//! The value an animation starts from when it names none: the one the element has without it.

use roxmltree::Node;

use super::{
    css::StyleSheet,
    props::{self, is_presentation},
};

const INHERITED: &[&str] = &[
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "color",
    "font-size",
    "letter-spacing",
    "word-spacing",
];

fn initial(name: &str) -> Option<&'static str> {
    Some(match name {
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" | "stroke-width" => "1",
        "stroke-miterlimit" => "4",
        "fill" | "color" | "stop-color" | "flood-color" => "black",
        "lighting-color" => "white",
        "transform" | "translate" | "rotate" | "scale" => "none",
        "stroke-dashoffset" | "letter-spacing" | "word-spacing" | "offset-distance" | "x" | "y" | "cx" | "cy" | "r"
        | "x1" | "y1" | "y2" | "dx" | "dy" => "0",
        _ => return None,
    })
}

/// The value of `name` that comes from the parents of `node`, or the initial one.
pub(super) fn inherited_or_initial(node: Node<'_, '_>, sheet: &StyleSheet<'_>, name: &str) -> Option<String> {
    INHERITED
        .contains(&name)
        .then(|| {
            node.ancestors()
                .skip(1)
                .filter(Node::is_element)
                .find_map(|parent| own(parent, sheet, name))
        })
        .flatten()
        .or_else(|| initial(name).map(str::to_owned))
}

fn own(node: Node<'_, '_>, sheet: &StyleSheet<'_>, name: &str) -> Option<String> {
    if is_presentation(name) {
        props::collect(node, sheet, None).get(name).map(str::to_owned)
    } else {
        node.attribute(name).map(str::to_owned)
    }
}

/// The value of `name` on `node` before any animation.
pub(super) fn underlying(node: Node<'_, '_>, sheet: &StyleSheet<'_>, name: &str) -> Option<String> {
    own(node, sheet, name).or_else(|| inherited_or_initial(node, sheet, name))
}
