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
