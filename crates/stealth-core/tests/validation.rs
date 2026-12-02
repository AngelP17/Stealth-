//! Validation of the handoff's input-handling list: EXIF, 16-bit, animation, hostile headers,
//! truncation, resize fallback and bounded search. Fixtures are generated in code.

use image::{
    codecs::{jpeg::JpegEncoder, webp::WebPEncoder},
    DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, Luma, LumaA, Rgb, RgbImage, Rgba,
    RgbaImage,
};
use std::io::Cursor;
use stealth_core::{compress, Error, Format, Options};

fn encode(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image.write_to(&mut buffer, format).unwrap();
    buffer.into_inner()
}

fn noisy(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        let h = x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503) ^ (x * y);
        Rgb([h as u8, (h >> 8) as u8, (h >> 16) as u8])
    }))
}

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

#[test]
fn exif_orientation_is_applied() {
    // 64 wide x 48 tall JPEG tagged "rotate 90 degrees clockwise" (orientation 6).
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .write_image(noisy(64, 48).as_bytes(), 64, 48, ExtendedColorType::Rgb8)
        .unwrap();
    let mut exif = Vec::new();
    exif.extend_from_slice(b"Exif\0\0");
    exif.extend_from_slice(b"MM\0*\0\0\0\x08"); // big-endian TIFF header, IFD at offset 8
    exif.extend_from_slice(&[0, 1]); // one entry
    exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]); // Orientation = 6
    exif.extend_from_slice(&[0, 0, 0, 0]); // no next IFD
    let mut tagged = jpeg[..2].to_vec();
    tagged.extend_from_slice(&[0xFF, 0xE1]);
    tagged.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    tagged.extend_from_slice(&exif);
    tagged.extend_from_slice(&jpeg[2..]);

    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        let out = compress(&tagged, Options::new(1_000_000, format)).unwrap();
        let decoded = image::load_from_memory(&out.bytes).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (48, 64),
            "{format:?} output must be upright"
        );
        assert_eq!(
            (out.report.original_width, out.report.original_height),
            (48, 64)
        );
    }
    // Untagged input keeps its shape.
    let out = compress(&jpeg, Options::new(1_000_000, Format::Jpeg)).unwrap();
    assert_eq!((out.report.width, out.report.height), (64, 48));
}

#[test]
fn sixteen_bit_png_is_preserved_losslessly_as_png() {
    let source = DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(32, 24, |x, y| {
        image::Rgb([
            (x * 2001) as u16,
            (y * 2711) as u16,
            ((x + y) * 1303) as u16,
        ])
    }));
    let input = encode(&source, ImageFormat::Png);
    let out = compress(&input, Options::new(1_000_000, Format::Png)).unwrap();
    let decoded = image::load_from_memory(&out.bytes).unwrap();
    assert!(matches!(decoded, DynamicImage::ImageRgb16(_)));
    assert_eq!(decoded.to_rgb16(), source.to_rgb16());
}

#[test]
fn sixteen_bit_png_to_webp_is_eight_bit_but_close() {
    let source = DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(16, 16, |x, y| {
        image::Rgb([(x * 4000) as u16, (y * 4000) as u16, 40_000])
    }));
    let input = encode(&source, ImageFormat::Png);
    let out = compress(&input, Options::new(1_000_000, Format::Webp)).unwrap();
    let decoded = image::load_from_memory(&out.bytes).unwrap().to_rgb8();
    let expected = source.to_rgb8();
    assert_eq!(decoded, expected, "WebP output equals the 8-bit conversion");
}

