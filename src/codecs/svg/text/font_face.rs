//! `@font-face` rules whose `src` is a `data:` URL: the fonts a document carries itself (TrueType, OpenType, collections, WOFF and WOFF2).

use super::{fonts::SvgFonts, spec::FontStyle, woff::sfnt_of};
use crate::codecs::svg::{css::StyleSheet, image::decode_data_url};

const MAX_FACES: usize = 16;
/// The font bytes of one document, all faces together.
const MAX_FONT_BYTES: usize = 1 << 25;
/// Fonts unpacked for one document, also those that turn out to be damaged: a few bytes may unpack to the whole limit.
const MAX_FONT_SOURCES: usize = 32;
const URL_OPEN: &str = "url(";
const BOLD: u16 = 700;
const REGULAR: u16 = 400;
const WEIGHT_STEP: u16 = 100;
const WEIGHTS: core::ops::RangeInclusive<u16> = 1..=1000;

pub(in crate::codecs::svg) struct FontFace {
    family: String,
    weights: Vec<u16>,
    style: Option<FontStyle>,
    data: Vec<u8>,
}

fn family_name(value: &str) -> String {
    value.trim().trim_matches(['"', '\'']).trim().to_owned()
}

fn weight_of(token: &str) -> Option<u16> {
    match token {
        "normal" => Some(REGULAR),
        "bold" => Some(BOLD),
        number => number.parse().ok().filter(|weight| WEIGHTS.contains(weight)),
    }
}

/// The weights to register a face under: `fontdb` knows one weight per face, so a range becomes its ends and the
/// hundreds between them. Empty for a value that is not one weight or a range, which leaves the weight of the file.
fn weights_of(value: &str) -> Vec<u16> {
    let Some(ends) = value.split_whitespace().map(weight_of).collect::<Option<Vec<_>>>() else {
        return Vec::new();
    };
    let (low, high) = match ends[..] {
        [weight] => (weight, weight),
        [a, b] => (a.min(b), a.max(b)),
        _ => return Vec::new(),
    };
    let mut weights = vec![low];
    weights.extend(((low / WEIGHT_STEP + 1) * WEIGHT_STEP..high).step_by(usize::from(WEIGHT_STEP)));
    if high > low {
        weights.push(high);
    }
    weights
}

fn style_of(value: &str) -> Option<FontStyle> {
    match value.split_whitespace().next()? {
        "normal" => Some(FontStyle::Normal),
        "italic" => Some(FontStyle::Italic),
        "oblique" => Some(FontStyle::Oblique),
        _ => None,
    }
}

/// What the fonts of one document may still take.
struct Budget {
    bytes: usize,
    sources: usize,
}

/// The first `url(data:...)` of a `src` list that holds a font this renderer can read.
fn font_bytes(src: &str, budget: &mut Budget) -> Option<Vec<u8>> {
    let mut rest = src;
    while let Some((_, after)) = rest.split_once(URL_OPEN) {
        let (url, tail) = after.split_once(')')?;
        let url = url.trim().trim_matches(['"', '\'']);
        if let Some(packed) = decode_data_url(url).filter(|b| b.len() <= budget.bytes) {
            budget.sources = budget.sources.checked_sub(1)?;
            if let Some(font) = sfnt_of(packed, budget.bytes) {
                budget.bytes -= font.len();
                return Some(font);
            }
        }
        rest = tail;
    }
    None
}

pub(in crate::codecs::svg) fn from_sheet(sheet: &StyleSheet) -> Vec<FontFace> {
    let mut budget = Budget {
        bytes: MAX_FONT_BYTES,
        sources: MAX_FONT_SOURCES,
    };
    let mut faces = Vec::new();
    for declarations in sheet.font_faces.iter().take(MAX_FACES) {
        let get = |name: &str| declarations.iter().rev().find(|d| d.name == name).map(|d| d.value);
        let (Some(family), Some(src)) = (get("font-family"), get("src")) else {
            continue;
        };
        let Some(data) = font_bytes(src, &mut budget) else {
            continue;
        };
        faces.push(FontFace {
            family: family_name(family),
            weights: get("font-weight").map(weights_of).unwrap_or_default(),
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
            fonts.add_face(&face.family, &face.weights, face.style.map(Into::into), face.data);
        }
        fonts
    }
}

#[cfg(test)]
mod tests {
    use super::{Budget, font_bytes, weights_of};

    #[test]
    fn a_weight_range_covers_its_ends_and_the_hundreds_between() {
        assert_eq!(weights_of("350 600"), [350, 400, 500, 600]);
        assert_eq!(weights_of("bold normal"), [400, 500, 600, 700]);
        assert_eq!(weights_of("410 420"), [410, 420]);
        assert_eq!(weights_of("bold"), [700]);
        for invalid in ["", "auto", "0", "100 1001", "100 200 300"] {
            assert!(weights_of(invalid).is_empty(), "{invalid}");
        }
    }

    #[test]
    fn a_list_of_damaged_fonts_ends_the_search() {
        const DAMAGED: &str = "url(data:font/woff2;base64,d09GMg==)";
        let font = "url(data:font/ttf;base64,AAEAAA==)";
        let search = |damaged: usize| {
            let src = format!("{}{font}", DAMAGED.repeat(damaged));
            let mut budget = Budget { bytes: 100, sources: 3 };
            font_bytes(&src, &mut budget).map(|font| (font.len(), budget.bytes))
        };
        assert_eq!(search(2), Some((4, 96)));
        assert_eq!(search(3), None);
    }
}
