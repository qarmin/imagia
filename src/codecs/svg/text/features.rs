//! OpenType features from `font-variant-numeric`, `-ligatures`, `-east-asian`, `-position` and `font-feature-settings` (CSS only, never presentation attributes).

use alloc::collections::BTreeMap;

pub(super) type FontFeature = ([u8; 4], u32);

const TAG_LEN: usize = 4;
const NORMAL: &str = "normal";
const ON: &str = "on";
const OFF: &str = "off";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Figure,
    Spacing,
    Fraction,
    Ordinal,
    Zero,
}

fn numeric_keyword(word: &str) -> Option<(Group, &'static [u8; 4])> {
    Some(match word {
        "lining-nums" => (Group::Figure, b"lnum"),
        "oldstyle-nums" => (Group::Figure, b"onum"),
        "proportional-nums" => (Group::Spacing, b"pnum"),
        "tabular-nums" => (Group::Spacing, b"tnum"),
        "diagonal-fractions" => (Group::Fraction, b"frac"),
        "stacked-fractions" => (Group::Fraction, b"afrc"),
        "ordinal" => (Group::Ordinal, b"ordn"),
        "slashed-zero" => (Group::Zero, b"zero"),
        _ => return None,
    })
}

/// `normal | [lining-nums | oldstyle-nums] || [proportional-nums | tabular-nums] || [diagonal-fractions |
/// stacked-fractions] || ordinal || slashed-zero`; `None` when invalid.
fn parse_numeric(value: &str) -> Option<Vec<FontFeature>> {
    let mut seen: Vec<Group> = Vec::new();
    let mut features = Vec::new();
    let value = value.trim();
    if value == NORMAL {
        return Some(features);
    }
    for word in value.split_whitespace() {
        let (group, tag) = numeric_keyword(word)?;
        if seen.contains(&group) {
            return None;
        }
        seen.push(group);
        features.push((*tag, 1));
    }
    (!features.is_empty()).then_some(features)
}

const COMMON_LIGATURES: [&[u8; 4]; 2] = [b"liga", b"clig"];

/// `normal | none | [common-ligatures | no-common-ligatures] || [discretionary-ligatures | ...] || [historical-ligatures | ...] || [contextual | no-contextual]`.
fn parse_ligatures(value: &str) -> Option<Vec<FontFeature>> {
    let value = value.trim();
    if value == NORMAL {
        return Some(Vec::new());
    }
    if value == "none" {
        return Some(
            [b"liga", b"clig", b"dlig", b"hlig", b"calt"]
                .into_iter()
                .map(|tag| (*tag, 0))
                .collect(),
        );
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut features = Vec::new();
    for word in value.split_whitespace() {
        let (on, base) = match word.strip_prefix("no-") {
            Some(base) => (0, base),
            None => (1, word),
        };
        let tags: &[&[u8; 4]] = match base {
            "common-ligatures" => &COMMON_LIGATURES,
            "discretionary-ligatures" => &[b"dlig"],
            "historical-ligatures" => &[b"hlig"],
            "contextual" => &[b"calt"],
            _ => return None,
        };
        if seen.contains(&base) {
            return None;
        }
        seen.push(base);
        features.extend(tags.iter().map(|tag| (**tag, on)));
    }
    (!features.is_empty()).then_some(features)
}

fn parse_tag(item: &str) -> Option<([u8; 4], &str)> {
    let quote = item.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let inner = item.get(1..)?;
    let end = inner.find(quote)?;
    let tag: [u8; TAG_LEN] = inner.get(..end)?.as_bytes().try_into().ok()?;
    tag.iter().all(|b| (0x20..=0x7e).contains(b)).then_some(())?;
    Some((tag, inner.get(end + 1..)?.trim()))
}

/// `normal | <string> [<integer> | on | off]` list; `None` when any item is invalid.
fn parse_settings(value: &str) -> Option<Vec<FontFeature>> {
    let value = value.trim();
    if value == NORMAL {
        return Some(Vec::new());
    }
    value
        .split(',')
        .map(|item| {
            let (tag, rest) = parse_tag(item.trim())?;
            let value = match rest {
                "" | ON => 1,
                OFF => 0,
                number => number.parse().ok()?,
            };
            Some((tag, value))
        })
        .collect()
}

const EAST_ASIAN_VARIANTS: [(&str, &[u8; 4]); 6] = [
    ("jis78", b"jp78"),
    ("jis83", b"jp83"),
    ("jis90", b"jp90"),
    ("jis04", b"jp04"),
    ("simplified", b"smpl"),
    ("traditional", b"trad"),
];
const EAST_ASIAN_WIDTHS: [(&str, &[u8; 4]); 2] = [("full-width", b"fwid"), ("proportional-width", b"pwid")];

/// `normal | [jis78 | jis83 | jis90 | jis04 | simplified | traditional] || [full-width | proportional-width] || ruby`.
fn parse_east_asian(value: &str) -> Option<Vec<FontFeature>> {
    let value = value.trim();
    if value == NORMAL {
        return Some(Vec::new());
    }
    let mut features: Vec<FontFeature> = Vec::new();
    let (mut variant, mut width) = (false, false);
    for word in value.split_whitespace() {
        let tag = if let Some((_, tag)) = EAST_ASIAN_VARIANTS.iter().find(|(name, _)| *name == word) {
            (!core::mem::replace(&mut variant, true)).then_some(())?;
            tag
        } else if let Some((_, tag)) = EAST_ASIAN_WIDTHS.iter().find(|(name, _)| *name == word) {
            (!core::mem::replace(&mut width, true)).then_some(())?;
            tag
        } else if word == "ruby" {
            b"ruby"
        } else {
            return None;
        };
        features.push((*tag, 1));
    }
    (!features.is_empty()).then_some(features)
}

/// `normal | sub | super`.
fn parse_position(value: &str) -> Option<Vec<FontFeature>> {
    match value.trim() {
        NORMAL => Some(Vec::new()),
        "sub" => Some(vec![(*b"subs", 1)]),
        "super" => Some(vec![(*b"sups", 1)]),
        _ => None,
    }
}

/// The raw CSS values the features come from.
#[derive(Default)]
pub(super) struct Sources<'a> {
    pub numeric: Option<&'a str>,
    pub ligatures: Option<&'a str>,
    pub east_asian: Option<&'a str>,
    pub position: Option<&'a str>,
    pub settings: Option<&'a str>,
}

