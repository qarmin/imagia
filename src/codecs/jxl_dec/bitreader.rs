//! LSB-first bit reader of the JPEG XL codestream (ISO/IEC 18181-1, section on bitstream conventions).

#[cfg(not(feature = "std"))]
use crate::prelude::*;
use crate::{Error, Result};

const CODEC: &str = "jxl";

#[derive(Clone, Copy, Debug)]
pub(crate) enum U32Dist {
    Val(u32),
    Bits(u32),
    BitsOffset(u32, u32),
}

#[derive(Clone)]
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub(crate) fn bit_position(&self) -> usize {
        self.pos
    }

    pub(crate) fn bits_left(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.pos)
    }

    pub(crate) fn overrun(&self) -> bool {
        self.pos > self.data.len() * 8
    }

    /// Bits past the end read as zero so entropy decoders can look ahead; `overrun` tells afterwards.
    pub(crate) fn peek(&self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        let at = self.pos >> 3;
        let mut word = [0u8; 8];
        if let Some(tail) = self.data.get(at..) {
            let len = tail.len().min(8);
            word[..len].copy_from_slice(&tail[..len]);
        }
        let v = u64::from_le_bytes(word) >> (self.pos & 7);
        (v & ((1u64 << n) - 1)) as u32
    }

    pub(crate) fn consume(&mut self, n: u32) {
        self.pos += n as usize;
    }

    pub(crate) fn read(&mut self, n: u32) -> Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        if self.bits_left() < n as usize {
            return Err(Error::corrupt(CODEC, "truncated codestream").with_kind(crate::ErrorKind::Truncated));
        }
        let v = self.peek(n);
        self.consume(n);
        Ok(v)
    }

    pub(crate) fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read(1)? == 1)
    }

    pub(crate) fn read_u64_bits(&mut self, n: u32) -> Result<u64> {
        debug_assert!(n <= 64);
        let low = self.read(n.min(32))?;
        if n <= 32 {
            return Ok(u64::from(low));
        }
        let high = self.read(n - 32)?;
        Ok(u64::from(low) | (u64::from(high) << 32))
    }

    pub(crate) fn read_u32(&mut self, dist: [U32Dist; 4]) -> Result<u32> {
        let selector = self.read(2)?;
        match dist[selector as usize] {
            U32Dist::Val(v) => Ok(v),
            U32Dist::Bits(n) => self.read(n),
            U32Dist::BitsOffset(n, offset) => self
                .read(n)?
                .checked_add(offset)
                .ok_or_else(|| Error::corrupt(CODEC, "U32 overflow")),
        }
    }

    /// The variable length U64 of the specification.
    pub(crate) fn read_u64(&mut self) -> Result<u64> {
        match self.read(2)? {
            0 => Ok(0),
            1 => Ok(1 + u64::from(self.read(4)?)),
            2 => Ok(17 + u64::from(self.read(8)?)),
            _ => {
                let mut value = u64::from(self.read(12)?);
                let mut shift = 12;
                while self.read_bool()? {
                    if shift == 60 {
                        value |= u64::from(self.read(4)?) << 60;
                        break;
                    }
                    value |= u64::from(self.read(8)?) << shift;
                    shift += 8;
                }
                Ok(value)
            }
        }
    }

    /// IEEE half precision value of the F16 field; infinity and NaN are invalid.
    pub(crate) fn read_f16(&mut self) -> Result<f32> {
        let bits = self.read(16)?;
        let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
        let exponent = (bits >> 10) & 31;
        let mantissa = (bits & 1023) as f32;
        if exponent == 31 {
            return Err(Error::corrupt(CODEC, "F16 infinity or NaN"));
        }
        if exponent == 0 {
            return Ok(sign * mantissa * (-24f32).exp2());
        }
        Ok(sign * (1.0 + mantissa / 1024.0) * ((exponent as f32) - 15.0).exp2())
    }

    /// Enum field: `U32(Val(0), Val(1), BitsOffset(4, 2), BitsOffset(6, 18))`.
    pub(crate) fn read_enum(&mut self) -> Result<u32> {
        self.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(1),
            U32Dist::BitsOffset(4, 2),
            U32Dist::BitsOffset(6, 18),
        ])
    }

    /// Skips to the next byte; the skipped bits must be zero.
    pub(crate) fn zero_pad_to_byte(&mut self) -> Result<()> {
        let rest = (8 - (self.pos & 7) as u32) & 7;
        if self.read(rest)? != 0 {
            return Err(Error::corrupt(CODEC, "non-zero padding bits"));
        }
        Ok(())
    }

    pub(crate) fn skip_bits(&mut self, n: usize) -> Result<()> {
        if self.bits_left() < n {
            return Err(Error::corrupt(CODEC, "truncated codestream").with_kind(crate::ErrorKind::Truncated));
        }
        self.pos += n;
        Ok(())
    }

    /// Whole bytes from the current byte-aligned position.
    pub(crate) fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        debug_assert_eq!(self.pos & 7, 0);
        let start = self.pos >> 3;
        let end = start.checked_add(n).filter(|&e| e <= self.data.len());
        let end =
            end.ok_or_else(|| Error::corrupt(CODEC, "truncated codestream").with_kind(crate::ErrorKind::Truncated))?;
        self.pos = end * 8;
        Ok(&self.data[start..end])
    }

    pub(crate) fn remaining_bytes(&self) -> &'a [u8] {
        self.data.get(self.pos >> 3..).unwrap_or(&[])
    }
}

