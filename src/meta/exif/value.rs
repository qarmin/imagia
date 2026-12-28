use core::fmt;

use crate::prelude::*;

/// The data types of TIFF/EXIF tag values.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Byte(Vec<u8>),
    Ascii(String),
    Short(Vec<u16>),
    Long(Vec<u32>),
    Rational(Vec<(u32, u32)>),
    SByte(Vec<i8>),
    Undefined(Vec<u8>),
    SShort(Vec<i16>),
    SLong(Vec<i32>),
    SRational(Vec<(i32, i32)>),
    Float(Vec<f32>),
    Double(Vec<f64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Endian {
    pub little: bool,
}

impl Endian {
    pub fn u16(self, b: &[u8], at: usize) -> Option<u16> {
        let v: [u8; 2] = b.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(v)
        } else {
            u16::from_be_bytes(v)
        })
    }

    pub fn u32(self, b: &[u8], at: usize) -> Option<u32> {
        let v: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(v)
        } else {
            u32::from_be_bytes(v)
        })
    }

    pub fn put_u16(self, v: u16) -> [u8; 2] {
        if self.little { v.to_le_bytes() } else { v.to_be_bytes() }
    }

    pub fn put_u32(self, v: u32) -> [u8; 4] {
        if self.little { v.to_le_bytes() } else { v.to_be_bytes() }
    }
}

/// Size in bytes of one element of TIFF type `id`; `None` for types not known.
pub(super) fn type_size(id: u16) -> Option<usize> {
    Some(match id {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => return None,
    })
}

impl Value {
    pub(super) fn decode(type_id: u16, count: usize, raw: &[u8], e: Endian) -> Option<Self> {
        let size = type_size(type_id).unwrap_or(1);
        if raw.len() != size.checked_mul(count)? {
            return None;
        }
        let chunks = || raw.chunks_exact(size);
        let u16s = || chunks().map(|c| e.u16(c, 0));
        let u32s = || chunks().map(|c| e.u32(c, 0));
        let pair = |c: &[u8]| Some((e.u32(c, 0)?, e.u32(c, 4)?));
        Some(match type_id {
            1 => Self::Byte(raw.to_vec()),
            2 => {
                let end = raw.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
                Self::Ascii(String::from_utf8_lossy(&raw[..end]).into_owned())
            }
            3 => Self::Short(u16s().collect::<Option<_>>()?),
            4 | 13 => Self::Long(u32s().collect::<Option<_>>()?),
            5 => Self::Rational(chunks().map(pair).collect::<Option<_>>()?),
            6 => Self::SByte(raw.iter().map(|&b| i8::from_ne_bytes([b])).collect()),
            8 => Self::SShort(u16s().map(|v| v.map(|v| v as i16)).collect::<Option<_>>()?),
            9 => Self::SLong(u32s().map(|v| v.map(|v| v as i32)).collect::<Option<_>>()?),
            10 => Self::SRational(
                chunks()
                    .map(|c| pair(c).map(|(a, b)| (a as i32, b as i32)))
                    .collect::<Option<_>>()?,
            ),
            11 => Self::Float(u32s().map(|v| v.map(f32::from_bits)).collect::<Option<_>>()?),
            12 => Self::Double(
                chunks()
                    .map(|c| {
                        let (hi, lo) = pair(c)?;
                        let (hi, lo) = if e.little { (lo, hi) } else { (hi, lo) };
                        Some(f64::from_bits(u64::from(hi) << 32 | u64::from(lo)))
                    })
                    .collect::<Option<_>>()?,
            ),
            _ => Self::Undefined(raw.to_vec()),
        })
    }

