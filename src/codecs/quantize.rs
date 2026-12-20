//! Colour reduction shared by the palette encoders: median cut and nearest-colour search.

#[cfg(feature = "png")]
use crate::{ColorType, Error, Image, Quantizer, Result};
use crate::{collections::HashMap, prelude::*};

/// Median cut over the distinct colours, weighted by pixel count.
pub(super) fn median_cut(colors: &HashMap<[u8; 3], u32>, max: usize) -> Vec<[u8; 3]> {
    let mut boxes: Vec<Vec<([u8; 3], u32)>> = vec![colors.iter().map(|(&c, &n)| (c, n)).collect()];
    while boxes.len() < max {
        let split = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by_key(|(_, b)| {
                (0..3).map(|ch| channel_range(b, ch)).max().unwrap_or(0) as u64
                    * b.iter().map(|x| u64::from(x.1)).sum::<u64>()
            });
        let Some((i, _)) = split else { break };
        let mut b = boxes.swap_remove(i);
        let ch = (0..3).max_by_key(|&ch| channel_range(&b, ch)).unwrap_or(0);
        b.sort_unstable_by_key(|x| (x.0[ch], x.0));
        let half = b.iter().map(|x| u64::from(x.1)).sum::<u64>() / 2;
        let mut acc = 0;
        let mut cut = 1;
        for (k, x) in b.iter().enumerate() {
            acc += u64::from(x.1);
            if acc >= half {
                cut = (k + 1).min(b.len() - 1);
                break;
            }
        }
        let upper = b.split_off(cut);
        boxes.push(b);
        boxes.push(upper);
    }
    boxes
        .iter()
        .map(|b| {
            let total: u64 = b.iter().map(|x| u64::from(x.1)).sum::<u64>().max(1);
            let avg =
                |ch: usize| (b.iter().map(|x| u64::from(x.0[ch]) * u64::from(x.1)).sum::<u64>() + total / 2) / total;
            [avg(0) as u8, avg(1) as u8, avg(2) as u8]
        })
        .collect()
}

fn channel_range(b: &[([u8; 3], u32)], ch: usize) -> u8 {
    let lo = b.iter().map(|x| x.0[ch]).min().unwrap_or(0);
    let hi = b.iter().map(|x| x.0[ch]).max().unwrap_or(0);
    hi - lo
}

const INDEX_BITS: u32 = 8;
const INDEX_MASK: i32 = (1 << INDEX_BITS) - 1;

/// Nearest-colour search over a palette kept as per-channel arrays, so that the distance loop vectorises.
pub(super) struct NearestSearch {
    channels: [Vec<i32>; 3],
}

impl NearestSearch {
    pub(super) fn new(palette: &[[u8; 3]]) -> Self {
        Self {
            channels: core::array::from_fn(|ch| palette.iter().map(|p| i32::from(p[ch])).collect()),
        }
    }

    pub(super) fn find(&self, c: [u8; 3]) -> u8 {
        let [r, g, b] = &self.channels;
        let (cr, cg, cb) = (i32::from(c[0]), i32::from(c[1]), i32::from(c[2]));
        let packed = |(i, ((&r, &g), &b)): (usize, ((&i32, &i32), &i32))| {
            (((r - cr).pow(2) + (g - cg).pow(2) + (b - cb).pow(2)) << INDEX_BITS) | i as i32
        };
        ((r.iter().zip(g).zip(b).enumerate().map(packed)).min().unwrap_or(0) & INDEX_MASK) as u8
    }
}

#[cfg(feature = "png")]
const MAX_COLORS: usize = 256;

/// Snaps the colours of an 8-bit image to a median cut palette of at most `colors` entries (2 to 256), with Floyd-Steinberg
/// error diffusion when `dither`; alpha is kept and the result is RGB or RGBA.
#[cfg(feature = "png")]
pub(crate) fn reduce_colors(image: &Image, colors: u16, dither: bool, quantizer: Quantizer) -> Result<Image> {
    reduce(image, colors, None, dither, quantizer)
}

