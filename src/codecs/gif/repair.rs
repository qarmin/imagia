//! Recovery of damaged GIF files for `Decode::partial`: where the next image starts, where its data starts, and which size and code size fit the data.

use super::{EXTENSION, IMAGE, ImageHeader, Indices, LzwEnd, Reader, TRAILER, corrupt, lzw_fill, stored_rows};
use crate::{Result, codecs::realign::realigned, prelude::*};

/// How many bytes the searches of one file may look at for each byte of it.
const SEARCH_EFFORT: usize = 4;
const FULL_BLOCK: usize = 255;
/// Code sizes of real files: at least two bits, at most the depth of a palette.
const CODE_SIZES: core::ops::RangeInclusive<u8> = 2..=8;
/// Bits of the image descriptor that are always zero.
const RESERVED_FLAGS: u8 = 0x18;
/// An end code may leave this many bytes of its last block unused.
const PADDING: usize = 1;

pub(super) fn search_budget(bytes: &[u8]) -> usize {
    bytes.len().saturating_mul(SEARCH_EFFORT)
}

/// What a graphic control extension says about the image after it.
#[derive(Clone, Copy, Default)]
pub(super) struct Control {
    pub disposal: u8,
    pub delay: u32,
    pub transparent: Option<u8>,
}

impl Control {
    pub fn new(data: &[u8]) -> Self {
        Self {
            disposal: (data[0] >> 2) & 7,
            transparent: (data[0] & 1 != 0).then_some(data[3]),
            delay: u32::from(u16::from_le_bytes([data[1], data[2]])) * 10,
        }
    }
}

const CONTROL_LABEL: u8 = 0xF9;
const CONTROL_LEN: u8 = 4;

