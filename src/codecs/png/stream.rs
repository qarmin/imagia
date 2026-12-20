//! Row-at-a-time inflate for non-interlaced images: the filtered rows are decompressed into a small window that is
//! unfiltered and converted right away, so the whole filtered image never exists in memory (page faults and cache misses
//! of a second image-sized buffer cost more than the filters).

use crate::{fdeflate::Decompressor, prelude::*};

/// The most recent bytes a deflate stream may refer back to.
const WINDOW: usize = 32 * 1024;
const SLACK: usize = 128 * 1024;

pub(super) struct RowStream<'a> {
    decoder: Decompressor,
    input: &'a [u8],
    consumed: usize,
    buf: Vec<u8>,
    start: usize,
    filled: usize,
    row_len: usize,
}

impl<'a> RowStream<'a> {
    /// `row_len` is the filter byte plus the bytes of one row.
    pub(super) fn new(input: &'a [u8], row_len: usize) -> Self {
        Self {
            decoder: Decompressor::new(),
            input,
            consumed: 0,
            buf: vec![0; WINDOW + SLACK.max(4 * row_len)],
            start: 0,
            filled: 0,
            row_len,
        }
    }

    fn make_room(&mut self) {
        let keep_from = self.start.min(self.filled.saturating_sub(WINDOW));
        if keep_from > 0 {
            self.buf.copy_within(keep_from..self.filled, 0);
            self.start -= keep_from;
            self.filled -= keep_from;
        }
    }

    fn decompress(&mut self) -> Option<()> {
        if self.buf.len() - self.filled < self.row_len.max(SLACK / 2) {
            self.make_room();
        }
        let (used, made) = self
            .decoder
            .read(&self.input[self.consumed..], &mut self.buf, self.filled, true)
            .ok()?;
        self.consumed += used;
        self.filled += made;
        (used > 0 || made > 0).then_some(())
    }

    /// The next row (filter byte first), or `None` when the stream is damaged or ends before it.
    pub(super) fn next_row(&mut self) -> Option<&[u8]> {
        while self.filled - self.start < self.row_len {
            self.decompress()?;
        }
        let row = &self.buf[self.start..self.start + self.row_len];
        self.start += self.row_len;
        Some(row)
    }

    /// True when the stream, which may hold nothing more than padding after the last row, ends cleanly with a valid checksum.
    pub(super) fn finish(&mut self) -> bool {
        while !self.decoder.is_done() {
            if self.decompress().is_none() {
                return false;
            }
        }
        true
    }
}
