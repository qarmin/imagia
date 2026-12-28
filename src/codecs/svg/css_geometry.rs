//! Geometry as CSS properties (`r`, `cx`, `width`, `d` and the like, SVG 2): the value a style sheet, a `style` attribute or a CSS animation gives wins over the attribute, so the document is written back with the attribute replaced before it is built.

use roxmltree::{Document, NodeId};

use super::{
    DecodeOptions,
    build::in_svg_namespace,
    css::DeclarationTokenizer,
    props,
    smil::xml::{self, Changes},
};
use crate::collections::HashMap;

const PATH_FUNCTION: &str = "path(";
const NONE: &str = "none";

const SIZE_AND_POSITION: &[&str] = &["x", "y", "width", "height"];
const ROUND_RECT: &[&str] = &["x", "y", "width", "height", "rx", "ry"];
const CIRCLE: &[&str] = &["cx", "cy", "r"];
const ELLIPSE: &[&str] = &["cx", "cy", "rx", "ry"];
const PATH_DATA: &str = "d";
const PATH: &[&str] = &[PATH_DATA];

pub(super) const PROPERTIES: [&str; 10] = ["x", "y", "width", "height", "cx", "cy", "r", "rx", "ry", "d"];

fn properties_of(tag: &str) -> &'static [&'static str] {
    match tag {
        "rect" => ROUND_RECT,
        "circle" => CIRCLE,
        "ellipse" => ELLIPSE,
        "path" => PATH,
        "image" | "svg" | "use" => SIZE_AND_POSITION,
        _ => &[],
    }
}

/// Whether a geometry property is only an attribute on elements called `tag` (`x` of `text`, `r` of a gradient).
pub(super) fn is_attribute_only(tag: &str, property: &str) -> bool {
    PROPERTIES.contains(&property) && !properties_of(tag).contains(&property)
}

/// A value of the attribute as CSS writes it.
pub(super) fn css_value(property: &str, value: String) -> String {
    if property == PATH_DATA && !value.starts_with(PATH_FUNCTION) {
        format!("{PATH_FUNCTION}\"{value}\")")
    } else {
        value
    }
}

fn names_geometry(sheet: &super::css::StyleSheet, doc: &Document) -> bool {
    let declared = |name: &str| PROPERTIES.contains(&name);
    sheet
        .rules
        .iter()
        .any(|r| r.declarations.iter().any(|d| declared(d.name)))
        || sheet
            .keyframes
            .iter()
            .any(|k| k.frames.iter().any(|(_, ds)| ds.iter().any(|d| declared(d.name))))
        || doc.descendants().any(|n| {
            n.attribute("style")
                .is_some_and(|style| DeclarationTokenizer::from(style).any(|d| declared(d.name)))
        })
}

fn attribute_value(property: &str, value: &str) -> Option<String> {
    if property != PATH_DATA {
        return Some(value.to_owned());
    }
    let inner = value.strip_prefix(PATH_FUNCTION)?.strip_suffix(')')?;
    Some(inner.trim().trim_matches(['"', '\'']).to_owned())
}

/// The document as text with the geometry attributes the CSS changes, `None` when it changes none.
pub(super) fn rewritten(doc: &Document, options: &DecodeOptions) -> Option<String> {
    let root = doc.root_element();
    let mut sheet = props::parse_stylesheets(root);
    if let Some(css) = &options.svg_metrics.options.stylesheet {
        sheet.parse_more(css);
    }
    if !names_geometry(&sheet, doc) {
        return None;
    }
    let mut changes: HashMap<NodeId, Changes> = HashMap::new();
    for node in doc.descendants().filter(roxmltree::Node::is_element) {
        if !in_svg_namespace(node.tag_name().namespace()) {
            continue;
        }
        let names = properties_of(node.tag_name().name());
        if names.is_empty() {
            continue;
        }
        let collected = props::collect(node, &sheet, options.svg_metrics.time);
        for name in names {
            let Some(value) = collected
                .get(name)
                .filter(|v| *v != NONE)
                .and_then(|v| attribute_value(name, v))
            else {
                continue;
            };
            if node.attribute(*name) != Some(value.as_str()) {
                changes
                    .entry(node.id())
                    .or_default()
                    .attributes
                    .push(((*name).to_owned(), value));
            }
        }
    }
    (!changes.is_empty()).then(|| xml::write(root, &changes))
}
