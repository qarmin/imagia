//! The text content of a `text` element as a tree of `tspan` and `textPath` elements and text nodes, with the white space
//! of `xml:space` processed the way browsers (and resvg) do.

use roxmltree::Node;

use crate::codecs::svg::build::{href, in_svg_namespace};

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Space {
    Default,
    Preserve,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ElementKind {
    Text,
    Tspan,
    TextPath,
}

pub(super) enum Content<'a> {
    Element { kind: ElementKind, node: Node<'a, 'a> },
    Text(String),
}

pub(super) struct Entry<'a> {
    pub content: Content<'a>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    space: Option<Space>,
}

pub(super) struct TextTree<'a> {
    pub entries: Vec<Entry<'a>>,
}

/// `white-space` (CSS only) wins over `xml:space`; `pre-line` and the wrapping values keep the default.
fn space_of(node: Node, white_space: &impl Fn(Node) -> Option<String>) -> Option<Space> {
    let from_css = white_space(node).map(|v| match v.trim() {
        "pre" | "pre-wrap" | "break-spaces" => Space::Preserve,
        _ => Space::Default,
    });
    from_css.or_else(|| {
        node.attribute((XML_NS, "space")).map(|v| match v {
            "preserve" => Space::Preserve,
            _ => Space::Default,
        })
    })
}

/// Tabs and line breaks become spaces; runs of spaces collapse unless the white space is preserved.
fn collapse(text: &str, space: Space) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous = None;
    for c in text.chars() {
        let c = if matches!(c, '\r' | '\n' | '\t') { ' ' } else { c };
        if space == Space::Default && c == ' ' && previous == Some(' ') {
            continue;
        }
        previous = Some(c);
        out.push(c);
    }
    out
}

fn svg_element<'a>(node: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    (node.is_element() && in_svg_namespace(node.tag_name().namespace())).then_some(node)
}

impl<'a> TextTree<'a> {
    pub(super) fn new(
        text: Node<'a, 'a>,
        ids: &impl Fn(&str) -> Option<Node<'a, 'a>>,
        white_space: &impl Fn(Node) -> Option<String>,
    ) -> Self {
        let space = text
            .ancestors()
            .find_map(|n| space_of(n, white_space))
            .unwrap_or(Space::Default);
        let mut tree = Self {
            entries: vec![Entry {
                content: Content::Element {
                    kind: ElementKind::Text,
                    node: text,
                },
                parent: None,
                children: Vec::new(),
                space: space_of(text, white_space),
            }],
        };
        tree.fill(0, text, space, ids, white_space);
        tree.trim(space);
        tree
    }

    fn push(&mut self, parent: usize, content: Content<'a>, space: Option<Space>) -> usize {
        let index = self.entries.len();
        self.entries.push(Entry {
            content,
            parent: Some(parent),
            children: Vec::new(),
            space,
        });
        self.entries[parent].children.push(index);
        index
    }

    fn fill(
        &mut self,
        parent: usize,
        source: Node<'a, 'a>,
        space: Space,
        ids: &impl Fn(&str) -> Option<Node<'a, 'a>>,
        white_space: &impl Fn(Node) -> Option<String>,
    ) {
        for child in source.children() {
            if child.is_text() {
                let text = collapse(child.text().unwrap_or(""), space);
                self.push(parent, Content::Text(text), None);
                continue;
            }
            let Some(child) = svg_element(child) else { continue };
            let (kind, is_tref) = match child.tag_name().name() {
                "tspan" | "a" => (ElementKind::Tspan, false),
                "tref" => (ElementKind::Tspan, true),
                "textPath" if source.tag_name().name() == "text" => (ElementKind::TextPath, false),
                _ => continue,
            };
            let own = space_of(child, white_space);
            let index = self.push(parent, Content::Element { kind, node: child }, own);
            let space = own.unwrap_or(space);
            if is_tref {
                if let Some(text) = tref_text(child, ids) {
                    self.push(index, Content::Text(collapse(&text, space)), None);
                }
            } else {
                self.fill(index, child, space, ids, white_space);
            }
        }
    }

    fn text_of(&self, index: usize) -> &str {
        match &self.entries[index].content {
            Content::Text(text) => text,
            Content::Element { .. } => "",
        }
    }

    fn text_mut(&mut self, index: usize) -> &mut String {
        match &mut self.entries[index].content {
            Content::Text(text) => text,
            Content::Element { .. } => unreachable!("only text entries are trimmed"),
        }
    }

