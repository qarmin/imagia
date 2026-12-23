//! Writes a parsed document back as XML text with some attributes replaced.

use core::fmt::Write;
use std::collections::HashMap;

use roxmltree::{Node, NodeId, NodeType};

const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const STYLE: &str = "style";

/// What replaces the attributes of one element: plain attributes and CSS declarations appended to `style`.
#[derive(Default)]
pub(in crate::codecs::svg) struct Changes {
    pub attributes: Vec<(String, String)>,
    pub style: Vec<(String, String)>,
}

pub(in crate::codecs::svg) fn write(root: Node, changes: &HashMap<NodeId, Changes>) -> String {
    let mut out = String::new();
    // a stack of its own: a document may nest deeper than the thread's stack allows
    let mut open = vec![(open_tag(root, changes, &mut out), root.first_child())];
    while let Some((name, next)) = open.last_mut() {
        let Some(child) = *next else {
            let _ = write!(out, "</{name}>");
            open.pop();
            continue;
        };
        *next = child.next_sibling();
        match child.node_type() {
            NodeType::Element => open.push((open_tag(child, changes, &mut out), child.first_child())),
            NodeType::Text => escape(child.text().unwrap_or_default(), &mut out),
            _ => {}
        }
    }
    out
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn prefixed(node: Node, namespace: Option<&str>, local: &str) -> String {
    match namespace {
        Some(XML_NAMESPACE) => format!("xml:{local}"),
        Some(uri) => match node.lookup_prefix(uri) {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}:{local}"),
            _ => local.to_owned(),
        },
        None => local.to_owned(),
    }
}

/// Writes the start tag of `node` and returns its name.
fn open_tag(node: Node, changes: &HashMap<NodeId, Changes>, out: &mut String) -> String {
    let tag = node.tag_name();
    let name = prefixed(node, tag.namespace(), tag.name());
    let _ = write!(out, "<{name}");
    let parent = node.parent_element();
    for ns in node.namespaces() {
        let inherited = parent.is_some_and(|p| p.namespaces().any(|q| q.name() == ns.name() && q.uri() == ns.uri()));
        if inherited {
            continue;
        }
        match ns.name() {
            Some(prefix) => {
                let _ = write!(out, " xmlns:{prefix}=\"");
            }
            None => out.push_str(" xmlns=\""),
        }
        escape(ns.uri(), out);
        out.push('"');
    }
    let own = changes.get(&node.id());
    for attribute in node.attributes() {
        let attr_name = prefixed(node, attribute.namespace(), attribute.name());
        let replaced = own.is_some_and(|c| {
            attribute.namespace().is_none() && c.attributes.iter().any(|(n, _)| n == attribute.name())
        });
        if replaced {
            continue;
        }
        let mut value = attribute.value().to_owned();
        if attribute.namespace().is_none()
            && attribute.name() == STYLE
            && let Some(c) = own
        {
            append_style(&mut value, &c.style);
        }
        let _ = write!(out, " {attr_name}=\"");
        escape(&value, out);
        out.push('"');
    }
    if let Some(c) = own {
        for (n, v) in &c.attributes {
            let _ = write!(out, " {n}=\"");
            escape(v, out);
            out.push('"');
        }
        if !c.style.is_empty() && node.attribute(STYLE).is_none() {
            let mut value = String::new();
            append_style(&mut value, &c.style);
            let _ = write!(out, " {STYLE}=\"");
            escape(&value, out);
            out.push('"');
        }
    }
    out.push('>');
    name
}

fn append_style(value: &mut String, declarations: &[(String, String)]) {
    for (name, v) in declarations {
        if !value.trim().is_empty() && !value.trim_end().ends_with(';') {
            value.push(';');
        }
        let _ = write!(value, "{name}:{v}");
    }
}