#[test]
fn transparency_detection_covers_all_alpha_layouts() {
    let opaque16 = DynamicImage::ImageRgba16(image::ImageBuffer::from_pixel(
        8,
        8,
        image::Rgba([1000, 2000, 3000, u16::MAX]),
    ));
    let nearly16 = DynamicImage::ImageRgba16(image::ImageBuffer::from_pixel(
        8,
        8,
        image::Rgba([1000, 2000, 3000, 65_000]),
    ));
    let gray_alpha =
        DynamicImage::ImageLumaA8(image::ImageBuffer::from_pixel(8, 8, LumaA([90, 100])));
    let opaque_rgba = DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255])));
    let jpeg = Options::new(1_000_000, Format::Jpeg);

    // Fully opaque alpha channels are not "transparency": JPEG output is allowed.
    assert!(compress(&encode(&opaque16, ImageFormat::Png), jpeg).is_ok());
    assert!(compress(&encode(&opaque_rgba, ImageFormat::Png), jpeg).is_ok());
    // Any partial alpha, even one that rounds to 255 in 8 bits, is refused without --flatten.
    for image in [&nearly16, &gray_alpha] {
        assert!(matches!(
            compress(&encode(image, ImageFormat::Png), jpeg),
            Err(Error::AlphaLoss)
        ));
    }
    let mut flatten = jpeg;
    flatten.flatten_alpha = true;
    assert!(
        compress(&encode(&gray_alpha, ImageFormat::Png), flatten)
            .unwrap()
            .report
            .flattened_alpha
    );
}

#[test]
fn grayscale_and_palette_like_inputs_work_for_every_format() {
    let gray = DynamicImage::ImageLuma8(image::ImageBuffer::from_fn(40, 30, |x, y| {
        Luma([(x * 6 + y) as u8])
    }));
    let input = encode(&gray, ImageFormat::Png);
    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        let out = compress(&input, Options::new(1_000_000, format)).unwrap();
        let decoded = image::load_from_memory(&out.bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (40, 30));
    }
}

#[test]
fn apng_is_rejected_as_animated() {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_animated(2, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[255u8; 4 * 4 * 4]).unwrap();
        writer.write_image_data(&[0u8; 4 * 4 * 4]).unwrap();
        writer.finish().unwrap();
    }
    assert!(matches!(
        compress(&out, Options::new(100_000, Format::Png)),
        Err(Error::Animated)
    ));
}

#[test]
fn animated_webp_is_rejected() {
    // Wrap a real lossless frame into a minimal animated RIFF container (VP8X + ANIM + ANMF).
    let rgba = RgbaImage::from_pixel(4, 4, Rgba([9, 9, 9, 255]));
    let mut still = Vec::new();
    WebPEncoder::new_lossless(&mut still)
        .write_image(rgba.as_raw(), 4, 4, ExtendedColorType::Rgba8)
        .unwrap();
    let vp8l_chunk = &still[12..]; // everything after "RIFF<size>WEBP"
    let chunk = |tag: &[u8; 4], body: &[u8]| {
        let mut c = tag.to_vec();
        c.extend_from_slice(&(body.len() as u32).to_le_bytes());
        c.extend_from_slice(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    };
    let mut vp8x = vec![0b0000_0010, 0, 0, 0]; // animation flag
    vp8x.extend_from_slice(&[3, 0, 0, 3, 0, 0]); // canvas 4x4 (stored minus one)
    let anim = [0u8, 0, 0, 0, 0, 0];
    let mut anmf = vec![0u8; 12]; // x, y, width-1, height-1 (3 bytes each, little endian)
    anmf[6] = 3;
    anmf[9] = 3;
    anmf.extend_from_slice(&[10, 0, 0, 0]); // duration 10ms, flags 0
    anmf.extend_from_slice(vp8l_chunk);
    let mut body = b"WEBP".to_vec();
    body.extend(chunk(b"VP8X", &vp8x));
    body.extend(chunk(b"ANIM", &anim));
    body.extend(chunk(b"ANMF", &anmf));
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend(body);
    assert!(matches!(
        compress(&file, Options::new(100_000, Format::Webp)),
        Err(Error::Animated)
    ));
}

#[test]
fn hostile_png_header_is_rejected_without_decoding() {
    // Valid signature and CRC, but claims a 100000 x 100000 RGB image and has no pixel data.
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&100_000u32.to_be_bytes());
    ihdr.extend_from_slice(&100_000u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    file.extend_from_slice(&13u32.to_be_bytes());
    file.extend_from_slice(&ihdr);
    file.extend_from_slice(&crc32(&ihdr).to_be_bytes());
    let started = std::time::Instant::now();
    let result = compress(&file, Options::new(100_000, Format::Jpeg));
    assert!(result.is_err());
    assert!(started.elapsed().as_secs() < 2, "must fail fast");
}

#[test]
fn oversized_but_legal_dimensions_are_rejected() {
    // 9000 x 2 passes the pixel cap but exceeds the 8192 dimension cap.
    let wide = encode(
        &DynamicImage::ImageLuma8(image::ImageBuffer::new(9000, 2)),
        ImageFormat::Png,
    );
    assert!(compress(&wide, Options::new(1_000_000, Format::Png)).is_err());
    // 4100 x 4100 is within the dimension cap but over 16 megapixels.
    let big = encode(
        &DynamicImage::ImageLuma8(image::ImageBuffer::new(4100, 4100)),
        ImageFormat::Png,
    );
    assert!(matches!(
        compress(&big, Options::new(10_000_000, Format::Png)),
        Err(Error::ImageTooLarge)
    ));
}

#[test]
fn truncated_and_corrupted_inputs_never_panic_or_break_the_contract() {
    let image = noisy(48, 40);
    let inputs = [
        encode(&image, ImageFormat::Jpeg),
        encode(&image, ImageFormat::Png),
        encode(&image, ImageFormat::WebP),
    ];
    for original in &inputs {
        for cut in (0..original.len()).step_by(13) {
            check_contract(&original[..cut]);
        }
        for position in (0..original.len()).step_by(17) {
            let mut corrupted = original.clone();
            corrupted[position] ^= 0xA5;
            check_contract(&corrupted);
        }
    }
    check_contract(&[]);
    check_contract(&[0xFF; 3]);
}

fn check_contract(input: &[u8]) {
    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        let options = Options::new(20_000, format);
        if let Ok(out) = compress(input, options) {
            assert!(out.bytes.len() <= options.target_bytes);
            assert!(image::load_from_memory(&out.bytes).is_ok());
        }
    }
}

