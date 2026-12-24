//! `@font-face` rules whose `src` is a `data:` URL: the fonts a document carries itself (TrueType, OpenType, collections, WOFF and WOFF2).

use super::{fonts::SvgFonts, spec::FontStyle, woff::sfnt_of};
use crate::codecs::svg::{css::StyleSheet, image::decode_data_url};

const MAX_FACES: usize = 16;
/// The font bytes of one document, all faces together.
const MAX_FONT_BYTES: usize = 1 << 25;
const URL_OPEN: &str = "url(";
const BOLD: u16 = 700;
const REGULAR: u16 = 400;

pub(in crate::codecs::svg) struct FontFace {
    family: String,
    weight: Option<u16>,
    style: Option<FontStyle>,
    data: Vec<u8>,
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
            .and_then(|bytes| sfnt_of(bytes, MAX_FONT_BYTES))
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
