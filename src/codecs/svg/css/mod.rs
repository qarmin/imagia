//! A CSS 2.1 subset parser and selector matcher, derived from simplecss 0.2.2 (Apache-2.0 OR MIT, the `SimpleCSS` Authors), extended with the `^=`, `$=` and `*=` attribute operators, `:last-child`, `:only-child`, `:nth-child`, `:nth-last-child`, the `-of-type` forms, `:empty`, `:root`, `:not`, `:is` and `:where`, and the `~` combinator.

use core::fmt;

mod selector;
mod stream;
mod tokenizer;

pub(super) use selector::*;
use stream::Stream;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    UnexpectedEndOfStream,
    InvalidIdent(TextPos),
    InvalidComment(TextPos),
    InvalidValue(TextPos),
    InvalidByte { expected: u8, actual: u8, pos: TextPos },
    SelectorMissing,
    UnexpectedSelector,
    UnexpectedCombinator,
    InvalidAttributeSelector,
    InvalidLanguagePseudoClass,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnexpectedEndOfStream => {
                write!(f, "unexpected end of stream")
            }
            Self::InvalidIdent(pos) => {
                write!(f, "invalid ident at {pos}")
            }
            Self::InvalidComment(pos) => {
                write!(f, "invalid comment at {pos}")
            }
            Self::InvalidValue(pos) => {
                write!(f, "invalid value at {pos}")
            }
            Self::InvalidByte { expected, actual, pos } => {
                write!(f, "expected '{}' not '{}' at {}", expected as char, actual as char, pos)
            }
            Self::SelectorMissing => {
                write!(f, "selector missing")
            }
            Self::UnexpectedSelector => {
                write!(f, "unexpected selector")
            }
            Self::UnexpectedCombinator => {
                write!(f, "unexpected combinator")
            }
            Self::InvalidAttributeSelector => {
                write!(f, "invalid or unsupported attribute selector")
            }
            Self::InvalidLanguagePseudoClass => {
                write!(f, "invalid language pseudo-class")
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextPos {
    pub row: u32,
    pub col: u32,
}

impl TextPos {
    pub fn new(row: u32, col: u32) -> Self {
        Self { row, col }
    }
}

impl fmt::Display for TextPos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.row, self.col)
    }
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
#[derive(Clone, Debug)]
pub struct StyleSheet<'a> {
    pub rules: Vec<Rule<'a>>,
    pub keyframes: Vec<Keyframes<'a>>,
    /// The declarations of every `@font-face` rule.
    pub font_faces: Vec<Vec<Declaration<'a>>>,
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
        }
    }
    pub fn parse_more(&mut self, text: &'a str) {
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

    s.skip_bytes(|c| c != b';' && c != b'{');

    match s.curr_byte()? {
        b';' => s.advance(1),
        b'{' => consume_block(s),
        _ => {}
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
    consume_until_block_end(s);
}

fn consume_until_block_end(s: &mut Stream<'_>) {
    // Block can have nested blocks, so we have to check for matching braces.
    // We simply counting the number of opening braces, which is incorrect,
    // since `{` can be inside a string, but it's fine for majority of the cases.

    let mut braces = 0;
    while !s.at_end() {
        match s.curr_byte_unchecked() {
            b'{' => {
                braces += 1;
            }
            b'}' => {
                if braces == 0 {
                    break;
                }
                braces -= 1;
            }
            _ => {}
        }

        s.advance(1);
    }

    s.try_consume_byte(b'}');
}

fn consume_declarations<'a>(s: &mut Stream<'a>) -> Vec<Declaration<'a>> {
    let mut declarations = Vec::new();

    while !s.at_end() && s.curr_byte() != Ok(b'}') {
        if let Ok(declaration) = consume_declaration(s) {
            declarations.push(declaration);
        } else {
            consume_until_block_end(s);
            break;
        }
    }

    declarations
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
        let _ = self.stream.skip_spaces_and_comments();

        if self.stream.at_end() {
            return None;
        }

        if let Ok(v) = consume_declaration(&mut self.stream) {
            Some(v)
        } else {
            self.stream.jump_to_end();
            None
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
        if s.slice_tail().starts_with("important") {
            s.advance(9);
            important = true;
        }
    }

    s.skip_spaces_and_comments()?;

    while s.curr_byte() == Ok(b';') {
        s.advance(1);
        s.skip_spaces_and_comments()?;
    }

    s.skip_spaces_and_comments()?;

    if value.is_empty() {
        return Err(Error::InvalidValue(s.gen_text_pos_from(start)));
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
        b',' => {
            s.advance(1);
        }
        _ => {
            let _ = s.consume_ident()?;

            // Consume function.
            if s.curr_byte() == Ok(b'(') {
                let mut depth = 0u32;
                s.skip_bytes(|c| {
                    match c {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    depth > 0
                });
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
