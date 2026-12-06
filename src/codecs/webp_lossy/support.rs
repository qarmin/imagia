//! Stand-ins for the types image-webp defines outside its `lossy` module, so the vendored files stay close to upstream.

use std::io::{self, Read, Write};

#[derive(Debug)]
pub(crate) enum DecodingError {
    Io(io::Error),
    BitStreamError,
    NotEnoughInitData,
    UnsupportedFeature(String),
    Vp8MagicInvalid([u8; 3]),
    InvalidDimensions,
    ColorSpaceInvalid(u8),
    LumaPredictionModeInvalid(i8),
    IntraPredictionModeInvalid(i8),
    ChromaPredictionModeInvalid(i8),
}

impl From<io::Error> for DecodingError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl std::fmt::Display for DecodingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug)]
pub(crate) enum EncodingError {
    Io(io::Error),
    InvalidDimensions,
}

impl From<io::Error> for EncodingError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) enum UpsamplingMethod {
    #[default]
    Bilinear,
    Simple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorType {
    L8,
    La8,
    Rgb8,
    Rgba8,
}

pub(crate) enum LittleEndian {}

pub(crate) trait ReadBytesExt: Read {
    fn read_u24<E>(&mut self) -> io::Result<u32> {
        let mut b = [0; 3];
        self.read_exact(&mut b)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], 0]))
    }

    fn read_u16<E>(&mut self) -> io::Result<u16> {
        let mut b = [0; 2];
        self.read_exact(&mut b)?;
        Ok(u16::from_le_bytes(b))
    }
}

impl<R: Read + ?Sized> ReadBytesExt for R {}

pub(crate) trait WriteBytesExt: Write {
    fn write_u24<E>(&mut self, v: u32) -> io::Result<()> {
        self.write_all(&v.to_le_bytes()[..3])
    }

    fn write_u16<E>(&mut self, v: u16) -> io::Result<()> {
        self.write_all(&v.to_le_bytes())
    }
}

impl<W: Write + ?Sized> WriteBytesExt for W {}
