//! A CSS 2.1 subset parser and selector matcher, derived from simplecss 0.2.2 (Apache-2.0 OR MIT, the `SimpleCSS` Authors), extended with the `^=`, `$=` and `*=` attribute operators, `:last-child`, `:only-child`, `:nth-child`, `:nth-last-child`, the `-of-type` forms, `:empty`, `:root`, `:not`, `:is` and `:where`, and the `~` combinator.

use core::fmt;

mod selector;
mod selector_parse;
mod siblings;
mod stream;
mod tokenizer;

pub(super) use selector::*;
use selector_parse::parse;
pub(super) use siblings::{SiblingCache, SiblingPosition};
pub(super) use stream::Stream;

const IMPORTANT: &str = "important";

/// Why a piece of a style sheet is skipped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    UnexpectedEndOfStream,
    InvalidIdent,
    InvalidComment,
    InvalidValue,
    InvalidByte,
    SelectorMissing,
    UnexpectedSelector,
    UnexpectedCombinator,
    InvalidAttributeSelector,
    InvalidLanguagePseudoClass,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Declaration<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub important: bool,
}
#[derive(Clone, Debug)]
pub struct Rule<'a> {
    pub selector: Selector<'a>,
    pub declarations: Vec<Declaration<'a>>,
}
#[derive(Debug)]
pub struct StyleSheet<'a> {
    pub rules: Vec<Rule<'a>>,
    pub keyframes: Vec<Keyframes<'a>>,
    /// The declarations of every `@font-face` rule.
    pub font_faces: Vec<Vec<Declaration<'a>>>,
    pub siblings: SiblingCache,
}

/// An `@keyframes` rule: frames at offsets 0 to 1, in source order.
#[derive(Clone, Debug)]
pub struct Keyframes<'a> {
    pub name: &'a str,
    pub frames: Vec<(f64, Vec<Declaration<'a>>)>,
}

impl<'a> StyleSheet<'a> {
    pub fn new() -> Self {
        StyleSheet {
            rules: Vec::new(),
            keyframes: Vec::new(),
            font_faces: Vec::new(),
            siblings: SiblingCache::default(),
        }
    }
    pub fn parse_more(&mut self, text: &'a str) {
        self.siblings = SiblingCache::default();
        let mut s = Stream::from(text);

        if s.skip_spaces_and_comments().is_err() {
            return;
        }

        while !s.at_end() {
            if s.skip_spaces_and_comments().is_err() {
                break;
            }

            let _ = consume_statement(&mut s, &mut self.rules, &mut self.keyframes, &mut self.font_faces);
        }

        s.at_end();

        // Remove empty rules.
        self.rules.retain(|rule| !rule.declarations.is_empty());

        // Sort the rules by specificity.
        self.rules.sort_by_cached_key(|rule| rule.selector.specificity());
    }
}

impl fmt::Display for StyleSheet<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, rule) in self.rules.iter().enumerate() {
            write!(f, "{} {{ ", rule.selector)?;
            for dec in &rule.declarations {
                write!(f, "{}:{}", dec.name, dec.value)?;
                if dec.important {
                    write!(f, " !important")?;
                }
                write!(f, ";")?;
            }
            write!(f, " }}")?;

            if i != self.rules.len() - 1 {
                writeln!(f)?;
            }
        }

        Ok(())
    }
}

impl Default for StyleSheet<'_> {
    fn default() -> Self {
        Self::new()
    }
}

fn consume_statement<'a>(
    s: &mut Stream<'a>,
    rules: &mut Vec<Rule<'a>>,
    keyframes: &mut Vec<Keyframes<'a>>,
    font_faces: &mut Vec<Vec<Declaration<'a>>>,
) -> Result<(), Error> {
    if s.curr_byte() == Ok(b'@') {
        s.advance(1);
        consume_at_rule(s, keyframes, font_faces)
    } else {
        consume_rule_set(s, rules)
    }
}

