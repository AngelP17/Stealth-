#![no_main]
use libfuzzer_sys::fuzz_target;
use stealth_core::{compress, Format, Options, MAX_DIMENSION, MAX_PIXELS};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn png_claiming(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut tagged = b"IHDR".to_vec();
    tagged.extend_from_slice(&ihdr);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    file.extend_from_slice(&13u32.to_be_bytes());
    file.extend_from_slice(&tagged);
    file.extend_from_slice(&crc32(&tagged).to_be_bytes());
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
    let canvas_w = width & 0x00FF_FFFF;
    let canvas_h = height & 0x00FF_FFFF;
    let mut vp8x = vec![0u8; 10];
    let w = canvas_w.saturating_sub(1);
    let h = canvas_h.saturating_sub(1);
    vp8x[4..7].copy_from_slice(&w.to_le_bytes()[..3]);
    vp8x[7..10].copy_from_slice(&h.to_le_bytes()[..3]);
    let mut body = b"WEBPVP8X".to_vec();
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&vp8x);
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() || data.len() > 256 * 1024 {
        return;
    }
    let input = if data.len() >= 9 && data[0] % 5 == 0 {
        let width = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
        let height = u32::from_le_bytes([data[5], data[6], data[7], data[8]]);
        match (data[0] / 5) % 3 {
            0 => png_claiming(width, height),
            1 => jpeg_claiming(width as u16, height as u16),
            _ => webp_claiming(width, height),
        }
    } else {
        data.to_vec()
    };
    let target = usize::from(data[0]).max(1);
    let mut options = Options::new(target, Format::Png);
    options.allow_resize = data.len() > 1 && data[1] & 1 != 0;
    options.min_short_edge = 16;
    match compress(&input, options) {
        Ok(output) => {
            assert!(output.bytes.len() <= target);
            assert!(output.report.width > 0 && output.report.height > 0);
            assert!(output.report.width <= MAX_DIMENSION && output.report.height <= MAX_DIMENSION);
            assert!(u64::from(output.report.width) * u64::from(output.report.height) <= MAX_PIXELS);
            assert_eq!(output.report.output_bytes, output.bytes.len());
        }
        Err(_) => {}
    }
});
