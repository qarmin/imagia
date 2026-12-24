//! CSS custom properties: `var(--name, fallback)` references inside a property value.

const VAR_FUNCTION: &str = "var(";
const CUSTOM_PREFIX: &str = "--";
pub(super) const MAX_DEPTH: u32 = 8;
/// References one property may follow, over all levels: values that refer to each other several times would multiply.
pub(super) const MAX_LOOKUPS: u32 = 1 << 12;
const MAX_LENGTH: usize = 1 << 20;

pub(super) fn is_custom_property(name: &str) -> bool {
    name.starts_with(CUSTOM_PREFIX)
}

pub(super) fn contains_reference(value: &str) -> bool {
    value.contains(VAR_FUNCTION)
}

/// Replaces every `var()` of `value`; `None` when a reference has neither a value nor a fallback.
/// `lookup` returns the value of a custom property with its own references already resolved.
pub(super) fn substitute(value: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    substitute_at(value, lookup, 0)
}

fn substitute_at(value: &str, lookup: &dyn Fn(&str) -> Option<String>, depth: u32) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some((before, after)) = rest.split_once(VAR_FUNCTION) {
        out.push_str(before);
        let (args, tail) = after.split_at_checked(closing_paren(after)?)?;
        let (name, fallback) = match args.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (args.trim(), None),
        };
        let resolved = lookup(name).or_else(|| fallback.and_then(|f| substitute_at(f, lookup, depth + 1)))?;
        out.push_str(resolved.trim());
        if out.len() > MAX_LENGTH {
            return None;
        }
        rest = tail.strip_prefix(')')?;
    }
    out.push_str(rest);
    Some(out)
}

fn closing_paren(text: &str) -> Option<usize> {
    let mut open = 1u32;
    for (i, c) in text.char_indices() {
        match c {
            '(' => open += 1,
            ')' => {
                open -= 1;
                if open == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(name: &str) -> Option<String> {
        (name == "--a" || name == "--b").then(|| "red".to_owned())
    }

    #[test]
    fn substitutes_nested_and_fallback() {
        assert_eq!(substitute("var(--a)", &lookup).as_deref(), Some("red"));
        assert_eq!(substitute("var(--b)", &lookup).as_deref(), Some("red"));
        assert_eq!(substitute("var(--x, blue)", &lookup).as_deref(), Some("blue"));
        assert_eq!(substitute("var(--x, var(--a))", &lookup).as_deref(), Some("red"));
        assert_eq!(substitute("1 var(--a) 2", &lookup).as_deref(), Some("1 red 2"));
        assert_eq!(substitute("var(--x)", &lookup), None);
    }
}
