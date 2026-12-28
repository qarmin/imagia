//! PNG text chunks (`tEXt`, `zTXt`, `iTXt`) as keyword and value pairs, for example the `Thumb::URI` and
//! `Thumb::MTime` of a freedesktop thumbnail.

use super::{SIGNATURE, be32, corrupt, write_chunk};
use crate::{Error, ErrorKind, Result, prelude::*};

/// Largest inflated value of a compressed chunk.
const MAX_TEXT: usize = 1 << 24;
/// A keyword is 1 to 79 bytes (PNG specification 11.3.4.2).
const MAX_KEYWORD: usize = 79;

/// Every text chunk of `bytes` in file order, `tEXt` and `zTXt` decoded from Latin-1, `iTXt` from UTF-8.
/// A chunk that does not decode is left out; a truncated file gives the chunks before the damage.
pub fn read(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    if !bytes.starts_with(SIGNATURE) {
        return Err(corrupt("missing signature").with_kind(ErrorKind::BadHeader));
    }
    let mut out = Vec::new();
    let mut at = SIGNATURE.len();
    while let Some(head) = bytes.get(at..at + 8) {
        let len = be32(bytes, at) as usize;
        let Some(body) = crate::slices::part(bytes, at + 8, len) else {
            break;
        };
        let entry = match &head[4..8] {
            b"tEXt" => text(body),
            b"zTXt" => compressed_text(body),
            b"iTXt" => international_text(body),
            b"IEND" => break,
            _ => None,
        };
        out.extend(entry);
        at += 12 + len;
    }
    Ok(out)
}

/// `png` with the given entries as text chunks right after `IHDR`; text chunks already carrying one of the keywords
/// are dropped. A value in Latin-1 goes into `tEXt`, any other into an uncompressed `iTXt`.
pub fn write(png: &[u8], entries: &[(&str, &str)]) -> Result<Vec<u8>> {
    if !png.starts_with(SIGNATURE) {
        return Err(corrupt("missing signature").with_kind(ErrorKind::BadHeader));
    }
    let keywords = entries
        .iter()
        .map(|(keyword, _)| latin1(keyword).filter(|k| valid_keyword(k)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| Error::InvalidArgument("PNG text keyword: 1 to 79 printable Latin-1 characters".into()))?;
    let mut out = SIGNATURE.to_vec();
    let mut at = SIGNATURE.len();
    let mut inserted = false;
    while let Some(head) = png.get(at..at + 8) {
        let len = be32(png, at) as usize;
        let chunk = png
            .get(at..len.saturating_add(at + 12))
            .ok_or_else(|| corrupt("truncated chunk").with_kind(ErrorKind::Truncated))?;
        let kind = &head[4..8];
        let body = &chunk[8..8 + len];
        let replaced = matches!(kind, b"tEXt" | b"zTXt" | b"iTXt")
            && keywords.iter().any(|k| {
                body.strip_prefix(k.as_slice())
                    .is_some_and(|rest| rest.first() == Some(&0))
            });
        if !replaced {
            out.extend_from_slice(chunk);
        }
        at += 12 + len;
        if kind == b"IHDR" && !inserted {
            inserted = true;
            for (keyword, (_, value)) in keywords.iter().zip(entries) {
                let mut body = keyword.clone();
                body.push(0);
                if let Some(value) = latin1(value).filter(|v| !v.contains(&0)) {
                    body.extend_from_slice(&value);
                    write_chunk(&mut out, *b"tEXt", &body);
                } else {
                    // no compression, no language tag, no translated keyword
                    body.extend_from_slice(&[0, 0, 0, 0]);
                    body.extend_from_slice(value.as_bytes());
                    write_chunk(&mut out, *b"iTXt", &body);
                }
            }
        }
    }
    if !inserted {
        return Err(corrupt("no IHDR chunk"));
    }
    Ok(out)
}

fn latin1(s: &str) -> Option<Vec<u8>> {
    s.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect()
}

fn valid_keyword(k: &[u8]) -> bool {
    let printable = |b: &u8| matches!(b, 32..=126 | 161..=255);
    (1..=MAX_KEYWORD).contains(&k.len())
        && k.iter().all(printable)
        && k.first() != Some(&b' ')
        && k.last() != Some(&b' ')
        && !k.windows(2).any(|w| w == b"  ")
}

fn from_latin1(b: &[u8]) -> String {
    b.iter().map(|&c| char::from(c)).collect()
}

fn split_keyword(body: &[u8]) -> Option<(String, &[u8])> {
    let end = body.iter().position(|&b| b == 0)?;
    Some((from_latin1(&body[..end]), &body[end + 1..]))
}

fn text(body: &[u8]) -> Option<(String, String)> {
    let (keyword, value) = split_keyword(body)?;
    Some((keyword, from_latin1(value)))
}

fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, MAX_TEXT).ok()
}

fn compressed_text(body: &[u8]) -> Option<(String, String)> {
    let (keyword, rest) = split_keyword(body)?;
    let (&method, data) = rest.split_first()?;
    (method == 0).then_some(())?;
    Some((keyword, from_latin1(&inflate(data)?)))
}

fn international_text(body: &[u8]) -> Option<(String, String)> {
    let (keyword, rest) = split_keyword(body)?;
    let (&compressed, rest) = rest.split_first()?;
    let rest = rest.get(1..)?;
    let rest = &rest[rest.iter().position(|&b| b == 0)? + 1..];
    let data = &rest[rest.iter().position(|&b| b == 0)? + 1..];
    let value = match compressed {
        0 => data.to_vec(),
        1 => inflate(data)?,
        _ => return None,
    };
    Some((keyword, String::from_utf8(value).ok()?))
}
