//! The frame wide dequantised LF image (one sample per 8x8 block and channel): LF dequantisation, chroma from luma and adaptive smoothing.

use super::lf::{LfChannelCorrelation, LfChannelDequantization, LfCoeff, Quantizer};
use crate::{Error, Result, codecs::jxl_dec::modular::transform::Channel, prelude::*};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// One plane of the LF image in XYB order, `width` by `height` samples.
pub(crate) struct LfPlane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

pub(crate) struct LfImage {
    pub planes: [LfPlane; 3],
    /// Per channel (hshift, vshift) from the JPEG upsampling mode, all zero when no channel is subsampled.
    pub shifts: [(u32, u32); 3],
}

pub(crate) fn channel_shifts(jpeg_upsampling: [u32; 3]) -> Result<[(u32, u32); 3]> {
    let hscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 2);
    let vscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 3);
    let mut out = [(0, 0); 3];
    for (c, slot) in out.iter_mut().enumerate() {
        let (h, v) = match jpeg_upsampling[c] {
            0 => (hscale, vscale),
            1 => (false, false),
            2 => (false, vscale),
            3 => (hscale, false),
            _ => return Err(bad("invalid jpeg upsampling")),
        };
        *slot = (h as u32, v as u32);
    }
    Ok(out)
}

/// Size of channel `c` of an LF image of `width` x `height` blocks: unsubsampled channels of a subsampled frame are padded to even sizes.
pub(crate) fn channel_size(
    jpeg_upsampling: [u32; 3],
    shifts: (u32, u32),
    width: usize,
    height: usize,
) -> (usize, usize) {
    let hscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 2);
    let vscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 3);
    let pad = |size: usize, scaled: bool, shifted: bool| {
        if !scaled {
            size
        } else if shifted {
            size.div_ceil(2)
        } else {
            size.div_ceil(2) * 2
        }
    };
    (pad(width, hscale, shifts.0 > 0), pad(height, vscale, shifts.1 > 0))
}

/// Dequantisation scale of one LF channel: `m_lf * 2^(9 - extra_precision) / (global_scale * quant_lf)`.
fn lf_scale(quantizer: &Quantizer, m_lf: f32, extra_precision: u32) -> f32 {
    let precision_scale = f64::from(1u32 << (9 - extra_precision));
    let scale_inv = u64::from(quantizer.global_scale) * u64::from(quantizer.quant_lf);
    (f64::from(m_lf) * precision_scale / scale_inv as f64) as f32
}

impl LfImage {
    /// Allocates a zeroed LF image for a frame of `width` by `height` pixels (the coded size).
    pub(crate) fn new(width: usize, height: usize, jpeg_upsampling: [u32; 3]) -> Result<Self> {
        let shifts = channel_shifts(jpeg_upsampling)?;
        let (bw, bh) = (width.div_ceil(8), height.div_ceil(8));
        let planes = core::array::from_fn(|c| {
            let (w, h) = channel_size(jpeg_upsampling, shifts[c], bw, bh);
            LfPlane {
                width: w,
                height: h,
                data: vec![0.0; w * h],
            }
        });
        Ok(Self { planes, shifts })
    }

    /// Uses the rendered planes of an LF frame as the LF image (no chroma from luma or smoothing applies to them).
    pub(crate) fn with_lf_frame(mut self, frame: &[super::hf_dequant::SamplePlane; 3]) -> Result<Self> {
        for (plane, src) in self.planes.iter_mut().zip(frame) {
            // The header of an LF frame has no crop, so for a cropped frame it covers the whole image.
            if plane.width > src.width || plane.height > src.height {
                return Err(bad("LF frame size"));
            }
            for (row, from) in plane
                .data
                .chunks_exact_mut(plane.width)
                .zip(src.data.chunks_exact(src.width))
            {
                row.copy_from_slice(&from[..plane.width]);
            }
        }
        Ok(self)
    }

    pub(crate) fn is_subsampled(&self) -> bool {
        self.shifts.iter().any(|&s| s != (0, 0))
    }

    /// Dequantises the LF coefficients of one LF group whose top left block is (`block_x`, `block_y`) in the full block grid.
    pub(crate) fn insert_group(
        &mut self,
        coeff: &LfCoeff,
        block_x: usize,
        block_y: usize,
        quantizer: &Quantizer,
        dequant: &LfChannelDequantization,
    ) -> Result<()> {
        if coeff.extra_precision >= 4 {
            return Err(bad("invalid LF extra precision"));
        }
        // Modular channel order is Y, X, B.
        let sources: [(usize, usize, f32); 3] =
            [(1, 0, dequant.m_x_lf), (0, 1, dequant.m_y_lf), (2, 2, dequant.m_b_lf)];
        for (src, dst, m_lf) in sources {
            let channel: &Channel = coeff.channels.get(src).ok_or_else(|| bad("missing LF channel"))?;
            let scale = lf_scale(quantizer, m_lf, coeff.extra_precision);
            let (hs, vs) = self.shifts[dst];
            let plane = &mut self.planes[dst];
            let (x0, y0) = (block_x >> hs, block_y >> vs);
            for y in 0..channel.info.height {
                let py = y0 + y;
                if py >= plane.height {
                    break;
                }
                for x in 0..channel.info.width {
                    let px = x0 + x;
                    if px >= plane.width {
                        break;
                    }
                    plane.data[py * plane.width + px] = channel.data[y * channel.info.width + x] as f32 * scale;
                }
            }
        }
        Ok(())
    }

