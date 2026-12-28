//! Frame header and table of contents (TOC) of a JPEG XL frame.

use super::{
    bitreader::{BitReader, U32Dist, unpack_signed},
    entropy::{Decoder, read_permutation},
    headers::{ImageHeader, Size, colour_space, skip_extensions},
};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameType {
    Regular,
    LfFrame,
    ReferenceOnly,
    SkipProgressive,
}

impl FrameType {
    pub(crate) fn is_normal(self) -> bool {
        matches!(self, Self::Regular | Self::SkipProgressive)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Encoding {
    VarDct,
    Modular,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameFlags(pub u64);

impl FrameFlags {
    pub(crate) fn noise(self) -> bool {
        self.0 & 0x1 != 0
    }
    pub(crate) fn patches(self) -> bool {
        self.0 & 0x2 != 0
    }
    pub(crate) fn splines(self) -> bool {
        self.0 & 0x10 != 0
    }
    pub(crate) fn use_lf_frame(self) -> bool {
        self.0 & 0x20 != 0
    }
    pub(crate) fn skip_adaptive_lf_smoothing(self) -> bool {
        self.0 & 0x80 != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlendMode {
    Replace,
    Add,
    Blend,
    MulAdd,
    Mul,
}

impl BlendMode {
    fn parse(r: &mut BitReader) -> Result<Self> {
        Ok(
            match r.read_u32([
                U32Dist::Val(0),
                U32Dist::Val(1),
                U32Dist::Val(2),
                U32Dist::BitsOffset(2, 3),
            ])? {
                0 => Self::Replace,
                1 => Self::Add,
                2 => Self::Blend,
                3 => Self::MulAdd,
                4 => Self::Mul,
                _ => return Err(bad("blend mode")),
            },
        )
    }

    pub(crate) fn uses_alpha(self) -> bool {
        matches!(self, Self::Blend | Self::MulAdd)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlendingInfo {
    pub mode: BlendMode,
    pub alpha_channel: u32,
    pub clamp: bool,
    pub source: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Passes {
    pub num_passes: u32,
    pub shift: Vec<u32>,
    pub downsample: Vec<u32>,
    pub last_pass: Vec<u32>,
}

impl Passes {
    fn single() -> Self {
        Self {
            num_passes: 1,
            shift: Vec::new(),
            downsample: Vec::new(),
            last_pass: Vec::new(),
        }
    }

    fn parse(r: &mut BitReader) -> Result<Self> {
        let num_passes = r.read_u32([
            U32Dist::Val(1),
            U32Dist::Val(2),
            U32Dist::Val(3),
            U32Dist::BitsOffset(3, 4),
        ])?;
        if num_passes == 1 {
            return Ok(Self::single());
        }
        let num_ds = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(1),
            U32Dist::Val(2),
            U32Dist::BitsOffset(1, 3),
        ])?;
        if num_ds >= num_passes {
            return Err(bad("downsampling steps"));
        }
        let mut shift = Vec::new();
        for _ in 0..num_passes - 1 {
            shift.push(r.read(2)?);
        }
        let ds_dist = [U32Dist::Val(1), U32Dist::Val(2), U32Dist::Val(4), U32Dist::Val(8)];
        let mut downsample = Vec::new();
        for _ in 0..num_ds {
            downsample.push(r.read_u32(ds_dist)?);
        }
        let mut last_pass = Vec::new();
        for _ in 0..num_ds {
            last_pass.push(r.read_u32([U32Dist::Val(0), U32Dist::Val(1), U32Dist::Val(2), U32Dist::Bits(3)])?);
        }
        Ok(Self {
            num_passes,
            shift,
            downsample,
            last_pass,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EpfParams {
    pub iterations: u32,
    pub sharp_lut: [f32; 8],
    pub channel_scale: [f32; 3],
    pub quant_mul: f32,
    pub pass0_sigma_scale: f32,
    pub pass2_sigma_scale: f32,
    pub border_sad_mul: f32,
    pub sigma_for_modular: f32,
}

impl EpfParams {
    fn default_params() -> Self {
        Self {
            iterations: 2,
            sharp_lut: [
                0.0,
                1.0 / 7.0,
                2.0 / 7.0,
                3.0 / 7.0,
                4.0 / 7.0,
                5.0 / 7.0,
                6.0 / 7.0,
                1.0,
            ],
            channel_scale: [40.0, 5.0, 3.5],
            quant_mul: 0.46,
            pass0_sigma_scale: 0.9,
            pass2_sigma_scale: 6.5,
            border_sad_mul: 2.0 / 3.0,
            sigma_for_modular: 1.0,
        }
    }

    fn parse(r: &mut BitReader, encoding: Encoding) -> Result<Option<Self>> {
        let iterations = r.read(2)?;
        if iterations == 0 {
            return Ok(None);
        }
        let mut p = Self::default_params();
        p.iterations = iterations;
        if encoding == Encoding::VarDct && r.read_bool()? {
            for v in &mut p.sharp_lut {
                *v = r.read_f16()?;
            }
        }
        if r.read_bool()? {
            for v in &mut p.channel_scale {
                *v = r.read_f16()?;
            }
            r.read(32)?;
        }
        if r.read_bool()? {
            if encoding == Encoding::VarDct {
                p.quant_mul = r.read_f16()?;
            }
            p.pass0_sigma_scale = r.read_f16()?;
            p.pass2_sigma_scale = r.read_f16()?;
            p.border_sad_mul = r.read_f16()?;
        }
        if encoding == Encoding::Modular {
            p.sigma_for_modular = r.read_f16()?;
        }
        Ok(Some(p))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RestorationFilter {
    /// Gaborish weights (side, diagonal) per channel when enabled.
    pub gaborish: Option<[[f32; 2]; 3]>,
    pub epf: Option<EpfParams>,
}

impl RestorationFilter {
    fn parse(r: &mut BitReader, encoding: Encoding) -> Result<Self> {
        let default_gab = Some([[0.115_169_525, 0.061_248_592]; 3]);
        if r.read_bool()? {
            return Ok(Self {
                gaborish: default_gab,
                epf: Some(EpfParams::default_params()),
            });
        }
        let gaborish = if r.read_bool()? {
            if r.read_bool()? {
                let mut weights = [[0.0f32; 2]; 3];
                for channel in &mut weights {
                    channel[0] = r.read_f16()?;
                    channel[1] = r.read_f16()?;
                    if (1.0 + (channel[0] + channel[1]) * 4.0).abs() < f32::EPSILON {
                        return Err(bad("Gaborish weights"));
                    }
                }
                Some(weights)
            } else {
                default_gab
            }
        } else {
            None
        };
        let epf = EpfParams::parse(r, encoding)?;
        skip_extensions(r)?;
        Ok(Self { gaborish, epf })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrameHeader {
    pub frame_type: FrameType,
    pub encoding: Encoding,
    pub flags: FrameFlags,
    pub do_ycbcr: bool,
    pub jpeg_upsampling: [u32; 3],
    pub upsampling: u32,
    pub ec_upsampling: Vec<u32>,
    pub group_size_shift: u32,
    pub x_qm_scale: u32,
    pub b_qm_scale: u32,
    pub passes: Passes,
    pub lf_level: u32,
    pub have_crop: bool,
    pub x0: i32,
    pub y0: i32,
    pub width: u32,
    pub height: u32,
    pub blending: BlendingInfo,
    pub ec_blending: Vec<BlendingInfo>,
    pub duration: u32,
    pub timecode: u32,
    pub is_last: bool,
    pub save_as_reference: u32,
    pub save_before_ct: bool,
    pub name: Vec<u8>,
    pub restoration: RestorationFilter,
    pub encoded_color_channels: usize,
}

struct Canvas {
    have_crop: bool,
    x0: i32,
    y0: i32,
    width: u32,
    height: u32,
    image: Size,
}

impl Canvas {
    fn covers_image(&self) -> bool {
        if self.x0 > 0 || self.y0 > 0 {
            return false;
        }
        i64::from(self.x0) + i64::from(self.width) >= i64::from(self.image.width)
            && i64::from(self.y0) + i64::from(self.height) >= i64::from(self.image.height)
    }

    fn resets(&self, mode: BlendMode) -> bool {
        mode == BlendMode::Replace && (!self.have_crop || self.covers_image())
    }
}

fn parse_blending(
    r: &mut BitReader,
    has_extra: bool,
    main_mode: Option<BlendMode>,
    canvas: &Canvas,
) -> Result<BlendingInfo> {
    let mode = BlendMode::parse(r)?;
    let alpha_channel = if has_extra && mode.uses_alpha() {
        r.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(1),
            U32Dist::Val(2),
            U32Dist::BitsOffset(3, 3),
        ])?
    } else {
        0
    };
    let clamp = if (has_extra && mode.uses_alpha()) || mode == BlendMode::Mul {
        r.read_bool()?
    } else {
        false
    };
    let source = if canvas.resets(main_mode.unwrap_or(mode)) {
        0
    } else {
        r.read(2)?
    };
    Ok(BlendingInfo {
        mode,
        alpha_channel,
        clamp,
        source,
    })
}

const CROP_DIST: [U32Dist; 4] = [
    U32Dist::Bits(8),
    U32Dist::BitsOffset(11, 256),
    U32Dist::BitsOffset(14, 2304),
    U32Dist::BitsOffset(30, 18688),
];

impl FrameHeader {
    pub(crate) fn parse(r: &mut BitReader, image: &ImageHeader) -> Result<Self> {
        let meta = &image.metadata;
        let ec_count = meta.extra_channels.len();
        let grayscale = meta.colour.colour_space == colour_space::GRAY;
        let mut h = Self {
            frame_type: FrameType::Regular,
            encoding: Encoding::VarDct,
            flags: FrameFlags(0),
            do_ycbcr: false,
            jpeg_upsampling: [0; 3],
            upsampling: 1,
            ec_upsampling: vec![1; ec_count],
            group_size_shift: 1,
            x_qm_scale: if meta.xyb_encoded { 3 } else { 2 },
            b_qm_scale: 2,
            passes: Passes::single(),
            lf_level: 0,
            have_crop: false,
            x0: 0,
            y0: 0,
            width: image.size.width,
            height: image.size.height,
            blending: BlendingInfo {
                mode: BlendMode::Replace,
                alpha_channel: 0,
                clamp: false,
                source: 0,
            },
            ec_blending: vec![
                BlendingInfo {
                    mode: BlendMode::Replace,
                    alpha_channel: 0,
                    clamp: false,
                    source: 0
                };
                ec_count
            ],
            duration: 0,
            timecode: 0,
            is_last: true,
            save_as_reference: 0,
            save_before_ct: false,
            name: Vec::new(),
            restoration: RestorationFilter {
                gaborish: Some([[0.115_169_525, 0.061_248_592]; 3]),
                epf: Some(EpfParams::default_params()),
            },
            encoded_color_channels: 3,
        };
        if r.read_bool()? {
            return Ok(h);
        }
        h.frame_type = match r.read(2)? {
            0 => FrameType::Regular,
            1 => FrameType::LfFrame,
            2 => FrameType::ReferenceOnly,
            _ => FrameType::SkipProgressive,
        };
        h.encoding = if r.read_bool()? {
            Encoding::Modular
        } else {
            Encoding::VarDct
        };
        h.flags = FrameFlags(r.read_u64()?);
        if !meta.xyb_encoded {
            h.do_ycbcr = r.read_bool()?;
        }
        h.encoded_color_channels = if h.encoding == Encoding::Modular && !h.do_ycbcr && !meta.xyb_encoded && grayscale {
            1
        } else {
            3
        };
        let uses_lf_frame = h.flags.use_lf_frame();
        if h.do_ycbcr && !uses_lf_frame {
            for v in &mut h.jpeg_upsampling {
                *v = r.read(2)?;
            }
        }
        let up_dist = [U32Dist::Val(1), U32Dist::Val(2), U32Dist::Val(4), U32Dist::Val(8)];
        if !uses_lf_frame {
            h.upsampling = r.read_u32(up_dist)?;
            for v in &mut h.ec_upsampling {
                *v = r.read_u32(up_dist)?;
            }
        }
        if h.encoding == Encoding::Modular {
            h.group_size_shift = r.read(2)?;
        }
        if meta.xyb_encoded && h.encoding == Encoding::VarDct {
            h.x_qm_scale = r.read(3)?;
            h.b_qm_scale = r.read(3)?;
        }
        if h.frame_type != FrameType::ReferenceOnly {
            h.passes = Passes::parse(r)?;
        }
        if h.frame_type == FrameType::LfFrame {
            h.lf_level = 1 + r.read(2)?;
        }
        if h.frame_type != FrameType::LfFrame {
            h.have_crop = r.read_bool()?;
        }
        if h.have_crop {
            if h.frame_type != FrameType::ReferenceOnly {
                h.x0 = unpack_signed(r.read_u32(CROP_DIST)?);
                h.y0 = unpack_signed(r.read_u32(CROP_DIST)?);
            }
            h.width = r.read_u32(CROP_DIST)?;
            h.height = r.read_u32(CROP_DIST)?;
        }
        if u64::from(h.width) > 1 << 30
            || u64::from(h.height) > 1 << 30
            || u64::from(h.width) * u64::from(h.height) > 1 << 40
        {
            return Err(bad("frame size"));
        }
        let canvas = Canvas {
            have_crop: h.have_crop,
            x0: h.x0,
            y0: h.y0,
            width: h.width,
            height: h.height,
            image: image.size,
        };
        if h.frame_type.is_normal() {
            let has_extra = ec_count > 0;
            h.blending = parse_blending(r, has_extra, None, &canvas)?;
            for i in 0..ec_count {
                h.ec_blending[i] = parse_blending(r, has_extra, Some(h.blending.mode), &canvas)?;
            }
            if meta.animation.is_some() {
                h.duration = r.read_u32([U32Dist::Val(0), U32Dist::Val(1), U32Dist::Bits(8), U32Dist::Bits(32)])?;
            }
            if meta.animation.is_some_and(|a| a.have_timecodes) {
                h.timecode = r.read(32)?;
            }
            h.is_last = r.read_bool()?;
        } else {
            h.is_last = false;
        }
        if h.frame_type != FrameType::LfFrame && !h.is_last {
            h.save_as_reference = r.read(2)?;
        }
        let resets_canvas = canvas.resets(h.blending.mode);
        h.save_before_ct = if h.frame_type == FrameType::ReferenceOnly
            || (resets_canvas
                && !h.is_last
                && (h.duration == 0 || h.save_as_reference != 0)
                && h.frame_type != FrameType::LfFrame)
        {
            r.read_bool()?
        } else {
            !h.frame_type.is_normal()
        };
        let name_len = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Bits(4),
            U32Dist::BitsOffset(5, 16),
            U32Dist::BitsOffset(10, 48),
        ])?;
        for _ in 0..name_len {
            h.name.push(r.read(8)? as u8);
        }
        h.restoration = RestorationFilter::parse(r, h.encoding)?;
        skip_extensions(r)?;

        if h.flags.use_lf_frame() && h.lf_level >= 4 {
            return Err(bad("lf_level"));
        }
        h.validate(image)?;
        Ok(h)
    }

    /// Size of the planes of the frame after upsampling: the frame itself, or an LF image.
    pub(crate) fn rendered_size(&self) -> (usize, usize) {
        let (width, height) = if self.frame_type == FrameType::LfFrame {
            (self.coded_width(), self.coded_height())
        } else {
            (self.width, self.height)
        };
        (width as usize, height as usize)
    }

    /// Whether the canvas is shown after this frame.
    pub(crate) fn is_visible(&self) -> bool {
        self.frame_type.is_normal() && (self.is_last || self.duration > 0)
    }

    fn validate(&self, image: &ImageHeader) -> Result<()> {
        let extra = &image.metadata.extra_channels;
        for info in core::iter::once(&self.blending).chain(&self.ec_blending) {
            if info.mode.uses_alpha() && !extra.is_empty() {
                let alpha = extra
                    .get(info.alpha_channel as usize)
                    .ok_or_else(|| bad("blending alpha channel"))?;
                if alpha.kind != super::headers::ec_type::ALPHA {
                    return Err(bad("blending channel is not alpha"));
                }
            }
        }
        let colour_shift = self.upsampling.trailing_zeros();
        for (up, info) in self.ec_upsampling.iter().zip(extra) {
            let shift = up.trailing_zeros() + info.dim_shift;
            if shift < colour_shift || shift > 6 {
                return Err(bad("extra channel upsampling"));
            }
        }
        Ok(())
    }

    fn scaled(&self, size: u32) -> u32 {
        let mut v = size.div_ceil(self.upsampling);
        if self.lf_level > 0 {
            let shift = 3 * self.lf_level;
            v = (v + (1 << shift) - 1) >> shift;
        }
        v
    }

    /// Width in samples of the colour channels as they are coded (before upsampling).
    pub(crate) fn coded_width(&self) -> u32 {
        self.scaled(self.width)
    }

    pub(crate) fn coded_height(&self) -> u32 {
        self.scaled(self.height)
    }

    pub(crate) fn group_dim(&self) -> u32 {
        128 << self.group_size_shift
    }

    pub(crate) fn lf_group_dim(&self) -> u32 {
        self.group_dim() * 8
    }

    pub(crate) fn groups_per_row(&self) -> u32 {
        self.coded_width().div_ceil(self.group_dim())
    }

    pub(crate) fn num_groups(&self) -> u32 {
        self.groups_per_row() * self.coded_height().div_ceil(self.group_dim())
    }

    pub(crate) fn lf_groups_per_row(&self) -> u32 {
        self.coded_width().div_ceil(self.lf_group_dim())
    }

    pub(crate) fn num_lf_groups(&self) -> u32 {
        self.lf_groups_per_row() * self.coded_height().div_ceil(self.lf_group_dim())
    }

    /// Width and height of group `index` of edge `dim` (a group or LF group size) in the coded colour plane.
    fn size_in(&self, dim: u32, per_row: u32, index: u32) -> (u32, u32) {
        let (col, row) = (index % per_row, index / per_row);
        let w = (self.coded_width() - col * dim).min(dim);
        let h = (self.coded_height() - row * dim).min(dim);
        (w, h)
    }

    pub(crate) fn group_size(&self, index: u32) -> (u32, u32) {
        self.size_in(self.group_dim(), self.groups_per_row(), index)
    }

    pub(crate) fn lf_group_size(&self, index: u32) -> (u32, u32) {
        self.size_in(self.lf_group_dim(), self.lf_groups_per_row(), index)
    }

    pub(crate) fn lf_group_of(&self, group: u32) -> u32 {
        let per_row = self.groups_per_row();
        (group % per_row) / 8 + (group / per_row) / 8 * self.lf_groups_per_row()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    All,
    LfGlobal,
    LfGroup(u32),
    HfGlobal,
    GroupPass { pass: u32, group: u32 },
}

/// Byte range of one section relative to the first byte after the TOC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub offset: usize,
    pub size: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Toc {
    num_lf_groups: usize,
    num_groups: usize,
    single: bool,
    /// Indexed by section number in the canonical order (`LfGlobal`, `LfGroups`, `HfGlobal`, group passes).
    entries: Vec<Entry>,
    pub total_size: usize,
}

impl Toc {
    /// Reads the TOC; `r` ends byte aligned at the start of the section data.
    pub(crate) fn parse(r: &mut BitReader, header: &FrameHeader) -> Result<Self> {
        let num_groups = header.num_groups() as usize;
        let num_lf_groups = header.num_lf_groups() as usize;
        let passes = header.passes.num_passes as usize;
        let single = num_groups == 1 && passes == 1;
        let count = if single {
            1
        } else {
            1 + num_lf_groups + 1 + num_groups * passes
        };
        if count > 65536 {
            return Err(bad("too many TOC entries"));
        }
        let permutation = if r.read_bool()? {
            let mut decoder = Decoder::parse(r, 8)?;
            decoder.begin(r)?;
            let p = read_permutation(r, &mut decoder, count as u32, 0)?;
            decoder.finalize(r)?;
            Some(p)
        } else {
            None
        };
        r.zero_pad_to_byte()?;
        let dist = [
            U32Dist::Bits(10),
            U32Dist::BitsOffset(14, 1024),
            U32Dist::BitsOffset(22, 17408),
            U32Dist::BitsOffset(30, 4_211_712),
        ];
        let mut sizes = Vec::with_capacity(count);
        for _ in 0..count {
            sizes.push(r.read_u32(dist)? as usize);
        }
        r.zero_pad_to_byte()?;
        let mut stored = Vec::with_capacity(count);
        let mut offset = 0usize;
        for &size in &sizes {
            stored.push(Entry { offset, size });
            offset = offset.checked_add(size).ok_or_else(|| bad("TOC size"))?;
        }
        let entries = match &permutation {
            Some(p) => p.iter().map(|&at| stored[at]).collect(),
            None => stored,
        };
        Ok(Self {
            num_lf_groups,
            num_groups,
            single,
            entries,
            total_size: offset,
        })
    }

    pub(crate) fn entry(&self, section: Section) -> Entry {
        let index = match section {
            Section::All | Section::LfGlobal => 0,
            Section::LfGroup(i) => 1 + i as usize,
            Section::HfGlobal => 1 + self.num_lf_groups,
            Section::GroupPass { pass, group } => {
                2 + self.num_lf_groups + pass as usize * self.num_groups + group as usize
            }
        };
        self.entries[index]
    }

    pub(crate) fn is_single(&self) -> bool {
        self.single
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_dec::headers::ImageHeader;

    struct Bits {
        bytes: Vec<u8>,
        used: usize,
    }

    impl Bits {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                used: 0,
            }
        }
        fn put(&mut self, n: u32, v: u32) -> &mut Self {
            for i in 0..n {
                if self.used.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                *self.bytes.last_mut().unwrap() |= (((v >> i) & 1) as u8) << (self.used % 8);
                self.used += 1;
            }
            self
        }
    }

    fn default_image(width_div8: u32, height_div8: u32) -> ImageHeader {
        let mut b = Bits::new();
        b.put(1, 1).put(5, height_div8 - 1).put(3, 0).put(5, width_div8 - 1);
        b.put(1, 1);
        b.put(1, 1);
        ImageHeader::parse(&mut BitReader::new(&b.bytes)).unwrap()
    }

    #[test]
    fn all_default_frame_header_covers_the_image() {
        let image = default_image(4, 2);
        let mut b = Bits::new();
        b.put(1, 1);
        let h = FrameHeader::parse(&mut BitReader::new(&b.bytes), &image).unwrap();
        assert_eq!((h.width, h.height), (32, 16));
        assert_eq!(h.frame_type, FrameType::Regular);
        assert!(h.is_last);
        assert_eq!((h.num_groups(), h.num_lf_groups()), (1, 1));
        assert_eq!(h.group_size(0), (32, 16));
    }

    #[test]
    fn group_geometry_of_a_large_modular_frame() {
        let image = default_image(1, 1);
        let mut h = FrameHeader::parse(&mut BitReader::new(&[1]), &image).unwrap();
        h.width = 300;
        h.height = 130;
        h.group_size_shift = 1;
        assert_eq!(h.group_dim(), 256);
        assert_eq!((h.groups_per_row(), h.num_groups()), (2, 2));
        assert_eq!(h.group_size(1), (44, 130));
        h.group_size_shift = 0;
        assert_eq!((h.groups_per_row(), h.num_groups()), (3, 3 * 2));
        assert_eq!(h.group_size(5), (44, 2));
        assert_eq!(h.lf_group_of(5), 0);
    }

    #[test]
    fn single_entry_toc_has_one_section() {
        let image = default_image(1, 1);
        let h = FrameHeader::parse(&mut BitReader::new(&[1]), &image).unwrap();
        let mut b = Bits::new();
        // not permuted, pad to byte, size 100 via selector 0 (10 bits), pad
        b.put(1, 0).put(7, 0).put(2, 0).put(10, 100);
        let toc = Toc::parse(&mut BitReader::new(&b.bytes), &h).unwrap();
        assert!(toc.is_single());
        assert_eq!(toc.entry(Section::All), Entry { offset: 0, size: 100 });
        assert_eq!(toc.total_size, 100);
    }
}
