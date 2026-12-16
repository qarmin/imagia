//! The CSS `font` shorthand: `[style || variant || weight || stretch]? size[/line-height]? family`.

const STYLES: &[&str] = &["italic", "oblique"];
const VARIANTS: &[&str] = &["small-caps"];
const WEIGHTS: &[&str] = &["bold", "bolder", "lighter"];
const STRETCHES: &[&str] = &[
    "ultra-condensed",
    "extra-condensed",
    "condensed",
    "semi-condensed",
    "semi-expanded",
    "expanded",
    "extra-expanded",
    "ultra-expanded",
];
const NAMED_SIZES: &[&str] = &[
    "xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "smaller", "larger",
];
const NORMAL: &str = "normal";
const FIRST_WEIGHT: u32 = 100;
const LAST_WEIGHT: u32 = 900;
const WEIGHT_STEP: u32 = 100;

/// The longhand values a `font` declaration sets; the first four fall back to `normal`.
pub(super) struct FontShorthand<'a> {
    pub style: &'a str,
    pub variant: &'a str,
    pub weight: &'a str,
    pub stretch: &'a str,
    pub size: &'a str,
    pub family: &'a str,
}

fn is_weight(token: &str) -> bool {
    WEIGHTS.contains(&token)
        || token
            .parse::<u32>()
            .is_ok_and(|n| (FIRST_WEIGHT..=LAST_WEIGHT).contains(&n) && n % WEIGHT_STEP == 0)
}

fn is_size(token: &str) -> bool {
    NAMED_SIZES.contains(&token) || token.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == '+')
}

pub(super) fn parse(value: &str) -> Option<FontShorthand<'_>> {
    let mut out = FontShorthand {
        style: NORMAL,
        variant: NORMAL,
        weight: NORMAL,
        stretch: NORMAL,
        size: "",
        family: "",
    };
    let mut rest = value.trim_start();
    loop {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = rest.get(..end)?;
        if token.is_empty() {
            return None;
        }
        let after = rest.get(end..)?.trim_start();
        if is_size(token) {
            let (size, line_height) = token.split_once('/').map_or((token, None), |(s, l)| (s, Some(l)));
            out.size = size;
            let mut family = after;
            if line_height == Some("") || family.starts_with('/') {
                let skip = family.trim_start_matches('/').trim_start();
                let end = skip.find(char::is_whitespace).unwrap_or(skip.len());
                family = skip.get(end..)?.trim_start();
            }
            out.family = family;
            return (!family.is_empty()).then_some(out);
        }
        if STYLES.contains(&token) {
            out.style = token;
        } else if VARIANTS.contains(&token) {
            out.variant = token;
        } else if is_weight(token) {
            out.weight = token;
        } else if STRETCHES.contains(&token) {
            out.stretch = token;
        } else if token != NORMAL {
            return None;
        }
        rest = after;
    }
}
