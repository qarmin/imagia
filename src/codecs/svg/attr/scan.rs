//! A cursor over attribute text with the number grammar of SVG (shared by every attribute parser).

#[derive(Clone, Copy, Debug)]
pub(crate) struct Scanner<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Scanner<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    pub(crate) fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    pub(crate) fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    pub(crate) fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    pub(crate) fn rest(&self) -> &'a str {
        self.text.get(self.pos..).unwrap_or_default()
    }

    pub(crate) fn skip(&mut self, count: usize) {
        self.pos = (self.pos + count).min(self.text.len());
    }

    pub(crate) fn jump_to_end(&mut self) {
        self.pos = self.text.len();
    }

    pub(crate) fn skip_spaces(&mut self) {
        while self.peek().is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    pub(crate) fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.pos += 1;
        }
        found
    }

    pub(crate) fn expect(&mut self, byte: u8) -> Option<()> {
        self.eat(byte).then_some(())
    }

    /// A trailing comma after a list item.
    pub(crate) fn list_separator(&mut self) {
        self.eat(b',');
    }

    pub(crate) fn take_while(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let start = self.pos;
        while self.peek().is_some_and(&keep) {
            self.pos += 1;
        }
        self.text.get(start..self.pos).unwrap_or_default()
    }

    fn skip_digits(&mut self) {
        self.take_while(|c| c.is_ascii_digit());
    }

    /// A finite number; an `e` that starts `em` or `ex` is a unit, not an exponent.
    pub(crate) fn number(&mut self) -> Option<f64> {
        self.skip_spaces();
        let start = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        match self.peek()? {
            b'0'..=b'9' => self.skip_digits(),
            b'.' => {}
            _ => return None,
        }
        if self.eat(b'.') {
            self.skip_digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let next = self.text.as_bytes().get(self.pos + 1).copied()?;
            if next != b'm' && next != b'x' {
                self.pos += 1;
                match self.peek()? {
                    b'+' | b'-' => {
                        self.pos += 1;
                        self.skip_digits();
                    }
                    b'0'..=b'9' => self.skip_digits(),
                    _ => return None,
                }
            }
        }
        self.text
            .get(start..self.pos)?
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
    }

    pub(crate) fn list_number(&mut self) -> Option<f64> {
        if self.at_end() {
            return None;
        }
        let n = self.number()?;
        self.skip_spaces();
        self.list_separator();
        Some(n)
    }

    /// A number with an optional `px` (CSS transforms), then the list separator.
    pub(crate) fn list_px(&mut self) -> Option<f64> {
        if self.at_end() {
            return None;
        }
        let n = self.number()?;
        if self.starts_with("px") {
            self.skip(2);
        }
        self.skip_spaces();
        self.list_separator();
        Some(n)
    }

    pub(crate) fn number_or_percent(&mut self) -> Option<f64> {
        self.skip_spaces();
        let n = self.number()?;
        Some(if self.eat(b'%') { n / 100.0 } else { n })
    }

    pub(crate) fn list_number_or_percent(&mut self) -> Option<f64> {
        if self.at_end() {
            return None;
        }
        let n = self.number_or_percent()?;
        self.skip_spaces();
        self.list_separator();
        Some(n)
    }
}

/// The pairs of an `x y x y ...` list; it ends at the first value that is not a number.
pub(crate) struct PointsParser<'a>(Scanner<'a>);

impl<'a> PointsParser<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self(Scanner::new(text))
    }
}

impl Iterator for PointsParser<'_> {
    type Item = (f64, f64);

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.at_end() {
            return None;
        }
        let x = self.0.list_number()?;
        let y = self.0.list_number()?;
        Some((x, y))
    }
}

/// A number that fills the whole text.
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let n = scanner.number()?;
    scanner.skip_spaces();
    scanner.at_end().then_some(n)
}

/// A list of numbers separated by spaces or commas; `None` when any item is not a number.
pub(crate) fn parse_number_list(text: &str) -> Option<Vec<f64>> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let mut out = Vec::new();
    while !scanner.at_end() {
        out.push(scanner.list_number()?);
    }
    Some(out)
}
