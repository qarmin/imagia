//! XMP packets: a tolerant scanner over the XML (no full RDF model) that lists the simple properties and the arrays of
//! the `rdf:Description` elements and, with the `metadata` feature, sets and removes them in the text. Everything else in
//! the packet stays as it is, byte for byte.
#![allow(
    clippy::string_slice,
    reason = "every index sits at an ASCII delimiter or at the end of the text"
)]
#![cfg_attr(not(feature = "metadata"), allow(dead_code, reason = "used by the editing code"))]

use std::ops::Range;

use crate::{Error, Result};

const CODEC: &str = "xmp";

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
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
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
        let text = std::str::from_utf8(bytes)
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
        for (d, description) in elements.iter().enumerate().filter(|(_, e)| e.name == "rdf:Description") {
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

#[cfg(feature = "metadata")]
mod edit {
    use std::ops::Range;

    use super::{Attr, CODEC, Element, Error, Place, Result, Xmp, XmpValue, escape, parse};

    const NAMESPACES: &[(&str, &str)] = &[
        ("dc", "http://purl.org/dc/elements/1.1/"),
        ("xmp", "http://ns.adobe.com/xap/1.0/"),
        ("xmpRights", "http://ns.adobe.com/xap/1.0/rights/"),
        ("xmpMM", "http://ns.adobe.com/xap/1.0/mm/"),
        ("photoshop", "http://ns.adobe.com/photoshop/1.0/"),
        ("exif", "http://ns.adobe.com/exif/1.0/"),
        ("aux", "http://ns.adobe.com/exif/1.0/aux/"),
        ("tiff", "http://ns.adobe.com/tiff/1.0/"),
        ("pdf", "http://ns.adobe.com/pdf/1.3/"),
        ("lr", "http://ns.adobe.com/lightroom/1.0/"),
        ("crs", "http://ns.adobe.com/camera-raw-settings/1.0/"),
        ("Iptc4xmpCore", "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/"),
        ("Iptc4xmpExt", "http://iptc.org/std/Iptc4xmpExt/2008-02-29/"),
        ("plus", "http://ns.useplus.org/ldf/xmp/1.0/"),
    ];

    const LANG_ALT: &[&str] = &[
        "dc:title",
        "dc:description",
        "dc:rights",
        "xmpRights:UsageTerms",
        "exif:UserComment",
    ];
    const SEQ: &[&str] = &["dc:creator", "dc:date", "exif:ISOSpeedRatings"];

    impl Xmp {
        fn element_xml(name: &str, value: &XmpValue) -> Result<String> {
            Ok(match value {
                XmpValue::Simple(s) if LANG_ALT.contains(&name) => {
                    format!(
                        "<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>",
                        escape(s)
                    )
                }
                XmpValue::Simple(s) => format!("<{name}>{}</{name}>", escape(s)),
                XmpValue::List(items) => {
                    let kind = if LANG_ALT.contains(&name) {
                        "Alt"
                    } else if SEQ.contains(&name) {
                        "Seq"
                    } else {
                        "Bag"
                    };
                    let lang = if kind == "Alt" { " xml:lang=\"x-default\"" } else { "" };
                    let li = items
                        .iter()
                        .map(|i| format!("<rdf:li{lang}>{}</rdf:li>", escape(i)))
                        .collect::<Vec<_>>()
                        .concat();
                    format!("<{name}><rdf:{kind}>{li}</rdf:{kind}></{name}>")
                }
                XmpValue::Struct(_) => return Err(Error::InvalidArgument("structure values cannot be written".into())),
            })
        }

        fn splice(&mut self, range: Range<usize>, with: &str) {
            self.text.replace_range(range, with);
        }

        fn first_description(&self) -> Option<(usize, Vec<Element>)> {
            let elements = parse(&self.text);
            let index = elements.iter().position(|e| e.name == "rdf:Description")?;
            Some((index, elements))
        }

        /// Packets that were written without any `rdf:Description` get one.
        fn ensure_description(&mut self) -> Result<()> {
            let elements = parse(&self.text);
            if elements.iter().any(|e| e.name == "rdf:Description") {
                return Ok(());
            }
            const DESCRIPTION: &str = "<rdf:Description rdf:about=\"\"></rdf:Description>";
            const RDF: &str = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"></rdf:Description></rdf:RDF>";
            if let Some(rdf) = elements.iter().find(|e| e.name == "rdf:RDF") {
                match &rdf.close {
                    Some(close) => self.text.insert_str(close.start, DESCRIPTION),
                    None => {
                        let end = rdf.open.end;
                        self.text
                            .replace_range(end - 2..end, &format!(">{DESCRIPTION}</rdf:RDF>"));
                    }
                }
            } else if let Some(meta) = elements
                .iter()
                .find(|e| e.name.ends_with(":xmpmeta") || e.name == "xmpmeta")
            {
                match &meta.close {
                    Some(close) => self.text.insert_str(close.start, RDF),
                    None => {
                        let end = meta.open.end;
                        let name = meta.name.clone();
                        self.text.replace_range(end - 2..end, &format!(">{RDF}</{name}>"));
                    }
                }
            } else {
                return Err(Error::corrupt(CODEC, "no rdf:RDF element"));
            }
            Ok(())
        }

        fn declare_namespace(&mut self, prefix: &str) -> Result<()> {
            if self.text.contains(&format!("xmlns:{prefix}=")) {
                return Ok(());
            }
            let uri = NAMESPACES
                .iter()
                .find(|(p, _)| *p == prefix)
                .map(|(_, u)| *u)
                .ok_or_else(|| Error::InvalidArgument(format!("XMP namespace prefix `{prefix}` is not declared")))?;
            let (index, elements) = self
                .first_description()
                .ok_or_else(|| Error::corrupt(CODEC, "no rdf:Description"))?;
            let open = &elements[index].open;
            let at = open.end - 1 - usize::from(elements[index].self_closing);
            self.text.insert_str(at, &format!(" xmlns:{prefix}=\"{uri}\""));
            Ok(())
        }

        fn insert(&mut self, xml: &str) -> Result<()> {
            let (index, elements) = self
                .first_description()
                .ok_or_else(|| Error::corrupt(CODEC, "no rdf:Description"))?;
            let description = &elements[index];
            match &description.close {
                Some(close) => self.text.insert_str(close.start, xml),
                None => {
                    let end = description.open.end;
                    self.text.replace_range(end - 2..end, "></rdf:Description>");
                    self.text.insert_str(end - 1, xml);
                }
            }
            Ok(())
        }

        /// Sets a property; the namespace prefix must be declared in the packet or be a common one (`dc`, `xmp`,
        /// `photoshop`, `exif`, `tiff`, `Iptc4xmpCore`, ...). Titles, descriptions and rights are written as language
        /// alternatives, other lists as `rdf:Bag` (`dc:creator` as `rdf:Seq`).
        pub fn set(&mut self, name: &str, value: impl Into<XmpValue>) -> Result<()> {
            let value = value.into();
            let (prefix, local) = name
                .split_once(':')
                .filter(|(p, l)| !p.is_empty() && !l.is_empty())
                .ok_or_else(|| Error::InvalidArgument(format!("`{name}` is not a prefix:name property")))?;
            if super::is_structural_attr(name) || local.contains(char::is_whitespace) {
                return Err(Error::InvalidArgument(format!("`{name}` cannot be set")));
            }
            let xml = Self::element_xml(name, &value)?;
            self.ensure_description()?;
            self.declare_namespace(prefix)?;
            let elements = parse(&self.text);
            let existing = self.places().into_iter().find(|(n, _)| n == name).map(|(_, p)| p);
            match (existing, &value) {
                (Some(Place::Attr(d, a)), XmpValue::Simple(s)) if !LANG_ALT.contains(&name) => {
                    let range = elements[d].attrs[a].value.clone();
                    self.splice(range, &escape(s));
                }
                (Some(Place::Attr(d, a)), _) => {
                    let range = elements[d].attrs[a].range.clone();
                    self.splice(range, "");
                    self.insert(&xml)?;
                }
                (Some(Place::Element(i)), _) => {
                    let range = elements[i].whole();
                    self.splice(range, &xml);
                }
                (None, _) => self.insert(&xml)?,
            }
            Ok(())
        }

        /// Removes a property; `false` when it was not there.
        pub fn remove(&mut self, name: &str) -> bool {
            let elements = parse(&self.text);
            let Some((_, place)) = self.places().into_iter().find(|(n, _)| n == name) else {
                return false;
            };
            let range = match place {
                Place::Attr(d, a) => {
                    let attr: &Attr = &elements[d].attrs[a];
                    attr.range.clone()
                }
                Place::Element(i) => elements[i].whole(),
            };
            self.splice(range, "");
            true
        }
    }
}