/// The merged features, `font-feature-settings` last so that it overrides the rest; a value that does not parse counts as none.
pub(super) fn resolve(sources: &Sources) -> Vec<FontFeature> {
    let parsed = [
        sources.numeric.and_then(parse_numeric),
        sources.ligatures.and_then(parse_ligatures),
        sources.east_asian.and_then(parse_east_asian),
        sources.position.and_then(parse_position),
        sources.settings.and_then(parse_settings),
    ];
    let merged: BTreeMap<[u8; 4], u32> = parsed.into_iter().flatten().flatten().collect();
    merged.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{Sources, resolve};

    fn numeric(value: &str) -> Vec<super::FontFeature> {
        resolve(&Sources {
            numeric: Some(value),
            ..Sources::default()
        })
    }

    #[test]
    fn numeric_conflicts_are_invalid_and_settings_override() {
        assert!(numeric("slashed-zero lining-nums oldstyle-nums").is_empty());
        assert_eq!(
            resolve(&Sources {
                numeric: Some("oldstyle-nums slashed-zero"),
                settings: Some("'onum' 0"),
                ..Sources::default()
            }),
            [(*b"onum", 0), (*b"zero", 1)]
        );
        let settings = |value| {
            resolve(&Sources {
                settings: Some(value),
                ..Sources::default()
            })
        };
        assert!(settings("'zero', 'tnu'").is_empty());
        assert_eq!(settings("\"zero\" off, 'liga' 2"), [(*b"liga", 2), (*b"zero", 0)]);
        assert!(numeric("normal").is_empty());
    }

    #[test]
    fn ligatures_east_asian_and_position() {
        let ligatures = |value| {
            resolve(&Sources {
                ligatures: Some(value),
                ..Sources::default()
            })
        };
        assert_eq!(
            ligatures("no-common-ligatures contextual"),
            [(*b"calt", 1), (*b"clig", 0), (*b"liga", 0)]
        );
        assert!(ligatures("contextual no-contextual").is_empty());
        assert_eq!(ligatures("none").len(), 5);
        let east = |value| {
            resolve(&Sources {
                east_asian: Some(value),
                ..Sources::default()
            })
        };
        assert_eq!(
            east("jis04 full-width ruby"),
            [(*b"fwid", 1), (*b"jp04", 1), (*b"ruby", 1)]
        );
        assert!(east("jis78 traditional").is_empty());
        assert!(east("full-width proportional-width").is_empty());
        let position = |value| {
            resolve(&Sources {
                position: Some(value),
                ..Sources::default()
            })
        };
        assert_eq!(position("sub"), [(*b"subs", 1)]);
        assert_eq!(position("super"), [(*b"sups", 1)]);
        assert!(position("up").is_empty());
    }
}
