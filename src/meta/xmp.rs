//! XMP packets: a tolerant scanner over the XML (no full RDF model) that lists the simple properties and the arrays of
//! the `rdf:Description` elements and, with the `metadata` feature, sets and removes them in the text. Everything else in
//! the packet stays as it is, byte for byte.
#![allow(
    clippy::string_slice,
    reason = "every index sits at an ASCII delimiter or at the end of the text"
)]
#![cfg_attr(not(feature = "metadata"), allow(dead_code, reason = "used by the editing code"))]
use core::ops::Range;

#[cfg(feature = "metadata")]
mod edit;

use crate::{Error, Result, prelude::*};

const CODEC: &str = "xmp";
const RDF: &str = "rdf:RDF";
const DESCRIPTION: &str = "rdf:Description";
const RESOURCE: &str = "rdf:resource";

/// The value of an XMP property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmpValue {
    Simple(String),
    /// The items of an `rdf:Bag`, `rdf:Seq` or `rdf:Alt`.
    List(Vec<String>),
    /// A structure or any other nested markup, as the XML between the property's tags.
    Struct(String),
}

impl XmpValue {
    /// The text of a simple value or the first item of a list.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Simple(s) => Some(s),
            Self::List(items) => items.first().map(String::as_str),
            Self::Struct(_) => None,
        }
    }
}

impl From<&str> for XmpValue {
    fn from(s: &str) -> Self {
        Self::Simple(s.to_owned())
    }
}

impl From<String> for XmpValue {
    fn from(s: String) -> Self {
        Self::Simple(s)
    }
}

impl From<Vec<String>> for XmpValue {
    fn from(items: Vec<String>) -> Self {
        Self::List(items)
    }
}

impl From<&[&str]> for XmpValue {
    fn from(items: &[&str]) -> Self {
        Self::List(items.iter().map(|s| (*s).to_owned()).collect())
    }
}

#[derive(Clone, Debug)]
struct Attr {
    name: String,
    /// The whole ` name="value"` including the leading whitespace.
    range: Range<usize>,
    value: Range<usize>,
}

#[derive(Clone, Debug)]
struct Element {
    name: String,
    open: Range<usize>,
    close: Option<Range<usize>>,
    self_closing: bool,
    attrs: Vec<Attr>,
    parent: Option<usize>,
}

impl Element {
    fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }

    /// From the start of the opening tag to the end of the closing one.
    fn whole(&self) -> Range<usize> {
        self.open.start..self.close.as_ref().map_or(self.open.end, |c| c.end)
    }

    fn inner(&self) -> Range<usize> {
        self.open.end..self.close.as_ref().map_or(self.open.end, |c| c.start)
    }
}

fn parse_attrs(text: &str, tag: Range<usize>, name_end: usize) -> Vec<Attr> {
    let bytes = text.as_bytes();
    let end = if bytes[tag.end - 2] == b'/' {
        tag.end - 2
    } else {
        tag.end - 1
    };
    let mut attrs = Vec::new();
    let mut at = name_end;
    while at < end {
        let start = at;
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let name_start = at;
        while at < end && !bytes[at].is_ascii_whitespace() && bytes[at] != b'=' {
            at += 1;
        }
        if at == name_start {
            break;
        }
        let name = text[name_start..at].to_owned();
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if bytes.get(at) != Some(&b'=') {
            continue;
        }
        at += 1;
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let quote = bytes.get(at).copied().filter(|q| *q == b'"' || *q == b'\'');
        let Some(quote) = quote else { break };
        let value_start = at + 1;
        let Some(len) = bytes[value_start..end].iter().position(|&b| b == quote) else {
            break;
        };
        at = value_start + len + 1;
        attrs.push(Attr {
            name,
            range: start..at,
            value: value_start..value_start + len,
        });
    }
    attrs
}

fn parse(text: &str) -> Vec<Element> {
    let bytes = text.as_bytes();
    let mut elements: Vec<Element> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let rest = &text[start..];
        let skip_to = |marker: &str| rest.find(marker).map_or(text.len(), |p| start + p + marker.len());
        if rest.starts_with("<!--") {
            at = skip_to("-->");
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            at = skip_to("]]>");
            continue;
        }
        if rest.starts_with("<?") {
            at = skip_to("?>");
            continue;
        }
        if rest.starts_with("<!") {
            at = skip_to(">");
            continue;
        }
        let mut end = start + 1;
        let mut quote = None;
        while end < bytes.len() {
            match (quote, bytes[end]) {
                (None, b'>') => break,
                (None, q @ (b'"' | b'\'')) => quote = Some(q),
                (Some(q), b) if b == q => quote = None,
                _ => {}
            }
            end += 1;
        }
        if end >= bytes.len() {
            break;
        }
        let tag = start..end + 1;
        at = tag.end;
        let closing = bytes[start + 1] == b'/';
        let name_start = start + 1 + usize::from(closing);
        let name_end = text[name_start..tag.end]
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .map_or(tag.end, |p| name_start + p);
        let name = &text[name_start..name_end];
        if closing {
            if let Some(depth) = stack.iter().rposition(|&i| elements[i].name == name) {
                let index = stack[depth];
                elements[index].close = Some(tag);
                stack.truncate(depth);
            }
            continue;
        }
        let self_closing = bytes[end - 1] == b'/';
        elements.push(Element {
            name: name.to_owned(),
            attrs: parse_attrs(text, tag.clone(), name_end),
            open: tag,
            close: None,
            self_closing,
            parent: stack.last().copied(),
        });
        if !self_closing {
            stack.push(elements.len() - 1);
        }
    }
    elements
}

