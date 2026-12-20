//! Stand-ins for the types image-webp defines outside its `lossy` module, so the vendored files stay close to upstream.

use crate::prelude::*;

pub(crate) use io::{Read, Write};

/// Just what the vendored code needs of `std::io`: reading exactly from a slice and writing to a `Vec`, so the codec builds without `std`.
pub(crate) mod io {
    use crate::prelude::*;

    /// Every failure is a slice that ended early.
    #[derive(Debug)]
    pub(crate) struct Error;

    pub(crate) type Result<T> = core::result::Result<T, Error>;

    pub(crate) trait Read {
        fn read_exact(&mut self, buf: &mut [u8]) -> Result<()>;
        fn read(&mut self, buf: &mut [u8]) -> Result<usize>;
        fn read_to_end(&mut self, out: &mut Vec<u8>) -> Result<usize>;
    }

    impl Read for &[u8] {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            let n = buf.len().min(self.len());
            let (head, tail) = self.split_at(n);
            buf[..n].copy_from_slice(head);
            *self = tail;
            Ok(n)
        }

        fn read_to_end(&mut self, out: &mut Vec<u8>) -> Result<usize> {
            out.extend_from_slice(self);
            let n = self.len();
            *self = &[];
            Ok(n)
        }

        fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
            let (head, tail) = self.split_at_checked(buf.len()).ok_or(Error)?;
            buf.copy_from_slice(head);
            *self = tail;
            Ok(())
        }
    }

    impl<R: Read + ?Sized> Read for &mut R {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            (**self).read(buf)
        }

        fn read_to_end(&mut self, out: &mut Vec<u8>) -> Result<usize> {
            (**self).read_to_end(out)
        }

        fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
            (**self).read_exact(buf)
        }
    }

    pub(crate) trait Write {
        fn write_all(&mut self, buf: &[u8]) -> Result<()>;
    }

    impl Write for Vec<u8> {
        fn write_all(&mut self, buf: &[u8]) -> Result<()> {
            self.extend_from_slice(buf);
            Ok(())
        }
    }

    impl<W: Write + ?Sized> Write for &mut W {
        fn write_all(&mut self, buf: &[u8]) -> Result<()> {
            (**self).write_all(buf)
        }
    }
}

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

impl core::fmt::Display for DecodingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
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
