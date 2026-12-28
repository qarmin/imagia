//! `@media` and `@supports` blocks of a style sheet: the CSS parser skips them, so the text of the blocks that apply is
//! handed over as plain rules.

use super::css::Stream;

const MEDIA_RULE: &str = "@media";
const SUPPORTS_RULE: &str = "@supports";
const NOT_OPERATOR: &str = "not";

#[derive(Clone, Copy)]
enum ConditionalRule {
    Media,
    Supports,
}

impl ConditionalRule {
    const ALL: [Self; 2] = [Self::Media, Self::Supports];

    fn keyword(self) -> &'static str {
        match self {
            Self::Media => MEDIA_RULE,
            Self::Supports => SUPPORTS_RULE,
        }
    }

    fn applies(self, condition: &str) -> bool {
        match self {
            Self::Media => query_matches(condition),
            Self::Supports => supports_matches(condition),
        }
    }

    fn at(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| {
            text.get(..rule.keyword().len())
                .is_some_and(|word| word.eq_ignore_ascii_case(rule.keyword()))
        })
    }
}

/// Moves to the next conditional rule outside comments and strings.
fn next_rule(s: &mut Stream) -> Option<ConditionalRule> {
    while let Ok(byte) = s.curr_byte() {
        if byte == b'@'
            && let Some(rule) = ConditionalRule::at(s.slice_tail())
        {
            return Some(rule);
        }
        s.skip_unit();
    }
    None
}

/// Style sheets nest no deeper in practice.
const MAX_NESTING: u32 = 32;

/// The parts of `css` that apply to a screen, in order: everything outside `@media`, plus the content of the
/// `@media` blocks whose query matches.
pub(super) fn applicable(css: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    collect_applicable(css, 0, &mut parts);
    parts
}

fn collect_applicable<'a>(css: &'a str, nesting: u32, parts: &mut Vec<&'a str>) {
    let mut s = Stream::from(css);
    let mut plain_from = 0;
    while let Some(rule) = next_rule(&mut s) {
        let start = s.pos();
        s.advance(rule.keyword().len());
        let query_from = s.pos();
        s.skip_to(b"{;");
        let query = s.slice_range(query_from, s.pos());
        if s.curr_byte() != Ok(b'{') {
            continue;
        }
        s.advance(1);
        let body_from = s.pos();
        s.skip_to(&[]);
        if s.at_end() {
            break;
        }
        parts.push(s.slice_range(plain_from, start));
        if nesting < MAX_NESTING && rule.applies(query) {
            collect_applicable(s.slice_range(body_from, s.pos()), nesting + 1, parts);
        }
        s.advance(1);
        plain_from = s.pos();
    }
    parts.push(s.slice_range(plain_from, css.len()));
}

const SCREEN_TYPES: [&str; 2] = ["all", "screen"];
/// Media features and the value they have here.
const PREFERENCES: [(&str, &str); 2] = [
    ("prefers-color-scheme", "light"),
    ("prefers-reduced-motion", "no-preference"),
];

/// Declarations and `selector()` tests are taken as supported, only `not` is evaluated: whether a browser knows a
/// property is not tracked.
fn supports_matches(condition: &str) -> bool {
    let lowered = condition.trim().to_ascii_lowercase();
    let negated = lowered
        .strip_prefix(NOT_OPERATOR)
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace() || c == '('));
    !negated
}

pub(super) fn query_matches(query: &str) -> bool {
    let lowered = query.to_ascii_lowercase();
    lowered.trim().is_empty() || lowered.split(',').any(|q| alternative_matches(q) == Some(true))
}

/// `None` when the result hangs on a feature that is not evaluated.
fn alternative_matches(alternative: &str) -> Option<bool> {
    let words = alternative.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    let (negated, rest) = match words.strip_prefix(NOT_OPERATOR) {
        Some(rest) if rest.starts_with([' ', '(']) => (true, rest.trim_start()),
        _ => (false, words.strip_prefix("only ").unwrap_or(&words)),
    };
    let mut result = Some(true);
    for (i, condition) in rest.split(" and ").enumerate() {
        let holds = if i > 0 || condition.starts_with('(') {
            feature_matches(condition)
        } else {
            Some(SCREEN_TYPES.contains(&condition))
        };
        result = match (result, holds) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        };
    }
    result.map(|matches| matches != negated)
}

fn feature_matches(feature: &str) -> Option<bool> {
    let compact: String = feature.chars().filter(|c| !c.is_whitespace()).collect();
    let (name, value) = compact.trim_matches(['(', ')']).split_once(':')?;
    PREFERENCES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, preferred)| *preferred == value)
}

#[cfg(test)]
mod tests {
    use super::applicable;

    #[test]
    fn keeps_screen_blocks_and_drops_print() {
        let css = "a { x: 1 } @media screen { b { x: 2 } } @media print { c { x: 3 } } d { x: 4 } @media (prefers-color-scheme: dark) { e { x: 5 } }";
        let joined: String = applicable(css).concat();
        assert!(joined.contains("b { x: 2 }") && joined.contains("a { x: 1 }") && joined.contains("d { x: 4 }"));
        assert!(!joined.contains("c { x: 3 }") && !joined.contains("e { x: 5 }"));
    }

    #[test]
    fn supports_blocks_apply_unless_negated() {
        let joined: String =
            applicable("@supports (fill: red) { a { x: 1 } } @supports not (fill: red) { b { x: 2 } }").concat();
        assert!(joined.contains("a { x: 1 }") && !joined.contains("b { x: 2 }"));
    }

    #[test]
    fn nested_braces_and_unclosed() {
        let joined = applicable("@media all { @supports (a:b) { p{ x:1 } } } q { x: 2 }").concat();
        assert!(joined.contains("q { x: 2 }") && joined.contains("p{ x:1 }") && !joined.contains("@supports"));
        applicable("@media screen { a{");
    }
}
