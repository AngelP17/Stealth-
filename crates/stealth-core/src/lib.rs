//! Bounded target-size image compression. No filesystem or network access.
#![forbid(unsafe_code)]

use image::codecs::{
    jpeg::JpegDecoder,
    png::{CompressionType, FilterType, PngDecoder, PngEncoder},
    webp::{WebPDecoder, WebPEncoder},
};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageEncoder, ImageFormat, Limits};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io::Cursor;
use thiserror::Error;

mod palette;

pub const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 16_000_000;
pub const MAX_DIMENSION: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_RESIZE_STEPS: u8 = 8;
// The experimental VP8 backend allocates analysis buffers in addition to RGBA.
const MAX_LOSSY_WEBP_PIXELS: u64 = 4_000_000;
const PROBES_PER_STAGE: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Jpeg,
    Png,
    Webp,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Chroma {
    Full,
    Subsampled,
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub target_bytes: usize,
    pub format: Format,
    pub min_quality: u8,
    pub max_quality: u8,
    pub allow_resize: bool,
    pub min_short_edge: u32,
    pub flatten_alpha: bool,
    /// Opt in to indexed PNG with this maximum number of palette entries.
    pub palette_colors: Option<u16>,
    /// Opt in to quality-controlled VP8 encoding; WebP remains lossless by default.
    pub lossy_webp: bool,
}

impl Options {
    pub fn new(target_bytes: usize, format: Format) -> Self {
        Self {
            target_bytes,
            format,
            min_quality: 40,
            max_quality: 95,
            allow_resize: false,
            min_short_edge: 128,
            flatten_alpha: false,
            palette_colors: None,
            lossy_webp: false,
        }
    }

