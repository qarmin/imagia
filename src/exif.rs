//! Parsed EXIF: every entry of IFD0, the thumbnail IFD, the Exif sub-IFD, the GPS IFD and the interoperability IFD,
//! with typed values. Input is what `metadata` returns (a TIFF header, optionally behind the `Exif\0\0` prefix).
//! Unknown tags are kept; entries with impossible offsets or counts are skipped instead of failing the whole parse.

use crate::{Error, Result};

const CODEC: &str = "exif";
const MAX_ENTRIES: usize = 4096;
const MAX_VALUE_BYTES: usize = 1 << 20;
const MAX_IFDS: usize = 16;

/// The directory an entry was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ifd {
    Primary,
    Thumbnail,
    Exif,
    Gps,
    Interoperability,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExifValue {
    Byte(Vec<u8>),
    Ascii(String),
    Short(Vec<u16>),
    Long(Vec<u32>),
    Rational(Vec<(u32, u32)>),
    SignedByte(Vec<i8>),
    Undefined(Vec<u8>),
    SignedShort(Vec<i16>),
    SignedLong(Vec<i32>),
    SignedRational(Vec<(i32, i32)>),
    Float(Vec<f32>),
    Double(Vec<f64>),
}

impl ExifValue {
    /// The first value as an unsigned integer (bytes, shorts, longs and non-negative signed values).
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Byte(v) | Self::Undefined(v) => v.first().map(|&x| u32::from(x)),
            Self::Short(v) => v.first().map(|&x| u32::from(x)),
            Self::Long(v) => v.first().copied(),
            Self::SignedByte(v) => v.first().and_then(|&x| u32::try_from(x).ok()),
            Self::SignedShort(v) => v.first().and_then(|&x| u32::try_from(x).ok()),
            Self::SignedLong(v) => v.first().and_then(|&x| u32::try_from(x).ok()),
            _ => None,
        }
    }

    /// The first value as a floating point number (rationals divided, `None` for a zero denominator).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Rational(v) => v
                .first()
                .and_then(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d))),
            Self::SignedRational(v) => v
                .first()
                .and_then(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d))),
            Self::Float(v) => v.first().map(|&x| f64::from(x)),
            Self::Double(v) => v.first().copied(),
            other => other.as_u32().map(f64::from),
        }
    }

    /// The text of an ASCII value up to its first NUL.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Ascii(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// TIFF type, value count and little-endian bytes.
    fn encode(&self) -> (u16, u32, Vec<u8>) {
        fn bytes<T: Copy, const N: usize>(v: &[T], f: impl Fn(T) -> [u8; N]) -> Vec<u8> {
            v.iter().flat_map(|&x| f(x)).collect()
        }
        match self {
            Self::Byte(v) => (1, v.len() as u32, v.clone()),
            Self::Ascii(s) => {
                let mut raw = s.as_bytes().to_vec();
                raw.push(0);
                (2, raw.len() as u32, raw)
            }
            Self::Short(v) => (3, v.len() as u32, bytes(v, u16::to_le_bytes)),
            Self::Long(v) => (4, v.len() as u32, bytes(v, u32::to_le_bytes)),
            Self::Rational(v) => (
                5,
                v.len() as u32,
                bytes(v, |(n, d)| pair(n.to_le_bytes(), d.to_le_bytes())),
            ),
            Self::SignedByte(v) => (6, v.len() as u32, v.iter().map(|&b| b as u8).collect()),
            Self::Undefined(v) => (7, v.len() as u32, v.clone()),
            Self::SignedShort(v) => (8, v.len() as u32, bytes(v, i16::to_le_bytes)),
            Self::SignedLong(v) => (9, v.len() as u32, bytes(v, i32::to_le_bytes)),
            Self::SignedRational(v) => (
                10,
                v.len() as u32,
                bytes(v, |(n, d)| pair(n.to_le_bytes(), d.to_le_bytes())),
            ),
            Self::Float(v) => (11, v.len() as u32, bytes(v, f32::to_le_bytes)),
            Self::Double(v) => (12, v.len() as u32, bytes(v, f64::to_le_bytes)),
        }
    }

    fn rationals(&self) -> Option<Vec<f64>> {
        match self {
            Self::Rational(v) => v
                .iter()
                .map(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d)))
                .collect(),
            _ => None,
        }
    }
}

