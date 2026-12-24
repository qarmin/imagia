//! Presentation properties of an element: attributes, `<style>` rules and the `style` attribute merged.

use alloc::borrow::Cow;
use core::cell::Cell;
use std::collections::HashMap;

use roxmltree::Node;

use super::{
    build::in_svg_namespace,
    css::{DeclarationTokenizer, StyleSheet},
    css_media, css_var,
    css_words::split_words,
    font_shorthand,
    xml_element::XmlElement,
};

const NONE: &str = "none";

/// The properties that can come from CSS; everything else is read from attributes only.
const PRESENTATION: &[&str] = &[
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "display",
    "visibility",
    "image-rendering",
    "color",
    "font-size",
    "clip-path",
    "clip-rule",
    "mask",
    "color-interpolation",
    "marker-start",
    "marker-mid",
    "marker-end",
    "mask-type",
    "mask-mode",
    "mix-blend-mode",
    "isolation",
    "stop-color",
    "stop-opacity",
    "shape-rendering",
    "paint-order",
    "pointer-events",
    "animation",
    "animation-name",
    "animation-duration",
    "animation-delay",
    "animation-iteration-count",
    "animation-direction",
    "animation-fill-mode",
    "animation-play-state",
    "animation-timing-function",
    "vector-effect",
    "overflow",
    "x",
    "y",
    "width",
    "height",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "d",
    "transform",
    "translate",
    "rotate",
    "scale",
    "offset-path",
    "offset-distance",
    "offset-rotate",
    "transform-origin",
    "transform-box",
    "background-color",
    "filter",
    "color-interpolation-filters",
    "flood-color",
    "flood-opacity",
    "lighting-color",
    "font-family",
    "font-style",
    "font-weight",
    "font-stretch",
    "font-variant",
    "font-variant-caps",
    "text-transform",
    "text-decoration-line",
    "text-decoration-style",
    "text-decoration-thickness",
    "text-underline-offset",
    "white-space",
    "font-variation-settings",
    "font-variant-numeric",
    "font-variant-ligatures",
    "font-variant-east-asian",
    "font-variant-position",
    "font-feature-settings",
    "font-kerning",
    "mask-mode",
    "font-optical-sizing",
    "kerning",
    "text-anchor",
    "text-decoration",
    "letter-spacing",
    "word-spacing",
    "baseline-shift",
    "dominant-baseline",
    "alignment-baseline",
    "writing-mode",
    "direction",
    "unicode-bidi",
    "text-rendering",
];

/// Properties of SVG 2 that exist only in CSS: as presentation attributes they are ignored.
const CSS_ONLY: &[&str] = &[
    "animation",
    "animation-name",
    "animation-duration",
    "animation-delay",
    "animation-iteration-count",
    "animation-direction",
    "animation-fill-mode",
    "animation-play-state",
    "animation-timing-function",
    "mix-blend-mode",
    "isolation",
    "font-variant-numeric",
    "font-variant-ligatures",
    "font-variant-east-asian",
    "font-variant-position",
    "font-variant-caps",
    "text-transform",
    "font-feature-settings",
    "font-kerning",
    "mask-mode",
    "text-decoration-line",
    "text-decoration-style",
    "text-decoration-thickness",
    "text-underline-offset",
    "white-space",
    "translate",
    "rotate",
    "scale",
    "offset-path",
    "offset-distance",
    "offset-rotate",
];
/// The CSS shorthand that sets all marker properties; as an attribute it is ignored.
const MARKER_SHORTHAND: &str = "marker";
const FONT_SHORTHAND: &str = "font";
const TEXT_DECORATION_SHORTHAND: &str = "text-decoration";
const FONT_KERNING_AUTO: &str = "auto";
const FONT_NORMAL: &str = "normal";
const MARKER_PROPERTIES: [&str; 3] = ["marker-start", "marker-mid", "marker-end"];

pub(super) fn is_presentation(name: &str) -> bool {
    PRESENTATION.contains(&name)
}

/// Whether CSS can set the property, so an animation of it has to go through the `style` attribute to beat style sheets.
pub(super) fn is_style_property(name: &str) -> bool {
    name != "transform" && PRESENTATION.contains(&name)
}

pub(super) struct Props<'a>(HashMap<&'static str, Cow<'a, str>>);

impl Props<'_> {
    /// See [`super::css_animation::end_time`].
    pub(super) fn animation_end(&self, sheet: &StyleSheet<'_>) -> Option<f64> {
        super::css_animation::end_time(&self.0, sheet)
    }

    pub(super) fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(|v| v.trim())
    }
}

