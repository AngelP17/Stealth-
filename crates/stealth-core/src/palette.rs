//! Deterministic indexed PNG for the explicit palette mode.
//! Coarsening to 16 buckets per channel bounds the histogram independently of image size.

use image::RgbaImage;
use std::cmp::Reverse;

const BINS: usize = 1 << 16;
const WEIGHTS: [u64; 4] = [2, 4, 1, 4];

#[derive(Clone, Copy, Default)]
struct Bin {
    count: u32,
    sum: [u64; 4],
}

#[derive(Clone, Copy)]
struct Color {
    key: usize,
    bin: Bin,
}

impl Bin {
    fn mean(self) -> [u8; 4] {
        self.sum
            .map(|sum| ((sum + u64::from(self.count) / 2) / u64::from(self.count)) as u8)
    }
}

fn key(pixel: &[u8]) -> usize {
    pixel
        .iter()
        .fold(0, |index, value| (index << 4) | usize::from(value >> 4))
}

fn split_axis(colors: &[Color]) -> (u64, usize) {
    let mut lo = [u8::MAX; 4];
    let mut hi = [0u8; 4];
    let mut count = 0;
    for color in colors {
        let mean = color.bin.mean();
        for axis in 0..4 {
            lo[axis] = lo[axis].min(mean[axis]);
            hi[axis] = hi[axis].max(mean[axis]);
        }
        count += u64::from(color.bin.count);
    }
    (0..4)
        .map(|axis| {
            let range = u64::from(hi[axis] - lo[axis]);
            (range * range * WEIGHTS[axis] * count, axis)
        })
        .max()
        .expect("four color channels")
}

fn partitions(colors: Vec<Color>, max_colors: usize) -> Vec<Vec<Color>> {
    if colors.is_empty() {
        return Vec::new();
    }
    let mut priorities = vec![split_axis(&colors)];
    let mut groups = vec![colors];
    while groups.len() < max_colors {
        let Some((_, axis, index)) = groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.len() > 1)
            .map(|(index, _)| {
                let (score, axis) = priorities[index];
                (score, axis, Reverse(index))
            })
            .max()
        else {
            break;
        };
        let group = &mut groups[index.0];
        group.sort_unstable_by_key(|color| (color.bin.mean()[axis], color.key));
        let half = group.iter().map(|color| color.bin.count).sum::<u32>() / 2;
        let mut count = 0;
        let mut split = 0;
        for color in group.iter().take(group.len() - 1) {
            count += color.bin.count;
            split += 1;
            if count >= half {
                break;
            }
        }
        let upper = group.split_off(split);
        priorities[index.0] = split_axis(group);
        priorities.push(split_axis(&upper));
        groups.push(upper);
    }
    groups
}

pub(crate) fn encode(image: &RgbaImage, max_colors: usize) -> Result<Vec<u8>, png::EncodingError> {
    let mut histogram = vec![Bin::default(); BINS];
    let mut transparent = false;
    for pixel in image.as_raw().chunks_exact(4) {
        if pixel[3] == 0 {
            transparent = true;
            continue;
        }
        let bin = &mut histogram[key(pixel)];
        bin.count += 1;
        for (sum, value) in bin.sum.iter_mut().zip(pixel) {
            *sum += u64::from(*value);
        }
    }
    let colors = histogram
        .into_iter()
        .enumerate()
        .filter(|(_, bin)| bin.count != 0)
        .map(|(key, bin)| Color { key, bin })
        .collect();
    let groups = partitions(colors, max_colors - usize::from(transparent));
    let mut lookup = vec![0u8; BINS];
    let mut rgb = Vec::with_capacity(max_colors * 3);
    let mut alpha = Vec::with_capacity(max_colors);
    if transparent {
        rgb.extend([0; 3]);
        alpha.push(0);
    }
    for group in groups {
        let index = alpha.len() as u8;
        let mut aggregate = Bin::default();
        for color in group {
            lookup[color.key] = index;
            aggregate.count += color.bin.count;
            for (total, value) in aggregate.sum.iter_mut().zip(color.bin.sum) {
                *total += value;
            }
        }
        let mean = aggregate.mean();
        rgb.extend_from_slice(&mean[..3]);
        alpha.push(mean[3]);
    }
    let indices: Vec<u8> = image
        .as_raw()
        .chunks_exact(4)
        .map(|pixel| {
            if pixel[3] == 0 {
                0
            } else {
                lookup[key(pixel)]
            }
        })
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width(), image.height());
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(rgb);
    if let Some(last) = alpha.iter().rposition(|&value| value != u8::MAX) {
        alpha.truncate(last + 1);
        encoder.set_trns(alpha);
    }
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&indices)?;
    writer.finish()?;
    Ok(out)
}
