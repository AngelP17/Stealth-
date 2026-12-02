//! Seeded, deterministic mutation stress test. NOT coverage-guided fuzzing and not a substitute
//! for `cargo +nightly fuzz run compress`; it exists so a stable toolchain (and CI) can still
//! hammer the decoders with hostile bytes. Same invariants as the fuzz target:
//! no panic, no pathological runtime, and `Ok` output never exceeds the target and decodes.
//!
//! `STEALTH_STRESS_ITERS` raises the iteration count (default is small enough for CI).
//! `STEALTH_STRESS_SEED` changes the PRNG seed. Failing inputs are written to the test tmp dir.

use image::{DynamicImage, ImageFormat, Luma, LumaA, Rgb, RgbImage};
use std::{
    io::Cursor,
    panic::{catch_unwind, AssertUnwindSafe},
    time::{Duration, Instant},
};
use stealth_core::{compress, Format, Options};

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }
}

fn encode(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image.write_to(&mut buffer, format).unwrap();
    buffer.into_inner()
}

fn seeds() -> Vec<Vec<u8>> {
    let rgb = DynamicImage::ImageRgb8(RgbImage::from_fn(24, 20, |x, y| {
        Rgb([(x * 10) as u8, (y * 12) as u8, ((x ^ y) * 9) as u8])
    }));
    let rgb16 = DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(12, 10, |x, y| {
        image::Rgb([(x * 5000) as u16, (y * 6000) as u16, 30_000])
    }));
    let gray_alpha = DynamicImage::ImageLumaA8(image::ImageBuffer::from_fn(16, 16, |x, y| {
        LumaA([(x * 15) as u8, (y * 15) as u8])
    }));
    let gray = DynamicImage::ImageLuma8(image::ImageBuffer::from_fn(16, 16, |x, y| {
        Luma([(x * y) as u8])
    }));
    vec![
        encode(&rgb, ImageFormat::Jpeg),
        encode(&rgb, ImageFormat::Png),
        encode(&rgb, ImageFormat::WebP),
        encode(&rgb16, ImageFormat::Png),
        encode(&gray_alpha, ImageFormat::Png),
        encode(&gray, ImageFormat::Jpeg),
    ]
}

const INTERESTING: [u32; 8] = [
    0,
    1,
    0x7FFF,
    0xFFFF,
    0x1_0000,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFF,
];

fn mutate(rng: &mut XorShift, seed: &[u8]) -> Vec<u8> {
    let mut data = seed.to_vec();
    for _ in 0..=rng.below(4) {
        if data.is_empty() {
            data.push(rng.next() as u8);
            continue;
        }
        let at = rng.below(data.len());
        match rng.below(7) {
            0 => data[at] ^= 1 << rng.below(8),
            1 => data[at] = [0x00, 0xFF, 0x7F, 0x80][rng.below(4)],
            2 => data.truncate(at),
            3 => {
                let end = (at + 1 + rng.below(16)).min(data.len());
                data.drain(at..end);
            }
            4 => {
                let end = (at + 1 + rng.below(32)).min(data.len());
                let chunk = data[at..end].to_vec();
                data.splice(at..at, chunk);
            }
            5 => {
                let extra: Vec<u8> = (0..1 + rng.below(8)).map(|_| rng.next() as u8).collect();
                data.splice(at..at, extra);
            }
            _ => {
                // Overwrite four bytes (both endiannesses) with boundary values: hits sizes,
                // dimensions and chunk lengths.
                let value = INTERESTING[rng.below(INTERESTING.len())];
                let bytes = if rng.below(2) == 0 {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                };
                for (i, b) in bytes.iter().enumerate() {
                    if let Some(slot) = data.get_mut(at + i) {
                        *slot = *b;
                    }
                }
            }
        }
    }
    data
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn mutated_inputs_never_panic_stall_or_break_the_size_contract() {
    let iterations = env_u64("STEALTH_STRESS_ITERS", 400);
    let mut rng = XorShift(env_u64("STEALTH_STRESS_SEED", 0x5EED_1234_ABCD_EF01) | 1);
    let seeds = seeds();
    let formats = [Format::Jpeg, Format::Png, Format::Webp];
    let slow_limit = Duration::from_secs(5);
    let (mut ok, mut rejected, mut slowest) = (0u64, 0u64, Duration::ZERO);

    for iteration in 0..iterations {
        let seed_index = rng.below(seeds.len());
        let input = mutate(&mut rng, &seeds[seed_index]);
        let format = formats[rng.below(formats.len())];
        let mut options = Options::new(2048 + rng.below(8192), format);
        options.allow_resize = rng.below(2) == 0;
        options.flatten_alpha = rng.below(2) == 0;
        options.min_short_edge = 1 + rng.below(32) as u32;

        let started = Instant::now();
        let outcome = catch_unwind(AssertUnwindSafe(|| compress(&input, options)));
        let elapsed = started.elapsed();
        slowest = slowest.max(elapsed);

        let failure = match &outcome {
            Err(_) => Some("panic".to_string()),
            Ok(_) if elapsed > slow_limit => Some(format!("took {elapsed:?}")),
            Ok(Ok(encoded)) => {
                if encoded.bytes.len() > options.target_bytes {
                    Some("output exceeds target".to_string())
                } else if image::load_from_memory(&encoded.bytes).is_err() {
                    Some("output does not decode".to_string())
                } else {
                    ok += 1;
                    None
                }
            }
            Ok(Err(_)) => {
                rejected += 1;
                None
            }
        };
        if let Some(reason) = failure {
            let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("stress-failure-{iteration}.bin"));
            std::fs::write(&path, &input).unwrap();
            panic!(
                "iteration {iteration}: {reason} (format {format:?}, options {options:?}); input saved to {}",
                path.display()
            );
        }
    }
    eprintln!(
        "mutation stress: {iterations} iterations, {ok} compressed, {rejected} rejected, slowest {slowest:?}"
    );
}