pub(super) fn parse_stylesheets<'a>(root: Node<'a, 'a>) -> StyleSheet<'a> {
    const CSS_TYPE: &str = "text/css";
    let mut sheet = StyleSheet::new();
    for node in root.descendants().filter(Node::is_element) {
        let tag = node.tag_name();
        if tag.name() != "style" || !in_svg_namespace(tag.namespace()) {
            continue;
        }
        if node
            .attribute("type")
            .is_some_and(|t| !t.is_empty() && !t.eq_ignore_ascii_case(CSS_TYPE))
        {
            continue;
        }
        if node
            .attribute("media")
            .is_some_and(|query| !css_media::query_matches(query))
        {
            continue;
        }
        for text in node.children().filter_map(|c| c.text()) {
            for part in css_media::applicable(text) {
                sheet.parse_more(part);
            }
        }
    }
    sheet
}

fn insert_declaration<'a>(map: &mut HashMap<&'static str, Cow<'a, str>>, name: &str, value: &'a str) {
    if name == MARKER_SHORTHAND {
        for property in MARKER_PROPERTIES {
            insert(map, property, value);
        }
    } else if name == TEXT_DECORATION_SHORTHAND {
        map.remove("text-decoration-line");
        map.remove("text-decoration-style");
        insert(map, name, value);
    } else if name == FONT_SHORTHAND {
        if let Some(font) = font_shorthand::parse(value) {
            for (property, value) in [
                ("font-style", font.style),
                ("font-variant", font.variant),
                ("font-weight", font.weight),
                ("font-stretch", font.stretch),
                ("font-kerning", FONT_KERNING_AUTO),
                ("font-variant-numeric", FONT_NORMAL),
                ("font-variant-ligatures", FONT_NORMAL),
                ("font-variant-east-asian", FONT_NORMAL),
                ("font-variant-position", FONT_NORMAL),
                ("font-feature-settings", FONT_NORMAL),
                ("font-size", font.size),
                ("font-family", font.family),
            ] {
                insert(map, property, value);
            }
        }
    } else {
        insert(map, name, value);
    }
}

fn insert<'a>(map: &mut HashMap<&'static str, Cow<'a, str>>, name: &str, value: &'a str) {
    if let Some(key) = PRESENTATION.iter().find(|p| **p == name) {
        map.insert(key, Cow::Borrowed(value));
    }
}

/// Declarations that apply to `node` in cascade order (a later one wins): rules, then `style`; then the `!important` ones of both.
fn cascade<'a>(node: Node<'a, 'a>, sheet: &StyleSheet<'a>, mut apply: impl FnMut(&'a str, &'a str)) {
    let element = XmlElement {
        node,
        cache: &sheet.siblings,
    };
    for important in [false, true] {
        for rule in sheet.rules.iter().filter(|rule| rule.selector.matches(&element)) {
            for declaration in rule.declarations.iter().filter(|d| d.important == important) {
                apply(declaration.name, declaration.value);
            }
        }
        if let Some(style) = node.attribute("style") {
            for declaration in DeclarationTokenizer::from(style).filter(|d| d.important == important) {
                apply(declaration.name, declaration.value);
            }
        }
    }
}

/// The inherited value of the custom property `name` as seen from `node`, its references resolved where it is declared.
fn custom_property(
    node: Node<'_, '_>,
    sheet: &StyleSheet<'_>,
    name: &str,
    depth: u32,
    lookups_left: &Cell<u32>,
) -> Option<String> {
    if depth > css_var::MAX_DEPTH {
        return None;
    }
    lookups_left.set(lookups_left.get().checked_sub(1)?);
    let (owner, raw) = node.ancestors().filter(Node::is_element).find_map(|ancestor| {
        let mut found = None;
        cascade(ancestor, sheet, |declared, value| {
            if declared == name {
                found = Some(value);
            }
        });
        found.map(|value| (ancestor, value))
    })?;
    css_var::substitute(raw, &|inner| {
        custom_property(owner, sheet, inner, depth + 1, lookups_left)
    })
}

fn resolve_references(node: Node<'_, '_>, sheet: &StyleSheet<'_>, map: &mut HashMap<&'static str, Cow<'_, str>>) {
    let lookups_left = Cell::new(css_var::MAX_LOOKUPS);
    let lookup = |name: &str| custom_property(node, sheet, name, 0, &lookups_left);
    map.retain(|_, value| {
        if !css_var::contains_reference(value) {
            return true;
        }
        match css_var::substitute(value, &lookup) {
            Some(resolved) => {
                *value = Cow::Owned(resolved);
                true
            }
            None => false,
        }
    });
}