impl Reader<'_> {
    /// Reads up to the next image descriptor. `first`: no image was found before, so the trailer cannot be the end yet.
    pub(super) fn seek_image(&mut self, screen: (usize, usize), first: bool) -> Result<Control> {
        let mut control = Control::default();
        loop {
            let start = self.at;
            let lost = match self.u8()? {
                EXTENSION => {
                    let label = self.u8()?;
                    let data = if self.partial && label == CONTROL_LABEL && self.has_wrong_control_length() {
                        self.take(usize::from(CONTROL_LEN) + 2)?[1..].to_vec()
                    } else {
                        match self.blocks() {
                            Ok(data) => data,
                            Err(_) if self.partial => {
                                if let Some(found) = self.find_image(start + 1, screen) {
                                    control = found;
                                }
                                continue;
                            }
                            Err(e) => return Err(e),
                        }
                    };
                    if label == CONTROL_LABEL && data.len() >= usize::from(CONTROL_LEN) {
                        control = Control::new(&data);
                    }
                    self.partial && !self.at_block(self.at) && !self.is_image(self.at + 1, screen)
                }
                IMAGE => return Ok(control),
                TRAILER if self.partial && first => {
                    if self.find_image(start + 1, screen).is_none() {
                        return Err(corrupt("no image in the file"));
                    }
                    continue;
                }
                TRAILER if first => return Err(corrupt("no image in the file")),
                TRAILER => return Err(corrupt("end of file")),
                _ if self.partial && self.is_image(start + 1, screen) => return Ok(control),
                _ if self.partial => true,
                _ => return Err(corrupt("unknown block")),
            };
            if lost && let Some(found) = self.find_image(start + 1, screen) {
                control = found;
            }
        }
    }

    fn has_wrong_control_length(&self) -> bool {
        self.b.get(self.at).is_some_and(|&n| n != CONTROL_LEN)
            && self.b.get(self.at + usize::from(CONTROL_LEN) + 1) == Some(&0)
            && self.at_block(self.at + usize::from(CONTROL_LEN) + 2)
    }

    /// Whether a block or the end of the file is at `at`.
    fn at_block(&self, at: usize) -> bool {
        matches!(self.b.get(at), None | Some(&(EXTENSION | IMAGE | TRAILER)))
    }

    /// Whether the sub-blocks at `at` hold data and end where another block starts.
    fn has_whole_blocks(&mut self, at: usize) -> bool {
        let mut pos = at;
        while let Some(&n) = self.b.get(pos) {
            let Some(budget) = self.budget.checked_sub(1) else {
                return false;
            };
            self.budget = budget;
            pos += 1 + usize::from(n);
            if n == 0 {
                return pos > at + 1 && self.at_block(pos);
            }
        }
        false
    }

    fn is_image_data(&mut self, at: usize) -> bool {
        self.b.get(at).is_some_and(|size| CODE_SIZES.contains(size)) && self.has_whole_blocks(at + 1)
    }

    /// Whether the bytes at `at` look like an image descriptor (without its first byte) and are followed by whole image data.
    fn is_image(&mut self, at: usize, screen: (usize, usize)) -> bool {
        let Some(d) = self.b.get(at..at + 9) else {
            return false;
        };
        let [left, top, w, h] = [0, 2, 4, 6].map(|field| usize::from(u16::from_le_bytes([d[field], d[field + 1]])));
        w > 0
            && h > 0
            && left + w <= screen.0
            && top + h <= screen.1
            && d[8] & RESERVED_FLAGS == 0
            && self.is_image_data(at + 9 + table_len(d[8]))
    }

    /// Moves to the next image descriptor from `from` on and gives the control extension right before it.
    fn find_image(&mut self, from: usize, screen: (usize, usize)) -> Option<Control> {
        for at in from..self.b.len() {
            self.budget = self.budget.checked_sub(1)?;
            if self.b[at] != IMAGE || !self.is_image(at + 1, screen) {
                continue;
            }
            self.at = at;
            let control = match at.checked_sub(7).map(|start| &self.b[start..at]) {
                Some(&[CONTROL_LABEL, CONTROL_LEN, ref data @ .., 0]) => Control::new(data),
                _ => Control::default(),
            };
            return Some(control);
        }
        None
    }

    /// The flags of an image descriptor, with another colour table size when more image data follows a table of that size than the one they announce.
    pub(super) fn repaired_table_flags(&mut self, flags: u8) -> u8 {
        if !self.partial {
            return flags;
        }
        let others = flags & !(HAS_TABLE | TABLE_SIZE);
        let sizes = (0..=TABLE_SIZE).map(|size| others | HAS_TABLE | size);
        let mut best = (flags, self.full_blocks_after(flags));
        for candidate in core::iter::once(others).chain(sizes) {
            let blocks = self.full_blocks_after(candidate);
            if blocks > best.1 {
                best = (candidate, blocks);
            }
        }
        best.0
    }

    /// How many blocks the image data after the colour table has when all but the last are full, also when one length or the code size is damaged; `None` when there is no such data.
    fn full_blocks_after(&mut self, flags: u8) -> Option<usize> {
        let at = self.at + table_len(flags);
        let good_size = CODE_SIZES.contains(self.b.get(at)?);
        let (mut odd, mut regular) = self.end_of_full_blocks(at + 1);
        if !regular && good_size {
            (odd, regular) = self.end_of_full_blocks(odd + 1 + FULL_BLOCK);
        }
        let full = (odd - at) / (1 + FULL_BLOCK);
        let empty = full == 0 && self.b.get(odd) == Some(&0);
        (regular && !empty && (good_size || full > 0)).then_some(full)
    }

    /// The first block from `at` on that is not a full one, and whether the image data ends regularly there: with that block or before it.
    fn end_of_full_blocks(&mut self, at: usize) -> (usize, bool) {
        let mut pos = at;
        while self.b.get(pos).copied().map(usize::from) == Some(FULL_BLOCK) {
            let Some(budget) = self.budget.checked_sub(1) else {
                return (pos, false);
            };
            self.budget = budget;
            pos += 1 + FULL_BLOCK;
        }
        let end = match self.b.get(pos) {
            Some(&0) => pos,
            Some(&n) => pos + 1 + usize::from(n),
            None => return (pos, false),
        };
        (pos, self.is_terminator(end))
    }

    fn is_terminator(&self, at: usize) -> bool {
        self.b.get(at) == Some(&0) && self.at_block(at + 1)
    }

    /// Image data sub-blocks; with `partial` a missing terminator or a cut block ends the data instead of failing, and a damaged length is replaced: writers fill every block but the last.
    pub(super) fn image_blocks(&mut self) -> Result<Vec<u8>> {
        if !self.partial {
            return self.blocks();
        }
        let mut out = Vec::new();
        let (odd, regular) = self.end_of_full_blocks(self.at);
        if !regular {
            let whole = self.has_whole_blocks(odd);
            let next = odd + 1 + FULL_BLOCK;
            if self.end_of_full_blocks(next).1 || !whole && self.has_whole_blocks(next) {
                self.take_full_blocks(next, &mut out);
            } else if !whole {
                for last in [Some(odd), odd.checked_sub(1 + FULL_BLOCK)].into_iter().flatten() {
                    let end = (last + 1..=last + 1 + FULL_BLOCK).find(|&end| self.is_terminator(end));
                    if last >= self.at
                        && let Some(end) = end
                    {
                        self.take_full_blocks(last, &mut out);
                        out.extend_from_slice(&self.b[last + 1..end]);
                        self.at = end + 1;
                        return Ok(out);
                    }
                }
            }
        }
        while let Ok(n) = self.u8()
            && n > 0
        {
            if let Ok(block) = self.take(usize::from(n)) {
                out.extend_from_slice(block);
            } else {
                out.extend_from_slice(&self.b[self.at..]);
                self.at = self.b.len();
            }
        }
        Ok(out)
    }

    /// The blocks up to `end`, whatever length they claim.
    fn take_full_blocks(&mut self, end: usize, out: &mut Vec<u8>) {
        while self.at < end {
            out.extend_from_slice(&self.b[self.at + 1..=self.at + FULL_BLOCK]);
            self.at += 1 + FULL_BLOCK;
        }
    }
}

