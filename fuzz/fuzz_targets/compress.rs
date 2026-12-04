#![no_main]
use libfuzzer_sys::fuzz_target;
use stealth_core::{compress, Error, Format, Options};

fuzz_target!(|data: &[u8]| {
    if data.len() < 5 || data.len() > 64 * 1024 {
        return;
    }
    let format = match data[0] % 3 {
        0 => Format::Jpeg,
        1 => Format::Png,
        _ => Format::Webp,
    };
    let target = usize::from(u16::from_le_bytes([data[1], data[2]])) + 1;
    let mut options = Options::new(target, format);
    options.min_quality = 1 + data[3] % 95;
    options.allow_resize = data[4] & 1 != 0;
    options.flatten_alpha = data[4] & 2 != 0;
    if format == Format::Png && data[4] & 4 != 0 {
        options.palette_colors = Some(16);
    }
    if format == Format::Webp && data[4] & 8 != 0 {
        options.lossy_webp = true;
    }
    options.min_short_edge = 16;
    match compress(&data[5..], options) {
        Ok(output) => {
            assert!(output.bytes.len() <= target);
            assert_eq!(output.report.output_bytes, output.bytes.len());
            assert_eq!(output.report.target_bytes, target);
            assert!(output.report.attempts <= 144);
            assert!(output.report.width > 0 && output.report.height > 0);
            if !options.allow_resize {
                assert!(!output.report.resized);
            }
            let decoded = image::load_from_memory(&output.bytes).expect("successful output must decode");
            assert_eq!((decoded.width(), decoded.height()), (output.report.width, output.report.height));
        }
        Err(Error::TargetUnreachable { target_bytes, closest_bytes }) => {
            assert_eq!(target_bytes, target);
            assert!(closest_bytes > target);
        }
        Err(_) => {}
    }
});