    /// Checks option invariants. `compress` calls this too; front ends can call it
    /// first to fail a whole batch before touching any input.
    pub fn validate(self) -> Result<(), Error> {
        if self.target_bytes == 0 {
            return Err(Error::InvalidOptions("target must be positive"));
        }
        if self.min_quality == 0 || self.max_quality > 100 || self.min_quality > self.max_quality {
            return Err(Error::InvalidOptions(
                "quality range must be within 1..=100",
            ));
        }
        if self
            .palette_colors
            .is_some_and(|colors| self.format != Format::Png || !(2..=256).contains(&colors))
        {
            return Err(Error::InvalidOptions(
                "palette color limit must be 2..=256 and requires PNG output",
            ));
        }
        if self.lossy_webp && self.format != Format::Webp {
            return Err(Error::InvalidOptions("lossy WebP requires WebP output"));
        }
        if self.min_short_edge == 0 || self.min_short_edge > MAX_DIMENSION {
            return Err(Error::InvalidOptions("invalid minimum short edge"));
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid options: {0}")]
    InvalidOptions(&'static str),
    #[error("input exceeds {MAX_INPUT_BYTES} bytes")]
    InputTooLarge,
    #[error("image exceeds dimension, pixel or decoded-byte limit")]
    ImageTooLarge,
    #[error("unsupported input: only static JPEG, PNG and WebP are accepted")]
    Unsupported,
    #[error("animated input is not supported")]
    Animated,
    #[error("JPEG would lose transparency; use PNG/WebP or explicitly flatten alpha")]
    AlphaLoss,
    #[error("target {target_bytes} bytes is infeasible within the search budget; smallest observed {closest_bytes} bytes")]
    TargetUnreachable {
        target_bytes: usize,
        closest_bytes: usize,
    },
    #[error("image codec error: {0}")]
    Image(#[from] image::ImageError),
    #[error("JPEG encoder error: {0}")]
    Jpeg(String),
    #[error("indexed PNG encoder error: {0}")]
    IndexedPng(#[from] png::EncodingError),
    #[error("lossy WebP requires an encoding frame of at most {MAX_LOSSY_WEBP_PIXELS} pixels; enable resizing or choose lossless WebP")]
    LossyWebpTooLarge,
    #[error("lossy WebP encoder error: {0}")]
    LossyWebp(String),
    #[error("experimental lossy WebP produced output an independent decoder rejected ({0}); no file was written, use lossless WebP")]
    LossyWebpUndecodable(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub target_bytes: usize,
    pub original_width: u32,
    pub original_height: u32,
    pub width: u32,
    pub height: u32,
    pub format: Format,
    pub quality: Option<u8>,
    pub chroma: Option<Chroma>,
    pub attempts: usize,
    pub resized: bool,
    pub flattened_alpha: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette_color_limit: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webp_lossy: Option<bool>,
}

#[derive(Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub report: Report,
}

fn decoder_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits
}

fn decode_checked(mut decoder: impl ImageDecoder) -> Result<DynamicImage, Error> {
    let (width, height) = decoder.dimensions();
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || decoder.total_bytes() > MAX_DECODE_BYTES
    {
        return Err(Error::ImageTooLarge);
    }
    decoder.set_limits(decoder_limits())?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn decode(input: &[u8]) -> Result<DynamicImage, Error> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(Error::InputTooLarge);
    }
    let reader = Cursor::new(input);
    match image::guess_format(input).map_err(|_| Error::Unsupported)? {
        ImageFormat::Jpeg => decode_checked(JpegDecoder::new(reader)?),
        ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(reader, decoder_limits())?;
            if decoder.is_apng()? {
                return Err(Error::Animated);
            }
            decode_checked(decoder)
        }
        ImageFormat::WebP => {
            let decoder = WebPDecoder::new(reader)?;
            if decoder.has_animation() {
                return Err(Error::Animated);
            }
            decode_checked(decoder)
        }
        _ => Err(Error::Unsupported),
    }
}

/// Codecs expose the encoding knobs used by the search, not an assumption of monotonicity.
trait Codec {
    fn lossy(&self) -> bool;
    fn encode(&self, image: &DynamicImage, quality: u8, chroma: Chroma) -> Result<Vec<u8>, Error>;
}

impl Codec for Format {
    fn lossy(&self) -> bool {
        *self == Self::Jpeg
    }

    fn encode(&self, image: &DynamicImage, quality: u8, chroma: Chroma) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        let (width, height) = image.dimensions();
        match self {
            Self::Jpeg => {
                let rgb = match image.as_rgb8() {
                    Some(rgb) => Cow::Borrowed(rgb),
                    None => Cow::Owned(image.to_rgb8()),
                };
                let mut encoder = jpeg_encoder::Encoder::new(&mut out, quality);
                encoder.set_sampling_factor(match chroma {
                    Chroma::Full => jpeg_encoder::SamplingFactor::F_1_1,
                    Chroma::Subsampled => jpeg_encoder::SamplingFactor::F_2_2,
                });
                encoder
                    .encode(
                        rgb.as_raw(),
                        width as u16,
                        height as u16,
                        jpeg_encoder::ColorType::Rgb,
                    )
                    .map_err(|e| Error::Jpeg(e.to_string()))?;
            }
            Self::Png => {
                let color = image.color();
                PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
                    .write_image(image.as_bytes(), width, height, color.into())?;
            }
            Self::Webp => {
                let rgba = match image.as_rgba8() {
                    Some(rgba) => Cow::Borrowed(rgba),
                    None => Cow::Owned(image.to_rgba8()),
                };
                WebPEncoder::new_lossless(&mut out).write_image(
                    rgba.as_raw(),
                    width,
                    height,
                    image::ExtendedColorType::Rgba8,
                )?;
            }
        }
        Ok(out)
    }
}

struct IndexedPng(u16);

impl Codec for IndexedPng {
    fn lossy(&self) -> bool {
        // Palette colors are controlled by an explicit cap rather than a quality scale.
        false
    }

    fn encode(&self, image: &DynamicImage, _: u8, _: Chroma) -> Result<Vec<u8>, Error> {
        let rgba = match image.as_rgba8() {
            Some(rgba) => Cow::Borrowed(rgba),
            None => Cow::Owned(image.to_rgba8()),
        };
        Ok(palette::encode(&rgba, usize::from(self.0))?)
    }
}

struct LossyWebp;

impl Codec for LossyWebp {
    fn lossy(&self) -> bool {
        true
    }

