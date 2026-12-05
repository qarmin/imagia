//! VarDCT parts of the LF global and HF global sections of a frame.

use super::dequant::DequantMatrices;
use super::hf_pass::HfPass;
use super::lf::{HfBlockContext, LfChannelCorrelation, LfChannelDequantization, Quantizer};
use crate::codecs::jxl_dec::bitreader::BitReader;
use crate::codecs::jxl_dec::noise::NoiseParams;
use crate::codecs::jxl_dec::modular::ma::MaConfig;
use crate::{Error, Result};

/// Parameters of the LF global section that precede the global modular part of a VarDCT frame.
pub(crate) struct VarDctLfGlobal {
    pub noise: Option<NoiseParams>,
    pub lf_dequant: LfChannelDequantization,
    pub quantizer: Quantizer,
    pub hf_block_ctx: HfBlockContext,
    pub lf_correlation: LfChannelCorrelation,
}

impl VarDctLfGlobal {
    /// Call after patches and splines (unsupported, so absent); `has_noise` is the frame header noise flag. Stops before the global modular tree flag.
    pub(crate) fn parse(r: &mut BitReader, has_noise: bool) -> Result<Self> {
        let noise = if has_noise { Some(NoiseParams::read(r)?) } else { None };
        let lf_dequant = LfChannelDequantization::parse(r)?;
        let quantizer = Quantizer::parse(r)?;
        let hf_block_ctx = HfBlockContext::parse(r)?;
        let lf_correlation = LfChannelCorrelation::parse(r)?;
        Ok(Self { noise, lf_dequant, quantizer, hf_block_ctx, lf_correlation })
    }
}

/// The HF global section: dequantisation matrices, number of HF presets and the coefficient decoding setup of every pass.
pub(crate) struct HfGlobal {
    pub matrices: DequantMatrices,
    pub num_hf_presets: u32,
    pub passes: Vec<HfPass>,
}

impl HfGlobal {
    pub(crate) fn parse(
        r: &mut BitReader,
        ctx: &HfBlockContext,
        tree: Option<&MaConfig>,
        num_lf_groups: u32,
        num_groups: u32,
        num_passes: u32,
        bit_depth: u32,
    ) -> Result<Self> {
        let first_stream = num_lf_groups
            .checked_mul(3)
            .and_then(|v| v.checked_add(1))
            .ok_or_else(|| Error::corrupt("jxl", "LF group count"))?;
        let matrices = DequantMatrices::read(r, tree, first_stream, bit_depth)?;
        let preset_bits = num_groups.next_power_of_two().trailing_zeros();
        let num_hf_presets = r.read(preset_bits)? + 1;
        if num_hf_presets > num_groups {
            return Err(Error::corrupt("jxl", "too many HF presets"));
        }
        let mut passes = Vec::with_capacity(num_passes as usize);
        for _ in 0..num_passes {
            passes.push(HfPass::parse(r, ctx, num_hf_presets)?);
        }
        Ok(Self { matrices, num_hf_presets, passes })
    }
}