#[test]
fn resize_fallback_only_runs_when_enabled_and_meets_the_target() {
    let input = encode(&noisy(256, 192), ImageFormat::Png);
    let closest = match compress(&input, Options::new(1, Format::Jpeg)) {
        Err(Error::TargetUnreachable { closest_bytes, .. }) => closest_bytes,
        other => panic!("expected unreachable, got {other:?}"),
    };
    let target = closest / 2;

    // Off by default: refuses rather than silently changing dimensions.
    assert!(matches!(
        compress(&input, Options::new(target, Format::Jpeg)),
        Err(Error::TargetUnreachable { .. })
    ));

    let mut options = Options::new(target, Format::Jpeg);
    options.allow_resize = true;
    options.min_short_edge = 16;
    let out = compress(&input, options).unwrap();
    assert!(out.bytes.len() <= target);
    assert!(out.report.resized);
    assert!(out.report.width < 256 && out.report.height < 192);
    assert!(out.report.width.min(out.report.height) >= 16);
    // Aspect ratio is preserved within rounding.
    let ratio = f64::from(out.report.width) / f64::from(out.report.height);
    assert!((ratio - 256.0 / 192.0).abs() < 0.05);
    let decoded = image::load_from_memory(&out.bytes).unwrap();
    assert_eq!(
        (decoded.width(), decoded.height()),
        (out.report.width, out.report.height)
    );
}

#[test]
fn resize_never_goes_below_the_short_edge_floor() {
    let input = encode(&noisy(200, 150), ImageFormat::Png);
    let mut options = Options::new(1, Format::Jpeg);
    options.allow_resize = true;
    options.min_short_edge = 100;
    assert!(matches!(
        compress(&input, options),
        Err(Error::TargetUnreachable { closest_bytes, .. }) if closest_bytes > 1
    ));
}

#[test]
fn search_budget_is_bounded_even_when_everything_fails() {
    // 9 resize stages x 2 chroma stages x 8 probes is the hard ceiling for lossy output.
    let input = encode(&noisy(300, 300), ImageFormat::Png);
    let mut options = Options::new(1, Format::Jpeg);
    options.allow_resize = true;
    options.min_short_edge = 8;
    let started = std::time::Instant::now();
    assert!(compress(&input, options).is_err());
    assert!(started.elapsed().as_secs() < 60);

    // And on success the reported attempts never exceed the same ceiling.
    let mut ok = Options::new(20_000, Format::Jpeg);
    ok.allow_resize = true;
    let out = compress(&input, ok).unwrap();
    assert!(out.report.attempts <= 9 * 2 * 8);
}