    fn encode(&self, image: &DynamicImage, quality: u8, _: Chroma) -> Result<Vec<u8>, Error> {
        let rgba = match image.as_rgba8() {
            Some(rgba) => Cow::Borrowed(rgba),
            None => Cow::Owned(image.to_rgba8()),
        };
        let config = webp_rust::LossyEncodingConfig {
            quality: f32::from(quality),
            method: 2,
            ..webp_rust::LossyEncodingConfig::default()
        };
        let bytes = webp_rust::encoder::encode_lossy_rgba_to_webp_with_config(
            rgba.width() as usize,
            rgba.height() as usize,
            rgba.as_raw(),
            &config,
        )
        .map_err(|error| Error::LossyWebp(error.to_string()))?;
        verify_lossy_webp(&bytes, rgba.width(), rgba.height())?;
        Ok(bytes)
    }
}

/// The lossy encoder is experimental, so every candidate is decoded by the
/// independent `image-webp` decoder before it can be returned. Undecodable or
/// mis-sized output is a hard failure, never a file on disk.
fn verify_lossy_webp(bytes: &[u8], width: u32, height: u32) -> Result<(), Error> {
    let undecodable = |reason: String| Error::LossyWebpUndecodable(reason);
    let decoder =
        WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| undecodable(e.to_string()))?;
    let (w, h) = decoder.dimensions();
    if (w, h) != (width, height) {
        return Err(undecodable(format!(
            "decoded as {w}x{h}, expected {width}x{height}"
        )));
    }
    DynamicImage::from_decoder(decoder).map_err(|e| undecodable(e.to_string()))?;
    Ok(())
}

#[derive(Debug)]
struct Candidate {
    bytes: Vec<u8>,
    quality: u8,
    chroma: Chroma,
}

/// Counters shared across every stage of one `compress` call.
#[derive(Debug)]
struct Stats {
    attempts: usize,
    closest: usize,
}

impl Stats {
    const fn new() -> Self {
        Self {
            attempts: 0,
            closest: usize::MAX,
        }
    }
}

fn probe(
    codec: &dyn Codec,
    image: &DynamicImage,
    options: Options,
    chroma: Chroma,
    quality: u8,
    stats: &mut Stats,
    best: &mut Option<Candidate>,
) -> Result<(), Error> {
    let bytes = codec.encode(image, quality, chroma)?;
    stats.attempts += 1;
    stats.closest = stats.closest.min(bytes.len());
    if bytes.len() <= options.target_bytes && best.as_ref().is_none_or(|old| quality > old.quality)
    {
        *best = Some(Candidate {
            bytes,
            quality,
            chroma,
        });
    }
    Ok(())
}

/// Sample the entire range before refining near the best feasible sample.
/// This is a bounded heuristic: arbitrary non-monotonic curves cannot be optimized exactly
/// without exhaustive search. The byte ceiling is exact regardless of search quality.
fn search_stage(
    codec: &dyn Codec,
    image: &DynamicImage,
    options: Options,
    chroma: Chroma,
    stats: &mut Stats,
) -> Result<Option<Candidate>, Error> {
    let mut best = None;
    let mut seen = BTreeSet::new();
    let lo = u16::from(options.min_quality);
    let hi = u16::from(options.max_quality);
    let coarse = if codec.lossy() { 5 } else { 1 };
    for i in 0..coarse {
        let q = if coarse == 1 {
            hi as u8
        } else {
            (hi - (hi - lo) * i / (coarse - 1)) as u8
        };
        if seen.insert(q) {
            probe(codec, image, options, chroma, q, stats, &mut best)?;
            if best
                .as_ref()
                .is_some_and(|b| b.quality == options.max_quality)
            {
                return Ok(best);
            }
        }
    }
    if codec.lossy() {
        while seen.len() < PROBES_PER_STAGE {
            let Some(current) = best.as_ref().map(|b| b.quality) else {
                break;
            };
            let next = seen
                .range((
                    std::ops::Bound::Excluded(current),
                    std::ops::Bound::Unbounded,
                ))
                .next()
                .copied()
                .unwrap_or(options.max_quality);
            if next <= current.saturating_add(1) {
                break;
            }
            let q = current + (next - current) / 2;
            if !seen.insert(q) {
                break;
            }
            probe(codec, image, options, chroma, q, stats, &mut best)?;
        }
    }
    Ok(best)
}