const HAS_TABLE: u8 = 0x80;
const TABLE_SIZE: u8 = 7;

/// Bytes of the colour table that the flags of a screen or image descriptor announce.
fn table_len(flags: u8) -> usize {
    if flags & HAS_TABLE != 0 {
        3 << ((flags & TABLE_SIZE) + 1)
    } else {
        0
    }
}

/// Place and row order of an image on the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Frame {
    pub left: usize,
    pub top: usize,
    pub w: usize,
    pub h: usize,
    pub interlaced: bool,
}

/// The pixels of an image of a damaged file. The frame of `header` changes when the data shows that it is wrong.
pub(super) fn decode_indices(
    data: &[u8],
    min_code: u8,
    header: &mut ImageHeader,
    (screen_w, screen_h): (usize, usize),
) -> Result<Indices> {
    let ImageHeader {
        stated,
        frame,
        flags,
        palette,
    } = header;
    let fits_screen = (stated.left, stated.top, stated.w, stated.h) == (0, 0, screen_w, screen_h);
    let count = frame.w * frame.h;
    let most = count.max(screen_w * screen_h) + 1;
    let run = |min_code: u8, lenient: bool| {
        let mut values = Vec::new();
        let end = lzw_fill(data, min_code, most, &mut values, lenient);
        let whole = matches!(end, Ok(LzwEnd::Code { unread: 0..=PADDING }));
        (values, end, whole)
    };
    let repaired = |values: Vec<u8>| {
        Ok(Indices {
            read: values.len(),
            values,
            repaired: true,
        })
    };
    let difference = |a: &[u8], b: &[u8]| colour_difference(palette, a, b);
    let (mut values, end, whole) = run(min_code, false);
    if whole && values.len() == count {
        let other = Frame {
            interlaced: !frame.interlaced,
            ..*frame
        };
        let changed = *flags & RESERVED_FLAGS != 0
            && roughness(&values, other, difference) * 2.0 < roughness(&values, *frame, difference);
        if changed {
            *frame = other;
        }
        return Ok(Indices {
            read: count,
            values,
            repaired: changed,
        });
    }
    if whole
        && !fits_screen
        && let Some(fitting) = fitting_frame(&values, *stated, (screen_w, screen_h), difference)
    {
        *frame = fitting;
        return repaired(values);
    }
    if !whole {
        for other in CODE_SIZES.filter(|&size| size != min_code) {
            let (values, _, whole) = run(other, false);
            if whole && values.len() == count {
                return repaired(values);
            }
        }
        let (lenient, _, whole) = run(min_code, true);
        if whole && lenient.len() == count {
            return repaired(lenient);
        }
        if whole && let Some(rows) = realigned(&lenient, frame.w, frame.h, difference) {
            return repaired(rows);
        }
    } else if values.len() < most
        && !values.len().is_multiple_of(frame.w)
        && let Some(rows) = realigned(&values, frame.w, frame.h, difference)
    {
        return repaired(rows);
    }
    if values.is_empty() {
        end?;
        return Err(corrupt("LZW data ends early").with_kind(crate::ErrorKind::Truncated));
    }
    let read = values.len().min(count);
    values.resize(count, 0);
    Ok(Indices {
        values,
        read,
        repaired: false,
    })
}

