//! Browser adapter; the actual compression algorithm lives in stealth-core.
#![forbid(unsafe_code)]

use stealth_core::{compress, Format, Options, MAX_INPUT_BYTES};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct BrowserResult {
    bytes: Vec<u8>,
    report_json: String,
}

#[wasm_bindgen]
impl BrowserResult {
    pub fn take_bytes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }

    pub fn report_json(&self) -> String {
        self.report_json.clone()
    }
}

#[wasm_bindgen]
pub fn max_input_bytes() -> u32 {
    MAX_INPUT_BYTES as u32
}

#[wasm_bindgen]
pub fn compress_image(
    input: &[u8],
    target_bytes: u32,
    format: &str,
    min_quality: u8,
    allow_resize: bool,
    flatten_alpha: bool,
) -> Result<BrowserResult, JsValue> {
    let palette_colors = (format == "png-palette").then_some(128);
    let lossy_webp = format == "webp-lossy";
    let format = match format {
        "jpeg" => Format::Jpeg,
        "png" | "png-palette" => Format::Png,
        "webp" | "webp-lossy" => Format::Webp,
        _ => return Err(JsValue::from_str("Unsupported output format")),
    };
    let mut options = Options::new(target_bytes as usize, format);
    options.min_quality = min_quality;
    options.allow_resize = allow_resize;
    options.flatten_alpha = flatten_alpha;
    options.palette_colors = palette_colors;
    options.lossy_webp = lossy_webp;
    let encoded =
        compress(input, options).map_err(|error| JsValue::from_str(&error.to_string()))?;
    let report_json = serde_json::to_string(&encoded.report)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    Ok(BrowserResult {
        bytes: encoded.bytes,
        report_json,
    })
}