/// Like `reduce_colors`, but picks the fewest colours (2 to `max_colors`) whose RMS error per sample is within `max_error`.
#[cfg(feature = "png")]
pub(crate) fn reduce_colors_within(image: &Image, max_colors: u16, max_error: u8, dither: bool) -> Result<Image> {
    reduce(image, max_colors, Some(max_error), dither, Quantizer::MedianCut)
}

#[cfg(feature = "png")]
fn palette_error(counts: &HashMap<[u8; 3], u32>, palette: &[[u8; 3]]) -> f64 {
    let search = NearestSearch::new(palette);
    let (mut sum, mut total) = (0.0, 0.0);
    for (&c, &n) in counts {
        let got = palette[usize::from(search.find(c))];
        let sq: i32 = (0..3).map(|ch| (i32::from(c[ch]) - i32::from(got[ch])).pow(2)).sum();
        sum += f64::from(sq) * f64::from(n);
        total += f64::from(n) * 3.0;
    }
    (sum / total.max(1.0)).sqrt()
}

#[cfg(feature = "png")]
fn fewest_colors_within(counts: &HashMap<[u8; 3], u32>, max: usize, bound: f64) -> Vec<[u8; 3]> {
    let (mut lo, mut hi) = (2, max);
    let mut best = median_cut(counts, max);
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        let palette = median_cut(counts, mid);
        if palette_error(counts, &palette) <= bound {
            best = palette;
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    best
}

#[cfg(feature = "png")]
fn reduce(image: &Image, colors: u16, max_error: Option<u8>, dither: bool, quantizer: Quantizer) -> Result<Image> {
    let max = usize::from(colors);
    if !(2..=MAX_COLORS).contains(&max) {
        return Err(Error::unsupported("quantize", "colours must be 2..=256"));
    }
    if image.bits() != 8 {
        return Err(Error::unsupported("quantize", "needs 8-bit samples"));
    }
    let has_alpha = image.color().has_alpha();
    let color = if has_alpha { ColorType::Rgba } else { ColorType::Rgb };
    let converted = image.to_color(color);
    let samples = converted
        .as_u8()
        .ok_or_else(|| Error::unsupported("quantize", "needs 8-bit samples"))?;
    let channels = color.channels();
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut counts: HashMap<[u8; 3], u32> = HashMap::new();
    for px in samples.chunks_exact(channels) {
        *counts.entry([px[0], px[1], px[2]]).or_default() += 1;
    }
    if counts.len() <= max {
        return Ok(converted);
    }
    let palette = match max_error {
        Some(bound) => fewest_colors_within(&counts, max, f64::from(bound)),
        None => match quantizer {
            Quantizer::MedianCut => median_cut(&counts, max),
            Quantizer::NeuQuant { sample_factor } => {
                let pixels: Vec<[u8; 3]> = samples.chunks_exact(channels).map(|px| [px[0], px[1], px[2]]).collect();
                super::neuquant::palette(&pixels, max, sample_factor)
            }
        },
    };
    let search = NearestSearch::new(&palette);
    let mut out = samples.to_vec();
    let mut cache: HashMap<[u8; 3], [u8; 3]> = HashMap::new();
    let (mut row, mut next) = (vec![[0i32; 3]; w + 2], vec![[0i32; 3]; w + 2]);
    for y in 0..h {
        for x in 0..w {
            let at = (y * w + x) * channels;
            let k = x + 1;
            let src: [u8; 3] = core::array::from_fn(|c| samples[at + c]);
            let got = if dither {
                let want: [u8; 3] = core::array::from_fn(|c| (i32::from(src[c]) + row[k][c] / 16).clamp(0, 255) as u8);
                let got = palette[usize::from(search.find(want))];
                for c in 0..3 {
                    let diff = i32::from(want[c]) - i32::from(got[c]);
                    row[k + 1][c] += diff * 7;
                    next[k - 1][c] += diff * 3;
                    next[k][c] += diff * 5;
                    next[k + 1][c] += diff;
                }
                got
            } else {
                *cache
                    .entry(src)
                    .or_insert_with(|| palette[usize::from(search.find(src))])
            };
            out[at..at + 3].copy_from_slice(&got);
        }
        core::mem::swap(&mut row, &mut next);
        next.fill([0; 3]);
    }
    Image::from_u8(image.width(), image.height(), color, out)
}