/// True when any pixel is not fully opaque. Checks in the native sample type so no
/// full-size converted copy is allocated.
fn has_transparency(image: &DynamicImage) -> bool {
    match image {
        DynamicImage::ImageLumaA8(i) => i.pixels().any(|p| p[1] != u8::MAX),
        DynamicImage::ImageRgba8(i) => i.pixels().any(|p| p[3] != u8::MAX),
        DynamicImage::ImageLumaA16(i) => i.pixels().any(|p| p[1] != u16::MAX),
        DynamicImage::ImageRgba16(i) => i.pixels().any(|p| p[3] != u16::MAX),
        DynamicImage::ImageRgba32F(i) => i.pixels().any(|p| p[3] < 1.0),
        _ => false,
    }
}

fn flatten_white(image: &DynamicImage) -> DynamicImage {
    let rgba = match image.as_rgba8() {
        Some(rgba) => Cow::Borrowed(rgba),
        None => Cow::Owned(image.to_rgba8()),
    };
    let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let a = u32::from(p[3]);
        image::Rgb(std::array::from_fn(|c| {
            ((u32::from(p[c]) * a + 255 * (255 - a) + 127) / 255) as u8
        }))
    });
    DynamicImage::ImageRgb8(rgb)
}

fn next_dimensions(width: u32, height: u32, floor: u32) -> Option<(u32, u32)> {
    let short = width.min(height);
    if short <= floor {
        return None;
    }
    let next_short = (short * 4 / 5).max(floor);
    let w = (u64::from(width) * u64::from(next_short) / u64::from(short)) as u32;
    let h = (u64::from(height) * u64::from(next_short) / u64::from(short)) as u32;
    Some((w.max(1), h.max(1)))
}

