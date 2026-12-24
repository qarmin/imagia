// Copyright 2016 the SimpleCSS Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use core::str;

use super::Error;

pub(super) const ESCAPE: char = '\\';
pub(super) const MAX_HEX_DIGITS: usize = 6;

trait CssCharExt {
    fn is_name_start(&self) -> bool;
    fn is_name_char(&self) -> bool;
    fn is_non_ascii(&self) -> bool;
}

impl CssCharExt for char {
    #[inline]
    fn is_name_start(&self) -> bool {
        match *self {
            '_' | 'a'..='z' | 'A'..='Z' => true,
            _ => self.is_non_ascii(),
        }
    }

    #[inline]
    fn is_name_char(&self) -> bool {
        match *self {
            '_' | 'a'..='z' | 'A'..='Z' | '0'..='9' | '-' => true,
            _ => self.is_non_ascii(),
        }
    }

    #[inline]
    fn is_non_ascii(&self) -> bool {
        !self.is_ascii()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Stream<'a> {
    text: &'a str,
    pos: usize,
    end: usize,
}

impl<'a> From<&'a str> for Stream<'a> {
    fn from(text: &'a str) -> Self {
        Stream::new(text)
    }
}

impl<'a> Stream<'a> {
    pub fn new(text: &'a str) -> Self {
        Stream {
            text,
            pos: 0,
            end: text.len(),
        }
    }

    #[inline]
    pub fn pos(&self) -> usize {
        self.pos
    }

    #[inline]
    pub fn at_end(&self) -> bool {
        self.pos >= self.end
    }

    #[inline]
    pub fn curr_byte(&self) -> Result<u8, Error> {
        if self.at_end() {
            return Err(Error::UnexpectedEndOfStream);
        }

        Ok(self.curr_byte_unchecked())
    }

    #[inline]
    pub fn curr_byte_unchecked(&self) -> u8 {
        self.text.as_bytes()[self.pos]
    }

    #[inline]
    pub fn next_byte(&self) -> Result<u8, Error> {
        if self.pos + 1 >= self.end {
            return Err(Error::UnexpectedEndOfStream);
        }

        Ok(self.text.as_bytes()[self.pos + 1])
    }

    #[inline]
    pub fn advance(&mut self, n: usize) {
        debug_assert!(self.pos + n <= self.end);
        self.pos += n;
    }

    pub fn consume_byte(&mut self, c: u8) -> Result<(), Error> {
        if self.curr_byte()? != c {
            return Err(Error::InvalidByte);
        }

        self.advance(1);
        Ok(())
    }

    pub fn try_consume_byte(&mut self, c: u8) {
        if self.curr_byte() == Ok(c) {
            self.advance(1);
        }
    }

    pub fn consume_bytes<F>(&mut self, f: F) -> &'a str
    where
        F: FnMut(u8) -> bool,
    {
        let start = self.pos;
        self.skip_bytes(f);
        self.slice_back(start)
    }

    pub fn skip_bytes<F>(&mut self, mut f: F)
    where
        F: FnMut(u8) -> bool,
    {
        while !self.at_end() && f(self.curr_byte_unchecked()) {
            self.advance(1);
        }
    }

