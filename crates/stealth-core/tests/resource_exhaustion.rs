//! Hostile dimensions and oversized buffers must fail before they become allocations.
//! These are bounded rejection checks, not a proof that every malformed file is safe.

use image::{DynamicImage, ImageFormat, RgbImage};
use std::time::Instant;
use stealth_core::{compress, Error, Format, Options, MAX_DIMENSION, MAX_INPUT_BYTES, MAX_PIXELS};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A real 1×1 PNG whose IHDR is then rewritten. The IDAT stays tiny.
fn png_claiming(width: u32, height: u32) -> Vec<u8> {
    let mut file = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut file, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, 0, 0]).unwrap();
        writer.finish().unwrap();
    }
    assert_eq!(&file[12..16], b"IHDR", "png encoder layout changed");
    file[16..20].copy_from_slice(&width.to_be_bytes());
    file[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&file[12..29]);
    file[29..33].copy_from_slice(&crc.to_be_bytes());
    file
}

fn jpeg_claiming(width: u16, height: u16) -> Vec<u8> {
    let mut sof = vec![0xFF, 0xC0, 0x00, 17, 8];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.extend_from_slice(&[3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    let mut file = vec![0xFF, 0xD8];
    file.extend(sof);
    file.extend_from_slice(&[0xFF, 0xD9]);
    file
}

fn webp_claiming(width: u32, height: u32) -> Vec<u8> {
    let canvas_w = (width & 0x00FF_FFFF).saturating_sub(1);
    let canvas_h = (height & 0x00FF_FFFF).saturating_sub(1);
    let mut vp8x = vec![0u8; 10];
    vp8x[4..7].copy_from_slice(&canvas_w.to_le_bytes()[..3]);
    vp8x[7..10].copy_from_slice(&canvas_h.to_le_bytes()[..3]);
    let mut body = b"WEBPVP8X".to_vec();
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&vp8x);
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

fn assert_rejected_quickly(input: &[u8], label: &str) {
    let started = Instant::now();
    let result = compress(input, Options::new(1_000_000, Format::Png));
    let elapsed = started.elapsed();
    assert!(result.is_err(), "{label} was accepted: {result:?}");
    assert!(elapsed.as_secs() < 2, "{label} took {elapsed:?}");
}

#[test]
fn input_byte_ceiling_is_exact() {
    let over = vec![0u8; MAX_INPUT_BYTES + 1];
    let started = Instant::now();
    assert!(matches!(
        compress(&over, Options::new(1_000, Format::Jpeg)),
        Err(Error::InputTooLarge)
    ));
    assert!(started.elapsed().as_millis() < 2_000);

    let boundary = vec![0u8; MAX_INPUT_BYTES];
    assert!(matches!(
        compress(&boundary, Options::new(1_000, Format::Jpeg)),
        Err(Error::Unsupported)
    ));
}

#[test]
fn claimed_dimensions_over_the_caps_fail_before_expanding() {
    let hostile = [
        ("png-zero", png_claiming(0, 1)),
        ("png-wide", png_claiming(MAX_DIMENSION + 1, 2)),
        ("png-tall", png_claiming(2, MAX_DIMENSION + 1)),
        ("png-pixels", png_claiming(4000, 4100)),
        ("png-huge", png_claiming(100_000, 100_000)),
        ("png-max", png_claiming(u32::MAX, u32::MAX)),
        ("jpeg-wide", jpeg_claiming(9000, 2)),
        ("jpeg-max", jpeg_claiming(u16::MAX, u16::MAX)),
        ("webp-huge", webp_claiming(100_000, 100_000)),
        ("webp-max-canvas", webp_claiming(0x00FF_FFFF, 0x00FF_FFFF)),
    ];
    for (label, input) in &hostile {
        assert!(input.len() < 4096, "{label} fixture itself must stay small");
        assert_rejected_quickly(input, label);
    }
    assert!(u64::from(4000u32) * u64::from(4100u32) > MAX_PIXELS);
}

#[test]
fn repeated_header_bombs_stay_bounded() {
    let bomb = png_claiming(100_000, 100_000);
    let started = Instant::now();
    for _ in 0..200 {
        assert!(matches!(
            compress(&bomb, Options::new(10_000, Format::Jpeg)),
            Err(Error::ImageTooLarge | Error::Unsupported | Error::Image(_))
        ));
    }
    assert!(
        started.elapsed().as_secs() < 5,
        "repeated bombs took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_real_image_under_the_caps_still_encodes() {
    let image = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 24, |x, y| {
        image::Rgb([(x * 3) as u8, (y * 5) as u8, 20])
    }));
    let mut buffer = std::io::Cursor::new(Vec::new());
    image.write_to(&mut buffer, ImageFormat::Png).unwrap();
    let out = compress(buffer.get_ref(), Options::new(1_000_000, Format::Png)).unwrap();
    assert!(out.bytes.len() <= 1_000_000);
    assert!(out.report.width <= MAX_DIMENSION && out.report.height <= MAX_DIMENSION);
}
