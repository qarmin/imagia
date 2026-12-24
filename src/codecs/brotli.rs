//! Brotli (RFC 7932) streams of JPEG XL `brob` boxes, `unci` items and WOFF2 fonts, unpacked without `std::io`.

use brotli_decompressor::{
    Allocator, BrotliDecompressStream, BrotliResult, BrotliState, SliceWrapper, SliceWrapperMut,
};

use crate::prelude::*;

const CHUNK: usize = 1 << 16;

#[derive(Clone, Copy)]
struct VecAllocator;

struct Buffer<T>(Vec<T>);

impl<T> Default for Buffer<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> SliceWrapper<T> for Buffer<T> {
    fn slice(&self) -> &[T] {
        &self.0
    }
}

impl<T> SliceWrapperMut<T> for Buffer<T> {
    fn slice_mut(&mut self) -> &mut [T] {
        &mut self.0
    }
}

impl<T: Clone + Default> Allocator<T> for VecAllocator {
    type AllocatedMemory = Buffer<T>;

    fn alloc_cell(&mut self, len: usize) -> Buffer<T> {
        Buffer(vec![T::default(); len])
    }

    fn free_cell(&mut self, _: Buffer<T>) {}
}

/// The unpacked bytes; `None` for a damaged or cut stream and for one of more than `limit` bytes. What follows the end of
/// the stream is ignored.
pub(crate) fn unpack(packed: &[u8], limit: usize) -> Option<Vec<u8>> {
    // the windows above 16 MiB of the "large window" extension are no part of any of the three formats
    let mut state = BrotliState::new_strict(VecAllocator, VecAllocator, VecAllocator);
    let mut out = Vec::new();
    let mut chunk = vec![0u8; CHUNK.min(limit.saturating_add(1))];
    let (mut left, mut at, mut total) = (packed.len(), 0, 0);
    loop {
        let (mut room, mut written) = (chunk.len(), 0);
        let result = BrotliDecompressStream(
            &mut left,
            &mut at,
            packed,
            &mut room,
            &mut written,
            &mut chunk,
            &mut total,
            &mut state,
        );
        if out.len() + written > limit {
            return None;
        }
        out.extend_from_slice(chunk.get(..written)?);
        match result {
            BrotliResult::ResultSuccess => return Some(out),
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::NeedsMoreInput | BrotliResult::ResultFailure => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brotli 1.2 of the reference implementation for 200000 bytes `a`.
    const LONG_RUN: &[u8] = &[
        0x5b, 0x3f, 0x0d, 0x83, 0x5f, 0x22, 0x2c, 0x1e, 0x0b, 0x04, 0xf2, 0x09, 0x06, 0x00,
    ];

    #[test]
    fn unpacks_up_to_the_limit() {
        assert_eq!(unpack(LONG_RUN, 200_000), Some(vec![b'a'; 200_000]));
        assert_eq!(unpack(LONG_RUN, 199_999), None);
        assert_eq!(unpack(&LONG_RUN[..LONG_RUN.len() - 1], 200_000), None);
    }

    #[test]
    fn an_empty_stream_and_no_stream() {
        // RFC 7932, 9.1: WBITS 16 (one 0 bit), ISLAST and ISLASTEMPTY
        assert_eq!(unpack(&[0x06], 0), Some(Vec::new()));
        assert_eq!(unpack(&[], 10), None);
    }
}
