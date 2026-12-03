//! Executable evidence for the native beta's output contract.

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const BUDGET: u64 = 16_384;

fn run(input: &Path, output: &Path, format: &str, target: u64) -> (Output, Value) {
    let result = Command::new(env!("CARGO_BIN_EXE_stealth"))
        .arg(input)
        .arg("--out-dir")
        .arg(output)
        .args(["--format", format, "--target-size", &target.to_string()])
        .arg("--json")
        .output()
        .expect("launch the Stealth binary");
    let row = serde_json::from_slice(&result.stdout).unwrap_or_else(|error| {
        panic!(
            "expected one JSON line: {error}; stdout={}; stderr={}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
    });
    (result, row)
}

fn check_success(
    input: &Path,
    result: &Output,
    row: &Value,
    target: u64,
    format: ImageFormat,
    dimensions: (u32, u32),
) -> Vec<u8> {
    assert_eq!(result.status.code(), Some(0), "{row}");
    assert_eq!(row["status"], "ok", "{row}");
    let path = row["output"].as_str().expect("JSON output path");
    let bytes = fs::read(path).expect("read the published image");
    let len = bytes.len() as u64;
    let report = &row["report"];
    assert!(len <= target, "{len} bytes exceeded target {target}");
    assert_eq!(report["input_bytes"], fs::metadata(input).unwrap().len());
    assert_eq!(report["output_bytes"], len);
    assert_eq!(report["target_bytes"], target);
    assert_eq!(report["original_width"], dimensions.0);
    assert_eq!(report["original_height"], dimensions.1);
    assert_eq!(report["width"], dimensions.0);
    assert_eq!(report["height"], dimensions.1);
    assert_eq!(report["resized"], false);
    assert_eq!(report["flattened_alpha"], false);
    assert_eq!(image::guess_format(&bytes).unwrap(), format);
    let decoded = image::load_from_memory_with_format(&bytes, format).expect("decode output");
    assert_eq!((decoded.width(), decoded.height()), dimensions);
    bytes
}

fn check_failure(output: &Path, result: &Output, row: &Value) {
    assert_eq!(result.status.code(), Some(1), "{row}");
    assert_eq!(row["status"], "error", "{row}");
    assert!(row["error"].as_str().is_some_and(|text| !text.is_empty()));
    assert!(row.get("report").is_none(), "{row}");
    assert_eq!(fs::read_dir(output).unwrap().count(), 0);
}

#[test]
fn jpeg_png_and_webp_obey_budget_and_match_their_reports() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("prueba-宮城.png");
    let fixture = RgbImage::from_fn(48, 32, |x, y| {
        Rgb([(x * 5) as u8, (y * 7) as u8, ((x + y) * 3) as u8])
    });
    fixture.save(&input).unwrap();
    for (name, format) in [
        ("jpeg", ImageFormat::Jpeg),
        ("png", ImageFormat::Png),
        ("webp", ImageFormat::WebP),
    ] {
        let output = dir.path().join(name);
        let (result, row) = run(&input, &output, name, BUDGET);
        assert_eq!(row["report"]["format"], name);
        let bytes = check_success(&input, &result, &row, BUDGET, format, (48, 32));
        if format != ImageFormat::Jpeg {
            let decoded = image::load_from_memory(&bytes).unwrap().into_rgb8();
            assert_eq!(decoded, fixture, "{name} changed decoded RGB pixels");
        }
    }
}

#[test]
fn lossless_png_accepts_exact_budget_and_rejects_one_byte_less() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("alpha.png");
    let fixture = RgbaImage::from_fn(16, 16, |x, y| {
        Rgba([53, (y * 16) as u8, (x * 16) as u8, ((x + y) * 8) as u8])
    });
    fixture.save(&input).unwrap();

    let initial = dir.path().join("initial");
    let (result, row) = run(&input, &initial, "png", BUDGET);
    let bytes = check_success(&input, &result, &row, BUDGET, ImageFormat::Png, (16, 16));
    assert_eq!(
        image::load_from_memory(&bytes).unwrap().into_rgba8(),
        fixture
    );

    let exact = dir.path().join("exact");
    let target = bytes.len() as u64;
    let (result, row) = run(&input, &exact, "png", target);
    assert_eq!(
        check_success(&input, &result, &row, target, ImageFormat::Png, (16, 16)),
        bytes
    );

    let too_small = dir.path().join("too-small");
    let (result, row) = run(&input, &too_small, "png", target - 1);
    check_failure(&too_small, &result, &row);
    assert!(row["error"].as_str().unwrap().contains("infeasible"));
}

#[test]
fn truncated_png_and_unapproved_alpha_loss_publish_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.png");
    fs::write(&broken, b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0d").unwrap();
    let broken_out = dir.path().join("broken-output");
    let (result, row) = run(&broken, &broken_out, "png", BUDGET);
    check_failure(&broken_out, &result, &row);

    let input = dir.path().join("alpha.png");
    RgbaImage::from_pixel(16, 16, Rgba([42, 90, 130, 80]))
        .save(&input)
        .unwrap();
    let alpha_out = dir.path().join("alpha-output");
    let (result, row) = run(&input, &alpha_out, "jpeg", BUDGET);
    check_failure(&alpha_out, &result, &row);
    assert!(row["error"].as_str().unwrap().contains("transparency"));
}

#[test]
fn jpeg_exif_orientation_is_applied_before_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("rotated.jpg");
    let fixture = RgbImage::from_fn(48, 32, |x, _| {
        if x < 24 {
            Rgb([240, 10, 10])
        } else {
            Rgb([10, 10, 240])
        }
    });
    fixture.save(&input).unwrap();
    let encoded = fs::read(&input).unwrap();
    assert_eq!(&encoded[..2], b"\xff\xd8");
    // APP1: little-endian TIFF with a single SHORT orientation tag (6 = clockwise).
    let exif = b"\xff\xe1\x00\x22Exif\x00\x00II*\x00\x08\x00\x00\x00\
                 \x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00";
    let mut with_orientation = encoded[..2].to_vec();
    with_orientation.extend_from_slice(exif);
    with_orientation.extend_from_slice(&encoded[2..]);
    fs::write(&input, with_orientation).unwrap();

    let (result, row) = run(&input, &dir.path().join("out"), "png", BUDGET);
    let bytes = check_success(&input, &result, &row, BUDGET, ImageFormat::Png, (32, 48));
    let decoded = image::load_from_memory(&bytes).unwrap().into_rgb8();
    let top = decoded.get_pixel(16, 8);
    let bottom = decoded.get_pixel(16, 40);
    assert!(top[0] > top[2] && bottom[2] > bottom[0]);
}

#[cfg(windows)]
#[test]
fn long_unicode_paths_survive_the_cli_and_json_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    // Individual components stay under normal filesystem component limits.
    let mut nested = dir.path().to_path_buf();
    for _ in 0..8 {
        nested.push("long-stealth-beta-proof-directory");
    }
    let input = nested.join("prueba-宮城.png");
    assert!(input.as_os_str().len() > 260);
    fs::create_dir_all(&nested).unwrap();
    RgbImage::from_pixel(16, 16, Rgb([5, 100, 200]))
        .save(&input)
        .unwrap();
    let (result, row) = run(&input, &nested.join("out"), "png", BUDGET);
    check_success(&input, &result, &row, BUDGET, ImageFormat::Png, (16, 16));
}
