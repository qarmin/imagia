//! Splitting CSS values into words and list items without cutting functions apart.

/// A comma list that is not split inside parentheses.
pub(super) fn split_list(text: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0usize, 0usize, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(text.get(start..i).unwrap_or_default().trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(text.get(start..).unwrap_or_default().trim());
    out
}

/// The arguments of a function, separated by commas or spaces.
pub(super) fn split_arguments(text: &str) -> Vec<&str> {
    split_list(text).into_iter().flat_map(split_words).collect()
}

/// The text before the parenthesis that closes the one opened just before `text`, and what follows it.
pub(super) fn split_at_closing(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some((text.get(..i)?, text.get(i + 1..)?)),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Words split at spaces outside parentheses.
pub(super) fn split_words(text: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0usize, None, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if let Some(s) = start.take() {
                    out.push(text.get(s..i).unwrap_or_default());
                }
                continue;
            }
            _ => {}
        }
        start.get_or_insert(i);
    }
    if let Some(s) = start {
        out.push(text.get(s..).unwrap_or_default());
    }
    out
}