fn colour_difference(palette: &[[u8; 3]], a: &[u8], b: &[u8]) -> u64 {
    let colour = |i: u8| palette.get(usize::from(i)).copied().unwrap_or_default();
    a.iter()
        .zip(b)
        .filter(|(a, b)| a != b)
        .map(|(&a, &b)| {
            let (a, b) = (colour(a), colour(b));
            (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))).sum::<u64>()
        })
        .sum()
}

/// Mean difference between neighbouring rows of the picture.
fn roughness(values: &[u8], frame: Frame, difference: impl Fn(&[u8], &[u8]) -> u64) -> f64 {
    if frame.h < 2 {
        return f64::INFINITY;
    }
    let mut stored_at = vec![0; frame.h];
    for (stored, y) in stored_rows(frame.h, frame.interlaced).into_iter().enumerate() {
        stored_at[y] = stored;
    }
    let row = |stored: usize| &values[stored * frame.w..][..frame.w];
    let sum: u64 = stored_at
        .windows(2)
        .map(|pair| difference(row(pair[0]), row(pair[1])))
        .sum();
    sum as f64 / ((frame.h - 1) * frame.w) as f64
}

/// The place inside the screen whose size is that of the data, when the size in the descriptor is not: one of its two fields kept, or a field of the screen; the smoothest picture of them.
fn fitting_frame(
    values: &[u8],
    frame: Frame,
    (screen_w, screen_h): (usize, usize),
    difference: impl Fn(&[u8], &[u8]) -> u64,
) -> Option<Frame> {
    let count = values.len();
    let by_width = |w: usize| (w > 0 && count.is_multiple_of(w)).then(|| (w, count / w));
    let by_height = |h: usize| by_width(h).map(|(h, w)| (w, h));
    let mut best: Option<(Frame, f64)> = None;
    for (w, h) in [
        by_width(frame.w),
        by_height(frame.h),
        by_width(screen_w),
        by_height(screen_h),
    ]
    .into_iter()
    .flatten()
    {
        if h == 0 || w == 0 || w > screen_w || h > screen_h {
            continue;
        }
        let candidate = Frame {
            left: frame.left.min(screen_w - w),
            top: frame.top.min(screen_h - h),
            w,
            h,
            ..frame
        };
        let cost = roughness(values, candidate, &difference);
        if best.is_none_or(|(_, lowest)| cost < lowest) {
            best = Some((candidate, cost));
        }
    }
    best.map(|(frame, _)| frame)
}
