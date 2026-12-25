//! XYB to linear RGB, the Gaborish smoothing filter and the edge preserving filter (EPF) on frame sized planes.

use super::hf_dequant::SamplePlane;
use crate::{
    Error, Result,
    codecs::jxl_dec::{frame::EpfParams, headers::CustomTransformData},
    prelude::*,
    threading::{for_each_chunk_mut, resolve},
};

/// Converts XYB samples to linear RGB in place; `intensity_target` is the tone mapping value of the image metadata.
pub(crate) fn xyb_to_linear_rgb(
    planes: &mut [SamplePlane; 3],
    transform: &CustomTransformData,
    intensity_target: f32,
    threads: usize,
) -> Result<()> {
    let len = planes[0].data.len();
    if planes.iter().any(|p| p.data.len() != len) {
        return Err(Error::unsupported("jxl", "XYB to RGB with subsampled channels"));
    }
    let bias = transform.opsin_biases;
    let cbrt_bias = bias.map(f32::cbrt);
    let scale = 255.0 / intensity_target;
    let m = transform.inverse_matrix.map(|v| v * scale);
    let [px, py, pb] = planes;
    let chunk = len.div_ceil(resolve(threads) * 4).max(4096);
    let mut bands: Vec<_> = px
        .data
        .chunks_mut(chunk)
        .zip(py.data.chunks_mut(chunk))
        .zip(pb.data.chunks_mut(chunk))
        .collect();
    for_each_chunk_mut(&mut bands, 1, threads, |_, band| {
        crate::avx2::with_avx2(
            #[inline(always)]
            || {
                for ((xs, ys), bs) in band {
                    for ((x, y), b) in xs.iter_mut().zip(ys.iter_mut()).zip(bs.iter_mut()) {
                        let gl = *y + *x - cbrt_bias[0];
                        let gm = *y - *x - cbrt_bias[1];
                        let gs = *b - cbrt_bias[2];
                        let l = gl * gl * gl + bias[0];
                        let mm = gm * gm * gm + bias[1];
                        let s = gs * gs * gs + bias[2];
                        *x = m[0] * l + m[1] * mm + m[2] * s;
                        *y = m[3] * l + m[4] * mm + m[5] * s;
                        *b = m[6] * l + m[7] * mm + m[8] * s;
                    }
                }
            },
        );
    });
    Ok(())
}

/// One output row of [`gaborish`] from the rows above, at and below it (all `line.len()` samples long, edge columns mirrored).
#[inline(always)]
fn gaborish_row(line: &mut [f32], above: &[f32], here: &[f32], below: &[f32], side: f32, diag: f32, norm: f32) {
    let width = line.len();
    let edge = |x: usize, xm: usize, xp: usize| {
        let sides = above[x] + below[x] + here[xm] + here[xp];
        let corners = above[xm] + above[xp] + below[xm] + below[xp];
        (here[x] + side * sides + diag * corners) * norm
    };
    if width < 3 {
        let mirror_x = |v: isize| {
            if width == 1 {
                0
            } else if v < 0 {
                (-v - 1) as usize
            } else if v >= width as isize {
                (2 * width as isize - v - 1) as usize
            } else {
                v as usize
            }
        };
        for x in 0..width {
            line[x] = edge(x, mirror_x(x as isize - 1), mirror_x(x as isize + 1));
        }
        return;
    }
    line[0] = edge(0, 0, 1);
    line[width - 1] = edge(width - 1, width - 2, width - 1);
    let inner = line[1..width - 1]
        .iter_mut()
        .zip(above.windows(3))
        .zip(here.windows(3))
        .zip(below.windows(3));
    for (((out, a), h), b) in inner {
        let sides = a[1] + b[1] + h[0] + h[2];
        let corners = a[0] + a[2] + b[0] + b[2];
        *out = (h[1] + side * sides + diag * corners) * norm;
    }
}

