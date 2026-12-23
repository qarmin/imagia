//! TIFF 6.0 and `BigTIFF` container walker for camera raw files: header, image file directories, sub-IFD trees and typed
//! value access. Every offset and count is checked against the file length before anything is allocated.

use super::corrupt;
use crate::Result;

/// Directories followed from one file (main chain, sub-IFDs and Exif pointers together).
const MAX_IFDS: usize = 64;
const MAX_DEPTH: usize = 4;
const SUB_IFD: u16 = 330;
const EXIF_IFD: u16 = 34665;

#[derive(Debug, Clone, Copy)]
pub(super) struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: u64,
    /// Absolute offset of the value bytes (inside the entry when they fit there).
    at: usize,
}

impl Entry {
    pub fn value_offset(&self) -> usize {
        self.at
    }
}

#[derive(Debug)]
pub(super) struct Ifd {
    pub offset: usize,
    entries: Vec<Entry>,
    next: u64,
}

impl Ifd {
    pub fn get(&self, tag: u16) -> Option<&Entry> {
        self.entries.iter().find(|e| e.tag == tag)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

pub(super) struct Tiff<'a> {
    pub data: &'a [u8],
    pub little: bool,
    big: bool,
    first: u64,
}

const fn unit_size(kind: u16) -> Option<usize> {
    Some(match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 | 16..=18 => 8,
        _ => return None,
    })
}