    /// The TIFF type id, the element count and the bytes in the byte order of `e`.
    pub(super) fn encode(&self, e: Endian) -> (u16, usize, Vec<u8>) {
        let mut out = Vec::new();
        let put16 = |out: &mut Vec<u8>, v: u16| out.extend_from_slice(&e.put_u16(v));
        let put32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&e.put_u32(v));
        let (id, count) = match self {
            Self::Byte(v) => {
                out.extend_from_slice(v);
                (1, v.len())
            }
            Self::Ascii(s) => {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
                (2, out.len())
            }
            Self::Short(v) => {
                for &x in v {
                    put16(&mut out, x);
                }
                (3, v.len())
            }
            Self::Long(v) => {
                for &x in v {
                    put32(&mut out, x);
                }
                (4, v.len())
            }
            Self::Rational(v) => {
                for &(a, b) in v {
                    put32(&mut out, a);
                    put32(&mut out, b);
                }
                (5, v.len())
            }
            Self::SByte(v) => {
                out.extend(v.iter().map(|&x| x.to_ne_bytes()[0]));
                (6, v.len())
            }
            Self::Undefined(v) => {
                out.extend_from_slice(v);
                (7, v.len())
            }
            Self::SShort(v) => {
                for &x in v {
                    put16(&mut out, x as u16);
                }
                (8, v.len())
            }
            Self::SLong(v) => {
                for &x in v {
                    put32(&mut out, x as u32);
                }
                (9, v.len())
            }
            Self::SRational(v) => {
                for &(a, b) in v {
                    put32(&mut out, a as u32);
                    put32(&mut out, b as u32);
                }
                (10, v.len())
            }
            Self::Float(v) => {
                for &x in v {
                    put32(&mut out, x.to_bits());
                }
                (11, v.len())
            }
            Self::Double(v) => {
                for &x in v {
                    let bits = x.to_bits();
                    let (hi, lo) = ((bits >> 32) as u32, bits as u32);
                    let (first, second) = if e.little { (lo, hi) } else { (hi, lo) };
                    put32(&mut out, first);
                    put32(&mut out, second);
                }
                (12, v.len())
            }
        };
        (id, count, out)
    }

    /// The TIFF type id of this value.
    pub fn type_id(&self) -> u16 {
        match self {
            Self::Byte(_) => 1,
            Self::Ascii(_) => 2,
            Self::Short(_) => 3,
            Self::Long(_) => 4,
            Self::Rational(_) => 5,
            Self::SByte(_) => 6,
            Self::Undefined(_) => 7,
            Self::SShort(_) => 8,
            Self::SLong(_) => 9,
            Self::SRational(_) => 10,
            Self::Float(_) => 11,
            Self::Double(_) => 12,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Ascii(s) => Some(s),
            _ => None,
        }
    }

    /// The first element of an integer value.
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Byte(v) => v.first().map(|&x| u32::from(x)),
            Self::Short(v) => v.first().map(|&x| u32::from(x)),
            Self::Long(v) => v.first().copied(),
            _ => None,
        }
    }

    /// The first element of any numeric value as a float (a rational is divided; zero denominators give `None`).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Rational(v) => v
                .first()
                .and_then(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d))),
            Self::SRational(v) => v
                .first()
                .and_then(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d))),
            Self::SByte(v) => v.first().map(|&x| f64::from(x)),
            Self::SShort(v) => v.first().map(|&x| f64::from(x)),
            Self::SLong(v) => v.first().map(|&x| f64::from(x)),
            Self::Float(v) => v.first().map(|&x| f64::from(x)),
            Self::Double(v) => v.first().copied(),
            other => other.as_u32().map(f64::from),
        }
    }

    /// The raw bytes of a byte-like value.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Byte(v) | Self::Undefined(v) => Some(v),
            Self::Ascii(s) => Some(s.as_bytes()),
            _ => None,
        }
    }

    /// An EXIF `UserComment` value: the 8-byte `ASCII` or `UNICODE` character code prefix and the text.
    pub fn user_comment(text: &str) -> Self {
        let mut bytes = if text.is_ascii() {
            b"ASCII\0\0\0".to_vec()
        } else {
            b"UNICODE\0".to_vec()
        };
        if text.is_ascii() {
            bytes.extend_from_slice(text.as_bytes());
        } else {
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        }
        Self::Undefined(bytes)
    }

    /// The text of an EXIF `UserComment` value written by [`Value::user_comment`] or another program.
    pub fn as_user_comment(&self) -> Option<String> {
        let bytes = self.as_bytes()?;
        let (code, text) = bytes.split_at_checked(8)?;
        let text = match code {
            b"ASCII\0\0\0" | b"\0\0\0\0\0\0\0\0" => String::from_utf8_lossy(text).into_owned(),
            b"UNICODE\0" => utf16_of_unknown_order(text),
            _ => return None,
        };
        Some(text.trim_end_matches('\0').to_owned())
    }

    /// Converts an integer value to the first of the TIFF types in `allowed` (a bit mask over type ids) that holds it.
    pub(super) fn coerce(self, allowed: u16) -> Option<Self> {
        if allowed & (1 << self.type_id()) != 0 {
            return Some(self);
        }
        let ints: Vec<i64> = match &self {
            Self::Byte(v) | Self::Undefined(v) => v.iter().map(|&x| i64::from(x)).collect(),
            Self::Short(v) => v.iter().map(|&x| i64::from(x)).collect(),
            Self::Long(v) => v.iter().map(|&x| i64::from(x)).collect(),
            Self::SShort(v) => v.iter().map(|&x| i64::from(x)).collect(),
            Self::SLong(v) => v.iter().map(|&x| i64::from(x)).collect(),
            _ => return None,
        };
        let fits = |lo: i64, hi: i64| ints.iter().all(|&x| (lo..=hi).contains(&x));
        let has = |id: u16| allowed & (1 << id) != 0;
        if has(3) && fits(0, i64::from(u16::MAX)) {
            Some(Self::Short(ints.iter().map(|&x| x as u16).collect()))
        } else if has(4) && fits(0, i64::from(u32::MAX)) {
            Some(Self::Long(ints.iter().map(|&x| x as u32).collect()))
        } else if has(1) && fits(0, 255) {
            Some(Self::Byte(ints.iter().map(|&x| x as u8).collect()))
        } else if has(8) && fits(i64::from(i16::MIN), i64::from(i16::MAX)) {
            Some(Self::SShort(ints.iter().map(|&x| x as i16).collect()))
        } else if has(9) && fits(i64::from(i32::MIN), i64::from(i32::MAX)) {
            Some(Self::SLong(ints.iter().map(|&x| x as i32).collect()))
        } else {
            None
        }
    }
}

