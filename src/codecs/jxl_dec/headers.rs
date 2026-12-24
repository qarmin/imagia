//! Image header of a JPEG XL codestream: size header, image metadata, colour encoding and custom transform data.

use core::ops::Range;

use super::bitreader::{BitReader, U32Dist, unpack_signed};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";

const RATIOS: [(u64, u64); 7] = [(1, 1), (12, 10), (4, 3), (3, 2), (16, 9), (5, 4), (2, 1)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size {
    pub width: u32,
    pub height: u32,
}

fn dimension(r: &mut BitReader, div8: bool) -> Result<u32> {
    if div8 {
        return Ok((r.read(5)? + 1) * 8);
    }
    r.read_u32([
        U32Dist::BitsOffset(9, 1),
        U32Dist::BitsOffset(13, 1),
        U32Dist::BitsOffset(18, 1),
        U32Dist::BitsOffset(30, 1),
    ])
}

impl Size {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        let div8 = r.read_bool()?;
        let height = dimension(r, div8)?;
        let ratio = r.read(3)?;
        let width = if ratio == 0 {
            dimension(r, div8)?
        } else {
            let (num, den) = RATIOS[ratio as usize - 1];
            u32::try_from(u64::from(height) * num / den).map_err(|_| Error::corrupt(CODEC, "image width"))?
        };
        Ok(Self { width, height })
    }
}

fn preview_dimension(r: &mut BitReader, div8: bool) -> Result<u32> {
    if div8 {
        let v = r.read_u32([
            U32Dist::Val(16),
            U32Dist::Val(32),
            U32Dist::BitsOffset(5, 1),
            U32Dist::BitsOffset(9, 33),
        ])?;
        return Ok(v * 8);
    }
    r.read_u32([
        U32Dist::BitsOffset(6, 1),
        U32Dist::BitsOffset(8, 65),
        U32Dist::BitsOffset(10, 321),
        U32Dist::BitsOffset(12, 1345),
    ])
}

