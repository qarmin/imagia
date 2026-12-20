//! Floating point images: samples are linear values with 1.0 as nominal white, not clamped (HDR content exceeds 1.0).

use crate::{ColorType, Error, Image, Result, prelude::*};

#[derive(Debug, Clone, PartialEq)]
pub struct FloatImage {
    width: u32,
    height: u32,
    color: ColorType,
    data: Vec<f32>,
}

impl FloatImage {
    pub fn new(width: u32, height: u32, color: ColorType, data: Vec<f32>) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument(format!("empty image {width}x{height}")));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(color.channels()))
            .ok_or_else(|| Error::InvalidArgument("image size overflows".into()))?;
        if data.len() != expected {
            return Err(Error::InvalidArgument(format!(
                "{} samples, {expected} expected",
                data.len()
            )));
        }
        Ok(Self {
            width,
            height,
            color,
            data,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn color(&self) -> ColorType {
        self.color
    }

    pub fn channels(&self) -> usize {
        self.color.channels()
    }

    /// Interleaved samples, rows top to bottom.
    pub fn data(&self) -> &[f32] {
        &self.data
    }

    pub fn into_data(self) -> Vec<f32> {
        self.data
    }

    /// Integer samples scaled to `bits` (1 to 16): values are clamped to 0..1 and rounded, NaN becomes 0.
    pub fn to_image(&self, bits: u8) -> Result<Image> {
        let max = f64::from(crate::max_value(bits));
        let samples = self
            .data
            .iter()
            .map(|&v| {
                if v.is_nan() {
                    0
                } else {
                    (f64::from(v).clamp(0.0, 1.0) * max + 0.5) as u16
                }
            })
            .collect();
        Image::from_samples(self.width, self.height, bits, self.color, samples)
    }

    /// Samples divided by the maximum of their bit depth.
    pub fn from_image(image: &Image) -> Self {
        let max = f32::from(image.max_value());
        let data = match image.pixels() {
            crate::Pixels::U8(v) => v.iter().map(|&s| f32::from(s) / max).collect(),
            crate::Pixels::U16(v) => v.iter().map(|&s| f32::from(s) / max).collect(),
        };
        Self {
            width: image.width(),
            height: image.height(),
            color: image.color(),
            data,
        }
    }

    pub fn encode(&self, how: EncodeFloat) -> Result<Vec<u8>> {
        self.encode_threaded(how, 1)
    }

    /// Like [`FloatImage::encode`] with up to `threads` threads for one picture (0 = all CPUs, 1 = none spawned);
    /// the output does not depend on the count.
    pub fn encode_threaded(&self, how: EncodeFloat, threads: usize) -> Result<Vec<u8>> {
        crate::codecs::encode_float(self, how, threads)
    }
}

/// Formats that keep floating point samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeFloat {
    /// `OpenEXR` with ZIP compression; HALF samples when `half`, else FLOAT.
    Exr { half: bool },
    /// `OpenEXR` with a chosen compression (PXR24 is lossy for FLOAT samples: 24 bits are kept).
    ExrWith { half: bool, compression: ExrCompression },
    /// `OpenEXR` with square tiles of `tile` pixels (one level) instead of scanline blocks.
    ExrTiled {
        half: bool,
        compression: ExrCompression,
        tile: u16,
    },
    /// Radiance RGBE (alpha is dropped, gray becomes RGB).
    Hdr,
    /// Portable float map, little-endian (gray or RGB; alpha is dropped).
    Pfm,
    /// TIFF with 32-bit float samples and Deflate.
    Tiff,
    /// DDS with BC6H (unsigned half-float blocks, DX10 header), lossy; alpha is dropped and gray becomes RGB.
    DdsBc6h,
    /// Like `DdsBc6h` with signed half-float blocks (DXGI `BC6H_SF16`); negative samples are kept.
    DdsBc6hSigned,
}

/// `OpenEXR` compression of the written file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExrCompression {
    None,
    Rle,
    Zips,
    Zip,
    Piz,
    /// HALF channels in lossy 4x4 blocks (about 2.3:1); FLOAT channels are stored as they are.
    B44,
    /// Like `B44`, but flat 4x4 blocks take 3 bytes instead of 14.
    B44A,
    Pxr24,
    /// Lossy DCT in 8x8 blocks (R, G, B as Y, Cb, Cr in a gamma space; quality level 45), 32 lines per block; FLOAT channels are deflated as they are.
    Dwaa,
    /// Like `Dwaa` with 256 lines per block.
    Dwab,
    /// `Dwaa` with the quality level of `OpenEXR`'s `dwaCompressionLevel` (45 is `Dwaa`; larger is smaller and coarser).
    DwaaWith {
        level: u16,
    },
    /// `Dwab` with a chosen quality level, see `DwaaWith`.
    DwabWith {
        level: u16,
    },
}

impl ExrCompression {
    /// The DWA quality level, `None` for the other compressions.
    #[cfg(feature = "exr")]
    pub(crate) fn dwa_level(self) -> Option<f32> {
        const DEFAULT_LEVEL: f32 = 45.0;
        match self {
            Self::Dwaa | Self::Dwab => Some(DEFAULT_LEVEL),
            Self::DwaaWith { level } | Self::DwabWith { level } => Some(f32::from(level)),
            _ => None,
        }
    }
}