/// Applies the Gaborish 3x3 filter (`weights` are side and diagonal weight per channel) to the top left `width` by `height` samples of each plane, mirroring at the edges.
pub(crate) fn gaborish(
    planes: &mut [SamplePlane; 3],
    weights: &[[f32; 2]; 3],
    width: usize,
    height: usize,
    threads: usize,
) {
    for (plane, w) in planes.iter_mut().zip(weights) {
        if width == 0 || height == 0 || plane.width < width || plane.height < height {
            continue;
        }
        let [side, diag] = *w;
        let norm = 1.0 / (1.0 + 4.0 * side + 4.0 * diag);
        let stride = plane.width;
        let src = plane.data.clone();
        let mirror = |v: isize, n: usize| -> usize {
            if n == 1 {
                return 0;
            }
            let n = n as isize;
            let v = if v < 0 { -v - 1 } else { v };
            (if v >= n { 2 * n - v - 1 } else { v }) as usize
        };
        let rows = crate::threading::rows_per_band(height, threads);
        let (data, src) = (&mut plane.data[..height * stride], &src);
        for_each_chunk_mut(data, rows * stride, threads, |band, out| {
            crate::avx2::with_avx2(
                #[inline(always)]
                || {
                    for (row, line) in out.chunks_mut(stride).enumerate() {
                        let y = band * rows + row;
                        let (ym, yp) = (mirror(y as isize - 1, height), mirror(y as isize + 1, height));
                        let (above, here, below) = (
                            &src[ym * stride..][..width],
                            &src[y * stride..][..width],
                            &src[yp * stride..][..width],
                        );
                        gaborish_row(&mut line[..width], above, here, below, side, diag, norm);
                    }
                },
            );
        });
    }
}