/// The `rdf:Description` elements of the packet itself; one inside a property is the value of a structure.
fn descriptions(elements: &[Element]) -> impl Iterator<Item = (usize, &Element)> {
    elements.iter().enumerate().filter(|(_, e)| {
        e.name == DESCRIPTION
            && e.parent
                .is_none_or(|p| elements[p].name == RDF || elements[p].name.ends_with("xmpmeta"))
    })
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(semi) = rest.find(';').filter(|&s| s <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        if let Some(c) = decoded {
            out.push(c);
            rest = &rest[semi + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(feature = "metadata")]
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn is_structural_attr(name: &str) -> bool {
    name.starts_with("xmlns") || name.starts_with("rdf:") || name.starts_with("xml:")
}

/// Where a property lives.
enum Place {
    Attr(usize, usize),
    Element(usize),
}

const EMPTY: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"></rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>";

/// An XMP packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xmp {
    text: String,
}

impl Default for Xmp {
    fn default() -> Self {
        Self::new()
    }
}

impl Xmp {
    /// A packet without properties.
    pub fn new() -> Self {
        Self { text: EMPTY.to_owned() }
    }

    /// Reads a packet (UTF-8, with or without the `xpacket` wrapper and byte order mark).
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let text = core::str::from_utf8(bytes)
            .map_err(|_| Error::corrupt(CODEC, "the packet is not UTF-8"))?
            .trim_start_matches('\u{feff}');
        if !text.contains("<rdf:RDF") && !text.contains("xmpmeta") {
            return Err(Error::corrupt(CODEC, "no rdf:RDF element"));
        }
        Ok(Self { text: text.to_owned() })
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.text.into_bytes()
    }

    fn places(&self) -> Vec<(String, Place)> {
        let elements = parse(&self.text);
        let mut out = Vec::new();
        for (d, description) in descriptions(&elements) {
            for (a, attr) in description.attrs.iter().enumerate() {
                if !is_structural_attr(&attr.name) {
                    out.push((attr.name.clone(), Place::Attr(d, a)));
                }
            }
            for (i, e) in elements.iter().enumerate() {
                if e.parent == Some(d) {
                    out.push((e.name.clone(), Place::Element(i)));
                }
            }
        }
        out
    }

    fn value_of(&self, elements: &[Element], place: &Place) -> XmpValue {
        match *place {
            Place::Attr(d, a) => XmpValue::Simple(unescape(&self.text[elements[d].attrs[a].value.clone()])),
            Place::Element(i) => {
                let element = &elements[i];
                let inner = &self.text[element.inner()];
                let children: Vec<&Element> = elements.iter().filter(|e| e.parent == Some(i)).collect();
                match children.first() {
                    None if let Some(uri) = element.attr(RESOURCE).filter(|_| inner.trim().is_empty()) => {
                        XmpValue::Simple(unescape(&self.text[uri.value.clone()]))
                    }
                    None => XmpValue::Simple(unescape(inner.trim())),
                    Some(array) if matches!(array.name.as_str(), "rdf:Bag" | "rdf:Seq" | "rdf:Alt") => {
                        let index = elements.iter().position(|e| e.open == array.open).unwrap_or(0);
                        let items = elements
                            .iter()
                            .filter(|e| e.parent == Some(index) && e.name == "rdf:li")
                            .map(|e| unescape(self.text[e.inner()].trim()))
                            .collect();
                        XmpValue::List(items)
                    }
                    Some(_) => XmpValue::Struct(inner.trim().to_owned()),
                }
            }
        }
    }

    /// Every property as `("dc:creator", value)`, in file order.
    pub fn properties(&self) -> Vec<(String, XmpValue)> {
        let elements = parse(&self.text);
        self.places()
            .into_iter()
            .map(|(name, place)| {
                let value = self.value_of(&elements, &place);
                (name, value)
            })
            .collect()
    }

    /// The value of a property such as `"xmp:CreatorTool"`.
    pub fn get(&self, name: &str) -> Option<XmpValue> {
        let elements = parse(&self.text);
        let (_, place) = self.places().into_iter().find(|(n, _)| n == name)?;
        Some(self.value_of(&elements, &place))
    }
}
