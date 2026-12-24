//! Noise synthesis of a frame (ISO 18181-1 section on noise): per group xorshift128+ random planes, a 5x5 high pass convolution and the luminance dependent strength added to XYB samples. Ported from `jxl-render` 0.12.4 `features/noise.rs` (MIT/Apache), computed on frame sized planes instead of group subgrids.

use super::{bitreader::BitReader, vardct::hf_dequant::SamplePlane};
use crate::{Result, prelude::*, threading::map_parallel};

const LANES: usize = 8;
const MIN_STRENGTH: f32 = 1e-3;

/// The 8 point strength curve of the frame header noise bundle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NoiseParams {
    pub lut: [f32; 8],
}

impl NoiseParams {
    pub(crate) fn read(r: &mut BitReader) -> Result<Self> {
        let mut lut = [0.0f32; 8];
        for slot in &mut lut {
            *slot = r.read(10)? as f32 / 1024.0;
        }
        Ok(Self { lut })
    }

    /// Whether the noise is drawn: like libjxl, a curve that nowhere exceeds the smallest step counts as empty.
    pub(crate) fn has_any(&self) -> bool {
        self.lut.iter().any(|&strength| strength > MIN_STRENGTH)
    }
}

fn split_mix_64(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

struct XorShift128Plus {
    s0: [u64; LANES],
    s1: [u64; LANES],
}

impl XorShift128Plus {
    fn new(seed0: u64, seed1: u64) -> Self {
        let mut s0 = [0u64; LANES];
        let mut s1 = [0u64; LANES];
        s0[0] = split_mix_64(seed0.wrapping_add(0x9E37_79B9_7F4A_7C15));
        s1[0] = split_mix_64(seed1.wrapping_add(0x9E37_79B9_7F4A_7C15));
        for i in 1..LANES {
            s0[i] = split_mix_64(s0[i - 1]);
            s1[i] = split_mix_64(s1[i - 1]);
        }
        Self { s0, s1 }
    }

    /// 16 random words: the low then the high half of each lane's 64 bit output, as in a little endian reinterpretation.
    fn next_batch(&mut self) -> [u32; LANES * 2] {
        let mut out = [0u32; LANES * 2];
        for i in 0..LANES {
            let mut s1 = self.s0[i];
            let s0 = self.s1[i];
            let ret = s1.wrapping_add(s0);
            self.s0[i] = s0;
            s1 ^= s1 << 23;
            self.s1[i] = s1 ^ (s0 ^ (s1 >> 18) ^ (s0 >> 5));
            out[2 * i] = ret as u32;
            out[2 * i + 1] = (ret >> 32) as u32;
        }
        out
    }
}

/// Random samples in [1, 2) of one group, three channels, each `width` by `height`.
fn group_noise(width: usize, height: usize, seed0: u64, seed1: u64) -> [Vec<f32>; 3] {
    let batches_per_row = width.div_ceil(LANES * 2);
    let stride = batches_per_row * LANES * 2;
    let mut rng = XorShift128Plus::new(seed0, seed1);
    core::array::from_fn(|_| {
        let mut out = Vec::with_capacity(width * height);
        let mut row = vec![0.0f32; stride];
        for _ in 0..height {
            for b in 0..batches_per_row {
                let bits = rng.next_batch();
                for (slot, v) in row[b * LANES * 2..][..LANES * 2].iter_mut().zip(bits) {
                    *slot = f32::from_bits((v >> 9) | 0x3f80_0000);
                }
            }
            out.extend_from_slice(&row[..width]);
        }
        out
    })
}

fn mirror(v: isize, n: usize) -> usize {
    let n = n as isize;
    let v = if v < 0 { -v - 1 } else { v };
    let v = if v >= n { 2 * n - v - 1 } else { v };
    v.clamp(0, n - 1) as usize
}

/// Convolved noise planes for a frame of `width` by `height` (the size after upsampling); `visible_frames` counts the visible frames up to and including this one, `invisible_frames` the invisible ones since the last visible one.
pub(crate) fn synthesize(
    width: usize,
    height: usize,
    group_dim: usize,
    visible_frames: usize,
    invisible_frames: usize,
    threads: usize,
) -> [Vec<f32>; 3] {
    if width == 0 || height == 0 || group_dim == 0 {
        return [Vec::new(), Vec::new(), Vec::new()];
    }
    let seed0 = ((visible_frames as u64) << 32).wrapping_add(invisible_frames as u64);
    let groups_per_row = width.div_ceil(group_dim);
    let group_ids: Vec<usize> = (0..groups_per_row * height.div_ceil(group_dim)).collect();
    let groups = map_parallel(&group_ids, threads, |&id| {
        let x0 = (id % groups_per_row) * group_dim;
        let y0 = (id / groups_per_row) * group_dim;
        let seed1 = ((x0 as u64) << 32).wrapping_add(y0 as u64);
        group_noise(group_dim.min(width - x0), group_dim.min(height - y0), seed0, seed1)
    });

    let mut raw: [Vec<f32>; 3] = core::array::from_fn(|_| vec![0.0f32; width * height]);
    for (id, group) in groups.iter().enumerate() {
        let x0 = (id % groups_per_row) * group_dim;
        let y0 = (id / groups_per_row) * group_dim;
        let gw = group_dim.min(width - x0);
        let gh = group_dim.min(height - y0);
        for (plane, samples) in raw.iter_mut().zip(group) {
            for y in 0..gh {
                plane[(y0 + y) * width + x0..][..gw].copy_from_slice(&samples[y * gw..][..gw]);
            }
        }
    }

    let jobs: Vec<(usize, usize)> = (0..3).flat_map(|c| (0..height).map(move |y| (c, y))).collect();
    let rows = map_parallel(&jobs, threads, |&(c, y)| {
        let src = &raw[c];
        let ys: [usize; 5] = core::array::from_fn(|i| mirror(y as isize + i as isize - 2, height));
        (0..width)
            .map(|x| {
                let xs: [usize; 5] = core::array::from_fn(|i| mirror(x as isize + i as isize - 2, width));
                let mut sum = 0.0f32;
                for &yy in &ys {
                    for &xx in &xs {
                        sum += src[yy * width + xx] * 0.16;
                    }
                }
                sum - src[y * width + x] * 4.0
            })
            .collect::<Vec<f32>>()
    });
    let mut out: [Vec<f32>; 3] = core::array::from_fn(|_| Vec::with_capacity(width * height));
    for ((c, _), row) in jobs.iter().zip(rows) {
        out[*c].extend_from_slice(&row);
    }
    out
}

/// Adds the noise to XYB planes (before XYB to RGB); `corr` is the base chroma from luma factor pair (x, b), `(0.0, 1.0)` by default.
pub(crate) fn add_noise(planes: &mut [SamplePlane; 3], noise: &[Vec<f32>; 3], params: &NoiseParams, corr: (f32, f32)) {
    let mut lut = [0.0f32; 9];
    lut[..8].copy_from_slice(&params.lut);
    lut[8] = params.lut[7];
    let width = planes[0].width;
    let rows = planes[0].height.min(noise[0].len().checked_div(width).unwrap_or(0));
    let [px, py, pb] = planes;
    for y in 0..rows {
        for x in 0..width {
            let i = y * width + x;
            let (gx, gy) = (px.data[i], py.data[i]);
            let scaled_x = f32::max(0.0, (gy + gx) * 3.0);
            let scaled_y = f32::max(0.0, (gy - gx) * 3.0);
            let ix = (scaled_x as usize).min(7);
            let iy = (scaled_y as usize).min(7);
            let fx = scaled_x - ix as f32;
            let fy = scaled_y - iy as f32;
            let sx = (lut[ix + 1] - lut[ix]) * fx + lut[ix];
            let sy = (lut[iy + 1] - lut[iy]) * fy + lut[iy];
            let nx = 0.22 * sx * (0.0078125 * noise[0][i] + 0.9921875 * noise[2][i]);
            let ny = 0.22 * sy * (0.0078125 * noise[1][i] + 0.9921875 * noise[2][i]);
            px.data[i] += corr.0 * (nx + ny) + nx - ny;
            py.data[i] += nx + ny;
            pb.data[i] += corr.1 * (nx + ny);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let a = group_noise(20, 3, 1, 2);
        let b = group_noise(20, 3, 1, 2);
        assert_eq!(a, b);
        assert!(a.iter().flatten().all(|v| (1.0..2.0).contains(v)));
        assert_ne!(a[0], a[1]);
        assert_ne!(group_noise(20, 3, 1, 3)[0], a[0]);
    }

    #[test]
    fn synthesize_is_thread_independent_and_sized() {
        let one = synthesize(37, 21, 16, 0, 0, 1);
        let four = synthesize(37, 21, 16, 0, 0, 4);
        assert_eq!(one, four);
        assert!(one.iter().all(|c| c.len() == 37 * 21));
    }

    #[test]
    fn convolution_of_constant_is_zero_mean() {
        // 25 * 0.16 - 4.0 = 0, so a flat field maps to zero
        let n = synthesize(1, 1, 16, 0, 0, 1);
        assert_eq!(n[0].len(), 1);
        assert!(n[0][0].abs() < 1e-4);
    }

    #[test]
    fn zero_lut_adds_nothing() {
        let mut planes: [SamplePlane; 3] = core::array::from_fn(|_| SamplePlane {
            width: 2,
            height: 2,
            data: vec![0.5; 4],
        });
        let noise = [vec![1.5f32; 4], vec![1.5; 4], vec![1.5; 4]];
        add_noise(&mut planes, &noise, &NoiseParams { lut: [0.0; 8] }, (0.0, 1.0));
        assert!(planes.iter().all(|p| p.data.iter().all(|&v| (v - 0.5).abs() < 1e-6)));
    }

    #[test]
    fn strengths_of_one_step_count_as_no_noise() {
        assert!(!NoiseParams { lut: [1.0 / 1024.0; 8] }.has_any());
        let mut lut = [0.0; 8];
        lut[5] = 2.0 / 1024.0;
        assert!(NoiseParams { lut }.has_any());
    }

    #[test]
    fn params_read_ten_bit_values() {
        let mut bytes = vec![0u8; 10];
        bytes[0] = 0xFF;
        bytes[1] = 0x03;
        let p = NoiseParams::read(&mut BitReader::new(&bytes)).unwrap();
        assert_eq!(p.lut[0], 1023.0 / 1024.0);
        assert_eq!(p.lut[1], 0.0);
    }
}
