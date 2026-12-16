//! `@media` blocks of a style sheet: the CSS parser skips them, so the text of the blocks that apply is handed over as
//! plain rules.

const MEDIA_RULE: &str = "@media";
const SCREEN_TYPES: [&str; 2] = ["all", "screen"];
const LIGHT_SCHEME_FEATURE: &str = "prefers-color-scheme:light";

/// The parts of `css` that apply to a screen, in order: everything outside `@media`, plus the content of the
/// `@media` blocks whose query matches.
pub(super) fn applicable(css: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut plain_from = 0;
    while let Some(at) = slice(css, plain_from..).find(MEDIA_RULE) {
        let start = plain_from + at;
        let query_from = start + MEDIA_RULE.len();
        let after = slice(css, query_from..);
        let Some(open) = after.find('{') else { break };
        let body_start = query_from + open + 1;
        let Some(len) = block_len(slice(css, body_start..)) else {
            break;
        };
        parts.push(slice(css, plain_from..start));
        if query_matches(slice(after, ..open)) {
            parts.push(slice(css, body_start..body_start + len));
        }
        plain_from = body_start + len + 1;
    }
    parts.push(slice(css, plain_from..));
    parts
}

fn slice<R: std::slice::SliceIndex<str, Output = str>>(text: &str, range: R) -> &str {
    text.get(range).unwrap_or_default()
}

/// Length of a block body up to its closing brace (`None` when it is not closed).
fn block_len(body: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (i, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn query_matches(query: &str) -> bool {
    let lowered = query.to_ascii_lowercase();
    lowered.is_empty() || lowered.split(',').any(alternative_matches)
}

fn alternative_matches(alternative: &str) -> bool {
    let alternative = alternative.trim();
    let alternative = alternative.strip_prefix("only ").unwrap_or(alternative).trim_start();
    let mut conditions = alternative.split(" and ").map(str::trim);
    let Some(first) = conditions.next() else {
        return true;
    };
    let first_ok = if first.starts_with('(') {
        feature_matches(first)
    } else {
        SCREEN_TYPES.contains(&first)
    };
    first_ok && conditions.all(feature_matches)
}

fn feature_matches(feature: &str) -> bool {
    let compact: String = feature.chars().filter(|c| !c.is_whitespace()).collect();
    let inner = compact.trim_start_matches('(').trim_end_matches(')');
    inner == LIGHT_SCHEME_FEATURE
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
    fn nested_braces_and_unclosed() {
        assert!(
            applicable("@media all { @supports (a:b) { p{x:1} } } q { x: 2 }")
                .concat()
                .contains("q { x: 2 }")
        );
        applicable("@media screen { a{");
    }
}
