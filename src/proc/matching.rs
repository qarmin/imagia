use super::Gray;
use crate::{Error, Image, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateMethod {
    /// Sum of squared differences of the luminance: 0 is a perfect match, smaller is better.
    SumSquaredDiff,
    /// Zero-mean normalised cross-correlation: 1 is a perfect match, larger is better, robust against brightness.
    NormalizedCrossCorrelation,
}

/// One score per position of the template's top left corner: `(width - template_width + 1)` x
/// `(height - template_height + 1)` values.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreMap {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    pub method: TemplateMethod,
}

impl ScoreMap {
    pub fn get(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    /// Position and score of the best match for the method of the map.
    pub fn best(&self) -> (usize, usize, f32) {
        let better = |a: f32, b: f32| match self.method {
            TemplateMethod::SumSquaredDiff => a < b,
            TemplateMethod::NormalizedCrossCorrelation => a > b,
        };
        let mut best = (0, 0, self.data[0]);
        for (i, &v) in self.data.iter().enumerate() {
            if better(v, best.2) {
                best = (i % self.width, i / self.width, v);
            }
        }
        best
    }
}

/// Slides `template` over `image` and scores every position (brute force, `O(pixels * template pixels)`). Both are
/// compared by their luminance scaled to 0..=255.
pub fn match_template(image: &Image, template: &Image, method: TemplateMethod) -> Result<ScoreMap> {
    let (img, tpl) = (Gray::of(image), Gray::of(template));
    if tpl.w == 0 || tpl.h == 0 || tpl.w > img.w || tpl.h > img.h {
        return Err(Error::InvalidArgument(
            "match_template: the template does not fit in the image".into(),
        ));
    }
    let (a, t) = (img.to_f32_255(), tpl.to_f32_255());
    let (w, h) = (img.w - tpl.w + 1, img.h - tpl.h + 1);
    let n = t.len() as f32;
    let t_mean = t.iter().sum::<f32>() / n;
    let t_dev: Vec<f32> = t.iter().map(|v| v - t_mean).collect();
    let t_norm = t_dev.iter().map(|v| v * v).sum::<f32>().sqrt();
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let window = (0..tpl.h).flat_map(|ty| {
                let at = (y + ty) * img.w + x;
                a[at..at + tpl.w].iter().copied()
            });
            data.push(match method {
                TemplateMethod::SumSquaredDiff => window.zip(&t).map(|(p, q)| (p - q) * (p - q)).sum(),
                TemplateMethod::NormalizedCrossCorrelation => {
                    let values: Vec<f32> = window.collect();
                    let mean = values.iter().sum::<f32>() / n;
                    let (mut dot, mut norm) = (0.0_f32, 0.0_f32);
                    for (v, d) in values.iter().zip(&t_dev) {
                        dot += (v - mean) * d;
                        norm += (v - mean) * (v - mean);
                    }
                    let denom = norm.sqrt() * t_norm;
                    if denom > 1e-6 { dot / denom } else { 0.0 }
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