/// Returns bytes only when the exact byte count fits the requested target.
pub fn compress(input: &[u8], options: Options) -> Result<Encoded, Error> {
    options.validate()?;
    let decoded = decode(input)?;
    let (original_width, original_height) = decoded.dimensions();
    let has_alpha = has_transparency(&decoded);
    if options.format == Format::Jpeg && has_alpha && !options.flatten_alpha {
        return Err(Error::AlphaLoss);
    }
    let flattened_alpha = options.format == Format::Jpeg && has_alpha;
    let original = if flattened_alpha {
        flatten_white(&decoded)
    } else {
        decoded
    };
    // Normalize once instead of allocating a full converted buffer at every probe.
    // JPEG and WebP are deliberately 8-bit; PNG keeps its native pixel layout.
    let original = match options.format {
        Format::Jpeg => DynamicImage::ImageRgb8(original.into_rgb8()),
        Format::Webp => DynamicImage::ImageRgba8(original.into_rgba8()),
        Format::Png if options.palette_colors.is_some() => {
            DynamicImage::ImageRgba8(original.into_rgba8())
        }
        Format::Png => original,
    };
    let indexed = options.palette_colors.map(IndexedPng);
    let codec: &dyn Codec = match (&indexed, options.lossy_webp) {
        (Some(codec), _) => codec,
        (None, true) => &LossyWebp,
        (None, false) => &options.format,
    };
    let mut dimensions = (original_width, original_height);
    let mut stats = Stats::new();
    for step in 0..=MAX_RESIZE_STEPS {
        if options.lossy_webp
            && u64::from(dimensions.0) * u64::from(dimensions.1) > MAX_LOSSY_WEBP_PIXELS
        {
            if !options.allow_resize {
                return Err(Error::LossyWebpTooLarge);
            }
            dimensions = next_dimensions(dimensions.0, dimensions.1, options.min_short_edge)
                .ok_or(Error::LossyWebpTooLarge)?;
            continue;
        }
        let resized = step > 0;
        let reduced;
        let frame = if resized {
            reduced = original.resize_exact(
                dimensions.0,
                dimensions.1,
                image::imageops::FilterType::Lanczos3,
            );
            &reduced
        } else {
            &original
        };
        let chromas: &[Chroma] = if options.format.lossy() {
            &[Chroma::Full, Chroma::Subsampled]
        } else {
            &[Chroma::Full]
        };
        for &chroma in chromas {
            if let Some(candidate) = search_stage(codec, frame, options, chroma, &mut stats)? {
                let report = Report {
                    input_bytes: input.len(),
                    output_bytes: candidate.bytes.len(),
                    target_bytes: options.target_bytes,
                    original_width,
                    original_height,
                    width: dimensions.0,
                    height: dimensions.1,
                    format: options.format,
                    quality: codec.lossy().then_some(candidate.quality),
                    chroma: options.format.lossy().then_some(candidate.chroma),
                    attempts: stats.attempts,
                    resized,
                    flattened_alpha,
                    palette_color_limit: options.palette_colors,
                    webp_lossy: options.lossy_webp.then_some(true),
                };
                return Ok(Encoded {
                    bytes: candidate.bytes,
                    report,
                });
            }
        }
        if !options.allow_resize {
            break;
        }
        match next_dimensions(dimensions.0, dimensions.1, options.min_short_edge) {
            Some(next) => dimensions = next,
            None => break,
        }
    }
    if stats.attempts == 0 {
        return Err(Error::LossyWebpTooLarge);
    }
    Err(Error::TargetUnreachable {
        target_bytes: options.target_bytes,
        closest_bytes: stats.closest,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn lossy_webp_guard_rejects_undecodable_output() {
        use super::{verify_lossy_webp, Chroma, Codec, Error, LossyWebp};
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(32, 24, |x, y| {
            image::Rgba([(x * 8) as u8, (y * 10) as u8, 128, 255])
        }));
        let good = LossyWebp.encode(&image, 75, Chroma::Full).unwrap();
        verify_lossy_webp(&good, 32, 24).unwrap();
        assert!(matches!(
            verify_lossy_webp(&good, 31, 24),
            Err(Error::LossyWebpUndecodable(_))
        ));
        for cut in [good.len() / 2, 20, 0] {
            assert!(matches!(
                verify_lossy_webp(&good[..cut], 32, 24),
                Err(Error::LossyWebpUndecodable(_))
            ));
        }
        let mut corrupt = good.clone();
        let end = corrupt.len();
        corrupt[30..end].iter_mut().for_each(|b| *b = 0xFF);
        assert!(verify_lossy_webp(&corrupt, 32, 24).is_err());
    }

    use super::*;

    struct NonMonotonic;

    impl Codec for NonMonotonic {
        fn lossy(&self) -> bool {
            true
        }

        fn encode(&self, _: &DynamicImage, q: u8, _: Chroma) -> Result<Vec<u8>, Error> {
            Ok(vec![0; if q == 80 || q == 90 { 10 } else { 100 }])
        }
    }

    #[test]
    fn search_can_find_feasible_candidate_even_when_quality_floor_fails() {
        let mut options = Options::new(20, Format::Jpeg);
        options.min_quality = 60;
        options.max_quality = 100;
        let mut stats = Stats::new();
        let result = search_stage(
            &NonMonotonic,
            &DynamicImage::new_rgb8(1, 1),
            options,
            Chroma::Full,
            &mut stats,
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.quality, 90);
        assert!(stats.attempts <= PROBES_PER_STAGE);
        assert_eq!(stats.closest, 10);
    }

    #[test]
    fn resize_respects_floor() {
        assert_eq!(next_dimensions(200, 100, 80), Some((160, 80)));
        assert_eq!(next_dimensions(160, 80, 80), None);
    }
}
