//! LF global parameters of VarDCT frames (LF dequantisation, quantizer, chroma from luma, HF block context) and the quantised LF image of one LF group.

use crate::codecs::jxl_dec::bitreader::{BitReader, U32Dist, unpack_signed};
use crate::codecs::jxl_dec::entropy::read_clusters;
use crate::codecs::jxl_dec::modular::image::decode_stream;
use crate::codecs::jxl_dec::modular::ma::MaConfig;
use crate::codecs::jxl_dec::modular::transform::ChannelInfo;
use crate::{Error, Result};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Debug)]
pub(crate) struct LfChannelDequantization {
    pub m_x_lf: f32,
    pub m_y_lf: f32,
    pub m_b_lf: f32,
}

impl LfChannelDequantization {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self {
                m_x_lf: 1.0 / 32.0,
                m_y_lf: 1.0 / 4.0,
                m_b_lf: 1.0 / 2.0,
            });
        }
        Ok(Self {
            m_x_lf: r.read_f16()?,
            m_y_lf: r.read_f16()?,
            m_b_lf: r.read_f16()?,
        })
    }

    pub(crate) fn m_x_lf_unscaled(&self) -> f32 {
        self.m_x_lf / 128.0
    }

    pub(crate) fn m_y_lf_unscaled(&self) -> f32 {
        self.m_y_lf / 128.0
    }

    pub(crate) fn m_b_lf_unscaled(&self) -> f32 {
        self.m_b_lf / 128.0
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Quantizer {
    pub global_scale: u32,
    pub quant_lf: u32,
}

impl Quantizer {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        let global_scale = r.read_u32([
            U32Dist::BitsOffset(11, 1),
            U32Dist::BitsOffset(11, 2049),
            U32Dist::BitsOffset(12, 4097),
            U32Dist::BitsOffset(16, 8193),
        ])?;
        let quant_lf = r.read_u32([
            U32Dist::Val(16),
            U32Dist::BitsOffset(5, 1),
            U32Dist::BitsOffset(8, 1),
            U32Dist::BitsOffset(16, 1),
        ])?;
        Ok(Self { global_scale, quant_lf })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LfChannelCorrelation {
    pub colour_factor: u32,
    pub base_correlation_x: f32,
    pub base_correlation_b: f32,
    pub x_factor_lf: u32,
    pub b_factor_lf: u32,
}

impl LfChannelCorrelation {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self {
                colour_factor: 84,
                base_correlation_x: 0.0,
                base_correlation_b: 1.0,
                x_factor_lf: 128,
                b_factor_lf: 128,
            });
        }
        let colour_factor = r.read_u32([
            U32Dist::Val(84),
            U32Dist::Val(256),
            U32Dist::BitsOffset(8, 2),
            U32Dist::BitsOffset(16, 258),
        ])?;
        let base_correlation_x = r.read_f16()?;
        let base_correlation_b = r.read_f16()?;
        let x_factor_lf = r.read(8)?;
        let b_factor_lf = r.read(8)?;
        Ok(Self {
            colour_factor,
            base_correlation_x,
            base_correlation_b,
            x_factor_lf,
            b_factor_lf,
        })
    }
}

/// Context information of the HF coefficient entropy decoder: maps (block class, LF bucket, quantiser bucket) to a cluster.
#[derive(Clone, Debug, Default)]
pub(crate) struct HfBlockContext {
    pub qf_thresholds: Vec<u32>,
    pub lf_thresholds: [Vec<i32>; 3],
    pub block_ctx_map: Vec<u8>,
    pub num_block_clusters: usize,
}

const DEFAULT_BLOCK_CTX_MAP: [u8; 39] = [
    0, 1, 2, 2, 3, 3, 4, 5, 6, 6, 6, 6, 6, 7, 8, 9, 9, 10, 11, 12, 13, 14, 14, 14, 14, 14, 7, 8, 9, 9, 10, 11, 12, 13,
    14, 14, 14, 14, 14,
];

