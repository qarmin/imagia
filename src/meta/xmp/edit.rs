//! Setting and removing XMP properties in the text of the packet.
#![allow(
    clippy::string_slice,
    reason = "every index sits at an ASCII delimiter or at the end of the text"
)]

use core::ops::Range;

use super::{Attr, CODEC, Element, Error, Place, RDF, Result, Xmp, XmpValue, descriptions, escape, parse};
use crate::prelude::*;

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

/// Line breaks and tabs in an attribute would be read back as spaces.
fn escape_attr(text: &str, quote: u8) -> String {
    let text = escape(text)
        .replace('\n', "&#xA;")
        .replace('\r', "&#xD;")
        .replace('\t', "&#x9;");
    if quote == b'\'' {
        text.replace('\'', "&apos;")
    } else {
        text
    }
}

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

    fn first_description(&self) -> Result<(usize, Vec<Element>)> {
        let elements = parse(&self.text);
        let index = descriptions(&elements)
            .next()
            .map(|(index, _)| index)
            .ok_or_else(|| Error::corrupt(CODEC, "no rdf:Description"))?;
        Ok((index, elements))
    }

    /// Puts `xml` inside `element` behind its other children.
    fn append_child(&mut self, element: &Element, xml: &str) -> Result<()> {
        if let Some(close) = &element.close {
            self.text.insert_str(close.start, xml);
        } else if element.self_closing {
            let end = element.open.end;
            self.text
                .replace_range(end - 2..end, &format!(">{xml}</{}>", element.name));
        } else {
            return Err(Error::corrupt(CODEC, format!("{} is not closed", element.name)));
        }
        Ok(())
    }

    /// Packets that were written without any `rdf:Description` get one.
    fn ensure_description(&mut self) -> Result<()> {
        let elements = parse(&self.text);
        if descriptions(&elements).next().is_some() {
            return Ok(());
        }
        const EMPTY_DESCRIPTION: &str = "<rdf:Description rdf:about=\"\"></rdf:Description>";
        const EMPTY_RDF: &str = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"></rdf:Description></rdf:RDF>";
        let find = |name: &str| elements.iter().find(|e| e.name == name || e.name.ends_with(name));
        if let Some(rdf) = find(RDF) {
            self.append_child(rdf, EMPTY_DESCRIPTION)
        } else if let Some(meta) = find("xmpmeta") {
            self.append_child(meta, EMPTY_RDF)
        } else {
            Err(Error::corrupt(CODEC, "no rdf:RDF element"))
        }
    }

    /// Declares the prefix on the element at `index` unless it or an element around it does.
    fn declare_namespace(&mut self, prefix: &str, index: usize) -> Result<()> {
        let elements = parse(&self.text);
        let attribute = format!("xmlns:{prefix}");
        let mut scope = Some(index);
        while let Some(i) = scope {
            if elements[i].attr(&attribute).is_some() {
                return Ok(());
            }
            scope = elements[i].parent;
        }
        let declared = elements.iter().find_map(|e| e.attr(&attribute));
        let uri = match (declared, NAMESPACES.iter().find(|(p, _)| *p == prefix)) {
            (Some(attr), _) => self.text[attr.value.clone()].replace('"', "&quot;"),
            (None, Some((_, uri))) => (*uri).to_owned(),
            (None, None) => {
                return Err(Error::InvalidArgument(format!(
                    "XMP namespace prefix `{prefix}` is not declared"
                )));
            }
        };
        let element = &elements[index];
        let at = element.open.end - 1 - usize::from(element.self_closing);
        self.text.insert_str(at, &format!(" {attribute}=\"{uri}\""));
        Ok(())
    }

    fn insert(&mut self, prefix: &str, xml: &str) -> Result<()> {
        let (index, _) = self.first_description()?;
        self.declare_namespace(prefix, index)?;
        let (index, elements) = self.first_description()?;
        self.append_child(&elements[index], xml)
    }

    fn place(&self, name: &str) -> Option<Place> {
        self.places().into_iter().find(|(n, _)| n == name).map(|(_, p)| p)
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
        let mut edited = self.clone();
        edited.ensure_description()?;
        if let Some(Place::Element(i)) = edited.place(name)
            && let Some(description) = parse(&edited.text)[i].parent
        {
            edited.declare_namespace(prefix, description)?;
        }
        let elements = parse(&edited.text);
        match (edited.place(name), &value) {
            (Some(Place::Attr(d, a)), XmpValue::Simple(s)) if !LANG_ALT.contains(&name) => {
                let range = elements[d].attrs[a].value.clone();
                let quote = edited.text.as_bytes()[range.end];
                edited.splice(range, &escape_attr(s, quote));
            }
            (Some(Place::Attr(d, a)), _) => {
                let range = elements[d].attrs[a].range.clone();
                edited.splice(range, "");
                edited.insert(prefix, &xml)?;
            }
            (Some(Place::Element(i)), _) => {
                let element = &elements[i];
                if element.close.is_none() && !element.self_closing {
                    return Err(Error::corrupt(CODEC, format!("{name} is not closed")));
                }
                edited.splice(element.whole(), &xml);
            }
            (None, _) => edited.insert(prefix, &xml)?,
        }
        if edited.place(name).is_none() {
            return Err(Error::corrupt(CODEC, "elements that do not match"));
        }
        *self = edited;
        Ok(())
    }

    /// Removes a property; `false` when it was not there.
    pub fn remove(&mut self, name: &str) -> bool {
        let elements = parse(&self.text);
        let Some(place) = self.place(name) else {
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