fn parse_preview(r: &mut BitReader) -> Result<Size> {
    let div8 = r.read_bool()?;
    let height = preview_dimension(r, div8)?;
    let ratio = r.read(3)?;
    let width = if ratio == 0 {
        preview_dimension(r, div8)?
    } else {
        let (num, den) = RATIOS[ratio as usize - 1];
        u32::try_from(u64::from(height) * num / den).map_err(|_| Error::corrupt(CODEC, "preview width"))?
    };
    Ok(Size { width, height })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Animation {
    pub tps_numerator: u32,
    pub tps_denominator: u32,
    pub num_loops: u32,
    pub have_timecodes: bool,
}

impl Animation {
    fn parse(r: &mut BitReader) -> Result<Self> {
        Ok(Self {
            tps_numerator: r.read_u32([
                U32Dist::Val(100),
                U32Dist::Val(1000),
                U32Dist::BitsOffset(10, 1),
                U32Dist::BitsOffset(30, 1),
            ])?,
            tps_denominator: r.read_u32([
                U32Dist::Val(1),
                U32Dist::Val(1001),
                U32Dist::BitsOffset(8, 1),
                U32Dist::BitsOffset(10, 1),
            ])?,
            num_loops: r.read_u32([U32Dist::Val(0), U32Dist::Bits(3), U32Dist::Bits(16), U32Dist::Bits(32)])?,
            have_timecodes: r.read_bool()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BitDepth {
    pub float_sample: bool,
    pub bits_per_sample: u32,
    pub exponent_bits: u32,
}

impl BitDepth {
    pub(crate) const EIGHT: Self = Self {
        float_sample: false,
        bits_per_sample: 8,
        exponent_bits: 0,
    };

    fn parse(r: &mut BitReader) -> Result<Self> {
        let float_sample = r.read_bool()?;
        let (bits_per_sample, exponent_bits) = if float_sample {
            let bits = r.read_u32([
                U32Dist::Val(32),
                U32Dist::Val(16),
                U32Dist::Val(24),
                U32Dist::BitsOffset(6, 1),
            ])?;
            let exponent = r.read(4)? + 1;
            (bits, exponent)
        } else {
            (
                r.read_u32([
                    U32Dist::Val(8),
                    U32Dist::Val(10),
                    U32Dist::Val(12),
                    U32Dist::BitsOffset(6, 1),
                ])?,
                0,
            )
        };
        if float_sample {
            if !(2..=32).contains(&bits_per_sample)
                || !(1..=8).contains(&exponent_bits)
                || exponent_bits + 2 > bits_per_sample
            {
                return Err(Error::corrupt(CODEC, "float sample format"));
            }
        } else if !(1..=31).contains(&bits_per_sample) {
            return Err(Error::corrupt(CODEC, "bit depth"));
        }
        Ok(Self {
            float_sample,
            bits_per_sample,
            exponent_bits,
        })
    }
}

pub(crate) mod ec_type {
    pub const ALPHA: u32 = 0;
    pub const DEPTH: u32 = 1;
    pub const SPOT_COLOUR: u32 = 2;
    pub const SELECTION_MASK: u32 = 3;
    pub const BLACK: u32 = 4;
    pub const CFA: u32 = 5;
    pub const THERMAL: u32 = 6;
    pub const OPTIONAL: u32 = 16;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ExtraChannelInfo {
    pub kind: u32,
    pub bit_depth: BitDepth,
    pub dim_shift: u32,
    pub name: Vec<u8>,
    pub alpha_associated: bool,
    pub spot_colour: [f32; 4],
    pub cfa_channel: u32,
}

impl ExtraChannelInfo {
    fn default_alpha() -> Self {
        Self {
            kind: ec_type::ALPHA,
            bit_depth: BitDepth::EIGHT,
            dim_shift: 0,
            name: Vec::new(),
            alpha_associated: false,
            spot_colour: [0.0; 4],
            cfa_channel: 1,
        }
    }

    fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self::default_alpha());
        }
        let kind = r.read_enum()?;
        let bit_depth = BitDepth::parse(r)?;
        let dim_shift = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(3),
            U32Dist::Val(4),
            U32Dist::BitsOffset(3, 1),
        ])?;
        let name_len = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Bits(4),
            U32Dist::BitsOffset(5, 16),
            U32Dist::BitsOffset(10, 48),
        ])?;
        let mut name = Vec::with_capacity(name_len as usize);
        for _ in 0..name_len {
            name.push(r.read(8)? as u8);
        }
        let alpha_associated = kind == ec_type::ALPHA && r.read_bool()?;
        let mut spot_colour = [0.0; 4];
        if kind == ec_type::SPOT_COLOUR {
            for v in &mut spot_colour {
                *v = r.read_f16()?;
            }
        }
        let cfa_channel = if kind == ec_type::CFA {
            r.read_u32([
                U32Dist::Val(1),
                U32Dist::Bits(2),
                U32Dist::BitsOffset(4, 3),
                U32Dist::BitsOffset(8, 19),
            ])?
        } else {
            1
        };
        Ok(Self {
            kind,
            bit_depth,
            dim_shift,
            name,
            alpha_associated,
            spot_colour,
            cfa_channel,
        })
    }
}

pub(crate) mod colour_space {
    pub const RGB: u32 = 0;
    pub const GRAY: u32 = 1;
    pub const XYB: u32 = 2;
    pub const UNKNOWN: u32 = 3;
}

pub(crate) mod white_point {
    pub const D65: u32 = 1;
    pub const CUSTOM: u32 = 2;
    pub const E: u32 = 10;
    pub const DCI: u32 = 11;
}

pub(crate) mod primaries {
    pub const SRGB: u32 = 1;
    pub const CUSTOM: u32 = 2;
    pub const BT2100: u32 = 9;
    pub const P3: u32 = 11;
}

pub(crate) mod transfer {
    pub const BT709: u32 = 1;
    pub const UNKNOWN: u32 = 2;
    pub const LINEAR: u32 = 8;
    pub const SRGB: u32 = 13;
    pub const PQ: u32 = 16;
    pub const DCI: u32 = 17;
    pub const HLG: u32 = 18;
}

/// A chromaticity in units of 1e-6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Xy {
    pub x: i32,
    pub y: i32,
}

