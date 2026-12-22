//! TIFF and `BigTIFF` headers and the first image file directory.

use crate::{Error, Result, collections::HashMap, prelude::*};

fn corrupt(m: &str) -> Error {
    Error::corrupt("tiff", m)
}

pub(super) struct Entry {
    pub kind: u16,
    pub count: u64,
    /// Where the value bytes start (inside the entry when they fit, else the pointed-to offset).
    pub at: usize,
}

pub(super) struct Ifd<'a> {
    pub data: &'a [u8],
    pub little: bool,
    entries: HashMap<u16, Entry>,
    /// Offset of the next directory, 0 for the last.
    pub next: usize,
    /// Offset of this directory.
    pub at: usize,
}

fn type_size(kind: u16) -> Option<usize> {
    Some(match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 | 16..=18 => 8,
        _ => return None,
    })
}

/// Offset of the first classic or `BigTIFF` directory that looks real: ascending known tags, known types,
/// `ImageWidth` and `ImageLength` present.
fn scan_directory(data: &[u8], from: usize, skip: &dyn Fn(usize) -> bool) -> Option<usize> {
    let little = match data.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_of = |at: usize| -> Option<u16> {
        let b = data.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u64_of = |at: usize| -> Option<u64> {
        let b: [u8; 8] = data.get(at..at + 8)?.try_into().ok()?;
        Some(if little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    };
    let big = match u16_of(2)? {
        42 => false,
        43 => true,
        _ => return None,
    };
    let (count_size, entry_size) = if big { (8, 20) } else { (2, 12) };
    (from.max(8)..data.len().saturating_sub(count_size))
        .step_by(if big { 1 } else { 2 })
        .find(|&at| {
            if skip(at) {
                return false;
            }
            let count = if big {
                u64_of(at).and_then(|c| usize::try_from(c).ok())
            } else {
                u16_of(at).map(usize::from)
            };
            let Some(count) = count else {
                return false;
            };
            if !(4..=300).contains(&count) || at + count_size + count * entry_size > data.len() {
                return false;
            }
            let mut previous = None;
            let (mut width, mut height) = (false, false);
            for i in 0..count {
                let e = at + count_size + i * entry_size;
                let (Some(tag), Some(kind)) = (u16_of(e), u16_of(e + 2)) else {
                    return false;
                };
                if previous.is_some_and(|p| p >= tag) || type_size(kind).is_none() {
                    return false;
                }
                previous = Some(tag);
                width |= tag == 256;
                height |= tag == 257;
            }
            width && height
        })
}

impl<'a> Ifd<'a> {
    pub fn u16_at(&self, at: usize) -> Result<u16> {
        let b = at
            .checked_add(2)
            .and_then(|end| self.data.get(at..end))
            .ok_or_else(|| corrupt("truncated file").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if self.little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    }

    pub fn u32_at(&self, at: usize) -> Result<u32> {
        let b = at
            .checked_add(4)
            .and_then(|end| self.data.get(at..end))
            .ok_or_else(|| corrupt("truncated file").with_kind(crate::ErrorKind::Truncated))?;
        let b = [b[0], b[1], b[2], b[3]];
        Ok(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    fn u64_at(&self, at: usize) -> Result<u64> {
        let b = at
            .checked_add(8)
            .and_then(|end| self.data.get(at..end))
            .ok_or_else(|| corrupt("truncated file").with_kind(crate::ErrorKind::Truncated))?;
        let b = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
        Ok(if self.little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    }

    /// The directory at `offset`, or the first one when `None`.
    /// With `partial`, an entry count larger than the file or an entry table cut off by the end of the file keeps
    /// the entries that are present instead of failing.
    /// With `partial`, a first directory that is missing, out of the file or without ImageWidth/ImageLength is
    /// searched for by scanning the file for a plausible classic or `BigTIFF` directory.
    pub fn parse_with(data: &'a [u8], offset: Option<usize>, partial: bool) -> Result<Self> {
        let first = Self::parse_at(data, offset, partial);
        if !partial || offset.is_some() || first.as_ref().is_ok_and(|ifd| ifd.has(256) && ifd.has(257)) {
            return first;
        }
        match scan_directory(data, 8, &|_| false).map(|at| Self::parse_at(data, Some(at), partial)) {
            Some(Ok(found)) => Ok(found),
            _ => first,
        }
    }

    /// Next directory found by scanning the bytes after this one, for a chain link that is damaged; offsets in
    /// `seen` are not returned again.
    pub fn scan_next(&self, seen: &crate::collections::HashSet<usize>) -> Option<Self> {
        let from = (self.at + 1).next_multiple_of(2);
        let at = scan_directory(self.data, from, &|at| seen.contains(&at))?;
        Self::parse_at(self.data, Some(at), true).ok()
    }

    fn parse_at(data: &'a [u8], offset: Option<usize>, partial: bool) -> Result<Self> {
        let little = match data.get(..2) {
            Some(b"II") => true,
            Some(b"MM") => false,
            _ => return Err(corrupt("bad byte order mark")),
        };
        let mut ifd = Ifd {
            data,
            little,
            entries: HashMap::new(),
            next: 0,
            at: 0,
        };
        let big = match ifd.u16_at(2)? {
            42 => false,
            43 => true,
            _ => return Err(corrupt("bad version")),
        };
        let (mut at, count_size, entry_size, inline) = if big {
            if ifd.u16_at(4)? != 8 {
                return Err(corrupt("bad BigTIFF offset size"));
            }
            (
                match offset {
                    Some(o) => o,
                    None => usize::try_from(ifd.u64_at(8)?).map_err(|_| corrupt("bad IFD offset"))?,
                },
                8,
                20,
                8,
            )
        } else {
            (offset.map_or_else(|| ifd.u32_at(4).map(|v| v as usize), Ok)?, 2, 12, 4)
        };
        ifd.at = at;
        let mut count = if big {
            ifd.u64_at(at)?
        } else {
            u64::from(ifd.u16_at(at)?)
        };
        at += count_size;
        if count.saturating_mul(entry_size as u64) > data.len() as u64 {
            if !partial {
                return Err(corrupt("IFD larger than the file"));
            }
            count = (data.len() / entry_size) as u64;
        }
        for i in 0..count as usize {
            let e = at + i * entry_size;
            if partial && e + entry_size > data.len() {
                break;
            }
            let tag = ifd.u16_at(e)?;
            let kind = ifd.u16_at(e + 2)?;
            let n = if big {
                ifd.u64_at(e + 4)?
            } else {
                u64::from(ifd.u32_at(e + 4)?)
            };
            let value_field = e + if big { 12 } else { 8 };
            let Some(size) = type_size(kind) else { continue };
            let bytes = n.saturating_mul(size as u64);
            let start = if bytes <= inline {
                value_field
            } else if big {
                usize::try_from(ifd.u64_at(value_field)?).map_err(|_| corrupt("bad value offset"))?
            } else {
                ifd.u32_at(value_field)? as usize
            };
            if start
                .checked_add(usize::try_from(bytes).unwrap_or(usize::MAX))
                .is_none_or(|end| end > data.len())
            {
                continue;
            }
            ifd.entries.insert(
                tag,
                Entry {
                    kind,
                    count: n,
                    at: start,
                },
            );
        }
        let after = at + count as usize * entry_size;
        ifd.next = if big {
            usize::try_from(ifd.u64_at(after).unwrap_or(0)).unwrap_or(0)
        } else {
            ifd.u32_at(after).unwrap_or(0) as usize
        };
        Ok(ifd)
    }

    pub fn has(&self, tag: u16) -> bool {
        self.entries.contains_key(&tag)
    }

    /// Integer values of a tag (BYTE, SHORT, LONG, LONG8, IFD and their signed forms as unsigned bit patterns).
    pub fn ints(&self, tag: u16) -> Option<Vec<u64>> {
        let e = self.entries.get(&tag)?;
        let size = type_size(e.kind)?;
        let mut out = Vec::with_capacity(e.count.min(1 << 20) as usize);
        for i in 0..e.count as usize {
            let at = e.at + i * size;
            out.push(match e.kind {
                1 | 6 | 7 => u64::from(*self.data.get(at)?),
                3 | 8 => u64::from(self.u16_at(at).ok()?),
                4 | 9 | 13 => u64::from(self.u32_at(at).ok()?),
                16..=18 => self.u64_at(at).ok()?,
                _ => return None,
            });
        }
        Some(out)
    }

    /// RATIONAL and SRATIONAL values as floats (a zero denominator gives 0).
    pub fn rationals(&self, tag: u16) -> Option<Vec<f64>> {
        let e = self.entries.get(&tag)?;
        if !matches!(e.kind, 5 | 10) {
            // Integer types are accepted as libtiff does (zackthecat.tif stores ReferenceBlackWhite as LONG)
            return matches!(e.kind, 1 | 3 | 4)
                .then(|| self.ints(tag))
                .flatten()
                .map(|v| v.into_iter().take(64).map(|n| n as f64).collect());
        }
        (0..e.count.min(64) as usize)
            .map(|i| {
                let at = e.at.checked_add(i.checked_mul(8)?)?;
                let (num, den) = (self.u32_at(at).ok()?, self.u32_at(at + 4).ok()?);
                let (num, den) = if e.kind == 10 {
                    (f64::from(num as i32), f64::from(den as i32))
                } else {
                    (f64::from(num), f64::from(den))
                };
                Some(if den == 0.0 { 0.0 } else { num / den })
            })
            .collect()
    }

    pub fn int(&self, tag: u16) -> Option<u64> {
        self.ints(tag)?.first().copied()
    }

    pub fn int_or(&self, tag: u16, default: u64) -> u64 {
        self.int(tag).unwrap_or(default)
    }

    #[cfg_attr(not(feature = "jpeg"), allow(dead_code))]
    pub fn bytes(&self, tag: u16) -> Option<&'a [u8]> {
        let e = self.entries.get(&tag)?;
        self.data.get(
            e.at..e
                .at
                .checked_add(usize::try_from(e.count).ok()?.checked_mul(type_size(e.kind)?)?)?,
        )
    }
}
