use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use stealth_core::{compress, Error, Format, Options};

fn fixture() -> (RgbaImage, Vec<u8>) {
    let pixels = RgbaImage::from_fn(31, 37, |x, y| {
        Rgba([(x * 5) as u8, (y * 4) as u8, 96, (x * 8) as u8])
    });
    let mut input = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(pixels.clone())
        .write_to(&mut input, ImageFormat::Png)
        .unwrap();
    (pixels, input.into_inner())
}

#[test]
fn opt_in_webp_is_vp8_budgeted_and_preserves_alpha() {
    let (pixels, input) = fixture();
    let mut options = Options::new(8192, Format::Webp);
    options.lossy_webp = true;
    let result = compress(&input, options).unwrap();
    assert!(result.bytes.windows(4).any(|chunk| chunk == b"VP8 "));
    assert_eq!(result.report.output_bytes, result.bytes.len());
    assert_eq!(result.report.webp_lossy, Some(true));
    assert_eq!(result.report.quality, Some(options.max_quality));
    assert_eq!(result.report.chroma, None);
    assert!(result.bytes.len() <= options.target_bytes);
    let decoded = image::load_from_memory(&result.bytes).unwrap().to_rgba8();
    assert_eq!(decoded.dimensions(), pixels.dimensions());
    assert!(decoded
        .pixels()
        .zip(pixels.pixels())
        .all(|(output, input)| output[3] == input[3]));
}

#[test]
fn lossy_webp_rejects_other_formats_and_impossible_budgets() {
    let (_, input) = fixture();
    let mut options = Options::new(1, Format::Webp);
    options.lossy_webp = true;
    assert!(matches!(
        compress(&input, options),
        Err(Error::TargetUnreachable {
            target_bytes: 1,
            ..
        })
    ));
    options.format = Format::Jpeg;
    assert!(matches!(
        compress(&input, options),
        Err(Error::InvalidOptions(_))
    ));
}

#[test]
fn default_webp_stays_lossless() {
    let (pixels, input) = fixture();
    let result = compress(&input, Options::new(8192, Format::Webp)).unwrap();
    assert_eq!(result.report.webp_lossy, None);
    assert!(result.bytes.windows(4).any(|chunk| chunk == b"VP8L"));
    let decoded = image::load_from_memory(&result.bytes).unwrap().to_rgba8();
    // RGB hidden beneath fully transparent pixels is not a straight-alpha display guarantee.
    assert!(decoded
        .pixels()
        .zip(pixels.pixels())
        .all(|(output, input)| output[3] == input[3] && (input[3] == 0 || output == input)));
}