    /// Adds the luma correlation to X and B; only valid when no channel is subsampled.
    pub(crate) fn chroma_from_luma(&mut self, corr: &LfChannelCorrelation) {
        let kx = corr.base_correlation_x + (corr.x_factor_lf as i32 - 128) as f32 / corr.colour_factor as f32;
        let kb = corr.base_correlation_b + (corr.b_factor_lf as i32 - 128) as f32 / corr.colour_factor as f32;
        let [x, y, b] = &mut self.planes;
        for ((x, y), b) in x.data.iter_mut().zip(&y.data).zip(b.data.iter_mut()) {
            *x += kx * *y;
            *b += kb * *y;
        }
    }

    /// Smooths the LF image where the local gradient is small (the encoder did not intend an edge); skipped for subsampled images.
    pub(crate) fn adaptive_smoothing(&mut self, dequant: &LfChannelDequantization, quantizer: &Quantizer) {
        const SCALE_SELF: f32 = 0.052262735;
        const SCALE_SIDE: f32 = 0.2034514;
        const SCALE_DIAG: f32 = 0.03348292;

        if self.is_subsampled() {
            return;
        }
        let (width, height) = (self.planes[0].width, self.planes[0].height);
        if width <= 2 || height <= 2 {
            return;
        }
        let scale_inv = u64::from(quantizer.global_scale) * u64::from(quantizer.quant_lf);
        let inv =
            [dequant.m_x_lf, dequant.m_y_lf, dequant.m_b_lf].map(|m| (512.0 * f64::from(m) / scale_inv as f64) as f32);

        // Source copies keep the unsmoothed values so the filter reads original samples only.
        let src: [Vec<f32>; 3] = core::array::from_fn(|c| self.planes[c].data.clone());
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let at = |dx: usize, dy: usize| (y + dy - 1) * width + x + dx - 1;
                let mut wa = [0f32; 3];
                let mut gap = 0.5f32;
                for c in 0..3 {
                    let p = &src[c];
                    let own = p[at(1, 1)];
                    let side = p[at(0, 1)] + p[at(2, 1)] + p[at(1, 0)] + p[at(1, 2)];
                    let diag = p[at(0, 0)] + p[at(2, 0)] + p[at(0, 2)] + p[at(2, 2)];
                    wa[c] = own * SCALE_SELF + side * SCALE_SIDE + diag * SCALE_DIAG;
                    gap = gap.max((wa[c] - own).abs() / inv[c]);
                }
                let gap_scale = (3.0 - 4.0 * gap).max(0.0);
                for c in 0..3 {
                    let own = src[c][y * width + x];
                    self.planes[c].data[y * width + x] = (wa[c] - own) * gap_scale + own;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_dec::modular::transform::ChannelInfo;

    fn quantizer() -> Quantizer {
        Quantizer {
            global_scale: 4096,
            quant_lf: 64,
        }
    }

    fn dequant() -> LfChannelDequantization {
        LfChannelDequantization {
            m_x_lf: 1.0 / 32.0,
            m_y_lf: 1.0 / 4.0,
            m_b_lf: 1.0 / 2.0,
        }
    }

    #[test]
    fn new_image_sizes_follow_subsampling() {
        let img = LfImage::new(64, 32, [0, 0, 0]).unwrap();
        assert_eq!((img.planes[0].width, img.planes[0].height), (8, 4));
        assert!(!img.is_subsampled());
        let img = LfImage::new(64, 32, [1, 0, 1]).unwrap();
        assert!(img.is_subsampled());
        assert_eq!(img.planes[0].width, 8);
        assert_eq!(img.planes[1].width, 4);
    }

    #[test]
    fn insert_group_scales_samples() {
        let mut img = LfImage::new(16, 8, [0, 0, 0]).unwrap();
        let info = ChannelInfo::new(2, 1);
        let channels = vec![
            Channel {
                info,
                data: vec![10, 20],
            },
            Channel {
                info,
                data: vec![30, 40],
            },
            Channel {
                info,
                data: vec![50, 60],
            },
        ];
        let coeff = LfCoeff {
            extra_precision: 0,
            channels,
        };
        img.insert_group(&coeff, 0, 0, &quantizer(), &dequant()).unwrap();
        let scale_y = lf_scale(&quantizer(), 0.25, 0);
        assert!((img.planes[1].data[0] - 10.0 * scale_y).abs() < 1e-6);
        let scale_x = lf_scale(&quantizer(), 1.0 / 32.0, 0);
        assert!((img.planes[0].data[1] - 40.0 * scale_x).abs() < 1e-6);
    }

    #[test]
    fn chroma_from_luma_default_is_identity_for_x() {
        let mut img = LfImage::new(8, 8, [0, 0, 0]).unwrap();
        img.planes[1].data[0] = 2.0;
        img.planes[2].data[0] = 1.0;
        let corr = LfChannelCorrelation {
            colour_factor: 84,
            base_correlation_x: 0.0,
            base_correlation_b: 1.0,
            x_factor_lf: 128,
            b_factor_lf: 128,
        };
        img.chroma_from_luma(&corr);
        assert_eq!(img.planes[0].data[0], 0.0);
        assert_eq!(img.planes[2].data[0], 3.0);
    }

    #[test]
    fn smoothing_keeps_flat_image() {
        let mut img = LfImage::new(32, 32, [0, 0, 0]).unwrap();
        for p in &mut img.planes {
            p.data.iter_mut().for_each(|v| *v = 5.0);
        }
        img.adaptive_smoothing(&dequant(), &quantizer());
        for p in &img.planes {
            assert!(p.data.iter().all(|&v| (v - 5.0).abs() < 1e-4));
        }
    }
}
