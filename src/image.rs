use crate::{Error, Result, prelude::*};

/// Channels of a pixel, in this order in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorType {
    Gray,
    GrayAlpha,
    Rgb,
    Rgba,
    /// Cyan, magenta, yellow and black ink amounts (0 none, maximum full), the way CMYK files are read with `Decode::keep_cmyk`. Only the JPEG encoders write it as it is; every other encoder gets the image converted to RGB first.
    Cmyk,
}

impl ColorType {
    pub const fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba | Self::Cmyk => 4,
        }
    }

    pub const fn has_alpha(self) -> bool {
        matches!(self, Self::GrayAlpha | Self::Rgba)
    }

    pub const fn is_gray(self) -> bool {
        matches!(self, Self::Gray | Self::GrayAlpha)
    }
}

/// The RGB of the ink amounts `[c, m, y, k]` whose full value is `max`: `(max - ink) * (max - k) / max` per channel.
pub(crate) fn cmyk_to_rgb(ink: [u32; 4], max: u32) -> [u32; 3] {
    let light = max - ink[3].min(max);
    [0, 1, 2].map(|i| (max - ink[i].min(max)) * light / max)
}

/// Ink amounts for RGB samples with the black generation `k = max - brightest channel`.
pub(crate) fn rgb_to_cmyk(rgb: [u32; 3], max: u32) -> [u32; 4] {
    let brightest = rgb.into_iter().max().unwrap_or(0).min(max);
    let k = max - brightest;
    if brightest == 0 {
        return [0, 0, 0, max];
    }
    let ink = |v: u32| (brightest - v.min(brightest)) * max / brightest;
    [ink(rgb[0]), ink(rgb[1]), ink(rgb[2]), k]
}

/// Samples interleaved by pixel, rows top to bottom. `U8` holds images of 1 to 8 bits, `U16` of 9 to 16.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pixels {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