type Raw = (u16, u16, u32, Vec<u8>);

fn pair(first: [u8; 4], second: [u8; 4]) -> [u8; 8] {
    let mut out = [0; 8];
    out[..4].copy_from_slice(&first);
    out[4..].copy_from_slice(&second);
    out
}

fn block_size(entries: &[Raw]) -> usize {
    2 + 12 * entries.len()
        + 4
        + entries
            .iter()
            .map(|e| e.3.len() + e.3.len() % 2)
            .filter(|&n| n > 4)
            .sum::<usize>()
}

fn write_block(out: &mut Vec<u8>, entries: &[Raw]) {
    let mut data_at = out.len() + 2 + 12 * entries.len() + 4;
    let mut data = Vec::new();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, count, bytes) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if bytes.len() <= 4 {
            out.extend_from_slice(bytes);
            out.resize(out.len() + 4 - bytes.len(), 0);
        } else {
            out.extend_from_slice(&(data_at as u32).to_le_bytes());
            data.extend_from_slice(bytes);
            data.resize(data.len() + bytes.len() % 2, 0);
            data_at += bytes.len() + bytes.len() % 2;
        }
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&data);
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExifEntry {
    pub ifd: Ifd,
    pub tag: u16,
    pub value: ExifValue,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exif {
    pub entries: Vec<ExifEntry>,
}

struct Reader<'a> {
    data: &'a [u8],
    little: bool,
}

impl Reader<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.data.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    fn u16(&self, at: usize) -> Option<u16> {
        self.bytes(at).map(|b| {
            if self.little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(|b| {
            if self.little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            }
        })
    }

    fn value(&self, kind: u16, count: usize, field: usize) -> Option<ExifValue> {
        let unit = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            _ => return None,
        };
        let size = count.checked_mul(unit).filter(|&s| s <= MAX_VALUE_BYTES)?;
        let at = if size <= 4 { field } else { self.u32(field)? as usize };
        let raw = self.data.get(at..at.checked_add(size)?)?;
        let sub = Reader {
            data: raw,
            little: self.little,
        };
        Some(match kind {
            1 => ExifValue::Byte(raw.to_vec()),
            2 => {
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                ExifValue::Ascii(String::from_utf8_lossy(&raw[..end]).into_owned())
            }
            3 => ExifValue::Short((0..count).map(|i| sub.u16(i * 2)).collect::<Option<_>>()?),
            4 => ExifValue::Long((0..count).map(|i| sub.u32(i * 4)).collect::<Option<_>>()?),
            5 => ExifValue::Rational(
                (0..count)
                    .map(|i| Some((sub.u32(i * 8)?, sub.u32(i * 8 + 4)?)))
                    .collect::<Option<_>>()?,
            ),
            6 => ExifValue::SignedByte(raw.iter().map(|&b| b as i8).collect()),
            7 => ExifValue::Undefined(raw.to_vec()),
            8 => ExifValue::SignedShort(
                (0..count)
                    .map(|i| sub.u16(i * 2).map(|v| v as i16))
                    .collect::<Option<_>>()?,
            ),
            9 => ExifValue::SignedLong(
                (0..count)
                    .map(|i| sub.u32(i * 4).map(|v| v as i32))
                    .collect::<Option<_>>()?,
            ),
            10 => ExifValue::SignedRational(
                (0..count)
                    .map(|i| Some((sub.u32(i * 8)? as i32, sub.u32(i * 8 + 4)? as i32)))
                    .collect::<Option<_>>()?,
            ),
            11 => ExifValue::Float(
                (0..count)
                    .map(|i| sub.u32(i * 4).map(f32::from_bits))
                    .collect::<Option<_>>()?,
            ),
            _ => ExifValue::Double(
                (0..count)
                    .map(|i| {
                        let first = u64::from(sub.u32(i * 8)?);
                        let second = u64::from(sub.u32(i * 8 + 4)?);
                        let bits = if self.little {
                            second << 32 | first
                        } else {
                            first << 32 | second
                        };
                        Some(f64::from_bits(bits))
                    })
                    .collect::<Option<_>>()?,
            ),
        })
    }
}

