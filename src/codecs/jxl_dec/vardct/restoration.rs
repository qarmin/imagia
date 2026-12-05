//! XYB to linear RGB and the Gaborish smoothing filter on frame sized planes.

use super::hf_dequant::SamplePlane;
use crate::codecs::jxl_dec::headers::CustomTransformData;
use crate::{Error, Result};

/// Converts XYB samples to linear RGB in place; `intensity_target` is the tone mapping value of the image metadata.
pub(crate) fn xyb_to_linear_rgb(planes: &mut [SamplePlane; 3], transform: &CustomTransformData, intensity_target: f32) -> Result<()> {
    let len = planes[0].data.len();
    if planes.iter().any(|p| p.data.len() != len) {
        return Err(Error::unsupported("jxl", "XYB to RGB with subsampled channels"));
    }
    let bias = transform.opsin_biases;
    let cbrt_bias = bias.map(f32::cbrt);
    let scale = 255.0 / intensity_target;
    let m = transform.inverse_matrix.map(|v| v * scale);
    let [px, py, pb] = planes;
    for ((x, y), b) in px.data.iter_mut().zip(py.data.iter_mut()).zip(pb.data.iter_mut()) {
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
    Ok(())
}

/// Applies the Gaborish 3x3 filter (`weights` are side and diagonal weight per channel) to the top left `width` by `height` samples of each plane, mirroring at the edges.
pub(crate) fn gaborish(planes: &mut [SamplePlane; 3], weights: &[[f32; 2]; 3], width: usize, height: usize) {
    for (plane, w) in planes.iter_mut().zip(weights) {
        if width == 0 || height == 0 || plane.width < width || plane.height < height {
            continue;
        }
        let (side, diag) = (w[0], w[1]);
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
        for y in 0..height {
            let (ym, y0, yp) = (mirror(y as isize - 1, height), y, mirror(y as isize + 1, height));
            for x in 0..width {
                let (xm, xp) = (mirror(x as isize - 1, width), mirror(x as isize + 1, width));
                let at = |yy: usize, xx: usize| src[yy * stride + xx];
                let sides = at(ym, x) + at(yp, x) + at(y0, xm) + at(y0, xp);
                let corners = at(ym, xm) + at(ym, xp) + at(yp, xm) + at(yp, xp);
                plane.data[y * stride + x] = (at(y0, x) + side * sides + diag * corners) * norm;
            }
        }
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
        let mut planes = [plane(5, 4, |_, _| 2.0), plane(5, 4, |_, _| -1.0), plane(5, 4, |_, _| 0.5)];
        gaborish(&mut planes, &[[0.115_169_525, 0.061_248_592]; 3], 5, 4);
        assert!(planes[0].data.iter().all(|&v| (v - 2.0).abs() < 1e-5));
        assert!(planes[1].data.iter().all(|&v| (v + 1.0).abs() < 1e-5));
    }

    #[test]
    fn gaborish_spreads_an_impulse_normalised() {
        let mut planes: [SamplePlane; 3] = std::array::from_fn(|_| plane(5, 5, |x, y| if (x, y) == (2, 2) { 1.0 } else { 0.0 }));
        gaborish(&mut planes, &[[0.1, 0.05]; 3], 5, 5);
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
        let mut planes: [SamplePlane; 3] = std::array::from_fn(|_| plane(2, 2, |_, _| 0.0));
        xyb_to_linear_rgb(&mut planes, &transform, 255.0).unwrap();
        assert!(planes.iter().all(|p| p.data.iter().all(|&v| v.abs() < 1e-6)));
    }
}