fn fold_math(map: &mut HashMap<&'static str, Cow<'_, str>>) {
    for value in map.values_mut() {
        if let Some(folded) = super::css_calc::fold(value) {
            *value = Cow::Owned(folded);
        }
    }
}

/// The value of a property in a map of properties being built.
pub(super) fn current<'m>(map: &'m HashMap<&'static str, Cow<'_, str>>, name: &str) -> Option<&'m str> {
    map.get(name).map(AsRef::as_ref)
}

/// Sets a presentation property; others are ignored.
pub(super) fn set(map: &mut HashMap<&'static str, Cow<'_, str>>, name: &str, value: String) {
    if let Some(key) = PRESENTATION.iter().find(|p| **p == name) {
        map.insert(key, Cow::Owned(value));
    }
}

pub(super) fn collect<'a>(node: Node<'a, 'a>, sheet: &StyleSheet<'a>, time: Option<f64>) -> Props<'a> {
    let mut map = HashMap::new();
    for attribute in node
        .attributes()
        .filter(|a| a.namespace().is_none() && !CSS_ONLY.contains(&a.name()))
    {
        insert(&mut map, attribute.name(), attribute.value());
    }
    cascade(node, sheet, |name, value| {
        if !css_var::is_custom_property(name) {
            insert_declaration(&mut map, name, value);
        }
    });
    resolve_references(node, sheet, &mut map);
    fold_math(&mut map);
    if let Some(time) = time {
        super::css_animation::apply(&mut map, node, sheet, time);
    }
    compose_individual_transforms(&mut map);
    Props(map)
}

/// CSS `translate`, `rotate`, `scale` and the motion path (`offset-*`) apply before `transform`, in that order.
fn compose_individual_transforms(map: &mut HashMap<&'static str, Cow<'_, str>>) {
    let translate = map.remove("translate").and_then(|v| individual("translate", &v));
    let rotate = map.remove("rotate").and_then(|v| individual_rotate(&v));
    let scale = map.remove("scale").and_then(|v| individual("scale", &v));
    let offset = map.remove("offset-path").and_then(|path| {
        let distance = map.remove("offset-distance");
        let turn = map.remove("offset-rotate");
        super::smil::motion::css_offset(&path, distance.as_deref(), turn.as_deref())
    });
    let parts: Vec<String> = [translate, rotate, scale, offset].into_iter().flatten().collect();
    if parts.is_empty() {
        return;
    }
    let mut composed = parts.join(" ");
    if let Some(transform) = map.get("transform") {
        composed.push(' ');
        composed.push_str(transform);
    }
    map.insert("transform", Cow::Owned(composed));
}

/// `translate` or `scale` as a transform function; the third dimension has no effect on a flat picture.
fn individual(function: &str, value: &str) -> Option<String> {
    let words = split_words(value);
    if words == [NONE] || !words.iter().all(|w| is_plain_word(w)) {
        return None;
    }
    let flat = words
        .get(..words.len().min(2))
        .filter(|_| (1..=3).contains(&words.len()))?;
    Some(format!("{function}({})", flat.join(" ")))
}

/// `rotate` in the plane of the picture: an angle alone, with the axis `z` or with a vector along it.
fn individual_rotate(value: &str) -> Option<String> {
    let words = split_words(value);
    let (angle, axis) = match words.as_slice() {
        [angle] | [angle, "z"] | ["z", angle] => (*angle, 1.0),
        [x, y, z, angle] | [angle, x, y, z] if [x, y, z].iter().all(|w| w.parse::<f64>().is_ok()) => {
            let parsed = |w: &str| w.parse::<f64>().ok();
            if parsed(x)? != 0.0 || parsed(y)? != 0.0 {
                return None;
            }
            (*angle, parsed(z)?)
        }
        _ => return None,
    };
    if angle == NONE || axis == 0.0 || !is_plain_word(angle) {
        return None;
    }
    let sign = if axis < 0.0 { "scale(-1 1) " } else { "" };
    let back = if axis < 0.0 { " scale(-1 1)" } else { "" };
    Some(format!("{sign}rotate({angle}){back}"))
}

/// A word that stays one argument inside a transform function.
fn is_plain_word(word: &str) -> bool {
    super::css_calc::is_function(word) || !word.contains(['(', ')', ',', ';'])
}
