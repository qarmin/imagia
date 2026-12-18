//! CSS `text-transform` applied per character, so that character indices of `x`, `dx` and `rotate` stay valid.

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TextTransform {
    #[default]
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

impl TextTransform {
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("uppercase") => Self::Uppercase,
            Some("lowercase") => Self::Lowercase,
            Some("capitalize") => Self::Capitalize,
            _ => Self::None,
        }
    }

    /// Characters whose case mapping is not one to one (for example `ß`) stay unchanged.
    pub fn apply(self, c: char, word_start: bool) -> char {
        match self {
            Self::Uppercase => single(c.to_uppercase(), c),
            Self::Lowercase => single(c.to_lowercase(), c),
            Self::Capitalize if word_start => single(c.to_uppercase(), c),
            Self::None | Self::Capitalize => c,
        }
    }
}

fn single(mut mapped: impl Iterator<Item = char>, original: char) -> char {
    match (mapped.next(), mapped.next()) {
        (Some(c), None) => c,
        _ => original,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_one_to_one_only() {
        assert_eq!(TextTransform::Uppercase.apply('a', false), 'A');
        assert_eq!(TextTransform::Uppercase.apply('ß', false), 'ß');
        assert_eq!(TextTransform::Lowercase.apply('Ą', false), 'ą');
        assert_eq!(TextTransform::Capitalize.apply('a', true), 'A');
        assert_eq!(TextTransform::Capitalize.apply('a', false), 'a');
    }
}

/// CSS `font-variant-caps` keywords, each a set of OpenType features.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum FontVariantCaps {
    #[default]
    Normal,
    SmallCaps,
    AllSmallCaps,
    PetiteCaps,
    AllPetiteCaps,
    Unicase,
    TitlingCaps,
}

impl FontVariantCaps {
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("small-caps") => Self::SmallCaps,
            Some("all-small-caps") => Self::AllSmallCaps,
            Some("petite-caps") => Self::PetiteCaps,
            Some("all-petite-caps") => Self::AllPetiteCaps,
            Some("unicase") => Self::Unicase,
            Some("titling-caps") => Self::TitlingCaps,
            _ => Self::Normal,
        }
    }

    pub fn tags(self) -> &'static [&'static [u8; 4]] {
        match self {
            Self::Normal => &[],
            Self::SmallCaps => &[b"smcp"],
            Self::AllSmallCaps => &[b"smcp", b"c2sc"],
            Self::PetiteCaps => &[b"pcap"],
            Self::AllPetiteCaps => &[b"pcap", b"c2pc"],
            Self::Unicase => &[b"unic"],
            Self::TitlingCaps => &[b"titl"],
        }
    }
}

#[cfg(test)]
mod caps_tests {
    use super::FontVariantCaps;

    #[test]
    fn caps_keywords_map_to_features() {
        assert_eq!(
            FontVariantCaps::parse(Some("all-small-caps")).tags(),
            &[b"smcp", b"c2sc"]
        );
        assert_eq!(FontVariantCaps::parse(Some(" petite-caps ")).tags(), &[b"pcap"]);
        assert!(FontVariantCaps::parse(Some("normal")).tags().is_empty());
        assert!(FontVariantCaps::parse(None).tags().is_empty());
    }
}
