//! `@font-face` rules whose `src` is a `data:` URL: the fonts a document carries itself (TrueType, OpenType, collections and WOFF).

use super::{fonts::SvgFonts, spec::FontStyle};
use crate::codecs::svg::{css::StyleSheet, image::decode_data_url};

const MAX_FACES: usize = 16;
/// The font bytes of one document, all faces together.
const MAX_FONT_BYTES: usize = 1 << 25;
const WOFF_SIGNATURE: &[u8; 4] = b"wOFF";
const SFNT_SIGNATURES: [&[u8; 4]; 4] = [b"\0\x01\0\0", b"OTTO", b"true", b"ttcf"];
const WOFF_HEADER: usize = 44;
const WOFF_ENTRY: usize = 20;
const SFNT_HEADER: usize = 12;
const SFNT_ENTRY: usize = 16;
const TABLE_ALIGN: usize = 4;
/// More tables do not fit the 16-bit search fields of the sfnt header.
const MAX_TABLES: usize = u16::MAX as usize / SFNT_ENTRY;
const URL_OPEN: &str = "url(";
const BOLD: u16 = 700;
const REGULAR: u16 = 400;

pub(in crate::codecs::svg) struct FontFace {
    family: String,
    weight: Option<u16>,
    style: Option<FontStyle>,
    data: Vec<u8>,
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(crate::slices::part(bytes, at, 4)?.try_into().ok()?) as usize)
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(crate::slices::part(bytes, at, 2)?.try_into().ok()?))
}

fn align(len: usize) -> usize {
    len.div_ceil(TABLE_ALIGN) * TABLE_ALIGN
}

/// The bytes of an sfnt font, unpacked from WOFF when needed; `None` for WOFF2 and anything else.
fn sfnt_of(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let head: &[u8] = bytes.get(..4)?;
    if SFNT_SIGNATURES.iter().any(|s| head == *s) {
        return Some(bytes);
    }
    if head != WOFF_SIGNATURE {
        return None;
    }
    unpack_woff(&bytes)
}

fn unpack_woff(woff: &[u8]) -> Option<Vec<u8>> {
    let flavor = woff.get(4..8)?;
    let tables = usize::from(be16(woff, 12)?);
    if tables > MAX_TABLES {
        return None;
    }
    let mut records = Vec::with_capacity(tables);
    let mut offset = SFNT_HEADER + tables * SFNT_ENTRY;
    let mut bodies = Vec::with_capacity(tables);
    for i in 0..tables {
        let entry = WOFF_HEADER + i * WOFF_ENTRY;
        let tag = woff.get(entry..entry + 4)?;
        let (start, packed, original, checksum) = (
            be32(woff, entry + 4)?,
            be32(woff, entry + 8)?,
            be32(woff, entry + 12)?,
            be32(woff, entry + 16)?,
        );
        if original > MAX_FONT_BYTES || offset + original > MAX_FONT_BYTES {
            return None;
        }
        let data = woff.get(start..start.checked_add(packed)?)?;
        let body = if packed < original {
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, original).ok()?
        } else {
            data.to_vec()
        };
        if body.len() != original {
            return None;
        }
        records.push((tag, offset, original, checksum));
        offset += align(original);
        bodies.push(body);
    }
    let mut out = Vec::with_capacity(offset);
    out.extend_from_slice(flavor);
    out.extend_from_slice(&(tables as u16).to_be_bytes());
    let power = tables.max(1).ilog2();
    let search_range = (1u16 << power) * SFNT_ENTRY as u16;
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&(power as u16).to_be_bytes());
    out.extend_from_slice(&((tables as u16) * SFNT_ENTRY as u16 - search_range).to_be_bytes());
    for (tag, start, length, checksum) in &records {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(*checksum as u32).to_be_bytes());
        out.extend_from_slice(&(*start as u32).to_be_bytes());
        out.extend_from_slice(&(*length as u32).to_be_bytes());
    }
    for body in bodies {
        out.extend_from_slice(&body);
        out.resize(align(out.len()), 0);
    }
    Some(out)
}

fn family_name(value: &str) -> String {
    value.trim().trim_matches(['"', '\'']).trim().to_owned()
}

fn weight_of(value: &str) -> Option<u16> {
    match value.split_whitespace().next()? {
        "normal" => Some(REGULAR),
        "bold" => Some(BOLD),
        number => number.parse::<u16>().ok(),
    }
}

fn style_of(value: &str) -> Option<FontStyle> {
    match value.split_whitespace().next()? {
        "normal" => Some(FontStyle::Normal),
        "italic" => Some(FontStyle::Italic),
        "oblique" => Some(FontStyle::Oblique),
        _ => None,
    }
}

/// The first `url(data:...)` of a `src` list that holds a font this renderer can read.
fn font_bytes(src: &str) -> Option<Vec<u8>> {
    let mut rest = src;
    while let Some((_, after)) = rest.split_once(URL_OPEN) {
        let (url, tail) = after.split_once(')')?;
        let url = url.trim().trim_matches(['"', '\'']);
        if let Some(bytes) = decode_data_url(url)
            .filter(|b| b.len() <= MAX_FONT_BYTES)
            .and_then(sfnt_of)
        {
            return Some(bytes);
        }
        rest = tail;
    }
    None
}

pub(in crate::codecs::svg) fn from_sheet(sheet: &StyleSheet) -> Vec<FontFace> {
    let mut budget = MAX_FONT_BYTES;
    let mut faces = Vec::new();
    for declarations in sheet.font_faces.iter().take(MAX_FACES) {
        let get = |name: &str| declarations.iter().rev().find(|d| d.name == name).map(|d| d.value);
        let (Some(family), Some(src)) = (get("font-family"), get("src")) else {
            continue;
        };
        let Some(data) = font_bytes(src).filter(|d| d.len() <= budget) else {
            continue;
        };
        budget -= data.len();
        faces.push(FontFace {
            family: family_name(family),
            weight: get("font-weight").and_then(weight_of),
            style: get("font-style").and_then(style_of),
            data,
        });
    }
    faces
}

impl SvgFonts {
    /// These fonts plus the faces of a document, known under the family names the document gives them.
    pub(in crate::codecs::svg) fn with_faces(&self, faces: Vec<FontFace>) -> Self {
        let mut fonts = self.clone();
        for face in faces {
            fonts.add_face(&face.family, face.weight, face.style.map(Into::into), face.data);
        }
        fonts
    }
}