const EPF_KERNEL_PLUS: [(isize, isize); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];
const EPF_KERNEL_DIAMOND: [(isize, isize); 12] = [
    (0, -2),
    (-1, -1),
    (0, -1),
    (1, -1),
    (-2, 0),
    (-1, 0),
    (1, 0),
    (2, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
    (0, 2),
];
const EPF_DIST_STEP0: [(isize, isize); 5] = [(0, -1), (1, 0), (0, 0), (-1, 0), (0, 1)];
const EPF_DIST_STEP1: [(isize, isize); 5] = [(0, -1), (0, 0), (0, 1), (-1, 0), (1, 0)];

fn mirror(mut offset: isize, len: usize) -> usize {
    loop {
        if offset < 0 {
            offset = -(offset + 1);
        } else if offset as usize >= len {
            offset = 2 * len as isize - offset - 1;
        } else {
            return offset as usize;
        }
    }
}

/// The sums of absolute differences of each sample of the `N` rows, first row first.
#[inline(always)]
fn sum_of_differences<const N: usize>(out: &mut [f32], shifted: [&[f32]; N], base: [&[f32]; N]) {
    let width = out.len();
    let (shifted, base) = (shifted.map(|row| &row[..width]), base.map(|row| &row[..width]));
    for (x, out) in out.iter_mut().enumerate() {
        let mut sum = 0.0;
        for (p, q) in shifted.iter().zip(&base) {
            sum += (p[x] - q[x]).abs();
        }
        *out = sum;
    }
}

/// One EPF pass over the top left `width` by `height` samples; `sigma` holds one value per 8x8 block, rows of `sigma_stride`.
#[allow(clippy::too_many_arguments)]
fn epf_step(
    step: usize,
    planes: &mut [SamplePlane; 3],
    params: &EpfParams,
    sigma: &[f32],
    sigma_stride: usize,
    width: usize,
    height: usize,
    threads: usize,
) {
    let (kernel, dist_offsets): (&[(isize, isize)], Option<&[(isize, isize); 5]>) = match step {
        0 => (&EPF_KERNEL_DIAMOND, Some(&EPF_DIST_STEP0)),
        1 => (&EPF_KERNEL_PLUS, Some(&EPF_DIST_STEP1)),
        _ => (&EPF_KERNEL_PLUS, None),
    };
    let step_multiplier = match step {
        0 => params.pass0_sigma_scale,
        2 => params.pass2_sigma_scale,
        _ => 1.0,
    };
    let border_sad_mul = params.border_sad_mul;
    const PAD: usize = 3;
    let (pw, ph) = (width + 2 * PAD, height + 2 * PAD);
    let padded: [Vec<f32>; 3] = core::array::from_fn(|c| {
        let mut data = Vec::with_capacity(pw * ph);
        for py in 0..ph {
            let row = mirror(py as isize - PAD as isize, height) * planes[c].width;
            data.extend((0..PAD).map(|px| planes[c].data[row + mirror(px as isize - PAD as isize, width)]));
            data.extend_from_slice(&planes[c].data[row..row + width]);
            data.extend((width + PAD..pw).map(|px| planes[c].data[row + mirror(px as isize - PAD as isize, width)]));
        }
        data
    });
    let stride = pw as isize;
    let kernel_offsets: Vec<isize> = kernel.iter().map(|&(kx, ky)| ky * stride + kx).collect();
    let dist_deltas = dist_offsets.map(|offsets| offsets.map(|(ix, iy)| iy * stride + ix));
    let strides = [0, 1, 2].map(|c| planes[c].width);
    let [d0, d1, d2] = planes;
    let mut rows: Vec<(usize, [&mut [f32]; 3])> = d0
        .data
        .chunks_mut(strides[0])
        .zip(d1.data.chunks_mut(strides[1]))
        .zip(d2.data.chunks_mut(strides[2]))
        .take(height)
        .enumerate()
        .map(|(y, ((a, b), c))| (y, [a, b, c]))
        .collect();
    for_each_chunk_mut(&mut rows, 8, threads, |_, band| {
        crate::avx2::with_avx2(
            #[inline(always)]
            || {
                let mut sum_weights = vec![0f32; width];
                let mut dist = vec![0f32; width];
                let mut acc = vec![0f32; width];
                let mut neg_inv_sigma = vec![0f32; width];
                let mut sums: [Vec<f32>; 3] = core::array::from_fn(|_| vec![0f32; width]);
                for (y, out) in band {
                    let y = *y;
                    let is_y_border = (y + 1) & 0b110 == 0;
                    let inner = if is_y_border {
                        step_multiplier * border_sad_mul
                    } else {
                        step_multiplier
                    };
                    let edge = step_multiplier * border_sad_mul;
                    for (bx, block) in neg_inv_sigma.chunks_mut(8).enumerate() {
                        let sigma_val = sigma
                            .get((y / 8) * sigma_stride + bx)
                            .copied()
                            .unwrap_or(params.sigma_for_modular);
                        if sigma_val < 0.3 {
                            block.fill(0.0);
                            continue;
                        }
                        let scale = 6.6 * (core::f32::consts::FRAC_1_SQRT_2 - 1.0) / sigma_val;
                        block.fill(scale * inner);
                        block[0] = scale * edge;
                        if let Some(last) = block.get_mut(7) {
                            *last = scale * edge;
                        }
                    }
                    if neg_inv_sigma.iter().all(|&v| v == 0.0) {
                        continue;
                    }
                    let row_start = (y + PAD) * pw + PAD;
                    let window =
                        |c: usize, offset: isize| &padded[c][(row_start as isize + offset) as usize..][..width];
                    sum_weights.fill(1.0);
                    for (c, sum) in sums.iter_mut().enumerate() {
                        sum.copy_from_slice(window(c, 0));
                    }
                    for &koff in &kernel_offsets {
                        dist.fill(0.0);
                        for c in 0..3 {
                            match dist_deltas {
                                Some(deltas) => sum_of_differences(
                                    &mut acc,
                                    deltas.map(|d| window(c, koff + d)),
                                    deltas.map(|d| window(c, d)),
                                ),
                                None => sum_of_differences(&mut acc, [window(c, koff)], [window(c, 0)]),
                            }
                            let scale = params.channel_scale[c];
                            for (d, &a) in dist.iter_mut().zip(&acc) {
                                *d += scale * a;
                            }
                        }
                        for ((w, &d), &n) in acc.iter_mut().zip(&dist).zip(&neg_inv_sigma) {
                            *w = (1.0 + d * n).max(0.0);
                        }
                        for (total, &w) in sum_weights.iter_mut().zip(&acc) {
                            *total += w;
                        }
                        for (c, sum) in sums.iter_mut().enumerate() {
                            for ((v, &w), &p) in sum.iter_mut().zip(&acc).zip(window(c, koff)) {
                                *v += w * p;
                            }
                        }
                    }
                    for c in 0..3 {
                        for (x, o) in out[c][..width].iter_mut().enumerate() {
                            if neg_inv_sigma[x] != 0.0 {
                                *o = sums[c][x] / sum_weights[x];
                            }
                        }
                    }
                }
            },
        );
    });
}

/// Runs the EPF passes selected by `params.iterations` on the top left `width` by `height` samples.
#[allow(clippy::too_many_arguments)]
pub(crate) fn epf(
    planes: &mut [SamplePlane; 3],
    params: &EpfParams,
    sigma: &[f32],
    sigma_stride: usize,
    width: usize,
    height: usize,
    threads: usize,
) {
    if width == 0 || height == 0 || planes.iter().any(|p| p.width < width || p.height < height) {
        return;
    }
    let steps: &[usize] = match params.iterations {
        1 => &[1],
        2 => &[1, 2],
        3 => &[0, 1, 2],
        _ => &[],
    };
    for &step in steps {
        epf_step(step, planes, params, sigma, sigma_stride, width, height, threads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_dec::headers::{DEFAULT_OPSIN_BIASES, DEFAULT_OPSIN_INVERSE_MATRIX, DEFAULT_QUANT_BIASES};

    fn plane(width: usize, height: usize, f: impl Fn(usize, usize) -> f32) -> SamplePlane {
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                data.push(f(x, y));
            }
        }
        SamplePlane { width, height, data }
    }

    #[test]
    fn gaborish_keeps_a_flat_plane() {
        let mut planes = [
            plane(5, 4, |_, _| 2.0),
            plane(5, 4, |_, _| -1.0),
            plane(5, 4, |_, _| 0.5),
        ];
        gaborish(&mut planes, &[[0.115_169_525, 0.061_248_592]; 3], 5, 4, 1);
        assert!(planes[0].data.iter().all(|&v| (v - 2.0).abs() < 1e-5));
        assert!(planes[1].data.iter().all(|&v| (v + 1.0).abs() < 1e-5));
    }

    #[test]
    fn gaborish_spreads_an_impulse_normalised() {
        let mut planes: [SamplePlane; 3] =
            core::array::from_fn(|_| plane(5, 5, |x, y| if (x, y) == (2, 2) { 1.0 } else { 0.0 }));
        gaborish(&mut planes, &[[0.1, 0.05]; 3], 5, 5, 1);
        let norm = 1.0 / 1.6;
        assert!((planes[0].data[2 * 5 + 2] - norm).abs() < 1e-6);
        assert!((planes[0].data[2 * 5 + 3] - 0.1 * norm).abs() < 1e-6);
        assert!((planes[0].data[3 * 5 + 3] - 0.05 * norm).abs() < 1e-6);
    }

    #[test]
    fn zero_xyb_with_default_opsin_is_black() {
        let transform = CustomTransformData {
            inverse_matrix: DEFAULT_OPSIN_INVERSE_MATRIX,
            opsin_biases: DEFAULT_OPSIN_BIASES,
            quant_biases: DEFAULT_QUANT_BIASES,
            up2_weights: None,
            up4_weights: None,
            up8_weights: None,
        };
        let mut planes: [SamplePlane; 3] = core::array::from_fn(|_| plane(2, 2, |_, _| 0.0));
        xyb_to_linear_rgb(&mut planes, &transform, 255.0, 1).unwrap();
        assert!(planes.iter().all(|p| p.data.iter().all(|&v| v.abs() < 1e-6)));
    }

    fn params(iterations: u32) -> EpfParams {
        EpfParams {
            iterations,
            sharp_lut: [0.0; 8],
            channel_scale: [40.0, 5.0, 3.5],
            quant_mul: 0.46,
            pass0_sigma_scale: 0.9,
            pass2_sigma_scale: 6.5,
            border_sad_mul: 2.0 / 3.0,
            sigma_for_modular: 1.0,
        }
    }

    #[test]
    fn epf_keeps_a_flat_plane() {
        let mut planes: [SamplePlane; 3] = core::array::from_fn(|c| plane(9, 9, |_, _| c as f32 + 0.5));
        let sigma = vec![1.0; 4];
        epf(&mut planes, &params(3), &sigma, 2, 9, 9, 1);
        for (c, p) in planes.iter().enumerate() {
            assert!(p.data.iter().all(|&v| (v - (c as f32 + 0.5)).abs() < 1e-5));
        }
    }

    #[test]
    fn epf_with_tiny_sigma_copies_the_input() {
        let mut planes: [SamplePlane; 3] = core::array::from_fn(|_| plane(8, 8, |x, y| (x * 3 + y) as f32));
        let before = planes[0].data.clone();
        epf(&mut planes, &params(2), &[0.1], 1, 8, 8, 2);
        assert_eq!(planes[0].data, before);
    }

    #[test]
    fn mirror_reflects_both_sides() {
        assert_eq!(mirror(-1, 5), 0);
        assert_eq!(mirror(-2, 5), 1);
        assert_eq!(mirror(5, 5), 4);
        assert_eq!(mirror(6, 5), 3);
    }
}