impl Xy {
    fn parse(r: &mut BitReader) -> Result<Self> {
        let one = |r: &mut BitReader| -> Result<i32> {
            let v = r.read_u32([
                U32Dist::Bits(19),
                U32Dist::BitsOffset(19, 524_288),
                U32Dist::BitsOffset(20, 1_048_576),
                U32Dist::BitsOffset(21, 2_097_152),
            ])?;
            Ok(unpack_signed(v))
        };
        Ok(Self { x: one(r)?, y: one(r)? })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ColourEncoding {
    pub want_icc: bool,
    pub colour_space: u32,
    pub white_point: u32,
    pub white: Xy,
    pub primaries: u32,
    pub red: Xy,
    pub green: Xy,
    pub blue: Xy,
    /// Gamma in units of 1e-7 when `have_gamma`, else `transfer` holds the code.
    pub have_gamma: bool,
    pub gamma: u32,
    pub transfer: u32,
    pub rendering_intent: u32,
}

impl ColourEncoding {
    fn srgb() -> Self {
        Self {
            want_icc: false,
            colour_space: colour_space::RGB,
            white_point: white_point::D65,
            white: Xy { x: 312_700, y: 329_000 },
            primaries: primaries::SRGB,
            red: Xy { x: 640_000, y: 330_000 },
            green: Xy { x: 300_000, y: 600_000 },
            blue: Xy { x: 150_000, y: 60_000 },
            have_gamma: false,
            gamma: 0,
            transfer: transfer::SRGB,
            rendering_intent: 1,
        }
    }

    fn parse(r: &mut BitReader) -> Result<Self> {
        let mut c = Self::srgb();
        if r.read_bool()? {
            return Ok(c);
        }
        c.want_icc = r.read_bool()?;
        c.colour_space = r.read_enum()?;
        if c.want_icc {
            return Ok(c);
        }
        if c.colour_space != colour_space::XYB {
            c.white_point = r.read_enum()?;
            if c.white_point == white_point::CUSTOM {
                c.white = Xy::parse(r)?;
            }
        }
        if c.colour_space == colour_space::RGB || c.colour_space == colour_space::UNKNOWN {
            c.primaries = r.read_enum()?;
            if c.primaries == primaries::CUSTOM {
                c.red = Xy::parse(r)?;
                c.green = Xy::parse(r)?;
                c.blue = Xy::parse(r)?;
            }
        }
        c.have_gamma = r.read_bool()?;
        if c.have_gamma {
            c.gamma = r.read(24)?;
        } else {
            c.transfer = r.read_enum()?;
        }
        c.rendering_intent = r.read_enum()?;
        Ok(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ToneMapping {
    pub intensity_target: f32,
    pub min_nits: f32,
    pub relative_to_max_display: bool,
    pub linear_below: f32,
}

impl ToneMapping {
    const DEFAULT: Self = Self {
        intensity_target: 255.0,
        min_nits: 0.0,
        relative_to_max_display: false,
        linear_below: 0.0,
    };

    fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self::DEFAULT);
        }
        Ok(Self {
            intensity_target: r.read_f16()?,
            min_nits: r.read_f16()?,
            relative_to_max_display: r.read_bool()?,
            linear_below: r.read_f16()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ImageMetadata {
    pub orientation: u32,
    pub intrinsic_size: Option<Size>,
    pub preview: Option<Size>,
    pub animation: Option<Animation>,
    pub bit_depth: BitDepth,
    pub modular_16_bit_sufficient: bool,
    pub extra_channels: Vec<ExtraChannelInfo>,
    pub xyb_encoded: bool,
    pub colour: ColourEncoding,
    /// Bit range of the colour encoding in the codestream (after the signature).
    pub colour_span: Range<usize>,
    pub tone_mapping: ToneMapping,
}

/// Reads and discards the extension payload sizes; the payloads themselves are not interpreted.
pub(crate) fn skip_extensions(r: &mut BitReader) -> Result<()> {
    let mask = r.read_u64()?;
    let mut total = 0u64;
    for i in 0..64 {
        if mask >> i & 1 == 1 {
            total = total
                .checked_add(r.read_u64()?)
                .ok_or_else(|| Error::corrupt(CODEC, "extension size"))?;
        }
    }
    let bits = usize::try_from(total).map_err(|_| Error::corrupt(CODEC, "extension size"))?;
    r.skip_bits(bits)
}

impl ImageMetadata {
    fn parse(r: &mut BitReader) -> Result<Self> {
        let mut m = Self {
            orientation: 1,
            intrinsic_size: None,
            preview: None,
            animation: None,
            bit_depth: BitDepth::EIGHT,
            modular_16_bit_sufficient: true,
            extra_channels: Vec::new(),
            xyb_encoded: true,
            colour: ColourEncoding::srgb(),
            colour_span: 0..0,
            tone_mapping: ToneMapping::DEFAULT,
        };
        if r.read_bool()? {
            return Ok(m);
        }
        let extra_fields = r.read_bool()?;
        if extra_fields {
            m.orientation = r.read(3)? + 1;
            if r.read_bool()? {
                m.intrinsic_size = Some(Size::parse(r)?);
            }
            if r.read_bool()? {
                m.preview = Some(parse_preview(r)?);
            }
            if r.read_bool()? {
                m.animation = Some(Animation::parse(r)?);
            }
        }
        m.bit_depth = BitDepth::parse(r)?;
        m.modular_16_bit_sufficient = r.read_bool()?;
        let count = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(1),
            U32Dist::BitsOffset(4, 2),
            U32Dist::BitsOffset(12, 1),
        ])?;
        if count > 4096 {
            return Err(Error::corrupt(CODEC, "too many extra channels"));
        }
        for _ in 0..count {
            m.extra_channels.push(ExtraChannelInfo::parse(r)?);
        }
        m.xyb_encoded = r.read_bool()?;
        let colour_start = r.bit_position();
        m.colour = ColourEncoding::parse(r)?;
        m.colour_span = colour_start..r.bit_position();
        if extra_fields {
            m.tone_mapping = ToneMapping::parse(r)?;
        }
        skip_extensions(r)?;
        Ok(m)
    }
}

pub(crate) const DEFAULT_OPSIN_INVERSE_MATRIX: [f32; 9] = [
    11.031_567,
    -9.866_944,
    -0.164_623,
    -3.254_147_5,
    4.418_770_5,
    -0.164_623,
    -3.658_851_4,
    2.712_923,
    1.945_928_2,
];
pub(crate) const DEFAULT_OPSIN_BIASES: [f32; 3] = [-0.003_793_073_3; 3];
pub(crate) const DEFAULT_QUANT_BIASES: [f32; 4] = [0.945_349_9, 0.929_945_5, 0.950_064_9, 0.145];

/// Opsin inverse matrix and custom upsampling weights (the `CustomTransformData` bundle).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CustomTransformData {
    pub inverse_matrix: [f32; 9],
    pub opsin_biases: [f32; 3],
    pub quant_biases: [f32; 4],
    pub up2_weights: Option<Vec<f32>>,
    pub up4_weights: Option<Vec<f32>>,
    pub up8_weights: Option<Vec<f32>>,
}

impl CustomTransformData {
    fn parse(r: &mut BitReader, xyb_encoded: bool) -> Result<Self> {
        let mut t = Self {
            inverse_matrix: DEFAULT_OPSIN_INVERSE_MATRIX,
            opsin_biases: DEFAULT_OPSIN_BIASES,
            quant_biases: DEFAULT_QUANT_BIASES,
            up2_weights: None,
            up4_weights: None,
            up8_weights: None,
        };
        if r.read_bool()? {
            return Ok(t);
        }
        if xyb_encoded && !r.read_bool()? {
            for v in &mut t.inverse_matrix {
                *v = r.read_f16()?;
            }
            for v in &mut t.opsin_biases {
                *v = r.read_f16()?;
            }
            for v in &mut t.quant_biases {
                *v = r.read_f16()?;
            }
        }
        let mask = r.read(3)?;
        let weights = |r: &mut BitReader, n: usize| -> Result<Vec<f32>> { (0..n).map(|_| r.read_f16()).collect() };
        if mask & 1 != 0 {
            t.up2_weights = Some(weights(r, 15)?);
        }
        if mask & 2 != 0 {
            t.up4_weights = Some(weights(r, 55)?);
        }
        if mask & 4 != 0 {
            t.up8_weights = Some(weights(r, 210)?);
        }
        Ok(t)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ImageHeader {
    pub size: Size,
    pub metadata: ImageMetadata,
    pub transform: CustomTransformData,
}

impl ImageHeader {
    /// Reads everything up to the ICC profile (if any) and the first frame; `r` starts after the 0xFF0A signature.
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        let size = Size::parse(r)?;
        let metadata = ImageMetadata::parse(r)?;
        let transform = CustomTransformData::parse(r, metadata.xyb_encoded)?;
        Ok(Self {
            size,
            metadata,
            transform,
        })
    }

    /// Colour channels of the decoded image: one for gray, else three.
    pub(crate) fn colour_channels(&self) -> usize {
        if self.metadata.colour.colour_space == colour_space::GRAY {
            1
        } else {
            3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                let bit = (v >> i) & 1;
                *self.bytes.last_mut().unwrap() |= (bit as u8) << (self.used % 8);
                self.used += 1;
            }
            self
        }
    }

    #[test]
    fn size_header_with_ratio_and_div8() {
        let mut b = Bits::new();
        b.put(1, 1).put(5, 7).put(3, 7);
        let size = Size::parse(&mut BitReader::new(&b.bytes)).unwrap();
        assert_eq!(size, Size { width: 128, height: 64 });
    }

    #[test]
    fn size_header_with_explicit_width() {
        let mut b = Bits::new();
        b.put(1, 0).put(2, 0).put(9, 99).put(3, 0).put(2, 1).put(13, 999);
        let size = Size::parse(&mut BitReader::new(&b.bytes)).unwrap();
        assert_eq!(
            size,
            Size {
                width: 1000,
                height: 100
            }
        );
    }

    #[test]
    fn all_default_metadata_is_srgb_xyb_eight_bit() {
        let mut b = Bits::new();
        b.put(1, 1).put(1, 1);
        let mut r = BitReader::new(&b.bytes);
        let m = ImageMetadata::parse(&mut r).unwrap();
        assert!(m.xyb_encoded && m.extra_channels.is_empty());
        assert_eq!(m.bit_depth, BitDepth::EIGHT);
        assert_eq!(m.colour.transfer, transfer::SRGB);
        assert_eq!(m.orientation, 1);
    }

    #[test]
    fn full_header_with_alpha_and_gray_colour() {
        let mut b = Bits::new();
        // size: div8 with ratio 1:1, 8x8
        b.put(1, 1).put(5, 0).put(3, 1);
        // metadata: not all default, no extra fields
        b.put(1, 0).put(1, 0);
        // bit depth: integer 16 bits (selector 3, 6 bits of offset 1)
        b.put(1, 0).put(2, 3).put(6, 15);
        // modular_16_bit_sufficient, one extra channel (selector 1)
        b.put(1, 1).put(2, 1);
        // extra channel: all default (alpha)
        b.put(1, 1);
        // xyb_encoded false
        b.put(1, 0);
        // colour: not default, no icc, grey, white point D65 (enum 1), gamma false, transfer linear (8), intent 1
        b.put(1, 0)
            .put(1, 0)
            .put(2, 1)
            .put(2, 1)
            .put(1, 0)
            .put(2, 2)
            .put(4, 8 - 2)
            .put(2, 1);
        // extensions none, transform data all default
        b.put(2, 0).put(1, 1);
        let h = ImageHeader::parse(&mut BitReader::new(&b.bytes)).unwrap();
        assert_eq!(h.size, Size { width: 8, height: 8 });
        assert_eq!(h.metadata.bit_depth.bits_per_sample, 16);
        assert_eq!(h.metadata.extra_channels.len(), 1);
        assert_eq!(h.metadata.extra_channels[0].kind, ec_type::ALPHA);
        assert!(!h.metadata.xyb_encoded);
        assert_eq!(h.colour_channels(), 1);
        assert_eq!(h.metadata.colour.transfer, transfer::LINEAR);
        assert_eq!(h.transform.quant_biases, DEFAULT_QUANT_BIASES);
    }

    #[test]
    fn extensions_are_skipped_by_their_declared_size() {
        let mut b = Bits::new();
        // mask: selector 1 -> 1 + u(4) = 1 + 1 = 2 (bit 1 set), then that extension's size 5 bits: selector 1, u(4)=4 -> 5
        b.put(2, 1).put(4, 1).put(2, 1).put(4, 4).put(5, 0b10101).put(1, 1);
        let mut r = BitReader::new(&b.bytes);
        skip_extensions(&mut r).unwrap();
        assert!(r.read_bool().unwrap());
    }
}