    fn collect_texts(&self, parent: usize, depth: usize, out: &mut Vec<(usize, usize)>) {
        for &child in &self.entries[parent].children {
            match self.entries[child].content {
                Content::Text(_) => out.push((child, depth)),
                Content::Element { .. } => self.collect_texts(child, depth + 1, out),
            }
        }
    }

    /// The `xml:space` of the element that holds a text node, falling back to that of the `text` element.
    fn space_of_parent(&self, text: usize, default: Space) -> Space {
        let parent = self.entries[text].parent.unwrap_or(0);
        self.entries[parent].space.unwrap_or(default)
    }

    /// Drops the spaces that two neighbouring text nodes would double and those at the ends of the text.
    fn trim(&mut self, default: Space) {
        let mut texts = Vec::new();
        self.collect_texts(0, 0, &mut texts);
        match texts.len() {
            0 => {}
            1 => self.trim_single(texts[0].0, default),
            _ => self.trim_pairs(&texts, default),
        }
    }

    fn trim_single(&mut self, index: usize, default: Space) {
        if default != Space::Default {
            return;
        }
        let text = self.text_mut(index);
        if text == " " {
            text.clear();
            return;
        }
        if text.starts_with(' ') {
            text.remove(0);
        }
        if text.ends_with(' ') {
            text.pop();
        }
    }

    fn trim_pairs(&mut self, texts: &[(usize, usize)], default: Space) {
        let last_pair = texts.len() - 2;
        let mut last_non_empty: Option<usize> = None;
        for i in 0..texts.len() - 1 {
            let (mut first, depth1) = texts[i];
            let (second, depth2) = texts[i + 1];
            if self.text_of(first).is_empty()
                && let Some(n) = last_non_empty
            {
                first = n;
            }
            let space1 = self.space_of_parent(first, default);
            let space2 = self.space_of_parent(second, default);
            let first_start = self.text_of(first).bytes().next();
            let first_end = self.text_of(first).bytes().next_back();
            let second_start = self.text_of(second).bytes().next();
            let second_end = self.text_of(second).bytes().next_back();
            const SPACE: Option<u8> = Some(b' ');

            if depth1 < depth2 {
                if second_start == SPACE && space2 == Space::Default {
                    self.text_mut(second).remove(0);
                }
            } else if first_end == SPACE && first_end == second_start {
                if space1 == Space::Default && space2 == Space::Default {
                    self.text_mut(first).pop();
                } else if space1 == Space::Preserve && space2 == Space::Default {
                    self.text_mut(second).remove(0);
                }
            }

            if i == 0 && first_start == SPACE && space1 == Space::Default && !self.text_of(first).is_empty() {
                self.text_mut(first).remove(0);
            } else if i == last_pair
                && second_end == SPACE
                && !self.text_of(second).is_empty()
                && space2 == Space::Default
            {
                self.text_mut(second).pop();
            }

            if i == last_pair
                && first_end == SPACE
                && !self.text_of(first).is_empty()
                && self.text_of(second).is_empty()
                && self.text_of(first).ends_with(' ')
            {
                self.text_mut(first).pop();
            }

            if !self.text_of(first).trim().is_empty() {
                last_non_empty = Some(first);
            }
        }
    }

    /// The number of characters (code points) under an entry.
    pub(super) fn char_count(&self, index: usize) -> usize {
        match &self.entries[index].content {
            Content::Text(text) => text.chars().count(),
            Content::Element { .. } => self.entries[index].children.iter().map(|c| self.char_count(*c)).sum(),
        }
    }
}

const KNOWN_ELEMENTS: &[&str] = &[
    "a",
    "circle",
    "clipPath",
    "defs",
    "ellipse",
    "filter",
    "g",
    "image",
    "line",
    "linearGradient",
    "marker",
    "mask",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "style",
    "svg",
    "switch",
    "symbol",
    "text",
    "textPath",
    "tref",
    "tspan",
    "use",
];

fn is_known_element(node: Node) -> bool {
    let tag = node.tag_name();
    in_svg_namespace(tag.namespace()) && (KNOWN_ELEMENTS.contains(&tag.name()) || tag.name().starts_with("fe"))
}

fn tref_text<'a>(node: Node<'a, 'a>, ids: &impl Fn(&str) -> Option<Node<'a, 'a>>) -> Option<String> {
    let target = ids(href(node)?)?;
    if !is_known_element(target) {
        return None;
    }
    let text: String = target
        .descendants()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect();
    (!text.is_empty()).then_some(text)
}