    #[inline]
    fn chars(&self) -> str::Chars<'a> {
        self.text.get(self.pos..self.end).unwrap_or_default().chars()
    }

    #[inline]
    pub fn slice_range(&self, start: usize, end: usize) -> &'a str {
        self.text.get(start..end).unwrap_or_default()
    }

    #[inline]
    pub fn slice_back(&self, pos: usize) -> &'a str {
        self.text.get(pos..self.pos).unwrap_or_default()
    }

    #[inline]
    pub fn slice_tail(&self) -> &'a str {
        self.text.get(self.pos..).unwrap_or_default()
    }

    #[inline]
    pub fn skip_spaces(&mut self) {
        while !self.at_end() {
            match self.curr_byte_unchecked() {
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' => self.advance(1),
                _ => break,
            }
        }
    }

    #[inline]
    pub fn skip_spaces_and_comments(&mut self) -> Result<(), Error> {
        self.skip_spaces();
        while self.curr_byte() == Ok(b'/') && self.next_byte() == Ok(b'*') {
            self.skip_comment()?;
            self.skip_spaces();
        }

        Ok(())
    }

    /// Skips one character of a name, or an escape: `\\` and a character, or up to six hexadecimal digits and a space.
    fn skip_name_char(&mut self, allowed: impl Fn(&char) -> bool) -> bool {
        let mut chars = self.chars();
        let length = match (chars.next(), chars.next()) {
            (Some(ESCAPE), Some(digit)) if digit.is_ascii_hexdigit() => {
                let digits = self
                    .chars()
                    .skip(1)
                    .take(MAX_HEX_DIGITS)
                    .take_while(char::is_ascii_hexdigit)
                    .count();
                let space = self.chars().nth(1 + digits).is_some_and(|c| c.is_ascii_whitespace());
                1 + digits + usize::from(space)
            }
            (Some(ESCAPE), Some(next)) if next != '\n' => ESCAPE.len_utf8() + next.len_utf8(),
            (Some(c), _) if allowed(&c) => c.len_utf8(),
            _ => return false,
        };
        self.advance(length);
        true
    }

    /// Moves to the first of `stops` outside brackets, strings and comments, or to the `}` that ends the enclosing block.
    pub fn skip_to(&mut self, stops: &[u8]) {
        let (mut braces, mut brackets) = (0usize, 0usize);
        while !self.at_end() {
            let byte = self.curr_byte_unchecked();
            if braces + brackets == 0 && stops.contains(&byte) || braces == 0 && byte == b'}' {
                return;
            }
            match byte {
                b'(' | b'[' => brackets += 1,
                b')' | b']' => brackets = brackets.saturating_sub(1),
                b'{' => braces += 1,
                b'}' => {
                    braces -= 1;
                    brackets = 0;
                }
                _ => {}
            }
            self.skip_unit();
        }
    }

    /// Skips a comment, a string, an escape or one byte.
    pub fn skip_unit(&mut self) {
        let start = self.pos;
        let skipped = match self.curr_byte_unchecked() {
            b'/' if self.next_byte() == Ok(b'*') => {
                let _ = self.skip_comment();
                return;
            }
            b'"' | b'\'' => self.consume_string().is_ok(),
            b'\\' => {
                self.pos = (self.pos + 2).min(self.end);
                true
            }
            _ => false,
        };
        if !skipped {
            self.pos = start + 1;
        }
    }

    pub fn consume_ident(&mut self) -> Result<&'a str, Error> {
        let start = self.pos();

        if self.curr_byte() == Ok(b'-') {
            self.advance(1);
        }
        // A custom property name starts with two hyphens.
        let custom_property = start + 1 == self.pos() && self.curr_byte() == Ok(b'-');
        if custom_property {
            self.advance(1);
        }

        if !custom_property && !self.at_end() && !self.skip_name_char(CssCharExt::is_name_start) {
            return Err(Error::InvalidIdent);
        }
        while self.skip_name_char(CssCharExt::is_name_char) {}

        if start == self.pos() {
            return Err(Error::InvalidIdent);
        }

        let name = self.slice_back(start);
        Ok(name)
    }

    pub fn consume_string(&mut self) -> Result<&'a str, Error> {
        // Check for opening quote.
        let quote = self.curr_byte()?;
        if quote == b'\'' || quote == b'"' {
            self.advance(1);

            let start = self.pos();

            while !self.at_end() {
                let curr = self.curr_byte_unchecked();
                if curr == quote {
                    break;
                }
                let escaped = curr == b'\\' && self.next_byte().is_ok();
                self.advance(if escaped { 2 } else { 1 });
            }

            let value = self.slice_back(start);

            // Check for closing quote.
            self.consume_byte(quote)?;

            Ok(value)
        } else {
            self.consume_ident()
        }
    }

    pub fn skip_comment(&mut self) -> Result<(), Error> {
        self.skip_comment_impl().map_err(|_| Error::InvalidComment)
    }

    fn skip_comment_impl(&mut self) -> Result<(), Error> {
        self.consume_byte(b'/')?;
        self.consume_byte(b'*')?;

        while !self.at_end() {
            let curr = self.curr_byte_unchecked();
            if curr == b'*' && self.next_byte() == Ok(b'/') {
                break;
            }

            self.advance(1);
        }

        self.consume_byte(b'*')?;
        self.consume_byte(b'/')?;
        Ok(())
    }
}
