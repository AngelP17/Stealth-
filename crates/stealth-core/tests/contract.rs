use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use proptest::prelude::*;
use std::io::Cursor;
use stealth_core::{compress, Error, Format, Options};

fn fixture(alpha: bool) -> Vec<u8> {
    let image = if alpha {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(64, 48, Rgba([10, 50, 90, 120])))
    } else {
        DynamicImage::ImageRgb8(RgbImage::from_fn(64, 48, |x, y| {
            Rgb([(x * 13 + y * 7) as u8, (x * y) as u8, (y * 17) as u8])
        }))
    };
    let mut buffer = Cursor::new(Vec::new());
    image.write_to(&mut buffer, ImageFormat::Png).unwrap();
    buffer.into_inner()
}

#[test]
fn encodes_decodable_images_in_all_formats() {
    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        let result = compress(&fixture(false), Options::new(100_000, format)).unwrap();
        assert!(result.bytes.len() <= 100_000);
        assert_eq!(result.bytes.len(), result.report.output_bytes);
        let decoded = image::load_from_memory(&result.bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 48));
    }
}

#[test]
fn impossible_target_is_an_error_with_actual_smallest_size() {
    let error = compress(&fixture(false), Options::new(1, Format::Jpeg)).unwrap_err();
    assert!(
        matches!(error, Error::TargetUnreachable { target_bytes: 1, closest_bytes } if closest_bytes > 1)
    );
}

#[test]
fn transparency_is_not_silently_lost() {
    let input = fixture(true);
    assert!(matches!(
        compress(&input, Options::new(100_000, Format::Jpeg)),
        Err(Error::AlphaLoss)
    ));
    let mut options = Options::new(100_000, Format::Jpeg);
    options.flatten_alpha = true;
    assert!(compress(&input, options).unwrap().report.flattened_alpha);
    let output = compress(&input, Options::new(100_000, Format::Webp)).unwrap();
    assert_eq!(
        image::load_from_memory(&output.bytes)
            .unwrap()
            .to_rgba8()
            .get_pixel(0, 0)[3],
        120
    );
}

#[test]
fn invalid_input_and_options_fail() {
    assert!(compress(b"not an image", Options::new(1000, Format::Jpeg)).is_err());
    assert!(matches!(
        compress(&fixture(false), Options::new(0, Format::Jpeg)),
        Err(Error::InvalidOptions(_))
    ));
}

#[test]
fn repeated_runs_are_deterministic() {
    let input = fixture(false);
    // 3000 bytes is feasible for this fixture (smallest reachable at quality 40 is ~1.6 KB)
    // but still tight enough that the search has to reject the high-quality samples.
    let options = Options::new(3000, Format::Jpeg);
    let a = compress(&input, options).unwrap();
    let b = compress(&input, options).unwrap();
    assert!(a.bytes.len() <= 3000);
    assert!(a.report.quality.unwrap() < options.max_quality);
    assert_eq!(a.bytes, b.bytes);
    assert_eq!(a.report.attempts, b.report.attempts);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    #[test]
    fn successful_results_never_exceed_target(target in 1usize..6000, q in 1u8..=100) {
        let mut options = Options::new(target, Format::Jpeg);
        options.min_quality = q;
        options.max_quality = 100;
        if let Ok(output) = compress(&fixture(false), options) {
            prop_assert!(output.bytes.len() <= target);
            prop_assert_eq!(output.bytes.len(), output.report.output_bytes);
            prop_assert!(image::load_from_memory(&output.bytes).is_ok());
        }
    }
}
