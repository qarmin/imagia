//! Rate-distortion layers: every block keeps the passes whose distortion drop per byte is above the threshold of the layer (EBCOT post-compression rate allocation, T.800 annex J.14).

use super::{EncodedBlock, dwt, t1};
use crate::{prelude::*, sync::OnceLock};

const MEASURED_LEVELS: usize = 6;
const MEASURE_LENGTH: usize = 2048;
const BISECTIONS: u32 = 48;
const IMPULSE: i32 = 1 << 14;

/// Slope of a block's truncation points on its convex hull: the pass count and the distortion drop per byte that reaching it pays.
pub(super) struct HullPoint {
    pub passes: u32,
    pub rate: f64,
    pub slope: f64,
}

/// Synthesis gains of the 1D low-pass and high-pass band of each decomposition level (index 0: level 1), as L2 norms.
type LevelGains = [(f64, f64); MEASURED_LEVELS];

fn inverse_levels(signal: &mut [f32], levels: usize, reversible: bool) {
    for level in (1..=levels).rev() {
        let stride = 1usize << (level - 1);
        if reversible {
            let mut lane: Vec<i32> = signal.iter().step_by(stride).map(|&v| v as i32).collect();
            let mut halves = vec![0; lane.len()];
            dwt::inverse_53(&mut lane, 0, &mut halves);
            for (slot, v) in signal.iter_mut().step_by(stride).zip(lane) {
                *slot = v as f32;
            }
        } else {
            let mut lane: Vec<f32> = signal.iter().step_by(stride).copied().collect();
            let mut halves = vec![0.0; lane.len()];
            dwt::inverse_97(&mut lane, 0, &mut halves);
            for (slot, v) in signal.iter_mut().step_by(stride).zip(lane) {
                *slot = v;
            }
        }
    }
}

fn measure_gains(reversible: bool) -> LevelGains {
    core::array::from_fn(|index| {
        let level = index + 1;
        let norm = |position: usize| {
            let mut signal = vec![0f32; MEASURE_LENGTH];
            signal[position] = IMPULSE as f32;
            inverse_levels(&mut signal, level, reversible);
            (signal.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>()).sqrt() / f64::from(IMPULSE)
        };
        let centre = (MEASURE_LENGTH / 2) >> level << level;
        (norm(centre), norm(centre + (1 << (level - 1))))
    })
}

fn gains(reversible: bool) -> &'static LevelGains {
    static REVERSIBLE: OnceLock<LevelGains> = OnceLock::new();
    static IRREVERSIBLE: OnceLock<LevelGains> = OnceLock::new();
    if reversible {
        REVERSIBLE.get_or_init(|| measure_gains(true))
    } else {
        IRREVERSIBLE.get_or_init(|| measure_gains(false))
    }
}

fn level_gains(level: usize, reversible: bool) -> (f64, f64) {
    let table = gains(reversible);
    let (low, high) = table[level.clamp(1, MEASURED_LEVELS) - 1];
    let beyond = level.saturating_sub(MEASURED_LEVELS);
    if beyond == 0 {
        return (low, high);
    }
    let (previous_low, previous_high) = table[MEASURED_LEVELS - 2];
    let growth = (low / previous_low, high / previous_high);
    (low * growth.0.powi(beyond as i32), high * growth.1.powi(beyond as i32))
}

/// Squared error in the image per squared unit of an error in a coefficient of a band: `horizontal` and `vertical` tell whether the band is high-pass in that direction, `level` is its decomposition level (1: finest).
pub(super) fn band_energy(level: usize, horizontal: bool, vertical: bool, reversible: bool) -> f64 {
    let (low, high) = level_gains(level, reversible);
    let pick = |is_high: bool| if is_high { high } else { low };
    let gain = pick(horizontal) * pick(vertical);
    gain * gain
}

/// The truncation points on the lower convex hull of rate and remaining distortion.
pub(super) fn hull(block: &EncodedBlock, style: u8) -> Vec<HullPoint> {
    if block.remaining.len() != block.passes as usize + 1 {
        return Vec::new();
    }
    let mut segment_start = vec![0u32];
    for segment in &block.segments {
        segment_start.push(segment_start.last().copied().unwrap_or(0) + segment.len() as u32);
    }
    let rate = |passes: u32| {
        if passes == 0 {
            0.0
        } else {
            let (segment, _) = t1::segment_of(passes - 1, style);
            f64::from(segment_start[segment] + block.pass_ends[passes as usize - 1])
        }
    };
    let slope = |from: (f64, f64), to: (f64, f64)| (from.1 - to.1) / (to.0 - from.0).max(f64::MIN_POSITIVE);
    let mut stack: Vec<(u32, (f64, f64))> = vec![(0, (0.0, block.remaining[0]))];
    for passes in 1..=block.passes {
        let point = (rate(passes), block.remaining[passes as usize]);
        if point.1 >= stack[stack.len() - 1].1.1 {
            continue;
        }
        while stack.len() >= 2 {
            let (top, before) = (stack[stack.len() - 1].1, stack[stack.len() - 2].1);
            if slope(top, point) >= slope(before, top) {
                stack.pop();
            } else {
                break;
            }
        }
        stack.push((passes, point));
    }
    stack
        .windows(2)
        .map(|pair| HullPoint {
            passes: pair[1].0,
            rate: pair[1].1.0,
            slope: slope(pair[0].1, pair[1].1),
        })
        .collect()
}

