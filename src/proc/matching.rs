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
    score_positions(image, template, None, method, 1)
}

/// [`match_template`] with the rows of the score map spread over up to `threads` threads (0 means all CPUs).
pub fn match_template_parallel(
    image: &Image,
    template: &Image,
    method: TemplateMethod,
    threads: usize,
) -> Result<ScoreMap> {
    score_positions(image, template, None, method, threads)
}

/// Like [`match_template`], but every template pixel counts with the weight of the luminance of `mask` (0 ignores it,
/// 255 is the full weight), so the template may have any shape. `mask` must have the size of `template`.
pub fn match_template_with_mask(
    image: &Image,
    template: &Image,
    mask: &Image,
    method: TemplateMethod,
) -> Result<ScoreMap> {
    match_template_with_mask_parallel(image, template, mask, method, 1)
}

/// [`match_template_with_mask`] with the rows of the score map spread over up to `threads` threads (0 means all CPUs).
pub fn match_template_with_mask_parallel(
    image: &Image,
    template: &Image,
    mask: &Image,
    method: TemplateMethod,
    threads: usize,
) -> Result<ScoreMap> {
    if mask.width() != template.width() || mask.height() != template.height() {
        return Err(Error::InvalidArgument(
            "match_template_with_mask: the mask must have the size of the template".into(),
        ));
    }
    let weights: Vec<f32> = Gray::of(mask).to_f32_255().iter().map(|v| v / 255.0).collect();
    score_positions(image, template, Some(&weights), method, threads)
}

fn score_positions(
    image: &Image,
    template: &Image,
    weights: Option<&[f32]>,
    method: TemplateMethod,
    threads: usize,
) -> Result<ScoreMap> {
    let (img, tpl) = (Gray::of(image), Gray::of(template));
    if tpl.w == 0 || tpl.h == 0 || tpl.w > img.w || tpl.h > img.h {
        return Err(Error::InvalidArgument(
            "match_template: the template does not fit in the image".into(),
        ));
    }
    let (a, t) = (img.to_f32_255(), tpl.to_f32_255());
    let (w, h) = (img.w - tpl.w + 1, img.h - tpl.h + 1);
    let weights: Vec<f32> = weights.map_or_else(|| vec![1.0; t.len()], <[f32]>::to_vec);
    let total: f32 = weights.iter().sum();
    let t_mean = if total > 0.0 {
        t.iter().zip(&weights).map(|(v, m)| v * m).sum::<f32>() / total
    } else {
        0.0
    };
    let t_dev: Vec<f32> = t.iter().map(|v| v - t_mean).collect();
    let t_norm = t_dev.iter().zip(&weights).map(|(v, m)| m * v * v).sum::<f32>().sqrt();
    let rows: Vec<usize> = (0..h).collect();
    let score_rows = crate::threading::map_parallel(&rows, threads, |&y| {
        let mut row = Vec::with_capacity(w);
        for x in 0..w {
            let window = (0..tpl.h).flat_map(|ty| {
                let at = (y + ty) * img.w + x;
                a[at..at + tpl.w].iter().copied()
            });
            row.push(match method {
                TemplateMethod::SumSquaredDiff => window
                    .zip(&t)
                    .zip(&weights)
                    .map(|((p, q), m)| m * (p - q) * (p - q))
                    .sum(),
                TemplateMethod::NormalizedCrossCorrelation => {
                    let values: Vec<f32> = window.collect();
                    let mean = if total > 0.0 {
                        values.iter().zip(&weights).map(|(v, m)| v * m).sum::<f32>() / total
                    } else {
                        0.0
                    };
                    let (mut dot, mut norm) = (0.0_f32, 0.0_f32);
                    for ((v, d), m) in values.iter().zip(&t_dev).zip(&weights) {
                        dot += m * (v - mean) * d;
                        norm += m * (v - mean) * (v - mean);
                    }
                    let denom = norm.sqrt() * t_norm;
                    if denom > 1e-6 { dot / denom } else { 0.0 }
                }
            });
        }
        row
    });
    Ok(ScoreMap {
        width: w,
        height: h,
        data: score_rows.concat(),
        method,
    })
}