fn consume_at_rule<'a>(
    s: &mut Stream<'a>,
    keyframes: &mut Vec<Keyframes<'a>>,
    font_faces: &mut Vec<Vec<Declaration<'a>>>,
) -> Result<(), Error> {
    let name = s.consume_ident()?;
    if name.ends_with("keyframes") {
        return consume_keyframes(s, keyframes);
    }
    if name == "font-face" {
        s.skip_spaces_and_comments()?;
        s.consume_byte(b'{')?;
        font_faces.push(consume_declarations(s));
        s.try_consume_byte(b'}');
        return Ok(());
    }

    s.skip_to(b";{");

    match s.curr_byte()? {
        b'{' => consume_block(s),
        _ => s.advance(1),
    }

    Ok(())
}

fn consume_keyframes<'a>(s: &mut Stream<'a>, out: &mut Vec<Keyframes<'a>>) -> Result<(), Error> {
    s.skip_spaces_and_comments()?;
    let start = s.pos();
    s.skip_bytes(|c| c != b'{');
    let name = s.slice_back(start).trim().trim_matches(['"', '\'']);
    s.consume_byte(b'{')?;
    let mut frames = Vec::new();
    loop {
        s.skip_spaces_and_comments()?;
        if s.at_end() || s.curr_byte()? == b'}' {
            break;
        }
        let selector_start = s.pos();
        s.skip_bytes(|c| c != b'{' && c != b'}');
        let selectors = s.slice_back(selector_start);
        if s.curr_byte()? != b'{' {
            break;
        }
        s.advance(1);
        let declarations = consume_declarations(s);
        s.try_consume_byte(b'}');
        for selector in selectors.split(',') {
            let offset = match selector.trim() {
                "from" => Some(0.0),
                "to" => Some(1.0),
                percent => percent
                    .strip_suffix('%')
                    .and_then(|p| p.trim().parse::<f64>().ok())
                    .map(|p| p / 100.0),
            };
            if let Some(offset) = offset.filter(|o| (0.0..=1.0).contains(o)) {
                frames.push((offset, declarations.clone()));
            }
        }
    }
    s.try_consume_byte(b'}');
    out.push(Keyframes { name, frames });
    Ok(())
}

fn consume_rule_set<'a>(s: &mut Stream<'a>, rules: &mut Vec<Rule<'a>>) -> Result<(), Error> {
    let start_rule_idx = rules.len();

    while s.curr_byte()? == b',' || start_rule_idx == rules.len() {
        if s.curr_byte()? == b',' {
            s.advance(1);
        }

        let (selector, offset) = parse(s.slice_tail());
        s.advance(offset);
        s.skip_spaces();

        if let Some(selector) = selector {
            rules.push(Rule {
                selector,
                declarations: Vec::new(),
            });
        }

        match s.curr_byte()? {
            b'{' => break,
            b',' => {}
            _ => {
                s.skip_bytes(|c| c != b'{');
                break;
            }
        }
    }

    s.try_consume_byte(b'{');

    let declarations = consume_declarations(s);
    for rule in rules.iter_mut().skip(start_rule_idx) {
        rule.declarations = declarations.clone();
    }

    s.try_consume_byte(b'}');

    Ok(())
}

fn consume_block(s: &mut Stream<'_>) {
    s.try_consume_byte(b'{');
    s.skip_to(&[]);
    s.try_consume_byte(b'}');
}

/// The declarations up to the end of the block, whose `}` stays; invalid ones and nested rules are skipped.
fn consume_declarations<'a>(s: &mut Stream<'a>) -> Vec<Declaration<'a>> {
    let mut declarations = Vec::new();
    while let Some(declaration) = next_declaration(s) {
        declarations.push(declaration);
    }
    declarations
}

/// The next valid declaration before the end of the block or of the text.
fn next_declaration<'a>(s: &mut Stream<'a>) -> Option<Declaration<'a>> {
    loop {
        let _ = s.skip_spaces_and_comments();
        match s.curr_byte().ok()? {
            b'}' => return None,
            b';' => {
                s.advance(1);
                continue;
            }
            _ => {}
        }
        let start = *s;
        if let Ok(declaration) = consume_declaration(s) {
            return Some(declaration);
        }
        *s = start;
        s.skip_to(b";{");
        if s.curr_byte() == Ok(b'{') {
            consume_block(s);
        }
    }
}