/// Maps the unsigned code of a signed value (0, 1, 2 to 0, -1, 1) back, as `UnpackSigned` does.
pub(crate) fn unpack_signed(v: u32) -> i32 {
    ((v >> 1) as i32) ^ -((v & 1) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bits_lsb_first_across_bytes() {
        let mut r = BitReader::new(&[0b1010_1101, 0b0000_0011]);
        assert_eq!(r.read(3).unwrap(), 0b101);
        assert_eq!(r.read(7).unwrap(), 0b10101 | (0b11 << 5));
    }

    #[test]
    fn reads_across_a_byte_boundary() {
        let mut r = BitReader::new(&[0xFF, 0x01]);
        assert_eq!(r.read(4).unwrap(), 0xF);
        assert_eq!(r.read(8).unwrap(), 0x1F);
        assert_eq!(r.read(4).unwrap(), 0);
        r.read(1).unwrap_err();
    }

    #[test]
    fn peek_past_the_end_is_zero_and_flags_overrun() {
        let mut r = BitReader::new(&[0xFF]);
        assert_eq!(r.peek(16), 0xFF);
        r.consume(12);
        assert!(r.overrun());
    }

    #[test]
    fn u32_distributions() {
        let dist = [
            U32Dist::Val(7),
            U32Dist::Bits(4),
            U32Dist::BitsOffset(3, 10),
            U32Dist::BitsOffset(8, 100),
        ];
        assert_eq!(BitReader::new(&[0b00]).read_u32(dist).unwrap(), 7);
        assert_eq!(BitReader::new(&[0b01_0101]).read_u32(dist).unwrap(), 0b0101);
        assert_eq!(BitReader::new(&[0b1_0110]).read_u32(dist).unwrap(), 10 + 0b101);
    }

    #[test]
    fn u64_forms() {
        assert_eq!(BitReader::new(&[0b00]).read_u64().unwrap(), 0);
        assert_eq!(BitReader::new(&[0b00_1101]).read_u64().unwrap(), 1 + 0b0011);
        assert_eq!(BitReader::new(&[0b10, 0b0000_0011]).read_u64().unwrap(), 17 + 192);
    }

    #[test]
    fn f16_values() {
        let mut r = BitReader::new(&[0x00, 0x3C]);
        assert_eq!(r.read_f16().unwrap(), 1.0);
        let mut r = BitReader::new(&[0x00, 0xC0]);
        assert_eq!(r.read_f16().unwrap(), -2.0);
        let mut r = BitReader::new(&[0x00, 0x7C]);
        r.read_f16().unwrap_err();
    }

    #[test]
    fn signed_unpacking() {
        assert_eq!([0, 1, 2, 3, 4].map(unpack_signed), [0, -1, 1, -2, 2]);
    }

    #[test]
    fn padding_must_be_zero() {
        let mut r = BitReader::new(&[0b0000_1000]);
        r.read(1).unwrap();
        assert!(r.zero_pad_to_byte().is_err());
        let mut r = BitReader::new(&[0b0000_0001]);
        r.read(1).unwrap();
        r.zero_pad_to_byte().unwrap();
    }
}
