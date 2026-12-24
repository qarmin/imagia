//! Finds the codestream in a bare JPEG XL file or an ISO BMFF container (`jxlc` or `jxlp` boxes).

use alloc::borrow::Cow;

use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const SIGNATURE: [u8; 2] = [0xFF, 0x0A];

/// The codestream starting with the 0xFF0A signature; `jxlp` parts are joined.
pub(crate) fn codestream(bytes: &[u8]) -> Result<Cow<'_, [u8]>> {
    if bytes.starts_with(&SIGNATURE) {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut at = 0usize;
    let mut joined: Vec<u8> = Vec::new();
    let mut parts = 0usize;
    while at + 8 <= bytes.len() {
        let size32 = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let kind = &bytes[at + 4..at + 8];
        let (header, size) = match size32 {
            0 => (8usize, bytes.len() - at),
            1 => {
                let large = bytes.get(at + 8..at + 16).ok_or_else(|| {
                    Error::corrupt(CODEC, "truncated box header").with_kind(crate::ErrorKind::Truncated)
                })?;
                let size = u64::from_be_bytes(large.try_into().expect("8 bytes"));
                (
                    16usize,
                    usize::try_from(size).map_err(|_| Error::corrupt(CODEC, "box size"))?,
                )
            }
            n => (8usize, n as usize),
        };
        if size < header {
            return Err(Error::corrupt(CODEC, "box size"));
        }
        let end = at.checked_add(size).ok_or_else(|| Error::corrupt(CODEC, "box size"))?;
        let body = bytes.get(at + header..end.min(bytes.len()));
        match kind {
            b"jxlc" => {
                let body = body.ok_or_else(|| {
                    Error::corrupt(CODEC, "truncated jxlc box").with_kind(crate::ErrorKind::Truncated)
                })?;
                return Ok(Cow::Borrowed(body));
            }
            b"jxlp" => {
                let body = body.filter(|b| b.len() >= 4).ok_or_else(|| {
                    Error::corrupt(CODEC, "truncated jxlp box").with_kind(crate::ErrorKind::Truncated)
                })?;
                joined.extend_from_slice(&body[4..]);
                parts += 1;
                if body[0] & 0x80 != 0 {
                    return Ok(Cow::Owned(joined));
                }
            }
            _ => {}
        }
        if end > bytes.len() {
            break;
        }
        at = end;
    }
    if parts > 0 {
        // A cut file: the parts seen so far are a prefix of the codestream.
        return Ok(Cow::Owned(joined));
    }
    Err(Error::corrupt(CODEC, "no codestream"))
}

/// `bytes` with every codestream box replaced by one `jxlc` box holding `codestream` (at the place of the first one).
pub(crate) fn replace_codestream(bytes: &[u8], codestream: &[u8]) -> Result<Vec<u8>> {
    if bytes.starts_with(&SIGNATURE) {
        return Ok(codestream.to_vec());
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut written = false;
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let size32 = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let kind = &bytes[at + 4..at + 8];
        let size = match size32 {
            0 => bytes.len() - at,
            1 => {
                let large = bytes.get(at + 8..at + 16).ok_or_else(|| {
                    Error::corrupt(CODEC, "truncated box header").with_kind(crate::ErrorKind::Truncated)
                })?;
                usize::try_from(u64::from_be_bytes(large.try_into().expect("8 bytes")))
                    .map_err(|_| Error::corrupt(CODEC, "box size"))?
            }
            n => n as usize,
        };
        let end = at.checked_add(size).filter(|&e| size >= 8 && e <= bytes.len());
        let end = end.ok_or_else(|| Error::corrupt(CODEC, "box size"))?;
        if kind == b"jxlc" || kind == b"jxlp" {
            if !written {
                written = true;
                match u32::try_from(codestream.len() + 8) {
                    Ok(total) => out.extend_from_slice(&total.to_be_bytes()),
                    Err(_) => out.extend_from_slice(&1u32.to_be_bytes()),
                }
                out.extend_from_slice(b"jxlc");
                if u32::try_from(codestream.len() + 8).is_err() {
                    out.extend_from_slice(&(codestream.len() as u64 + 16).to_be_bytes());
                }
                out.extend_from_slice(codestream);
            }
        } else {
            out.extend_from_slice(&bytes[at..end]);
        }
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(&kind);
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn bare_codestream_is_returned_as_is() {
        let data = [0xFF, 0x0A, 1, 2, 3];
        assert_eq!(&*codestream(&data).unwrap(), &data);
    }

    #[test]
    fn jxlc_box_body_is_the_codestream() {
        let mut file = boxed(*b"JXL ", &[0x0D, 0x0A, 0x87, 0x0A]);
        file.extend(boxed(*b"ftyp", b"jxl \0\0\0\0jxl "));
        file.extend(boxed(*b"jxlc", &[0xFF, 0x0A, 9]));
        assert_eq!(&*codestream(&file).unwrap(), &[0xFF, 0x0A, 9]);
    }

    #[test]
    fn jxlp_parts_are_joined_up_to_the_last_one() {
        let mut file = boxed(*b"jxlp", &[0, 0, 0, 0, 0xFF, 0x0A]);
        file.extend(boxed(*b"jxlp", &[0x80, 0, 0, 1, 7, 8]));
        assert_eq!(&*codestream(&file).unwrap(), &[0xFF, 0x0A, 7, 8]);
    }

    #[test]
    fn missing_codestream_is_an_error() {
        codestream(&boxed(*b"free", &[0; 4])).unwrap_err();
        codestream(&[1, 2, 3]).unwrap_err();
    }
}
