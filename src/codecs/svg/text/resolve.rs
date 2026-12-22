//! Reading the font, baseline and decoration properties of a text element and of the elements above it.

use roxmltree::Node;

use super::{
    model::{Frame, Line, Shift},
    source::TextTree,
    spec::{self, FontSpec, FontStretch, FontStyle, NamedFamily, VariationSetting},
};
use crate::codecs::svg::{
    attr::{Length, LengthUnit},
    props::Props,
    units::{self, Axis},
};

const DEFAULT_FONT_FAMILY: &str = "Times New Roman";
const DEFAULT_WEIGHT: f32 = 400.0;
const BOLD_WEIGHT: f32 = 700.0;
const BLACK_WEIGHT: f32 = 900.0;
const LIGHT_WEIGHT: f32 = 100.0;
const MAX_WEIGHT: f32 = 1000.0;

const INHERIT: &str = "inherit";

pub(super) fn length_of(text: &str) -> Option<Length> {
    units::parse(text)
}

pub(super) struct Walk<'t, 'a> {
    pub tree: &'t TextTree<'a>,
    pub frames: Vec<Option<Frame<'a>>>,
    pub outer: Vec<Props<'a>>,
}

impl<'a> Walk<'_, 'a> {
    /// The properties of an entry and of everything above it, nearest first.
    pub fn chain(&self, index: usize) -> impl Iterator<Item = &Props<'a>> {
        let mut at = Some(index);
        let mut entries = Vec::new();
        while let Some(i) = at {
            if self.frames[i].is_some() {
                entries.push(i);
            }
            at = self.tree.entries[i].parent;
        }
        entries
            .into_iter()
            .filter_map(|i| self.frames[i].as_ref().map(|f| &f.props))
            .chain(self.outer.iter())
    }

    pub fn find(&self, index: usize, name: &str) -> Option<&str> {
        self.chain(index).filter_map(|p| p.get(name)).find(|v| *v != INHERIT)
    }

    /// The nearest element that sets `name` and its scope, for lengths that depend on the font size.
    pub fn find_length(&self, index: usize, name: &str) -> Option<f32> {
        let mut at = Some(index);
        while let Some(i) = at {
            if let Some(frame) = &self.frames[i]
                && let Some(value) = frame.props.get(name)
            {
                return Some(length_of(value).map_or(0.0, |l| frame.scope.units().resolve(l, Axis::X) as f32));
            }
            at = self.tree.entries[i].parent;
        }
        let units = self.frames[0].as_ref()?.scope.units();
        self.outer
            .iter()
            .find_map(|p| p.get(name))
            .map(|v| length_of(v).map_or(0.0, |l| units.resolve(l, Axis::X) as f32))
    }

    pub fn element_node(&self, index: usize) -> Option<Node<'a, 'a>> {
        self.frames[index].as_ref().map(|f| f.node)
    }
}

fn weight_of(walk: &Walk, index: usize) -> f32 {
    let mut elements: Vec<&str> = walk.chain(index).filter_map(|p| p.get("font-weight")).collect();
    elements.reverse();
    let mut weight = DEFAULT_WEIGHT;
    for value in elements {
        weight = match value {
            "normal" => DEFAULT_WEIGHT,
            "bold" => BOLD_WEIGHT,
            "bolder" => match weight {
                w if w < 350.0 => DEFAULT_WEIGHT,
                w if w < 550.0 => BOLD_WEIGHT,
                w if w < 900.0 => BLACK_WEIGHT,
                w => w,
            },
            "lighter" => match weight {
                w if w < 550.0 => w.min(LIGHT_WEIGHT),
                w if w < 750.0 => DEFAULT_WEIGHT,
                _ => BOLD_WEIGHT,
            },
            other => match other.parse::<f32>() {
                Ok(n) if (1.0..=MAX_WEIGHT).contains(&n) => n,
                _ => weight,
            },
        };
    }
    weight
}

pub(super) fn font_of(walk: &Walk, index: usize, default_family: Option<&str>) -> FontSpec {
    let style = match walk.find(index, "font-style") {
        Some("italic") => FontStyle::Italic,
        Some("oblique") => FontStyle::Oblique,
        _ => FontStyle::Normal,
    };
    let stretch = walk
        .find(index, "font-stretch")
        .map_or(FontStretch::Normal, FontStretch::parse);
    let weight = weight_of(walk, index);
    let mut variations = walk
        .find(index, "font-variation-settings")
        .map(spec::parse_variations)
        .unwrap_or_default();
    let has = |variations: &[VariationSetting], tag: &[u8; 4]| variations.iter().any(|v| &v.tag == tag);
    if !has(&variations, b"wght") {
        variations.push(VariationSetting::new(*b"wght", weight));
    }
    if !has(&variations, b"wdth") && stretch != FontStretch::Normal {
        variations.push(VariationSetting::new(*b"wdth", stretch.percent()));
    }
    if !has(&variations, b"ital") && style == FontStyle::Italic {
        variations.push(VariationSetting::new(*b"ital", 1.0));
    }
    if !has(&variations, b"slnt") && style == FontStyle::Oblique {
        variations.push(VariationSetting::new(*b"slnt", -12.0));
    }
    let mut families = walk
        .find(index, "font-family")
        .and_then(spec::parse_families)
        .unwrap_or_default();
    if families.is_empty() {
        families.push(NamedFamily::Name(
            default_family.unwrap_or(DEFAULT_FONT_FAMILY).to_owned(),
        ));
    }
    FontSpec {
        families,
        style,
        stretch,
        weight: weight.round() as u16,
        variations,
    }
}

pub(super) fn shifts_of(walk: &Walk, index: usize) -> Vec<Shift> {
    let mut shifts = Vec::new();
    let mut at = Some(index);
    while let Some(i) = at {
        let Some(frame) = &walk.frames[i] else { break };
        if i == 0 {
            break;
        }
        if let Some(value) = frame.props.get("baseline-shift") {
            shifts.push(match length_of(value) {
                Some(len) if len.unit == LengthUnit::Percent => {
                    Shift::Number(frame.scope.style.font_size as f32 * len.number as f32 / 100.0)
                }
                Some(len) => Shift::Number(frame.scope.units().resolve(len, Axis::Diagonal) as f32),
                None => match value {
                    "sub" => Shift::Subscript,
                    "super" => Shift::Superscript,
                    _ => Shift::Baseline,
                },
            });
        }
        at = walk.tree.entries[i].parent;
    }
    if shifts.iter().all(|s| *s == Shift::Baseline) {
        shifts.clear();
    }
    shifts
}

pub(super) fn has_line(props: &Props, line: Line) -> bool {
    props
        .get("text-decoration-line")
        .or_else(|| props.get("text-decoration"))
        .is_some_and(|v| v.split(' ').any(|word| word == line.keyword()))
}
