use super::{AttributeCase, AttributeOperator, Error, MatchList, NthKind, stream::Stream};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectorToken<'a> {
    UniversalSelector,
    TypeSelector(&'a str),
    ClassSelector(&'a str),
    IdSelector(&'a str),
    AttributeSelector(&'a str, AttributeOperator<'a>, AttributeCase),
    PseudoClass(&'a str),
    LangPseudoClass(&'a str),

    NthPseudoClass(NthKind, &'a str),

    ListPseudoClass(MatchList, &'a str),
    DescendantCombinator,
    ChildCombinator,
    AdjacentCombinator,
    GeneralSiblingCombinator,
}
pub struct SelectorTokenizer<'a> {
    pub(super) stream: Stream<'a>,
    after_combinator: bool,
    finished: bool,
}

impl<'a> From<&'a str> for SelectorTokenizer<'a> {
    fn from(text: &'a str) -> Self {
        SelectorTokenizer {
            stream: Stream::from(text),
            after_combinator: true,
            finished: false,
        }
    }
}

impl<'a> SelectorTokenizer<'a> {
    fn consume_parenthesised(&mut self) -> &'a str {
        let mut depth = 0u32;
        self.stream.consume_bytes(|c| {
            match c {
                b'(' => depth += 1,
                b')' if depth == 0 => return false,
                b')' => depth -= 1,
                _ => {}
            }
            true
        })
    }
}

impl<'a> Iterator for SelectorTokenizer<'a> {
    type Item = Result<SelectorToken<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished || self.stream.at_end() {
            if self.after_combinator {
                self.after_combinator = false;
                return Some(Err(Error::SelectorMissing));
            }

            return None;
        }

        macro_rules! try2 {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(e) => {
                        self.finished = true;
                        return Some(Err(e));
                    }
                }
            };
        }

        match self.stream.curr_byte_unchecked() {
            b'*' => {
                if !self.after_combinator {
                    self.finished = true;
                    return Some(Err(Error::UnexpectedSelector));
                }

                self.after_combinator = false;
                self.stream.advance(1);
                Some(Ok(SelectorToken::UniversalSelector))
            }
            b'#' => {
                self.after_combinator = false;
                self.stream.advance(1);
                let ident = try2!(self.stream.consume_ident());
                Some(Ok(SelectorToken::IdSelector(ident)))
            }
            b'.' => {
                self.after_combinator = false;
                self.stream.advance(1);
                let ident = try2!(self.stream.consume_ident());
                Some(Ok(SelectorToken::ClassSelector(ident)))
            }
            b'[' => {
                self.after_combinator = false;
                self.stream.advance(1);
                let ident = try2!(self.stream.consume_ident());

                let op = match try2!(self.stream.curr_byte()) {
                    b']' => AttributeOperator::Exists,
                    b'=' => {
                        self.stream.advance(1);
                        let value = try2!(self.stream.consume_string());
                        AttributeOperator::Matches(value)
                    }
                    b'~' => {
                        self.stream.advance(1);
                        try2!(self.stream.consume_byte(b'='));
                        let value = try2!(self.stream.consume_string());
                        AttributeOperator::Contains(value)
                    }
                    b'|' => {
                        self.stream.advance(1);
                        try2!(self.stream.consume_byte(b'='));
                        let value = try2!(self.stream.consume_string());
                        AttributeOperator::StartsWith(value)
                    }
                    b'^' => {
                        self.stream.advance(1);
                        try2!(self.stream.consume_byte(b'='));
                        AttributeOperator::Prefix(try2!(self.stream.consume_string()))
                    }
                    b'$' => {
                        self.stream.advance(1);
                        try2!(self.stream.consume_byte(b'='));
                        AttributeOperator::Suffix(try2!(self.stream.consume_string()))
                    }
                    b'*' => {
                        self.stream.advance(1);
                        try2!(self.stream.consume_byte(b'='));
                        AttributeOperator::Substring(try2!(self.stream.consume_string()))
                    }
                    _ => {
                        self.finished = true;
                        return Some(Err(Error::InvalidAttributeSelector));
                    }
                };

                self.stream.skip_spaces();
                let mut case = AttributeCase::Sensitive;
                if let Ok(flag) = self.stream.curr_byte() {
                    if matches!(flag, b'i' | b'I') {
                        case = AttributeCase::Insensitive;
                    }
                    if matches!(flag, b'i' | b'I' | b's' | b'S') {
                        self.stream.advance(1);
                        self.stream.skip_spaces();
                    }
                }
                try2!(self.stream.consume_byte(b']'));

                Some(Ok(SelectorToken::AttributeSelector(ident, op, case)))
            }
            b':' => {
                self.after_combinator = false;
                self.stream.advance(1);
                let ident = try2!(self.stream.consume_ident());

                if ident == "lang" {
                    try2!(self.stream.consume_byte(b'('));
                    let lang = self.stream.consume_bytes(|c| c != b')').trim();
                    try2!(self.stream.consume_byte(b')'));

                    if lang.is_empty() {
                        self.finished = true;
                        return Some(Err(Error::InvalidLanguagePseudoClass));
                    }

                    Some(Ok(SelectorToken::LangPseudoClass(lang)))
                } else if let Some(kind) = match ident {
                    "not" => Some(MatchList::Not),
                    "is" | "matches" | "-webkit-any" | "-moz-any" => Some(MatchList::Is),
                    "where" => Some(MatchList::Where),
                    "has" => Some(MatchList::Has),
                    _ => None,
                } {
                    try2!(self.stream.consume_byte(b'('));
                    let argument = self.consume_parenthesised();
                    try2!(self.stream.consume_byte(b')'));
                    Some(Ok(SelectorToken::ListPseudoClass(kind, argument)))
                } else if let Some(kind) = match ident {
                    "nth-child" => Some(NthKind::Child),
                    "nth-last-child" => Some(NthKind::LastChild),
                    "nth-of-type" => Some(NthKind::OfType),
                    "nth-last-of-type" => Some(NthKind::LastOfType),
                    _ => None,
                } {
                    try2!(self.stream.consume_byte(b'('));
                    let argument = self.consume_parenthesised();
                    try2!(self.stream.consume_byte(b')'));
                    Some(Ok(SelectorToken::NthPseudoClass(kind, argument)))
                } else {
                    Some(Ok(SelectorToken::PseudoClass(ident)))
                }
            }
            b'>' => {
                if self.after_combinator {
                    self.after_combinator = false;
                    self.finished = true;
                    return Some(Err(Error::UnexpectedCombinator));
                }

                self.stream.advance(1);
                self.after_combinator = true;
                Some(Ok(SelectorToken::ChildCombinator))
            }
            b'+' => {
                if self.after_combinator {
                    self.after_combinator = false;
                    self.finished = true;
                    return Some(Err(Error::UnexpectedCombinator));
                }

                self.stream.advance(1);
                self.after_combinator = true;
                Some(Ok(SelectorToken::AdjacentCombinator))
            }
            b'~' => {
                if self.after_combinator {
                    self.after_combinator = false;
                    self.finished = true;
                    return Some(Err(Error::UnexpectedCombinator));
                }

                self.stream.advance(1);
                self.after_combinator = true;
                Some(Ok(SelectorToken::GeneralSiblingCombinator))
            }
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' => {
                self.stream.skip_spaces();

                if self.after_combinator {
                    return self.next();
                }

                while self.stream.curr_byte() == Ok(b'/') {
                    try2!(self.stream.skip_comment());
                    self.stream.skip_spaces();
                }

                match self.stream.curr_byte() {
                    Ok(b'>' | b'+' | b'~' | b',' | b'{') | Err(_) => self.next(),
                    _ => {
                        if self.after_combinator {
                            self.after_combinator = false;
                            self.finished = true;
                            return Some(Err(Error::UnexpectedSelector));
                        }

                        self.after_combinator = true;
                        Some(Ok(SelectorToken::DescendantCombinator))
                    }
                }
            }
            b'/' => {
                if self.stream.next_byte() == Ok(b'*') {
                    try2!(self.stream.skip_comment());
                } else {
                    self.finished = true;
                }

                self.next()
            }
            b',' | b'{' => {
                self.finished = true;
                self.next()
            }
            _ => {
                let ident = try2!(self.stream.consume_ident());

                if !self.after_combinator {
                    self.finished = true;
                    return Some(Err(Error::UnexpectedSelector));
                }

                self.after_combinator = false;
                Some(Ok(SelectorToken::TypeSelector(ident)))
            }
        }
    }
}