impl Exif {
    /// Parses a TIFF-structured EXIF block; the `Exif\0\0` prefix of JPEG APP1 segments is skipped when present.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let data = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
        let little = match data.get(..4) {
            Some(b"II*\0") => true,
            Some(b"MM\0*") => false,
            _ => return Err(Error::corrupt(CODEC, "missing TIFF header")),
        };
        let reader = Reader { data, little };
        let first = reader.u32(4).ok_or_else(|| Error::corrupt(CODEC, "truncated header"))? as usize;
        let mut exif = Self::default();
        let mut visited: Vec<usize> = Vec::new();
        let mut queue = vec![(first, Ifd::Primary)];
        while let Some((offset, ifd)) = queue.pop() {
            if visited.contains(&offset) || visited.len() >= MAX_IFDS {
                continue;
            }
            visited.push(offset);
            let Some(count) = reader.u16(offset).map(usize::from) else {
                continue;
            };
            for i in 0..count.min(MAX_ENTRIES) {
                let at = offset + 2 + 12 * i;
                let (Some(tag), Some(kind), Some(n)) = (reader.u16(at), reader.u16(at + 2), reader.u32(at + 4)) else {
                    break;
                };
                let pointer = match (ifd, tag) {
                    (Ifd::Primary | Ifd::Thumbnail, 0x8769) => Some(Ifd::Exif),
                    (Ifd::Primary | Ifd::Thumbnail, 0x8825) => Some(Ifd::Gps),
                    (Ifd::Exif, 0xA005) => Some(Ifd::Interoperability),
                    _ => None,
                };
                if let Some(target) = pointer {
                    if let Some(sub) = reader.u32(at + 8) {
                        queue.push((sub as usize, target));
                    }
                    continue;
                }
                if let Some(value) = reader.value(kind, n as usize, at + 8) {
                    exif.entries.push(ExifEntry { ifd, tag, value });
                }
            }
            if ifd == Ifd::Primary
                && let Some(next) = reader.u32(offset + 2 + 12 * count.min(MAX_ENTRIES))
                && next != 0
            {
                queue.push((next as usize, Ifd::Thumbnail));
            }
        }
        exif.entries.sort_by_key(|e| (e.ifd as u8, e.tag));
        Ok(exif)
    }

    /// Serialises the entries as a little-endian TIFF structure (no `Exif\0\0` prefix) with the sub-IFD pointers
    /// rebuilt. The thumbnail directory is dropped because its offsets point into the original file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let take = |ifd: Ifd| -> Vec<Raw> {
            let mut raw: Vec<Raw> = self
                .entries
                .iter()
                .filter(|e| e.ifd == ifd)
                .map(|e| {
                    let (kind, count, bytes) = e.value.encode();
                    (e.tag, kind, count, bytes)
                })
                .collect();
            raw.sort_by_key(|e| e.0);
            raw
        };
        let (mut primary, mut exif, gps, interop) = (
            take(Ifd::Primary),
            take(Ifd::Exif),
            take(Ifd::Gps),
            take(Ifd::Interoperability),
        );
        let has = [
            true,
            !exif.is_empty() || !interop.is_empty(),
            !gps.is_empty(),
            !interop.is_empty(),
        ];
        if has[1] {
            primary.push((0x8769, 4, 1, vec![0; 4]));
        }
        if has[2] {
            primary.push((0x8825, 4, 1, vec![0; 4]));
        }
        if has[3] {
            exif.push((0xA005, 4, 1, vec![0; 4]));
        }
        primary.sort_by_key(|e| e.0);
        exif.sort_by_key(|e| e.0);
        let size = |on: bool, entries: &[Raw]| if on { block_size(entries) } else { 0 };
        let exif_at = 8 + block_size(&primary);
        let gps_at = exif_at + size(has[1], &exif);
        let interop_at = gps_at + size(has[2], &gps);
        let patch = |entries: &mut Vec<Raw>, tag: u16, offset: usize| {
            if let Some(entry) = entries.iter_mut().find(|e| e.0 == tag) {
                entry.3 = (offset as u32).to_le_bytes().to_vec();
            }
        };
        patch(&mut primary, 0x8769, exif_at);
        patch(&mut primary, 0x8825, gps_at);
        patch(&mut exif, 0xA005, interop_at);
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        write_block(&mut out, &primary);
        for (on, entries) in [(has[1], &exif), (has[2], &gps), (has[3], &interop)] {
            if on {
                write_block(&mut out, entries);
            }
        }
        out
    }

    /// The value of `tag` in `ifd`.
    pub fn get(&self, ifd: Ifd, tag: u16) -> Option<&ExifValue> {
        self.entries
            .iter()
            .find(|e| e.ifd == ifd && e.tag == tag)
            .map(|e| &e.value)
    }

    /// Camera manufacturer (tag 0x010F).
    pub fn make(&self) -> Option<&str> {
        self.get(Ifd::Primary, 0x010F)?.as_str()
    }

    /// Camera model (tag 0x0110).
    pub fn model(&self) -> Option<&str> {
        self.get(Ifd::Primary, 0x0110)?.as_str()
    }

    /// Original capture time as written, `YYYY:MM:DD HH:MM:SS` (tag 0x9003).
    pub fn date_time_original(&self) -> Option<&str> {
        self.get(Ifd::Exif, 0x9003)?.as_str()
    }

    /// Exposure time in seconds (tag 0x829A).
    pub fn exposure_time(&self) -> Option<f64> {
        self.get(Ifd::Exif, 0x829A)?.as_f64()
    }

    /// F number (tag 0x829D).
    pub fn f_number(&self) -> Option<f64> {
        self.get(Ifd::Exif, 0x829D)?.as_f64()
    }

    /// ISO speed (tag 0x8827).
    pub fn iso(&self) -> Option<u32> {
        self.get(Ifd::Exif, 0x8827)?.as_u32()
    }

    /// Focal length in millimetres (tag 0x920A).
    pub fn focal_length(&self) -> Option<f64> {
        self.get(Ifd::Exif, 0x920A)?.as_f64()
    }

    /// Latitude and longitude in degrees, south and west negative.
    pub fn gps_position(&self) -> Option<(f64, f64)> {
        let degrees = |tag: u16| {
            let parts = self.get(Ifd::Gps, tag)?.rationals()?;
            let &[d, m, s] = parts.as_slice() else { return None };
            Some(d + m / 60.0 + s / 3600.0)
        };
        let sign = |tag: u16, negative: &str| {
            let reference = self.get(Ifd::Gps, tag)?.as_str()?;
            Some(if reference.eq_ignore_ascii_case(negative) {
                -1.0
            } else {
                1.0
            })
        };
        Some((degrees(2)? * sign(1, "S")?, degrees(4)? * sign(3, "W")?))
    }
}

