//! RLE4, RLE8 and the RLE24 of OS/2, with the recovery of rows behind a damaged stretch.

use super::{CODEC, Compression, Info};
use crate::{Error, Result, collections::HashMap, prelude::*};

/// How many bytes [`Rows::after_damage`] may look at for each byte of the file.
const SEARCH_EFFORT: usize = 16;

/// Bytes of one pixel in the data: a palette index, or blue, green and red.
fn unit(info: &Info) -> usize {
    if info.compression == Compression::Rle24 { 3 } else { 1 }
}

/// The unpacked pixels in file order, [`unit`] bytes each.
pub(super) fn pixels(info: &Info, data: &[u8], partial: bool) -> Result<Vec<u8>> {
    let mut out = vec![0u8; info.width * info.height * unit(info)];
    if partial && let Some(tail) = Rows::new(info, data).after_damage(info.height) {
        let (head, rest) = out.split_at_mut((info.height - tail.rows) * info.width * unit(info));
        // whatever the damaged stretch gives is better than nothing
        let _ = fill(info, &data[..tail.at], head, &mut 0);
        fill(info, &data[tail.at..], rest, &mut 0)?;
        crate::report::record_rows(info.height, info.height);
        return Ok(out);
    }
    let mut row = 0;
    let result = fill(info, data, &mut out, &mut row);
    if partial && !matches!(result, Ok(true)) {
        if info.top_down {
            crate::report::record_rows(row.min(info.height), info.height);
        } else {
            crate::report::record_rows_from_bottom(row.min(info.height), info.height);
        }
    }
    match result {
        Err(_) if partial => Ok(out),
        result => result.map(|_| out),
    }
}

/// Complete rows up to the end of the bitmap.
struct Tail {
    at: usize,
    rows: usize,
}

struct Row {
    end: usize,
    /// It holds as many pixels as the picture is wide (`ImageMagick` rounds that up to a multiple of 4) and skips none.
    complete: bool,
    last: bool,
}

/// Looks at the structure of the data without unpacking it.
struct Rows<'a> {
    data: &'a [u8],
    width: usize,
    unit: usize,
    four: bool,
    effort: usize,
}

impl<'a> Rows<'a> {
    fn new(info: &Info, data: &'a [u8]) -> Self {
        Self {
            data,
            width: info.width,
            unit: unit(info),
            four: info.compression == Compression::Rle4,
            effort: data.len().saturating_mul(SEARCH_EFFORT),
        }
    }

    /// The row starting at `at`; `None` when the data ends inside it, when it is far too long or when the search took too long.
    fn row(&mut self, at: usize) -> Option<Row> {
        let (mut pos, mut x, mut skips) = (at, 0, false);
        loop {
            let (count, value) = (*self.data.get(pos)?, *self.data.get(pos + 1)?);
            self.effort = self.effort.checked_sub(1)?;
            match (count, value) {
                (0, end @ (0 | 1)) => {
                    return Some(Row {
                        end: pos + 2,
                        complete: (self.width..=self.width.next_multiple_of(4)).contains(&x) && !skips,
                        last: end == 1,
                    });
                }
                (0, 2) => {
                    skips = true;
                    pos += 4;
                }
                (0, count) => {
                    let count = usize::from(count);
                    let bytes = if self.four {
                        count.div_ceil(2)
                    } else {
                        count * self.unit
                    };
                    x += count;
                    pos += 2 + bytes + (bytes & 1);
                }
                (count, _) => {
                    x += usize::from(count);
                    pos += 1 + self.unit;
                }
            }
        }
    }

