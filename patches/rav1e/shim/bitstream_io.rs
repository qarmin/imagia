//! The part of the bitstream-io 4 API rav1e uses: a bit writer that is big endian, with the writes of OBU headers.

use std::io;

#[derive(Debug, Clone, Copy)]
pub struct BigEndian;

#[derive(Debug, Clone, Copy)]
pub struct LittleEndian;

pub struct BitWriter<W: io::Write, E> {
  writer: W,
  acc: u8,
  filled: u32,
  _endian: std::marker::PhantomData<E>,
}

impl<W: io::Write, E> BitWriter<W, E> {
  pub fn endian(writer: W, _endian: E) -> Self {
    Self { writer, acc: 0, filled: 0, _endian: std::marker::PhantomData }
  }
}

pub trait BitWrite {
  fn write_bit(&mut self, bit: bool) -> io::Result<()>;
  fn write_var<U: TryInto<u64>>(&mut self, bits: u32, value: U) -> io::Result<()>;
  fn write_signed_var<S: Into<i64>>(&mut self, bits: u32, value: S) -> io::Result<()>;
  fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()>;
  fn byte_align(&mut self) -> io::Result<()>;

  fn write<const BITS: u32, U: TryInto<u64>>(&mut self, value: U) -> io::Result<()> {
    self.write_var(BITS, value)
  }

  fn write_signed<const BITS: u32, S: Into<i64>>(&mut self, value: S) -> io::Result<()> {
    self.write_signed_var(BITS, value)
  }
}

impl<W: io::Write> BitWrite for BitWriter<W, BigEndian> {
  fn write_bit(&mut self, bit: bool) -> io::Result<()> {
    self.acc = (self.acc << 1) | u8::from(bit);
    self.filled += 1;
    if self.filled == 8 {
      self.writer.write_all(&[self.acc])?;
      self.acc = 0;
      self.filled = 0;
    }
    Ok(())
  }

  fn write_var<U: TryInto<u64>>(&mut self, bits: u32, value: U) -> io::Result<()> {
    let value: u64 = value
      .try_into()
      .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "negative value"))?;
    if bits > 64 || (bits < 64 && value >> bits != 0) {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "value does not fit in the bit count"));
    }
    for shift in (0..bits).rev() {
      self.write_bit((value >> shift) & 1 != 0)?;
    }
    Ok(())
  }

  fn write_signed_var<S: Into<i64>>(&mut self, bits: u32, value: S) -> io::Result<()> {
    let value: i64 = value.into();
    let magnitude = if bits >= 64 { value as u64 } else { (value as u64) & ((1u64 << bits) - 1) };
    self.write_var(bits, magnitude)
  }

  fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
    if self.filled == 0 {
      return self.writer.write_all(bytes);
    }
    for &byte in bytes {
      self.write_var(8, byte)?;
    }
    Ok(())
  }

  fn byte_align(&mut self) -> io::Result<()> {
    while self.filled != 0 {
      self.write_bit(false)?;
    }
    Ok(())
  }
}
