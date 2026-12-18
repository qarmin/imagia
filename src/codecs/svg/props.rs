//! Presentation properties of an element: attributes, `<style>` rules and the `style` attribute merged.

use std::collections::HashMap;

use roxmltree::Node;

use super::{
    build::in_svg_namespace,
    css::{AttributeCase, AttributeOperator, DeclarationTokenizer, Element, PseudoClass, StyleSheet},
    css_media, font_shorthand,
};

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
    "vector-effect",
    "overflow",
    "transform",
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
    "font-variation-settings",
    "font-variant-numeric",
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
    "mix-blend-mode",
    "isolation",
    "font-variant-numeric",
    "font-feature-settings",
    "font-kerning",
    "mask-mode",
];
/// The CSS shorthand that sets all marker properties; as an attribute it is ignored.
const MARKER_SHORTHAND: &str = "marker";
const FONT_SHORTHAND: &str = "font";
const FONT_KERNING_AUTO: &str = "auto";
const FONT_NORMAL: &str = "normal";
const MARKER_PROPERTIES: [&str; 3] = ["marker-start", "marker-mid", "marker-end"];

pub(super) struct Props<'a>(HashMap<&'static str, &'a str>);

impl<'a> Props<'a> {
    pub(super) fn get(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).map(|v| v.trim())
    }
}

#[derive(Clone, Copy)]
struct XmlElement<'a>(Node<'a, 'a>);

impl XmlElement<'_> {
    fn next_sibling_element(&self) -> Option<Self> {
        self.0.next_siblings().skip(1).find(Node::is_element).map(Self)
    }
}

impl Element for XmlElement<'_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Self)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_siblings().skip(1).find(Node::is_element).map(Self)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>, case: AttributeCase) -> bool {
        self.0.attribute(local_name).is_some_and(|v| operator.matches(v, case))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        match class {
            PseudoClass::FirstChild => self.prev_sibling_element().is_none(),
            PseudoClass::LastChild => self.next_sibling_element().is_none(),
            PseudoClass::OnlyChild => self.prev_sibling_element().is_none() && self.next_sibling_element().is_none(),
            PseudoClass::Empty => self
                .0
                .children()
                .all(|c| c.is_comment() || c.is_text() && c.text().is_some_and(str::is_empty)),
            PseudoClass::Root => self.0.parent_element().is_none(),
            PseudoClass::NthChild(nth) => nth.matches(self.0.prev_siblings().filter(Node::is_element).count() as i64),
            PseudoClass::NthLastChild(nth) => {
                nth.matches(self.0.next_siblings().filter(Node::is_element).count() as i64)
            }
            PseudoClass::NthOfType(nth) => nth.matches(self.same_type_siblings(self.0.prev_siblings())),
            PseudoClass::NthLastOfType(nth) => nth.matches(self.same_type_siblings(self.0.next_siblings())),
            PseudoClass::OnlyOfType => {
                self.same_type_siblings(self.0.prev_siblings()) == 1
                    && self.same_type_siblings(self.0.next_siblings()) == 1
            }
            _ => false,
        }
    }
}

impl XmlElement<'_> {
    /// Elements of the same name among `siblings` (which include the node itself), counted as 1-based position.
    fn same_type_siblings<'n>(&self, siblings: impl Iterator<Item = Node<'n, 'n>>) -> i64 {
        siblings
            .filter(|n| n.is_element() && n.tag_name() == self.0.tag_name())
            .count() as i64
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
        for text in node.children().filter_map(|c| c.text()) {
            for part in css_media::applicable(text) {
                sheet.parse_more(part);
            }
        }
    }
    sheet
}

fn insert_declaration<'a>(map: &mut HashMap<&'static str, &'a str>, name: &str, value: &'a str) {
    if name == MARKER_SHORTHAND {
        for property in MARKER_PROPERTIES {
            insert(map, property, value);
        }
    } else if name == FONT_SHORTHAND {
        if let Some(font) = font_shorthand::parse(value) {
            for (property, value) in [
                ("font-style", font.style),
                ("font-variant", font.variant),
                ("font-weight", font.weight),
                ("font-stretch", font.stretch),
                ("font-kerning", FONT_KERNING_AUTO),
                ("font-variant-numeric", FONT_NORMAL),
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

fn insert<'a>(map: &mut HashMap<&'static str, &'a str>, name: &str, value: &'a str) {
    if let Some(key) = PRESENTATION.iter().find(|p| **p == name) {
        map.insert(key, value);
    }
}

pub(super) fn collect<'a>(node: Node<'a, 'a>, sheet: &StyleSheet<'a>) -> Props<'a> {
    let mut map = HashMap::new();
    for attribute in node
        .attributes()
        .filter(|a| a.namespace().is_none() && !CSS_ONLY.contains(&a.name()))
    {
        insert(&mut map, attribute.name(), attribute.value());
    }
    let element = XmlElement(node);
    let matching = || sheet.rules.iter().filter(|rule| rule.selector.matches(&element));
    for important in [false, true] {
        for rule in matching() {
            for declaration in rule.declarations.iter().filter(|d| d.important == important) {
                insert_declaration(&mut map, declaration.name, declaration.value);
            }
        }
        if !important && let Some(style) = node.attribute("style") {
            for declaration in DeclarationTokenizer::from(style) {
                insert_declaration(&mut map, declaration.name, declaration.value);
            }
        }
    }
    Props(map)
}