    /// The rows from the first complete one behind a damaged stretch to the end of the bitmap, when the data holds another number of rows than the picture; they are counted from the end, because the stretch may have lost or gained some.
    fn after_damage(&mut self, height: usize) -> Option<Tail> {
        let (mut at, mut rows, mut damaged) = (0, 0, None);
        loop {
            if let Some(row) = self.row(at) {
                if !row.complete && row.end - at > 2 && damaged.is_none() {
                    damaged = Some((at, rows));
                }
                let empty_end = row.last && row.end - at == 2;
                rows += usize::from(!empty_end);
                at = row.end;
                if row.last {
                    break;
                }
            } else {
                damaged = damaged.or(Some((at, rows)));
                rows = usize::MAX;
                break;
            }
        }
        let (start, before) = damaged?;
        if rows == height {
            return None;
        }
        let mut complete: HashMap<usize, usize> = HashMap::new();
        let mut best = None;
        for at in (start + 2..self.data.len().saturating_sub(1)).rev() {
            if self.data[at - 2..at] != [0, 0] {
                continue;
            }
            let Some(row) = self.row(at) else {
                if self.effort == 0 {
                    break;
                }
                continue;
            };
            let below = if row.last || self.data.get(row.end..row.end + 2) == Some(&[0, 1]) {
                Some(0)
            } else {
                complete.get(&row.end).copied()
            };
            if let Some(below) = below
                && row.complete
                && below < height - before.min(height)
            {
                complete.insert(at, below + 1);
                best = Some(Tail { at, rows: below + 1 });
            }
        }
        best
    }
}

/// Unpacks into as many rows as `out` has. Returns whether the end-of-bitmap marker (or the last row) was reached; `row` is the row the stream had reached.
fn fill(info: &Info, data: &[u8], out: &mut [u8], row: &mut usize) -> Result<bool> {
    let unit = unit(info);
    let w = info.width;
    let h = out.len() / (w * unit).max(1);
    let (mut x, mut y, mut pos) = (0usize, 0usize, 0usize);
    let four = info.compression == Compression::Rle4;
    // The place of `count` pixels from (x, y) on, cut at the right edge.
    let place = |x: usize, y: usize, count: usize| {
        let (from, to) = if y < h { (x.min(w), (x + count).min(w)) } else { (0, 0) };
        let row = y.min(h) * w;
        (row + from) * unit..(row + to) * unit
    };
    let nibble = |byte: u8, k: usize| if k.is_multiple_of(2) { byte >> 4 } else { byte & 15 };
    let truncated = || Error::corrupt(CODEC, "truncated RLE data").with_kind(crate::ErrorKind::Truncated);
    while pos < data.len() {
        *row = y;
        let (count, value) = (
            *data.get(pos).ok_or_else(truncated)?,
            *data.get(pos + 1).ok_or_else(truncated)?,
        );
        if count > 0 {
            let pixel = data.get(pos + 1..pos + 1 + unit).ok_or_else(truncated)?;
            pos += 1 + unit;
            let target = &mut out[place(x, y, usize::from(count))];
            if four {
                for (k, slot) in target.iter_mut().enumerate() {
                    *slot = nibble(value, k);
                }
            } else if unit == 1 {
                target.fill(value);
            } else {
                for slot in target.chunks_exact_mut(unit) {
                    slot.copy_from_slice(pixel);
                }
            }
            x += usize::from(count);
            continue;
        }
        pos += 2;
        match value {
            0 => {
                x = 0;
                y += 1;
            }
            1 => return Ok(true),
            2 => {
                x += usize::from(*data.get(pos).ok_or_else(truncated)?);
                y += usize::from(*data.get(pos + 1).ok_or_else(truncated)?);
                pos += 2;
            }
            n => {
                let n = usize::from(n);
                let bytes = if four { n.div_ceil(2) } else { n * unit };
                let run = data.get(pos..pos + bytes).ok_or_else(truncated)?;
                let target = &mut out[place(x, y, n)];
                if four {
                    for (k, slot) in target.iter_mut().enumerate() {
                        *slot = nibble(run[k / 2], k);
                    }
                } else {
                    target.copy_from_slice(&run[..target.len()]);
                }
                x += n;
                pos += bytes + (bytes & 1);
            }
        }
        if y >= h {
            return Ok(true);
        }
    }
    Ok(false)
}