impl Pixels {
    pub fn len(&self) -> usize {
        match self {
            Self::U8(v) => v.len(),
            Self::U16(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, i: usize) -> Option<u16> {
        match self {
            Self::U8(v) => v.get(i).map(|&s| u16::from(s)),
            Self::U16(v) => v.get(i).copied(),
        }
    }
}

/// A decoded image. `bits` is the significant bit count of every sample (DICOM Bits Stored): a 12-bit
/// sensor frame is `bits == 12` in `Pixels::U16`, every sample at most 4095.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    bits: u8,
    color: ColorType,
    pixels: Pixels,
}

impl Image {
    /// Checks every invariant: `bits` in 1..=16 matching the sample type, the sample count, every sample in range.
    pub fn new(width: u32, height: u32, bits: u8, color: ColorType, pixels: Pixels) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument(format!("empty image {width}x{height}")));
        }
        let wide = matches!(pixels, Pixels::U16(_));
        if !(1..=16).contains(&bits) || (bits > 8) != wide {
            return Err(Error::InvalidArgument(format!(
                "{bits} bits in {} samples",
                if wide { "16-bit" } else { "8-bit" }
            )));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(color.channels()))
            .ok_or_else(|| Error::InvalidArgument("image size overflows".into()))?;
        if pixels.len() != expected {
            return Err(Error::InvalidArgument(format!(
                "{} samples, {expected} expected",
                pixels.len()
            )));
        }
        let max = max_value(bits);
        let in_range = match &pixels {
            Pixels::U8(v) => bits == 8 || v.iter().all(|&s| u16::from(s) <= max),
            Pixels::U16(v) => bits == 16 || v.iter().all(|&s| s <= max),
        };
        if !in_range {
            return Err(Error::InvalidArgument(format!("sample above {bits} bits")));
        }
        Ok(Self {
            width,
            height,
            bits,
            color,
            pixels,
        })
    }

    pub fn from_u8(width: u32, height: u32, color: ColorType, data: Vec<u8>) -> Result<Self> {
        Self::new(width, height, 8, color, Pixels::U8(data))
    }

    pub fn from_u16(width: u32, height: u32, bits: u8, color: ColorType, data: Vec<u16>) -> Result<Self> {
        Self::new(width, height, bits, color, Pixels::U16(data))
    }

    /// Samples as `u16` whatever their storage, for code that handles every bit depth the same way.
    pub fn from_samples(width: u32, height: u32, bits: u8, color: ColorType, samples: Vec<u16>) -> Result<Self> {
        if bits <= 8 {
            let narrow = samples
                .iter()
                .map(|&s| u8::try_from(s))
                .collect::<core::result::Result<Vec<u8>, _>>();
            let narrow = narrow.map_err(|_| Error::InvalidArgument(format!("sample above {bits} bits")))?;
            Self::new(width, height, bits, color, Pixels::U8(narrow))
        } else {
            Self::new(width, height, bits, color, Pixels::U16(samples))
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn bits(&self) -> u8 {
        self.bits
    }

    pub fn color(&self) -> ColorType {
        self.color
    }

    pub fn channels(&self) -> usize {
        self.color.channels()
    }

    pub fn pixels(&self) -> &Pixels {
        &self.pixels
    }

    pub fn into_pixels(self) -> Pixels {
        self.pixels
    }

    pub fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }

    pub fn max_value(&self) -> u16 {
        max_value(self.bits)
    }

    /// Size of the samples uncompressed: one byte each up to 8 bits, two above (DICOM Bits Allocated 8/16).
    pub fn native_len(&self) -> usize {
        self.pixels.len() * if self.bits <= 8 { 1 } else { 2 }
    }

    /// Every sample widened to `u16`.
    pub fn samples_u16(&self) -> Vec<u16> {
        match &self.pixels {
            Pixels::U8(v) => v.iter().map(|&s| u16::from(s)).collect(),
            Pixels::U16(v) => v.clone(),
        }
    }

    /// `Some` for images of at most 8 bits.
    pub fn as_u8(&self) -> Option<&[u8]> {
        match &self.pixels {
            Pixels::U8(v) => Some(v),
            Pixels::U16(_) => None,
        }
    }

    pub fn as_u8_mut(&mut self) -> Option<&mut [u8]> {
        match &mut self.pixels {
            Pixels::U8(v) => Some(v),
            Pixels::U16(_) => None,
        }
    }

    pub fn as_u16_mut(&mut self) -> Option<&mut [u16]> {
        match &mut self.pixels {
            Pixels::U16(v) => Some(v),
            Pixels::U8(_) => None,
        }
    }

    pub fn as_u16(&self) -> Option<&[u16]> {
        match &self.pixels {
            Pixels::U16(v) => Some(v),
            Pixels::U8(_) => None,
        }
    }

    /// One byte per sample up to 8 bits, two little-endian bytes above.
    pub fn to_le_bytes(&self) -> Vec<u8> {
        match &self.pixels {
            Pixels::U8(v) => v.clone(),
            Pixels::U16(v) => v.iter().flat_map(|s| s.to_le_bytes()).collect(),
        }
    }

    pub fn from_le_bytes(width: u32, height: u32, bits: u8, color: ColorType, bytes: &[u8]) -> Result<Self> {
        if bits <= 8 {
            Self::new(width, height, bits, color, Pixels::U8(bytes.to_vec()))
        } else {
            let (pairs, rest) = bytes.as_chunks::<2>();
            if !rest.is_empty() {
                return Err(Error::InvalidArgument("odd byte count for 16-bit samples".into()));
            }
            Self::new(
                width,
                height,
                bits,
                color,
                Pixels::U16(pairs.iter().map(|&p| u16::from_le_bytes(p)).collect()),
            )
        }
    }

    /// One `Vec` per channel.
    pub fn planes(&self) -> Vec<Vec<u16>> {
        let c = self.channels();
        let samples = self.samples_u16();
        (0..c)
            .map(|k| samples.iter().skip(k).step_by(c).copied().collect())
            .collect()
    }

    pub fn from_planes(width: u32, height: u32, bits: u8, color: ColorType, planes: &[Vec<u16>]) -> Result<Self> {
        let pixels = width as usize * height as usize;
        if planes.len() != color.channels() || planes.iter().any(|p| p.len() != pixels) {
            return Err(Error::InvalidArgument("plane count or length".into()));
        }
        let c = planes.len();
        if bits <= 8 {
            let mut narrow = vec![0_u8; pixels * c];
            let mut overflow = 0_u16;
            match planes {
                [p] => {
                    for (o, &v) in narrow.iter_mut().zip(p) {
                        overflow |= v;
                        *o = v as u8;
                    }
                }
                [r, g, b] => {
                    for (((o, &r), &g), &b) in narrow.as_chunks_mut::<3>().0.iter_mut().zip(r).zip(g).zip(b) {
                        overflow |= r | g | b;
                        o[0] = r as u8;
                        o[1] = g as u8;
                        o[2] = b as u8;
                    }
                }
                _ => {
                    for (k, p) in planes.iter().enumerate() {
                        for (o, &v) in narrow[k..].iter_mut().step_by(c).zip(p) {
                            overflow |= v;
                            *o = v as u8;
                        }
                    }
                }
            }
            if overflow > 0xFF {
                return Err(Error::InvalidArgument(format!("sample above {bits} bits")));
            }
            return Self::new(width, height, bits, color, Pixels::U8(narrow));
        }
        let mut samples = vec![0_u16; pixels * c];
        match planes {
            [p] => samples.copy_from_slice(p),
            [r, g, b] => {
                for (((o, &r), &g), &b) in samples.as_chunks_mut::<3>().0.iter_mut().zip(r).zip(g).zip(b) {
                    o[0] = r;
                    o[1] = g;
                    o[2] = b;
                }
            }
            _ => {
                for (k, p) in planes.iter().enumerate() {
                    for (o, &v) in samples[k..].iter_mut().step_by(c).zip(p) {
                        *o = v;
                    }
                }
            }
        }
        Self::from_samples(width, height, bits, color, samples)
    }
}

pub const fn max_value(bits: u8) -> u16 {
    if bits >= 16 { u16::MAX } else { (1 << bits) - 1 }
}
