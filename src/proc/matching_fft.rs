use core::f64::consts::PI;

use super::{
    Gray,
    matching::{ScoreMap, TemplateMethod},
};
use crate::{Error, Image, Result};

const FLAT_WINDOW_EPS: f64 = 1e-6;

/// [`super::match_template`] computed with FFT cross-correlation, `O(pixels * log pixels)` regardless of the template
/// size; scores equal the brute force ones up to rounding. The transforms are padded to powers of two (f64, so a
/// 4096 x 4096 padded image needs about 270 MB per buffer).
pub fn match_template_fft(image: &Image, template: &Image, method: TemplateMethod) -> Result<ScoreMap> {
    let (img, tpl) = (Gray::of(image), Gray::of(template));
    if tpl.w == 0 || tpl.h == 0 || tpl.w > img.w || tpl.h > img.h {
        return Err(Error::InvalidArgument(
            "match_template_fft: the template does not fit in the image".into(),
        ));
    }
    let a: Vec<f64> = img.to_f32_255().iter().map(|&v| f64::from(v)).collect();
    let t: Vec<f64> = tpl.to_f32_255().iter().map(|&v| f64::from(v)).collect();
    let (w, h) = (img.w - tpl.w + 1, img.h - tpl.h + 1);
    let n = (tpl.w * tpl.h) as f64;
    let t_mean = t.iter().sum::<f64>() / n;
    let t_sq: f64 = t.iter().map(|v| v * v).sum();
    let t_dev: Vec<f64> = t.iter().map(|v| v - t_mean).collect();
    let t_norm = t_dev.iter().map(|v| v * v).sum::<f64>().sqrt();

    let kernel = if method == TemplateMethod::SumSquaredDiff {
        &t
    } else {
        &t_dev
    };
    let corr = correlate(&a, (img.w, img.h), kernel, (tpl.w, tpl.h));
    let sums = WindowSums::new(&a, img.w, img.h);
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let dot = corr[y * img.w + x];
            let (sum, sq) = sums.window(x, y, tpl.w, tpl.h);
            data.push(match method {
                TemplateMethod::SumSquaredDiff => (sq - 2.0 * dot + t_sq).max(0.0) as f32,
                TemplateMethod::NormalizedCrossCorrelation => {
                    let norm = (sq - sum * sum / n).max(0.0).sqrt();
                    let denom = norm * t_norm;
                    if denom > FLAT_WINDOW_EPS {
                        (dot / denom) as f32
                    } else {
                        0.0
                    }
                }
            });
        }
    }
    Ok(ScoreMap {
        width: w,
        height: h,
        data,
        method,
    })
}

struct WindowSums {
    stride: usize,
    sum: Vec<f64>,
    sq: Vec<f64>,
}

impl WindowSums {
    fn new(a: &[f64], w: usize, h: usize) -> Self {
        let stride = w + 1;
        let mut sum = vec![0.0; stride * (h + 1)];
        let mut sq = vec![0.0; stride * (h + 1)];
        for y in 0..h {
            let (mut row_sum, mut row_sq) = (0.0, 0.0);
            for x in 0..w {
                let v = a[y * w + x];
                row_sum += v;
                row_sq += v * v;
                sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + row_sum;
                sq[(y + 1) * stride + x + 1] = sq[y * stride + x + 1] + row_sq;
            }
        }
        Self { stride, sum, sq }
    }

    fn window(&self, x: usize, y: usize, w: usize, h: usize) -> (f64, f64) {
        let at = |table: &[f64]| {
            let s = self.stride;
            table[(y + h) * s + x + w] - table[y * s + x + w] - table[(y + h) * s + x] + table[y * s + x]
        };
        (at(&self.sum), at(&self.sq))
    }
}

/// `out[y * image.0 + x] = sum over the kernel of image[x + kx, y + ky] * kernel[kx, ky]`, valid for positions where the
/// kernel fits; the padded transform is at least as large as the image, so wrap-around touches only the other positions.
fn correlate(image: &[f64], img: (usize, usize), kernel: &[f64], ker: (usize, usize)) -> Vec<f64> {
    let (pw, ph) = (img.0.next_power_of_two(), img.1.next_power_of_two());
    let mut fa = Spectrum::new(pw, ph);
    fa.load(image, img.0);
    let mut fk = Spectrum::new(pw, ph);
    fk.load(kernel, ker.0);
    fa.transform(false);
    fk.transform(false);
    for (a, k) in fa.data.iter_mut().zip(&fk.data) {
        let (re, im) = (a.0 * k.0 + a.1 * k.1, a.1 * k.0 - a.0 * k.1);
        *a = (re, im);
    }
    fa.transform(true);
    let mut out = vec![0.0; img.0 * img.1];
    for y in 0..img.1 {
        for x in 0..img.0 {
            out[y * img.0 + x] = fa.data[y * pw + x].0;
        }
    }
    out
}

struct Spectrum {
    w: usize,
    h: usize,
    data: Vec<(f64, f64)>,
}

impl Spectrum {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            data: vec![(0.0, 0.0); w * h],
        }
    }

    fn load(&mut self, samples: &[f64], width: usize) {
        for (y, row) in samples.chunks_exact(width).enumerate() {
            for (x, &v) in row.iter().enumerate() {
                self.data[y * self.w + x].0 = v;
            }
        }
    }

    fn transform(&mut self, inverse: bool) {
        for row in self.data.chunks_exact_mut(self.w) {
            fft(row, inverse);
        }
        let mut column = vec![(0.0, 0.0); self.h];
        for x in 0..self.w {
            for (y, c) in column.iter_mut().enumerate() {
                *c = self.data[y * self.w + x];
            }
            fft(&mut column, inverse);
            for (y, c) in column.iter().enumerate() {
                self.data[y * self.w + x] = *c;
            }
        }
        if inverse {
            let scale = 1.0 / (self.w * self.h) as f64;
            for v in &mut self.data {
                *v = (v.0 * scale, v.1 * scale);
            }
        }
    }
}

/// In-place iterative radix-2 FFT; `data.len()` must be a power of two. The inverse is not scaled.
fn fft(data: &mut [(f64, f64)], inverse: bool) {
    let n = data.len();
    if n < 2 {
        return;
    }
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            data.swap(i, j);
        }
    }
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2;
    while len <= n {
        let angle = sign * 2.0 * PI / len as f64;
        let step = (angle.cos(), angle.sin());
        for chunk in data.chunks_exact_mut(len) {
            let (lo, hi) = chunk.split_at_mut(len / 2);
            let mut twiddle = (1.0, 0.0);
            for (a, b) in lo.iter_mut().zip(hi) {
                let t = (b.0 * twiddle.0 - b.1 * twiddle.1, b.0 * twiddle.1 + b.1 * twiddle.0);
                *b = (a.0 - t.0, a.1 - t.1);
                *a = (a.0 + t.0, a.1 + t.1);
                twiddle = (
                    twiddle.0 * step.0 - twiddle.1 * step.1,
                    twiddle.0 * step.1 + twiddle.1 * step.0,
                );
            }
        }
        len <<= 1;
    }
}
