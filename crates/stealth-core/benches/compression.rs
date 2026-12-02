use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::{hint::black_box, io::Cursor, time::Instant};
use stealth_core::{compress, Format, Options};

fn main() {
    let fixture = DynamicImage::ImageRgb8(RgbImage::from_fn(1024, 768, |x, y| {
        Rgb([(x * 31 + y * 17) as u8, (x ^ y) as u8, (x * y) as u8])
    }));
    let mut source = Cursor::new(Vec::new());
    fixture.write_to(&mut source, ImageFormat::Png).unwrap();
    let input = source.into_inner();
    for target in [100_000, 200_000, 500_000] {
        let mut options = Options::new(target, Format::Jpeg);
        options.allow_resize = true;
        let _ = compress(&input, options);
        let mut times = Vec::new();
        let mut output = None;
        for _ in 0..5 {
            let start = Instant::now();
            let result = black_box(compress(black_box(&input), options));
            times.push(start.elapsed().as_micros());
            output = Some(result);
        }
        times.sort_unstable();
        match output.unwrap() {
            Ok(result) => println!(
                "target={},median_us={},bytes={},attempts={},width={},height={}",
                target,
                times[2],
                result.bytes.len(),
                result.report.attempts,
                result.report.width,
                result.report.height
            ),
            Err(error) => println!("target={},median_us={},error={}", target, times[2], error),
        }
    }
}