/// The standard does not say which byte order the text has: a byte order mark decides, else the order that gives more
/// Latin code units (below 256), big endian when both give the same number.
fn utf16_of_unknown_order(text: &[u8]) -> String {
    const MARK: char = '\u{feff}';
    let pairs = text.as_chunks::<2>().0;
    let zeros = |byte: usize| pairs.iter().filter(|p| p[byte] == 0 && p[1 - byte] != 0).count();
    let little = match pairs.first() {
        Some([0xFF, 0xFE]) => true,
        Some([0xFE, 0xFF]) => false,
        _ => zeros(1) > zeros(0),
    };
    let decode = if little { u16::from_le_bytes } else { u16::from_be_bytes };
    let units: Vec<u16> = pairs.iter().map(|&p| decode(p)).collect();
    String::from_utf16_lossy(&units).trim_start_matches(MARK).to_owned()
}

fn join<T: fmt::Display>(f: &mut fmt::Formatter<'_>, items: &[T]) -> fmt::Result {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(" ")?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ascii(s) => f.write_str(s),
            Self::Byte(v) | Self::Undefined(v) if v.len() > 32 => write!(f, "({} bytes)", v.len()),
            Self::Byte(v) | Self::Undefined(v) => join(f, v),
            Self::Short(v) => join(f, v),
            Self::Long(v) => join(f, v),
            Self::SByte(v) => join(f, v),
            Self::SShort(v) => join(f, v),
            Self::SLong(v) => join(f, v),
            Self::Float(v) => join(f, v),
            Self::Double(v) => join(f, v),
            Self::Rational(v) => {
                let items: Vec<String> = v.iter().map(|(n, d)| format!("{n}/{d}")).collect();
                join(f, &items)
            }
            Self::SRational(v) => {
                let items: Vec<String> = v.iter().map(|(n, d)| format!("{n}/{d}")).collect();
                join(f, &items)
            }
        }
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::Ascii(s.to_owned())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::Ascii(s)
    }
}

impl From<u16> for Value {
    fn from(v: u16) -> Self {
        Self::Short(vec![v])
    }
}

impl From<u32> for Value {
    fn from(v: u32) -> Self {
        Self::Long(vec![v])
    }
}

impl From<(u32, u32)> for Value {
    fn from(v: (u32, u32)) -> Self {
        Self::Rational(vec![v])
    }
}

impl From<Vec<(u32, u32)>> for Value {
    fn from(v: Vec<(u32, u32)>) -> Self {
        Self::Rational(v)
    }
}
