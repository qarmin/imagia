//! Group level glue of a `VarDCT` frame: LF groups (LF coefficients and HF metadata), the frame wide LF image and the reconstruction of pass groups into XYB planes.

use super::{
    global::{HfGlobal, VarDctLfGlobal},
    hf_coeff::{CoeffPlane, HfCoeffParams, View, read_hf_coeff},
    hf_dequant::{HfDequantParams, SamplePlane, chroma_from_luma_hf, dequant_hf, transform_group},
    hf_metadata::{HfMetadata, HfMetadataParams},
    lf::{LfCoeff, LfCoeffParams},
    lf_image::LfImage,
};
use crate::{
    Error, Result,
    codecs::jxl_dec::{bitreader::BitReader, frame::FrameHeader, headers::ImageHeader, modular::ma::MaConfig},
    prelude::*,
};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// Everything the group decoders need from the frame level sections.
pub(crate) struct VarDctContext<'a> {
    pub header: &'a FrameHeader,
    pub image: &'a ImageHeader,
    pub lf_global: &'a VarDctLfGlobal,
    /// Not needed for reading LF groups, which come before the HF global section.
    pub hf_global: Option<&'a HfGlobal>,
    pub tree: Option<&'a MaConfig>,
}

/// The decoded `VarDCT` part of one LF group.
pub(crate) struct LfGroupData {
    pub index: u32,
    /// Absent when the LF image comes from an LF frame.
    pub coeff: Option<LfCoeff>,
    pub meta: HfMetadata,
}