/// The entries of a MakerNote (tag 0x927C of the Exif IFD) as written by the camera maker.
#[derive(Debug, Clone, PartialEq)]
pub struct MakerNote {
    /// "Nikon", "Olympus", "Sony", "Panasonic", "Fujifilm", "Pentax", "Ricoh", "Leica", "Samsung", "Canon" or "unknown" (read as a plain IFD).
    pub vendor: &'static str,
    pub entries: Vec<(u16, ExifValue)>,
}

fn read_ifd(reader: &Reader<'_>, offset: usize) -> Vec<(u16, ExifValue)> {
    let Some(count) = reader.u16(offset).map(usize::from) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..count.min(MAX_ENTRIES) {
        let at = offset + 2 + 12 * i;
        let (Some(tag), Some(kind), Some(n)) = (reader.u16(at), reader.u16(at + 2), reader.u32(at + 4)) else {
            break;
        };
        if let Some(value) = reader.value(kind, n as usize, at + 8) {
            out.push((tag, value));
        }
    }
    out
}

impl MakerNote {
    /// Finds and decodes the MakerNote of a raw EXIF block (as `metadata` returns it); `None` without one or when its layout is not recognised.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let data = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
        let little = match data.get(..4)? {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return None,
        };
        let main = Reader { data, little };
        let ifd0 = main.u32(4)? as usize;
        let find = |reader: &Reader<'_>, ifd: usize, wanted: u16| -> Option<usize> {
            let count = usize::from(reader.u16(ifd)?).min(MAX_ENTRIES);
            (0..count)
                .map(|i| ifd + 2 + 12 * i)
                .find(|&at| reader.u16(at) == Some(wanted))
        };
        let exif_ifd = main.u32(find(&main, ifd0, 0x8769)? + 8)? as usize;
        let entry = find(&main, exif_ifd, 0x927C)?;
        let length = main.u32(entry + 4)? as usize;
        let start = if length <= 4 {
            entry + 8
        } else {
            main.u32(entry + 8)? as usize
        };
        let note = data.get(start..start.checked_add(length)?)?;
        let make = find(&main, ifd0, 0x010F)
            .and_then(|at| main.value(main.u16(at + 2)?, main.u32(at + 4)? as usize, at + 8))
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();

        let relative = |base_at: usize, little: bool, ifd: usize, vendor: &'static str| {
            let reader = Reader {
                data: data.get(base_at..)?,
                little,
            };
            Some(Self {
                vendor,
                entries: read_ifd(&reader, ifd),
            })
        };
        if note.starts_with(b"Nikon\0") && note.get(6) == Some(&2) {
            let header = data.get(start + 10..)?;
            let little = match header.get(..4)? {
                b"II*\0" => true,
                b"MM\0*" => false,
                _ => return None,
            };
            let embedded = Reader { data: header, little };
            return Some(Self {
                vendor: "Nikon",
                entries: read_ifd(&embedded, embedded.u32(4)? as usize),
            });
        }
        if note.starts_with(b"OLYMPUS\0II\x03\0") {
            return relative(start, true, 12, "Olympus");
        }
        if note.starts_with(b"OLYMP\0") {
            return relative(0, little, start + 8, "Olympus");
        }
        if note.starts_with(b"SONY DSC \0\0\0") {
            return relative(0, little, start + 12, "Sony");
        }
        if note.starts_with(b"Panasonic\0\0\0") {
            return relative(0, little, start + 12, "Panasonic");
        }
        if note.starts_with(b"FUJIFILM") {
            let ifd = u32::from_le_bytes(note.get(8..12)?.try_into().ok()?) as usize;
            return relative(start, true, ifd, "Fujifilm");
        }
        if note.starts_with(b"AOC\0") {
            let little = match note.get(4..6)? {
                b"II" => true,
                b"MM" => false,
                _ => return None,
            };
            return relative(0, little, start + 6, "Pentax");
        }
        if note.starts_with(b"LEICA\0") {
            return relative(0, little, start + 8, "Leica");
        }
        if note.len() >= 5 && note[..5].eq_ignore_ascii_case(b"Ricoh") {
            return relative(0, false, start + 8, "Ricoh");
        }
        let make_upper = make.to_ascii_uppercase();
        let vendor = [
            ("CANON", "Canon"),
            ("PENTAX", "Pentax"),
            ("RICOH", "Ricoh"),
            ("SAMSUNG", "Samsung"),
            ("LEICA", "Leica"),
        ]
        .into_iter()
        .find(|(prefix, _)| make_upper.starts_with(prefix))
        .map_or("unknown", |(_, vendor)| vendor);
        let entries = read_ifd(&main, start);
        (!entries.is_empty()).then_some(Self { vendor, entries })
    }
}
