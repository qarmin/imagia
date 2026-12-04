use crate::{Error, Format, Image, Limits, Result, codecs};

/// Shrinking applied while decoding. JPEG does it in the DCT domain (only the needed coefficients are
/// transformed, much faster than decoding in full); other formats decode in full and are averaged
/// down by the factor. The result is `ceil(side / factor)`, as libjpeg's scaled decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    #[default]
    Full,
    Half,
    Quarter,
    Eighth,
}

impl Scale {
    pub const fn factor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
            Self::Eighth => 8,
        }
    }

    /// The strongest scale that keeps both sides at least `min_side` (`Full` if none does).
    pub fn largest_keeping(width: u32, height: u32, min_side: u32) -> Self {
        [Self::Eighth, Self::Quarter, Self::Half]
            .into_iter()
            .find(|s| width.div_ceil(s.factor()) >= min_side && height.div_ceil(s.factor()) >= min_side)
            .unwrap_or(Self::Full)
    }
}

pub fn decode(bytes: &[u8]) -> Result<Image> {
    Decode::new(bytes).run()
}

pub fn decode_scaled(bytes: &[u8], scale: Scale) -> Result<Image> {
    Decode::new(bytes).scale(scale).run()
}

/// Width, height and channel count from the header, without decoding pixels (where the format allows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    pub channels: usize,
}

pub fn info(bytes: &[u8]) -> Result<Info> {
    let format = Format::detect(bytes).ok_or(Error::UnknownFormat)?;
    codecs::info(format, bytes)
}

/// Decoding with options; `decode` and `decode_scaled` cover the common cases.
#[derive(Debug, Clone)]
pub struct Decode<'a> {
    bytes: &'a [u8],
    format: Option<Format>,
    scale: Scale,
    limits: Limits,
}

impl<'a> Decode<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            format: None,
            scale: Scale::Full,
            limits: Limits::default(),
        }
    }

    /// Skips detection; needed for `Format::Raw`.
    pub fn format(mut self, format: Format) -> Self {
        self.format = Some(format);
        self
    }

    pub fn scale(mut self, scale: Scale) -> Self {
        self.scale = scale;
        self
    }

    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    pub fn run(self) -> Result<Image> {
        let format = match self.format {
            Some(f) => f,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        let options = codecs::DecodeOptions {
            scale: self.scale,
            limits: self.limits,
        };
        let (image, scaled) = codecs::decode(format, self.bytes, &options)?;
        if scaled || self.scale == Scale::Full {
            Ok(image)
        } else {
            Ok(crate::ops::downscale_box(&image, self.scale.factor()))
        }
    }
}