impl VarDctContext<'_> {
    fn bit_depth(&self) -> u32 {
        self.image.metadata.bit_depth.bits_per_sample
    }

    fn lf_blocks(&self) -> usize {
        (self.header.lf_group_dim() / 8) as usize
    }

    /// Top left block of an LF group in the frame block grid.
    fn lf_origin(&self, lf_group: u32) -> (usize, usize) {
        let per_row = self.header.lf_groups_per_row();
        let n = self.lf_blocks();
        ((lf_group % per_row) as usize * n, (lf_group / per_row) as usize * n)
    }

    /// Reads the LF coefficients and the HF metadata of an LF group of a frame without extra channels.
    pub(crate) fn read_lf_group(&self, r: &mut BitReader, lf_group: u32) -> Result<LfGroupData> {
        self.read_lf_group_with(r, lf_group, |_| Ok(()))
    }

    /// Like `read_lf_group`, calling `between` after the LF coefficients; the modular LF group of the extra channels sits there in the bitstream.
    pub(crate) fn read_lf_group_with(
        &self,
        r: &mut BitReader,
        lf_group: u32,
        between: impl FnOnce(&mut BitReader) -> Result<()>,
    ) -> Result<LfGroupData> {
        let h = self.header;
        let (lf_w, lf_h) = h.lf_group_size(lf_group);
        let coeff = if h.flags.use_lf_frame() {
            None
        } else {
            Some(LfCoeff::read(
                r,
                &LfCoeffParams {
                    lf_group_idx: lf_group,
                    lf_width: lf_w as usize,
                    lf_height: lf_h as usize,
                    jpeg_upsampling: h.jpeg_upsampling,
                    bit_depth: self.bit_depth(),
                    frame_tree: self.tree,
                },
            )?)
        };
        between(r)?;
        let epf = h
            .restoration
            .epf
            .as_ref()
            .filter(|e| e.iterations > 0)
            .map(|e| (e.quant_mul, e.sharp_lut));
        let meta = HfMetadata::read(
            r,
            &HfMetadataParams {
                num_lf_groups: h.num_lf_groups(),
                lf_group_idx: lf_group,
                lf_width: lf_w as usize,
                lf_height: lf_h as usize,
                jpeg_upsampling: h.jpeg_upsampling,
                bit_depth: self.bit_depth(),
                frame_tree: self.tree,
                epf,
                quantizer_global_scale: self.lf_global.quantizer.global_scale,
            },
        )?;
        Ok(LfGroupData {
            index: lf_group,
            coeff,
            meta,
        })
    }

    /// Builds the frame wide dequantised LF image from all LF groups (chroma from luma and adaptive smoothing included).
    pub(crate) fn assemble_lf_image(
        &self,
        groups: &[LfGroupData],
        lf_frame: Option<&[SamplePlane; 3]>,
    ) -> Result<LfImage> {
        let h = self.header;
        let mut image = LfImage::new(h.coded_width() as usize, h.coded_height() as usize, h.jpeg_upsampling)?;
        if self.header.flags.use_lf_frame() {
            let planes = lf_frame.ok_or_else(|| bad("LF frame missing"))?;
            return image.with_lf_frame(planes);
        }
        for g in groups {
            let (bx, by) = self.lf_origin(g.index);
            let coeff = g.coeff.as_ref().ok_or_else(|| bad("LF coefficients missing"))?;
            image.insert_group(coeff, bx, by, &self.lf_global.quantizer, &self.lf_global.lf_dequant)?;
        }
        if !image.is_subsampled() {
            image.chroma_from_luma(&self.lf_global.lf_correlation);
            if !h.flags.skip_adaptive_lf_smoothing() {
                image.adaptive_smoothing(&self.lf_global.lf_dequant, &self.lf_global.quantizer);
            }
        }
        Ok(image)
    }

    /// EPF sigma per 8x8 block of the frame (row stride is `ceil(coded_width / 8)` rounded up like the LF image plane).
    pub(crate) fn assemble_epf_sigma(&self, groups: &[LfGroupData]) -> (Vec<f32>, usize) {
        let h = self.header;
        let stride = (h.coded_width() as usize).div_ceil(8);
        let rows = (h.coded_height() as usize).div_ceil(8);
        let mut sigma = vec![0f32; stride * rows];
        for g in groups {
            let (bx, by) = self.lf_origin(g.index);
            for y in 0..g.meta.bh {
                for x in 0..g.meta.bw {
                    if bx + x < stride && by + y < rows {
                        sigma[(by + y) * stride + bx + x] = g.meta.epf_sigma[y * g.meta.bw + x];
                    }
                }
            }
        }
        (sigma, stride)
    }

    /// Decodes one pass group over the passes `readers[pass]` (a prefix of the frame's passes when the file is cut; none gives the group from the LF image alone) and returns its XYB samples; the group sits at `group_origin(group)`.
    pub(crate) fn decode_pass_group(
        &self,
        lf: &LfGroupData,
        lf_image: &LfImage,
        group: u32,
        readers: &mut [&mut BitReader],
    ) -> Result<[SamplePlane; 3]> {
        let h = self.header;
        let hf_global = self.hf_global.ok_or_else(|| bad("HF global section missing"))?;
        if readers.len() > hf_global.passes.len() {
            return Err(bad("pass reader count"));
        }
        let (bx, by) = self.group_origin(group);
        let (lf_x0, lf_y0) = self.lf_origin(lf.index);
        let (ox, oy) = (
            bx.checked_sub(lf_x0).ok_or_else(|| bad("group outside its LF group"))?,
            by.checked_sub(lf_y0).ok_or_else(|| bad("group outside its LF group"))?,
        );
        let meta = &lf.meta;
        let gd8 = (h.group_dim() / 8) as usize;
        let (gw, gh) = (gd8.min(meta.bw.saturating_sub(ox)), gd8.min(meta.bh.saturating_sub(oy)));
        if gw == 0 || gh == 0 {
            return Err(bad("empty pass group"));
        }
        let block_info = view_at(&meta.block_info, meta.bw, ox, oy)?;
        let shifts = lf_image.shifts;

        let mut coeffs: [CoeffPlane; 3] = core::array::from_fn(|c| {
            CoeffPlane::new(gw.div_ceil(1 << shifts[c].0) * 8, gh.div_ceil(1 << shifts[c].1) * 8)
        });
        // The modular channel order of LfCoeff is Y, X, B.
        let lf_quant = match &lf.coeff {
            Some(coeff) => {
                let mut views = Vec::with_capacity(3);
                for (c, src) in [1usize, 0, 2].into_iter().enumerate() {
                    let ch = coeff.channels.get(src).ok_or_else(|| bad("missing LF channel"))?;
                    views.push(view_at(&ch.data, ch.info.width, ox >> shifts[c].0, oy >> shifts[c].1)?);
                }
                let [x, y, b]: [View<i32>; 3] = views.try_into().map_err(|_| bad("LF channel count"))?;
                Some([x, y, b])
            }
            None => None,
        };
        for (pass, r) in readers.iter_mut().enumerate() {
            let coeff_shift = h.passes.shift.get(pass).copied().unwrap_or(0);
            read_hf_coeff(
                r,
                &HfCoeffParams {
                    num_hf_presets: hf_global.num_hf_presets,
                    hf_block_ctx: &self.lf_global.hf_block_ctx,
                    block_info,
                    width: gw,
                    height: gh,
                    jpeg_upsampling: h.jpeg_upsampling,
                    lf_quant,
                    hf_pass: &hf_global.passes[pass],
                    coeff_shift,
                },
                &mut coeffs,
            )?;
        }

        let params = HfDequantParams {
            quantizer: &self.lf_global.quantizer,
            matrices: &hf_global.matrices,
            quant_biases: self.image.transform.quant_biases,
            x_qm_scale: h.x_qm_scale,
            b_qm_scale: h.b_qm_scale,
            shifts,
        };
        let mut planes = dequant_hf(&coeffs, &block_info, gw, gh, &params)?;
        if !lf_image.is_subsampled() {
            let x_from_y = view_at(&meta.x_from_y, meta.cfl_width, ox / 8, oy / 8)?;
            let b_from_y = view_at(&meta.b_from_y, meta.cfl_width, ox / 8, oy / 8)?;
            chroma_from_luma_hf(&mut planes, &x_from_y, &b_from_y, &self.lf_global.lf_correlation)?;
        }
        let mut lf_views = Vec::with_capacity(3);
        for c in 0..3 {
            let plane = &lf_image.planes[c];
            lf_views.push(view_at(&plane.data, plane.width, bx >> shifts[c].0, by >> shifts[c].1)?);
        }
        let [lx, ly, lb]: [View<f32>; 3] = lf_views.try_into().map_err(|_| bad("LF view count"))?;
        transform_group(&mut planes, &[lx, ly, lb], &block_info, gw, gh, shifts)?;
        Ok(planes)
    }

    /// Top left block of a pass group in the frame block grid.
    pub(crate) fn group_origin(&self, group: u32) -> (usize, usize) {
        let per_row = self.header.groups_per_row();
        let n = (self.header.group_dim() / 8) as usize;
        ((group % per_row) as usize * n, (group / per_row) as usize * n)
    }

    /// Frame sized XYB planes (padded to whole blocks) that the group planes are copied into.
    pub(crate) fn frame_planes(lf_image: &LfImage) -> [SamplePlane; 3] {
        core::array::from_fn(|c| {
            let p = &lf_image.planes[c];
            let (width, height) = (p.width * 8, p.height * 8);
            SamplePlane {
                width,
                height,
                data: vec![0.0; width * height],
            }
        })
    }

    pub(crate) fn place_group(
        &self,
        frame: &mut [SamplePlane; 3],
        group: u32,
        planes: &[SamplePlane; 3],
        shifts: [(u32, u32); 3],
    ) {
        let (bx, by) = self.group_origin(group);
        for c in 0..3 {
            let (x0, y0) = ((bx * 8) >> shifts[c].0, (by * 8) >> shifts[c].1);
            let (src, dst) = (&planes[c], &mut frame[c]);
            let copy_w = src.width.min(dst.width.saturating_sub(x0));
            for y in 0..src.height {
                if y0 + y >= dst.height {
                    break;
                }
                let d = (y0 + y) * dst.width + x0;
                dst.data[d..d + copy_w].copy_from_slice(&src.data[y * src.width..y * src.width + copy_w]);
            }
        }
    }
}

/// A view onto `data` (rows of `stride`) starting at (`x`, `y`); an origin past the end is an error.
fn view_at<T>(data: &[T], stride: usize, x: usize, y: usize) -> Result<View<'_, T>> {
    let start = y * stride + x;
    let data = data.get(start..).ok_or_else(|| bad("group origin outside the plane"))?;
    Ok(View { data, stride })
}
