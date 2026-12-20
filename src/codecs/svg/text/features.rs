//! OpenType features from `font-variant-numeric`, `font-variant-ligatures` and `font-feature-settings` (CSS only, never presentation attributes).

use std::collections::BTreeMap;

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

/// The merged features, numeric first so that settings override it; a value that does not parse counts as none.
pub(super) fn resolve(numeric: Option<&str>, ligatures: Option<&str>, settings: Option<&str>) -> Vec<FontFeature> {
    let numeric = numeric.and_then(parse_numeric).unwrap_or_default();
    let ligatures = ligatures.and_then(parse_ligatures).unwrap_or_default();
    let settings = settings.and_then(parse_settings).unwrap_or_default();
    let merged: BTreeMap<[u8; 4], u32> = numeric.into_iter().chain(ligatures).chain(settings).collect();
    merged.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn numeric_conflicts_are_invalid_and_settings_override() {
        assert!(resolve(Some("slashed-zero lining-nums oldstyle-nums"), None, None).is_empty());
        assert_eq!(
            resolve(Some("oldstyle-nums slashed-zero"), None, Some("'onum' 0")),
            [(*b"onum", 0), (*b"zero", 1)]
        );
        assert!(resolve(None, None, Some("'zero', 'tnu'")).is_empty());
        assert_eq!(
            resolve(None, None, Some("\"zero\" off, 'liga' 2")),
            [(*b"liga", 2), (*b"zero", 0)]
        );
        assert!(resolve(Some("normal"), Some("normal"), Some("normal")).is_empty());
        assert_eq!(
            resolve(None, Some("no-common-ligatures contextual"), Some("'liga' 1")),
            [(*b"calt", 1), (*b"clig", 0), (*b"liga", 1)]
        );
        assert!(resolve(None, Some("contextual no-contextual"), None).is_empty());
        assert_eq!(resolve(None, Some("none"), None).len(), 5);
    }
}
