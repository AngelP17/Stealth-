use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use stealth_core::{compress, Error, Format, Options};

fn fixture() -> Vec<u8> {
    let pixels = RgbaImage::from_fn(64, 64, |x, y| {
        if x < 16 {
            Rgba([0, 0, 0, 0])
        } else {
            Rgba([(x * 4) as u8, (y * 4) as u8, 96, 255])
        }
    });
    let mut input = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(pixels)
        .write_to(&mut input, ImageFormat::Png)
        .unwrap();
    input.into_inner()
}

#[test]
fn indexed_png_is_deterministic_decodable_and_budgeted() {
    let input = fixture();
    let mut options = Options::new(4096, Format::Png);
    options.palette_colors = Some(16);
    let result = compress(&input, options).unwrap();
    assert_eq!(result.report.output_bytes, result.bytes.len());
    assert_eq!(result.report.palette_color_limit, Some(16));
    assert!(result.bytes.len() <= options.target_bytes);
    assert_eq!(result.bytes[25], 3, "IHDR must indicate indexed color");
    let decoded = image::load_from_memory(&result.bytes).unwrap().to_rgba8();
    assert_eq!(decoded.dimensions(), (64, 64));
    assert_eq!(decoded[(0, 0)][3], 0);
    assert_eq!(decoded[(63, 63)][3], 255);
    assert_eq!(compress(&input, options).unwrap().bytes, result.bytes);
}

#[test]
fn indexed_png_rejects_impossible_budget_and_other_formats() {
    let input = fixture();
    let mut options = Options::new(1, Format::Png);
    options.palette_colors = Some(16);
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
fn default_png_remains_lossless() {
    let input = fixture();
    let result = compress(&input, Options::new(4096, Format::Png)).unwrap();
    assert_eq!(result.report.palette_color_limit, None);
    assert_eq!(
        image::load_from_memory(&input).unwrap().to_rgba8(),
        image::load_from_memory(&result.bytes).unwrap().to_rgba8()
    );
}
