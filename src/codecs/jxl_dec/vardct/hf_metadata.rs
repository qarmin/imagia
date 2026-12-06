//! HF metadata of one LF group: chroma from luma maps, varblock layout (transform type and HF multiplier) and the EPF sigma per 8x8 block.

use super::transform::TransformType;
use crate::codecs::jxl_dec::bitreader::BitReader;
use crate::codecs::jxl_dec::modular::image::decode_stream;
use crate::codecs::jxl_dec::modular::ma::MaConfig;
use crate::codecs::jxl_dec::modular::transform::ChannelInfo;
use crate::{Error, Result};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

pub(crate) struct HfMetadataParams<'a> {
    pub num_lf_groups: u32,
    pub lf_group_idx: u32,
    /// Size of the LF group in pixels.
    pub lf_width: usize,
    pub lf_height: usize,
    pub jpeg_upsampling: [u32; 3],
    pub bit_depth: u32,
    pub frame_tree: Option<&'a MaConfig>,
    /// `(epf_quant_mul, epf_sharp_lut)` when the edge preserving filter is on.
    pub epf: Option<(f32, [f32; 8])>,
    pub quantizer_global_scale: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum BlockInfo {
    #[default]
    Uninit,
    Occupied,
    Data {
        dct_select: TransformType,
        hf_mul: i32,
    },
}

impl BlockInfo {
    fn is_occupied(self) -> bool {
        self != Self::Uninit
    }
}

pub(crate) struct HfMetadata {
    /// Chroma from luma maps, one value per 64x64 pixels.
    pub x_from_y: Vec<i32>,
    pub b_from_y: Vec<i32>,
    pub cfl_width: usize,
    pub cfl_height: usize,
    pub block_info: Vec<BlockInfo>,
    /// Block grid size in 8x8 blocks (rounded up to even for subsampled chroma).
    pub bw: usize,
    pub bh: usize,
    pub epf_sigma: Vec<f32>,
}

impl HfMetadata {
    pub(crate) fn read(r: &mut BitReader, p: &HfMetadataParams) -> Result<Self> {
        let mut bw = p.lf_width.div_ceil(8);
        let mut bh = p.lf_height.div_ceil(8);
        let h_upsample = p.jpeg_upsampling.iter().any(|&j| j == 1 || j == 2);
        let v_upsample = p.jpeg_upsampling.iter().any(|&j| j == 1 || j == 3);
        if h_upsample {
            bw = bw.div_ceil(2) * 2;
        }
        if v_upsample {
            bh = bh.div_ceil(2) * 2;
        }
        if bw == 0 || bh == 0 {
            return Err(bad("empty LF group"));
        }

        let nb_bits = (bw * bh).next_power_of_two().trailing_zeros();
        let nb_blocks = 1 + r.read(nb_bits)? as usize;

        let cfl_width = p.lf_width.div_ceil(64);
        let cfl_height = p.lf_height.div_ceil(64);
        let infos = vec![
            ChannelInfo::new(cfl_width, cfl_height),
            ChannelInfo::new(cfl_width, cfl_height),
            ChannelInfo::new(nb_blocks, 2),
            ChannelInfo::new(bw, bh),
        ];
        let stream_index = 1 + 2 * p.num_lf_groups + p.lf_group_idx;
        let channels = decode_stream(r, p.frame_tree, infos, stream_index, p.bit_depth)?;
        if channels.len() != 4 {
            return Err(bad("HF metadata channel count"));
        }
        let [x_from_y, b_from_y, raw, sharpness]: [_; 4] =
            channels.try_into().map_err(|_| bad("HF metadata channel count"))?;
        let (x_from_y, b_from_y, raw, sharpness) = (x_from_y.data, b_from_y.data, raw.data, sharpness.data);

        let epf = p
            .epf
            .map(|(quant_mul, lut)| (quant_mul * 65536.0 / p.quantizer_global_scale as f32, lut));
        let mut epf_sigma = vec![0f32; bw * bh];
        let mut block_info = vec![BlockInfo::Uninit; bw * bh];

        let mut data_idx = 0usize;
        for y in 0..bh {
            let mut x = 0usize;
            while x < bw {
                if block_info[y * bw + x].is_occupied() {
                    x += 1;
                    continue;
                }
                if data_idx >= nb_blocks {
                    return Err(bad("BlockInfo does not fill LF group"));
                }
                let select = raw[data_idx];
                let dct_select = u32::try_from(select)
                    .ok()
                    .and_then(TransformType::from_u32)
                    .ok_or_else(|| bad("invalid transform type"))?;
                let hf_mul = raw[nb_blocks + data_idx]
                    .checked_add(1)
                    .ok_or_else(|| bad("HfMul overflow"))?;
                if hf_mul <= 0 {
                    return Err(bad("non-positive HfMul"));
                }
                let (dw, dh) = dct_select.size_in_blocks();
                if x % 32 + dw > 32 || y % 32 + dh > 32 {
                    return Err(bad("varblock crosses a pass group border"));
                }
                if x + dw > bw || y + dh > bh {
                    return Err(bad("varblock does not fit in an LF group"));
                }
                let sigma_base = epf.map(|(quant_mul, lut)| (quant_mul / hf_mul as f32, lut));
                for dy in 0..dh {
                    for dx in 0..dw {
                        let idx = (y + dy) * bw + x + dx;
                        if block_info[idx].is_occupied() {
                            return Err(bad("varblocks overlap"));
                        }
                        block_info[idx] = if dx == 0 && dy == 0 {
                            BlockInfo::Data { dct_select, hf_mul }
                        } else {
                            BlockInfo::Occupied
                        };
                        if let Some((sigma, lut)) = sigma_base {
                            let sharp = sharpness[idx];
                            if !(0..8).contains(&sharp) {
                                return Err(bad("invalid EPF sharpness"));
                            }
                            epf_sigma[idx] = sigma * lut[sharp as usize];
                        }
                    }
                }
                data_idx += 1;
                x += dw;
            }
        }

        Ok(Self {
            x_from_y,
            b_from_y,
            cfl_width,
            cfl_height,
            block_info,
            bw,
            bh,
            epf_sigma,
        })
    }
}