/// Slope thresholds of the layers but the last (which takes everything): layer `l` of `n` holds about `1 / 2^(n - 1 - l)` of the bytes, found by bisection on the slope.
pub(super) fn thresholds(hulls: &[Vec<HullPoint>], layers: u32) -> Vec<f64> {
    let bytes_at = |threshold: f64| -> f64 {
        hulls
            .iter()
            .map(|hull| {
                hull.iter()
                    .take_while(|point| point.slope >= threshold)
                    .last()
                    .map_or(0.0, |point| point.rate)
            })
            .sum()
    };
    let slopes = || hulls.iter().flatten().map(|point| point.slope);
    let total = bytes_at(0.0);
    let (steepest, shallowest) = (
        slopes().fold(f64::MIN_POSITIVE, f64::max),
        slopes().fold(f64::INFINITY, f64::min).max(f64::MIN_POSITIVE),
    );
    (1..layers)
        .map(|layer| {
            let wanted = total / f64::from(1u32 << (layers - layer).min(30));
            let (mut low, mut high) = (shallowest.ln(), steepest.ln());
            for _ in 0..BISECTIONS {
                let middle = f64::midpoint(low, high);
                if bytes_at(middle.exp()) > wanted {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            high.exp()
        })
        .collect()
}

/// Cumulative passes of a block after each layer.
pub(super) fn cumulative(block: &EncodedBlock, style: u8, thresholds: &[f64]) -> Vec<u32> {
    let points = hull(block, style);
    let mut out: Vec<u32> = thresholds
        .iter()
        .map(|&threshold| {
            points
                .iter()
                .take_while(|point| point.slope >= threshold)
                .last()
                .map_or(0, |point| point.passes)
        })
        .collect();
    out.push(block.passes);
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Profile, TilePartSplit};
    use crate::{ColorType, Image};

    fn picture() -> Image {
        let (w, h) = (96usize, 80usize);
        let mut state = 12345u32;
        let data = (0..w * h * 3)
            .map(|i| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let (x, y) = ((i / 3) % w, (i / 3) / w);
                let smooth = 128.0 + 90.0 * ((x as f64 / 9.0).sin() * (y as f64 / 13.0).cos());
                (smooth + f64::from(state >> 28) - 8.0).clamp(0.0, 255.0) as u8
            })
            .collect();
        Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap()
    }

    fn psnr(a: &Image, b: &Image) -> f64 {
        let (a, b) = (a.samples_u16(), b.samples_u16());
        let mse = a
            .iter()
            .zip(&b)
            .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
            .sum::<f64>()
            / a.len() as f64;
        10.0 * (255.0f64.powi(2) / mse.max(1e-9)).log10()
    }

    /// The codestream cut after its first `parts` tile-parts (one tile).
    fn first_parts(stream: &[u8], parts: usize) -> Vec<u8> {
        let mut at = stream.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
        let mut end = at;
        for _ in 0..parts {
            let length = u32::from_be_bytes(stream[at + 6..at + 10].try_into().unwrap()) as usize;
            end = at + length;
            at = end;
        }
        let mut cut = stream[..end].to_vec();
        cut.extend_from_slice(&[0xFF, 0xD9]);
        cut
    }

    fn encode(image: &Image, layers: u32, rd_layers: bool, quality: Option<u8>) -> Vec<u8> {
        crate::codecs::j2k::encode_profile(
            image,
            4,
            32,
            1,
            quality,
            Profile {
                layers,
                rd_layers,
                tile_split: TilePartSplit::Layer,
                ..Default::default()
            },
        )
        .unwrap()
    }

    /// Size and PSNR of the stream cut after each tile-part.
    fn curve(stream: &[u8], image: &Image, layers: usize) -> Vec<(f64, f64)> {
        (1..=layers)
            .map(|parts| {
                let cut = first_parts(stream, parts);
                (cut.len() as f64, psnr(&crate::decode(&cut).unwrap(), image))
            })
            .collect()
    }

    /// PSNR of the polyline through `points` (size, PSNR) at `size`, interpolated on a log size axis.
    fn interpolate(points: &[(f64, f64)], size: f64) -> Option<f64> {
        points.windows(2).find_map(|pair| {
            (pair[0].0..=pair[1].0).contains(&size).then(|| {
                let t = (size.ln() - pair[0].0.ln()) / (pair[1].0.ln() - pair[0].0.ln());
                pair[0].1 + t * (pair[1].1 - pair[0].1)
            })
        })
    }

    #[test]
    fn distortion_layers_lie_above_the_bit_plane_rate_distortion_curve() {
        let image = picture();
        for quality in [None, Some(90)] {
            let (by_plane, by_slope) = (encode(&image, 10, false, quality), encode(&image, 4, true, quality));
            assert_eq!(crate::decode(&by_slope).unwrap().width(), image.width());
            if quality.is_none() {
                assert_eq!(crate::decode(&by_slope).unwrap(), image);
            }
            let plane = curve(&by_plane, &image, 10);
            let slope = curve(&by_slope, &image, 3);
            let mut compared = 0;
            let mut total_gain = 0.0;
            for &(size, quality_db) in &slope {
                if let Some(reference) = interpolate(&plane, size) {
                    compared += 1;
                    total_gain += quality_db - reference;
                    assert!(
                        quality_db >= reference - 0.1,
                        "{quality:?}: {size} bytes {quality_db} dB vs {reference} dB"
                    );
                }
            }
            assert!(compared > 0, "{quality:?}: no layer falls inside the bit-plane curve");
            assert!(
                total_gain / f64::from(compared) > 0.5,
                "{quality:?}: mean gain {total_gain} dB over {compared}"
            );
        }
    }
}
