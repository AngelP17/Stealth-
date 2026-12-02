#![no_main]
use libfuzzer_sys::fuzz_target;
use stealth_core::{compress, Format, Options};

fuzz_target!(|data: &[u8]| {
    if data.len() > 64 * 1024 {
        return;
    }
    let Some((&selector, input)) = data.split_first() else { return };
    let format = match selector % 3 {
        0 => Format::Jpeg,
        1 => Format::Png,
        _ => Format::Webp,
    };
    let options = Options::new(4096, format);
    if let Ok(output) = compress(input, options) {
        assert!(output.bytes.len() <= options.target_bytes);
        assert_eq!(output.report.output_bytes, output.bytes.len());
    }
});