impl<'a> Tiff<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        let little = match data.get(..2) {
            Some(b"II") => true,
            Some(b"MM") => false,
            _ => return Err(corrupt("not a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
        };
        let mut tiff = Self {
            data,
            little,
            big: false,
            first: 0,
        };
        match tiff.u16_at(2)? {
            // 0x4F52 and 0x5352 ("RO", "RS"): Olympus ORF; 0x55: Panasonic RW2
            42 | 0x4F52 | 0x5352 | 0x55 => tiff.first = u64::from(tiff.u32_at(4)?),
            43 => {
                if tiff.u16_at(4)? != 8 {
                    return Err(corrupt("BigTIFF offset size"));
                }
                tiff.big = true;
                tiff.first = tiff.u64_at(8)?;
            }
            _ => return Err(corrupt("not a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
        }
        Ok(tiff)
    }

    /// A view of maker note data that has directories but no TIFF header of its own.
    pub fn with_order(data: &'a [u8], little: bool) -> Self {
        Self {
            data,
            little,
            big: false,
            first: 0,
        }
    }

    pub fn u16_at(&self, at: usize) -> Result<u16> {
        let b: [u8; 2] = self
            .slice(at, 2)?
            .try_into()
            .map_err(|_| corrupt("short read").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    pub fn u32_at(&self, at: usize) -> Result<u32> {
        let b: [u8; 4] = self
            .slice(at, 4)?
            .try_into()
            .map_err(|_| corrupt("short read").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    pub fn u64_at(&self, at: usize) -> Result<u64> {
        let b: [u8; 8] = self
            .slice(at, 8)?
            .try_into()
            .map_err(|_| corrupt("short read").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if self.little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    }

    fn slice(&self, at: usize, len: usize) -> Result<&'a [u8]> {
        at.checked_add(len)
            .and_then(|end| self.data.get(at..end))
            .ok_or_else(|| corrupt("offset outside the file").with_kind(crate::ErrorKind::Truncated))
    }

    pub fn ifd_at(&self, offset: u64) -> Result<Ifd> {
        let offset = usize::try_from(offset).map_err(|_| corrupt("IFD offset"))?;
        let (count, header, entry_size) = if self.big {
            (self.u64_at(offset)?, 8, 20)
        } else {
            (u64::from(self.u16_at(offset)?), 2, 12)
        };
        let table = offset + header;
        let count = usize::try_from(count).map_err(|_| corrupt("IFD entry count"))?;
        if count.saturating_mul(entry_size) > self.data.len() {
            return Err(corrupt("IFD larger than the file"));
        }
        let inline = if self.big { 8 } else { 4 };
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let at = table + i * entry_size;
            let tag = self.u16_at(at)?;
            let kind = self.u16_at(at + 2)?;
            let (n, value_field) = if self.big {
                (self.u64_at(at + 4)?, at + 12)
            } else {
                (u64::from(self.u32_at(at + 4)?), at + 8)
            };
            let Some(unit) = unit_size(kind) else { continue };
            let Some(size) = n.checked_mul(unit as u64) else {
                continue;
            };
            let value_at = if size <= inline {
                value_field
            } else {
                let pointer = if self.big {
                    self.u64_at(value_field)
                } else {
                    self.u32_at(value_field).map(u64::from)
                };
                match pointer.ok().and_then(|p| usize::try_from(p).ok()) {
                    Some(p) => p,
                    None => continue,
                }
            };
            let fits = usize::try_from(size)
                .ok()
                .and_then(|s| value_at.checked_add(s))
                .is_some_and(|end| end <= self.data.len());
            if fits {
                entries.push(Entry {
                    tag,
                    kind,
                    count: n,
                    at: value_at,
                });
            }
        }
        let next_at = table + count * entry_size;
        let next = if self.big {
            self.u64_at(next_at)
        } else {
            self.u32_at(next_at).map(u64::from)
        }
        .unwrap_or(0);
        Ok(Ifd { offset, entries, next })
    }

    /// Every directory reachable from the header: the main chain, `SubIFDs` and the Exif directory, each once.
    pub fn all_ifds(&self) -> Result<Vec<Ifd>> {
        let mut found: Vec<Ifd> = Vec::new();
        let mut queue = vec![(self.first, 0_usize)];
        while let Some((offset, depth)) = queue.pop() {
            if offset == 0 || depth > MAX_DEPTH || found.len() >= MAX_IFDS {
                continue;
            }
            let Ok(at) = usize::try_from(offset) else { continue };
            if found.iter().any(|i| i.offset == at) {
                continue;
            }
            let ifd = match self.ifd_at(offset) {
                Ok(ifd) => ifd,
                Err(e) if found.is_empty() => return Err(e),
                Err(_) => continue,
            };
            let mut children = Vec::new();
            for entry in ifd.entries() {
                if matches!(entry.tag, SUB_IFD | EXIF_IFD) && matches!(entry.kind, 4 | 13 | 16 | 18) {
                    children.extend(self.uints(entry).into_iter().map(|o| (o, depth + 1)));
                }
            }
            let next = ifd.next;
            found.push(ifd);
            queue.extend(children.into_iter().rev());
            queue.push((next, depth));
        }
        if found.is_empty() {
            return Err(corrupt("no image file directory"));
        }
        found.sort_by_key(|i| i.offset);
        Ok(found)
    }

    /// The first directory of the main chain.
    pub fn first_ifd(&self) -> Result<Ifd> {
        self.ifd_at(self.first)
    }

    pub fn bytes(&self, entry: &Entry) -> &'a [u8] {
        let size = usize::try_from(entry.count)
            .unwrap_or(0)
            .saturating_mul(unit_size(entry.kind).unwrap_or(1));
        crate::slices::part(self.data, entry.at, size).unwrap_or(&[])
    }

    /// Unsigned integer values (BYTE, SHORT, LONG, LONG8, IFD, UNDEFINED); signed and floating types give nothing.
    pub fn uints(&self, entry: &Entry) -> Vec<u64> {
        let raw = self.bytes(entry);
        let unit = unit_size(entry.kind).unwrap_or(1);
        let read = |c: &[u8]| -> u64 {
            let mut buf = [0_u8; 8];
            if self.little {
                buf[..unit].copy_from_slice(c);
                u64::from_le_bytes(buf)
            } else {
                buf[8 - unit..].copy_from_slice(c);
                u64::from_be_bytes(buf)
            }
        };
        match entry.kind {
            1 | 3 | 4 | 7 | 13 | 16 | 18 => raw.chunks_exact(unit).map(read).collect(),
            _ => Vec::new(),
        }
    }

    /// Numbers of any type as `f64` (rationals divided, zero denominators give 0).
    pub fn floats(&self, entry: &Entry) -> Vec<f64> {
        let raw = self.bytes(entry);
        let unit = unit_size(entry.kind).unwrap_or(1);
        let u = |c: &[u8]| -> u64 {
            let mut buf = [0_u8; 8];
            if self.little {
                buf[..c.len()].copy_from_slice(c);
                u64::from_le_bytes(buf)
            } else {
                buf[8 - c.len()..].copy_from_slice(c);
                u64::from_be_bytes(buf)
            }
        };
        let signed = |v: u64, bytes: usize| -> f64 {
            let shift = 64 - 8 * bytes as u32;
            ((v << shift) as i64 >> shift) as f64
        };
        let ratio = |n: f64, d: f64| if d == 0.0 { 0.0 } else { n / d };
        match entry.kind {
            1 | 3 | 4 | 7 | 13 | 16 | 18 => raw.chunks_exact(unit).map(|c| u(c) as f64).collect(),
            6 | 8 | 9 | 17 => raw.chunks_exact(unit).map(|c| signed(u(c), unit)).collect(),
            11 => raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f64::from(f32::from_bits(u(c) as u32)))
                .collect(),
            12 => raw.as_chunks::<8>().0.iter().map(|c| f64::from_bits(u(c))).collect(),
            5 => raw
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| ratio(u(&c[..4]) as f64, u(&c[4..]) as f64))
                .collect(),
            10 => raw
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| ratio(signed(u(&c[..4]), 4), signed(u(&c[4..]), 4)))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// An ASCII value without the trailing NULs.
    pub fn text(&self, entry: &Entry) -> String {
        let raw = self.bytes(entry);
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        String::from_utf8_lossy(&raw[..end]).trim().to_owned()
    }
}

/// `ImageWidth` times `ImageLength`, 0 when one is missing.
pub(super) fn pixel_count(tiff: &Tiff<'_>, ifd: &Ifd) -> u64 {
    let size = |tag| first_uint(tiff, ifd, tag).unwrap_or(0);
    size(256).saturating_mul(size(257))
}

/// The sum of `StripByteCounts`.
pub(super) fn strip_bytes_total(tiff: &Tiff<'_>, ifd: &Ifd) -> u64 {
    uints(tiff, ifd, 279).into_iter().fold(0, u64::saturating_add)
}

pub(super) fn first_uint(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Option<u64> {
    ifd.get(tag).and_then(|e| tiff.uints(e).first().copied())
}

pub(super) fn uints(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Vec<u64> {
    ifd.get(tag).map(|e| tiff.uints(e)).unwrap_or_default()
}

pub(super) fn floats(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Vec<f64> {
    ifd.get(tag).map(|e| tiff.floats(e)).unwrap_or_default()
}

pub(super) fn text(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> String {
    ifd.get(tag).map(|e| tiff.text(e)).unwrap_or_default()
}

/// The value bytes of a tag read as 16-bit words in file byte order, whatever its declared type (maker blobs are often
/// `UNDEFINED`).
pub(super) fn words(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Vec<u16> {
    let Some(entry) = ifd.get(tag) else { return Vec::new() };
    tiff.bytes(entry)
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if tiff.little {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        })
        .collect()
}