pub struct DeclarationTokenizer<'a> {
    stream: Stream<'a>,
}

impl<'a> From<&'a str> for DeclarationTokenizer<'a> {
    fn from(text: &'a str) -> Self {
        DeclarationTokenizer {
            stream: Stream::from(text),
        }
    }
}

impl<'a> Iterator for DeclarationTokenizer<'a> {
    type Item = Declaration<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(declaration) = next_declaration(&mut self.stream) {
                return Some(declaration);
            }
            // a stray brace does not end a `style` attribute
            self.stream.curr_byte().ok()?;
            self.stream.advance(1);
        }
    }
}

fn consume_declaration<'a>(s: &mut Stream<'a>) -> Result<Declaration<'a>, Error> {
    s.skip_spaces_and_comments()?;

    // Parse name.

    // https://snook.ca/archives/html_and_css/targetting_ie7
    if s.curr_byte() == Ok(b'*') {
        s.advance(1);
    }

    let name = s.consume_ident()?;

    s.skip_spaces_and_comments()?;
    s.consume_byte(b':')?;
    s.skip_spaces_and_comments()?;

    // Parse value.
    let start = s.pos();
    let mut end = s.pos();
    while consume_term(s).is_ok() {
        end = s.pos();
        s.skip_spaces_and_comments()?;
    }
    let value = s.slice_range(start, end).trim();

    s.skip_spaces_and_comments()?;

    // Check for `important`.
    let mut important = false;
    if s.curr_byte() == Ok(b'!') {
        s.advance(1);
        s.skip_spaces_and_comments()?;
        important = s.consume_ident()?.eq_ignore_ascii_case(IMPORTANT);
        s.skip_spaces_and_comments()?;
    }

    let ended = matches!(s.curr_byte(), Err(_) | Ok(b';' | b'}'));
    if value.is_empty() || !ended {
        return Err(Error::InvalidValue);
    }

    Ok(Declaration { name, value, important })
}

fn consume_term(s: &mut Stream<'_>) -> Result<(), Error> {
    fn consume_digits(s: &mut Stream<'_>) {
        while let Ok(b'0'..=b'9') = s.curr_byte() {
            s.advance(1);
        }
    }

    match s.curr_byte()? {
        b'#' => {
            s.advance(1);
            match s.consume_ident() {
                Ok(_) => {}
                Err(_) => {
                    // Try consume as a hex color.
                    while let Ok(c) = s.curr_byte() {
                        match c {
                            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => s.advance(1),
                            _ => break,
                        }
                    }
                }
            }
        }
        b'+' | b'-' | b'0'..=b'9' | b'.' => {
            // Consume number.

            s.advance(1);
            consume_digits(s);
            if s.curr_byte() == Ok(b'.') {
                s.advance(1);
                consume_digits(s);
            }

            if s.curr_byte() == Ok(b'%') {
                s.advance(1);
            } else {
                // Consume suffix if any.
                let _ = s.consume_ident();
            }
        }
        b'\'' | b'"' => {
            s.consume_string()?;
        }
        b',' | b'/' => {
            s.advance(1);
        }
        _ => {
            let _ = s.consume_ident()?;

            // Consume function.
            if s.curr_byte() == Ok(b'(') {
                s.advance(1);
                s.skip_to(b")");
                s.consume_byte(b')')?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Nth, StyleSheet};

    #[test]
    fn nth_expressions() {
        let nth = |text| Nth::parse(text).unwrap();
        assert!(nth("odd").matches(3) && !nth("odd").matches(2));
        assert!(nth("2n").matches(4));
        assert!(nth("-n+3").matches(2) && !nth("-n+3").matches(4));
        assert!(nth("3").matches(3) && !nth("3").matches(6));
        assert!(nth("n").matches(1) && nth("2n + 1").matches(5));
        assert!(Nth::parse("2x").is_none());
    }

    #[test]
    fn unsupported_pseudo_class_skips_the_rule() {
        let mut sheet = StyleSheet::new();
        sheet.parse_more("a:hover-x { x: 1 } b:not(c d) { x: 2 } e { x: 3 }");
        assert_eq!(sheet.rules.len(), 1);
    }
}
