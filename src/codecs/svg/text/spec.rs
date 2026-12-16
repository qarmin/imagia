//! What a span asks of the font: families, weight, style, stretch and variation settings.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Generic {
    Serif,
    SansSerif,
    Cursive,
    Fantasy,
    Monospace,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum NamedFamily {
    Generic(Generic),
    Name(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

impl From<FontStyle> for fontdb::Style {
    fn from(style: FontStyle) -> Self {
        match style {
            FontStyle::Normal => Self::Normal,
            FontStyle::Italic => Self::Italic,
            FontStyle::Oblique => Self::Oblique,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FontStretch {
    UltraCondensed,
    ExtraCondensed,
    Condensed,
    SemiCondensed,
    #[default]
    Normal,
    SemiExpanded,
    Expanded,
    ExtraExpanded,
    UltraExpanded,
}

impl FontStretch {
    pub fn parse(text: &str) -> Self {
        match text {
            "narrower" | "condensed" => Self::Condensed,
            "ultra-condensed" => Self::UltraCondensed,
            "extra-condensed" => Self::ExtraCondensed,
            "semi-condensed" => Self::SemiCondensed,
            "semi-expanded" => Self::SemiExpanded,
            "wider" | "expanded" => Self::Expanded,
            "extra-expanded" => Self::ExtraExpanded,
            "ultra-expanded" => Self::UltraExpanded,
            _ => Self::Normal,
        }
    }

    /// The `wdth` axis value of the CSS percentage.
    pub fn percent(self) -> f32 {
        match self {
            Self::UltraCondensed => 50.0,
            Self::ExtraCondensed => 62.5,
            Self::Condensed => 75.0,
            Self::SemiCondensed => 87.5,
            Self::Normal => 100.0,
            Self::SemiExpanded => 112.5,
            Self::Expanded => 125.0,
            Self::ExtraExpanded => 150.0,
            Self::UltraExpanded => 200.0,
        }
    }
}

impl From<FontStretch> for fontdb::Stretch {
    fn from(stretch: FontStretch) -> Self {
        match stretch {
            FontStretch::UltraCondensed => Self::UltraCondensed,
            FontStretch::ExtraCondensed => Self::ExtraCondensed,
            FontStretch::Condensed => Self::Condensed,
            FontStretch::SemiCondensed => Self::SemiCondensed,
            FontStretch::Normal => Self::Normal,
            FontStretch::SemiExpanded => Self::SemiExpanded,
            FontStretch::Expanded => Self::Expanded,
            FontStretch::ExtraExpanded => Self::ExtraExpanded,
            FontStretch::UltraExpanded => Self::UltraExpanded,
        }
    }
}

/// An OpenType variation axis setting; the value is kept as bits so that it can be hashed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct VariationSetting {
    pub tag: [u8; 4],
    bits: u32,
}

impl VariationSetting {
    pub fn new(tag: [u8; 4], value: f32) -> Self {
        Self {
            tag,
            bits: value.to_bits(),
        }
    }

    pub fn value(self) -> f32 {
        f32::from_bits(self.bits)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FontSpec {
    pub families: Vec<NamedFamily>,
    pub style: FontStyle,
    pub stretch: FontStretch,
    pub weight: u16,
    pub variations: Vec<VariationSetting>,
}

const GENERICS: [(&str, Generic); 5] = [
    ("serif", Generic::Serif),
    ("sans-serif", Generic::SansSerif),
    ("cursive", Generic::Cursive),
    ("fantasy", Generic::Fantasy),
    ("monospace", Generic::Monospace),
];

/// The families of a `font-family` list; `None` when it cannot be parsed.
pub fn parse_families(text: &str) -> Option<Vec<NamedFamily>> {
    let mut families = Vec::new();
    for item in split_list(text)? {
        let item = item.trim();
        if item.is_empty() {
            return None;
        }
        if let Some(quote) = item.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let inner = item.strip_prefix(quote)?.strip_suffix(quote)?;
            families.push(NamedFamily::Name(inner.to_owned()));
            continue;
        }
        let name = item.split_whitespace().collect::<Vec<_>>().join(" ");
        match GENERICS.iter().find(|(keyword, _)| *keyword == name) {
            Some((_, generic)) => families.push(NamedFamily::Generic(*generic)),
            None => families.push(NamedFamily::Name(name)),
        }
    }
    Some(families)
}

/// Splits at commas that are not inside quotes.
fn split_list(text: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let (mut start, mut quote) = (0, None);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, ',') => {
                items.push(text.get(start..i)?);
                start = i + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() {
        return None;
    }
    items.push(text.get(start..)?);
    Some(items)
}

/// `font-variation-settings`: `"wght" 700, "wdth" 50`.
pub fn parse_variations(text: &str) -> Vec<VariationSetting> {
    const TAG_LENGTH: usize = 4;
    if text.eq_ignore_ascii_case("normal") {
        return Vec::new();
    }
    let parse = |part: &str| {
        let part = part.trim();
        let quote = part.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let rest = part.strip_prefix(quote)?;
        let (tag, value) = rest.split_once(quote)?;
        let tag: [u8; TAG_LENGTH] = tag.as_bytes().try_into().ok()?;
        Some(VariationSetting::new(tag, value.trim().parse().ok()?))
    };
    text.split(',').filter_map(parse).collect()
}