impl HfBlockContext {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self {
                block_ctx_map: DEFAULT_BLOCK_CTX_MAP.to_vec(),
                num_block_clusters: 15,
                ..Self::default()
            });
        }
        let mut lf_thresholds: [Vec<i32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut size = 1usize;
        for thresholds in &mut lf_thresholds {
            let count = r.read(4)? as usize;
            size *= count + 1;
            for _ in 0..count {
                let t = r.read_u32([
                    U32Dist::Bits(4),
                    U32Dist::BitsOffset(8, 16),
                    U32Dist::BitsOffset(16, 272),
                    U32Dist::BitsOffset(32, 65808),
                ])?;
                thresholds.push(unpack_signed(t));
            }
        }
        let count = r.read(4)? as usize;
        size *= count + 1;
        let mut qf_thresholds = Vec::new();
        for _ in 0..count {
            let t = r.read_u32([
                U32Dist::Bits(2),
                U32Dist::BitsOffset(3, 4),
                U32Dist::BitsOffset(5, 12),
                U32Dist::BitsOffset(8, 44),
            ])?;
            qf_thresholds.push(t.checked_add(1).ok_or_else(|| bad("qf threshold overflow"))?);
        }
        if size > 64 {
            return Err(bad("too many HF block contexts"));
        }
        let (num_block_clusters, block_ctx_map) = read_clusters(r, size * 39)?;
        if num_block_clusters > 16 {
            return Err(bad("too many HF block clusters"));
        }
        Ok(Self {
            qf_thresholds,
            lf_thresholds,
            block_ctx_map,
            num_block_clusters,
        })
    }
}

/// The quantised LF image of one LF group, channels in the order X, Y, B (modular channel order Y, X, B is undone).
pub(crate) struct LfCoeff {
    pub extra_precision: u32,
    /// Channels in bitstream order (modular order: index 0 is Y, 1 is X, 2 is B), each `width[i] * height[i]`.
    pub channels: Vec<crate::codecs::jxl_dec::modular::transform::Channel>,
}

pub(crate) struct LfCoeffParams<'a> {
    pub lf_group_idx: u32,
    /// Size of the LF group in pixels.
    pub lf_width: usize,
    pub lf_height: usize,
    pub jpeg_upsampling: [u32; 3],
    pub bit_depth: u32,
    pub frame_tree: Option<&'a MaConfig>,
}

fn upsampling_shifts(jpeg_upsampling: [u32; 3], idx: usize) -> Result<(i32, i32)> {
    let hscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 2);
    let vscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 3);
    let (h, v) = match jpeg_upsampling[idx] {
        0 => (hscale, vscale),
        1 => (false, false),
        2 => (false, vscale),
        3 => (hscale, false),
        _ => return Err(bad("invalid jpeg upsampling")),
    };
    Ok((h as i32, v as i32))
}

impl LfCoeff {
    pub(crate) fn read(r: &mut BitReader, p: &LfCoeffParams) -> Result<Self> {
        let extra_precision = r.read(2)?;
        let width = p.lf_width.div_ceil(8);
        let height = p.lf_height.div_ceil(8);
        let mut infos = Vec::new();
        for idx in [1usize, 0, 2] {
            let (hs, vs) = upsampling_shifts(p.jpeg_upsampling, idx)?;
            let (channel_width, channel_height) =
                super::lf_image::channel_size(p.jpeg_upsampling, (hs as u32, vs as u32), width, height);
            infos.push(ChannelInfo {
                width: channel_width,
                height: channel_height,
                hshift: hs,
                vshift: vs,
                orig_width: width,
                orig_height: height,
            });
        }
        let channels = decode_stream(r, p.frame_tree, infos, 1 + p.lf_group_idx, p.bit_depth)?;
        if channels.len() != 3 {
            return Err(bad("LF coefficient channel count"));
        }
        Ok(Self {
            extra_precision,
            channels,
        })
    }
}
