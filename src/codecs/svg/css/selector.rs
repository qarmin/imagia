// Copyright 2019 the SimpleCSS Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::fmt;

use super::{Error, stream::Stream};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttributeOperator<'a> {
    Exists,
    Matches(&'a str),
    Contains(&'a str),
    StartsWith(&'a str),
    Prefix(&'a str),
    Suffix(&'a str),
    Substring(&'a str),
}

impl AttributeOperator<'_> {
    pub fn matches(&self, value: &str, case: AttributeCase) -> bool {
        let fold = |s: &str| -> String {
            match case {
                AttributeCase::Sensitive => s.to_owned(),
                AttributeCase::Insensitive => s.to_ascii_lowercase(),
            }
        };
        let value = fold(value);
        let value = value.as_str();
        match *self {
            AttributeOperator::Exists => true,
            AttributeOperator::Matches(v) => value == fold(v),
            AttributeOperator::Contains(v) => {
                let v = fold(v);
                value.split(' ').any(|s| s == v)
            }
            AttributeOperator::StartsWith(v) => {
                let v = fold(v);
                value == v || value.strip_prefix(v.as_str()).is_some_and(|rest| rest.starts_with('-'))
            }
            AttributeOperator::Prefix(v) => !v.is_empty() && value.starts_with(fold(v).as_str()),
            AttributeOperator::Suffix(v) => !v.is_empty() && value.ends_with(fold(v).as_str()),
            AttributeOperator::Substring(v) => !v.is_empty() && value.contains(fold(v).as_str()),
        }
    }
}

/// The `i` and `s` flags of an attribute selector; values are folded ASCII-only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AttributeCase {
    #[default]
    Sensitive,
    Insensitive,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nth {
    pub step: i32,
    pub offset: i32,
}

impl Nth {
    const FIRST: Self = Self { step: 0, offset: 1 };

    pub fn parse(text: &str) -> Option<Self> {
        let text: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        match text.as_str() {
            "odd" => return Some(Self { step: 2, offset: 1 }),
            "even" => return Some(Self { step: 2, offset: 0 }),
            _ => {}
        }
        let Some((step, offset)) = text.split_once('n') else {
            return text.parse().ok().map(|offset| Self { step: 0, offset });
        };
        let step = match step {
            "" | "+" => 1,
            "-" => -1,
            digits => digits.parse().ok()?,
        };
        let offset = if offset.is_empty() { 0 } else { offset.parse().ok()? };
        Some(Self { step, offset })
    }

    pub fn matches(self, index: i64) -> bool {
        let (step, offset) = (i64::from(self.step), i64::from(self.offset));
        if step == 0 {
            return index == offset;
        }
        let distance = index - offset;
        distance % step == 0 && distance / step >= 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PseudoClass<'a> {
    FirstChild,
    LastChild,
    OnlyChild,
    Empty,
    Root,
    NthChild(Nth),
    NthLastChild(Nth),
    NthOfType(Nth),
    NthLastOfType(Nth),
    OnlyOfType,
    Link,
    Visited,
    Hover,
    Active,
    Focus,
    Lang(&'a str),
}

impl fmt::Display for PseudoClass<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PseudoClass::FirstChild => write!(f, "first-child"),
            PseudoClass::LastChild => write!(f, "last-child"),
            PseudoClass::OnlyChild => write!(f, "only-child"),
            PseudoClass::Empty => write!(f, "empty"),
            PseudoClass::Root => write!(f, "root"),
            PseudoClass::NthChild(nth) => write!(f, "nth-child({}n+{})", nth.step, nth.offset),
            PseudoClass::NthLastChild(nth) => write!(f, "nth-last-child({}n+{})", nth.step, nth.offset),
            PseudoClass::NthOfType(nth) => write!(f, "nth-of-type({}n+{})", nth.step, nth.offset),
            PseudoClass::NthLastOfType(nth) => write!(f, "nth-last-of-type({}n+{})", nth.step, nth.offset),
            PseudoClass::OnlyOfType => write!(f, "only-of-type"),
            PseudoClass::Link => write!(f, "link"),
            PseudoClass::Visited => write!(f, "visited"),
            PseudoClass::Hover => write!(f, "hover"),
            PseudoClass::Active => write!(f, "active"),
            PseudoClass::Focus => write!(f, "focus"),
            PseudoClass::Lang(lang) => write!(f, "lang({lang})"),
        }
    }
}
pub trait Element: Sized {
    fn parent_element(&self) -> Option<Self>;
    fn prev_sibling_element(&self) -> Option<Self>;
    fn next_sibling_element(&self) -> Option<Self>;
    fn has_local_name(&self, name: &str) -> bool;
    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>, case: AttributeCase) -> bool;
    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool;
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum SimpleSelectorType<'a> {
    Type(&'a str),
    Universal,
}

#[derive(Clone, PartialEq, Debug)]
enum SubSelector<'a> {
    Attribute(&'a str, AttributeOperator<'a>, AttributeCase),
    PseudoClass(PseudoClass<'a>),
    Match(MatchList, Vec<SimpleSelector<'a>>),
    /// `:nth-child(an+b of S)` and `:nth-last-child(an+b of S)`: the position counts only the siblings matching S.
    NthOf(NthKind, Nth, Vec<SimpleSelector<'a>>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NthKind {
    Child,
    LastChild,
    OfType,
    LastOfType,
}

/// The selector list functions: `:not()` needs none of the compound selectors to match, `:is()` and `:where()` any of them; `:where()` adds no specificity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchList {
    Not,
    Is,
    Where,
}

#[derive(Clone, PartialEq, Debug)]
struct SimpleSelector<'a> {
    kind: SimpleSelectorType<'a>,
    subselectors: Vec<SubSelector<'a>>,
}

impl SimpleSelector<'_> {
    fn add_specificity(&self, spec: &mut [u8; 3]) {
        if matches!(self.kind, SimpleSelectorType::Type(_)) {
            spec[2] = spec[2].saturating_add(1);
        }

        for sub in &self.subselectors {
            match sub {
                SubSelector::Attribute("id", ..) => spec[0] = spec[0].saturating_add(1),
                SubSelector::Match(MatchList::Where, _) => {}
                SubSelector::NthOf(_, _, list) => {
                    spec[1] = spec[1].saturating_add(1);
                    let mut highest = [0u8; 3];
                    for inner in list {
                        let mut own = [0u8; 3];
                        inner.add_specificity(&mut own);
                        highest = highest.max(own);
                    }
                    for (total, extra) in spec.iter_mut().zip(highest) {
                        *total = total.saturating_add(extra);
                    }
                }
                SubSelector::Match(_, list) => {
                    let mut highest = [0u8; 3];
                    for inner in list {
                        let mut own = [0u8; 3];
                        inner.add_specificity(&mut own);
                        highest = highest.max(own);
                    }
                    for (total, add) in spec.iter_mut().zip(highest) {
                        *total = total.saturating_add(add);
                    }
                }
                _ => spec[1] = spec[1].saturating_add(1),
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Combinator {
    None,
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Clone, Debug)]
struct Component<'a> {
    combinator: Combinator,
    selector: SimpleSelector<'a>,
}
#[derive(Clone, Debug)]
pub struct Selector<'a> {
    components: Vec<Component<'a>>,
}

impl Selector<'_> {
    pub fn specificity(&self) -> [u8; 3] {
        let mut spec = [0u8; 3];

        for selector in self.components.iter().map(|c| &c.selector) {
            selector.add_specificity(&mut spec);
        }

        spec
    }
    pub fn matches<E: Element>(&self, element: &E) -> bool {
        assert!(!self.components.is_empty(), "selector must not be empty");
        assert_eq!(
            self.components[0].combinator,
            Combinator::None,
            "the first component must not have a combinator"
        );

        self.matches_impl(self.components.len() - 1, element)
    }

    fn matches_impl<E: Element>(&self, idx: usize, element: &E) -> bool {
        let component = &self.components[idx];

        if !match_selector(&component.selector, element) {
            return false;
        }

        match component.combinator {
            Combinator::Descendant => {
                let mut parent = element.parent_element();
                while let Some(e) = parent {
                    if self.matches_impl(idx - 1, &e) {
                        return true;
                    }

                    parent = e.parent_element();
                }

                false
            }
            Combinator::Child => {
                if let Some(parent) = element.parent_element()
                    && self.matches_impl(idx - 1, &parent)
                {
                    return true;
                }

                false
            }
            Combinator::AdjacentSibling => {
                if let Some(prev) = element.prev_sibling_element()
                    && self.matches_impl(idx - 1, &prev)
                {
                    return true;
                }

                false
            }
            Combinator::GeneralSibling => {
                let mut prev = element.prev_sibling_element();
                while let Some(e) = prev {
                    if self.matches_impl(idx - 1, &e) {
                        return true;
                    }

                    prev = e.prev_sibling_element();
                }

                false
            }
            Combinator::None => true,
        }
    }
}

fn nth_step<E: Element>(kind: NthKind, element: &E) -> Option<E> {
    match kind {
        NthKind::LastChild => element.next_sibling_element(),
        _ => element.prev_sibling_element(),
    }
}

fn match_selector<E: Element>(selector: &SimpleSelector<'_>, element: &E) -> bool {
    if let SimpleSelectorType::Type(ident) = selector.kind
        && !element.has_local_name(ident)
    {
        return false;
    }

    for sub in &selector.subselectors {
        match sub {
            SubSelector::Attribute(name, operator, case) => {
                if !element.attribute_matches(name, *operator, *case) {
                    return false;
                }
            }
            SubSelector::PseudoClass(class) => {
                if !element.pseudo_class_matches(*class) {
                    return false;
                }
            }
            SubSelector::Match(kind, list) => {
                let any = list.iter().any(|inner| match_selector(inner, element));
                if any == (*kind == MatchList::Not) {
                    return false;
                }
            }
            SubSelector::NthOf(kind, nth, list) => {
                let in_list = |e: &E| list.iter().any(|inner| match_selector(inner, e));
                if !in_list(element) {
                    return false;
                }
                let mut position = 1i64;
                let mut sibling = nth_step(*kind, element);
                while let Some(e) = sibling {
                    position += i64::from(in_list(&e));
                    sibling = nth_step(*kind, &e);
                }
                if !nth.matches(position) {
                    return false;
                }
            }
        }
    }

    true
}

fn split_of(argument: &str) -> Option<(&str, &str)> {
    let lower = argument.to_ascii_lowercase();
    let at = lower.find(" of ")?;
    let (nth, rest) = argument.split_at_checked(at)?;
    Some((nth, rest.get(" of ".len()..)?))
}

pub(crate) fn parse(text: &str) -> (Option<Selector<'_>>, usize) {
    let mut components: Vec<Component<'_>> = Vec::new();
    let mut combinator = Combinator::None;

    let mut tokenizer = SelectorTokenizer::from(text);
    for token in &mut tokenizer {
        let mut add_sub = |sub| {
            if combinator == Combinator::None && !components.is_empty() {
                if let Some(ref mut component) = components.last_mut() {
                    component.selector.subselectors.push(sub);
                }
            } else {
                components.push(Component {
                    selector: SimpleSelector {
                        kind: SimpleSelectorType::Universal,
                        subselectors: vec![sub],
                    },
                    combinator,
                });

                combinator = Combinator::None;
            }
        };

        let Ok(token) = token else {
            return (None, tokenizer.stream.pos());
        };

        match token {
            SelectorToken::UniversalSelector => {
                components.push(Component {
                    selector: SimpleSelector {
                        kind: SimpleSelectorType::Universal,
                        subselectors: Vec::new(),
                    },
                    combinator,
                });

                combinator = Combinator::None;
            }
            SelectorToken::TypeSelector(ident) => {
                components.push(Component {
                    selector: SimpleSelector {
                        kind: SimpleSelectorType::Type(ident),
                        subselectors: Vec::new(),
                    },
                    combinator,
                });

                combinator = Combinator::None;
            }
            SelectorToken::ClassSelector(ident) => {
                add_sub(SubSelector::Attribute(
                    "class",
                    AttributeOperator::Contains(ident),
                    AttributeCase::Sensitive,
                ));
            }
            SelectorToken::IdSelector(id) => {
                add_sub(SubSelector::Attribute(
                    "id",
                    AttributeOperator::Matches(id),
                    AttributeCase::Sensitive,
                ));
            }
            SelectorToken::AttributeSelector(name, op, case) => {
                add_sub(SubSelector::Attribute(name, op, case));
            }
            SelectorToken::PseudoClass(ident) => {
                let class = match ident {
                    "first-child" => PseudoClass::FirstChild,
                    "last-child" => PseudoClass::LastChild,
                    "only-child" => PseudoClass::OnlyChild,
                    "empty" => PseudoClass::Empty,
                    "root" => PseudoClass::Root,
                    "first-of-type" => PseudoClass::NthOfType(Nth::FIRST),
                    "last-of-type" => PseudoClass::NthLastOfType(Nth::FIRST),
                    "only-of-type" => PseudoClass::OnlyOfType,
                    "link" => PseudoClass::Link,
                    "visited" => PseudoClass::Visited,
                    "hover" => PseudoClass::Hover,
                    "active" => PseudoClass::Active,
                    "focus" => PseudoClass::Focus,
                    _ => {
                        return (None, tokenizer.stream.pos());
                    }
                };

                // TODO: duplicates
                // TODO: order

                add_sub(SubSelector::PseudoClass(class));
            }
            SelectorToken::LangPseudoClass(lang) => {
                add_sub(SubSelector::PseudoClass(PseudoClass::Lang(lang)));
            }
            SelectorToken::NthPseudoClass(kind, argument) => {
                if let Some((nth_text, list_text)) = split_of(argument) {
                    let nth_kind = match kind {
                        NthKind::Child | NthKind::LastChild => kind,
                        NthKind::OfType | NthKind::LastOfType => return (None, tokenizer.stream.pos()),
                    };
                    let (Some(nth), Some(list)) = (Nth::parse(nth_text), parse_compound_list(list_text)) else {
                        return (None, tokenizer.stream.pos());
                    };
                    add_sub(SubSelector::NthOf(nth_kind, nth, list));
                    continue;
                }
                let Some(nth) = Nth::parse(argument) else {
                    return (None, tokenizer.stream.pos());
                };
                add_sub(SubSelector::PseudoClass(match kind {
                    NthKind::Child => PseudoClass::NthChild(nth),
                    NthKind::LastChild => PseudoClass::NthLastChild(nth),
                    NthKind::OfType => PseudoClass::NthOfType(nth),
                    NthKind::LastOfType => PseudoClass::NthLastOfType(nth),
                }));
            }
            SelectorToken::ListPseudoClass(kind, argument) => {
                let Some(list) = parse_compound_list(argument) else {
                    return (None, tokenizer.stream.pos());
                };
                add_sub(SubSelector::Match(kind, list));
            }
            SelectorToken::DescendantCombinator => {
                combinator = Combinator::Descendant;
            }
            SelectorToken::ChildCombinator => {
                combinator = Combinator::Child;
            }
            SelectorToken::GeneralSiblingCombinator => {
                combinator = Combinator::GeneralSibling;
            }
            SelectorToken::AdjacentCombinator => {
                combinator = Combinator::AdjacentSibling;
            }
        }
    }

    if components.is_empty() {
        (None, tokenizer.stream.pos())
    } else if components[0].combinator != Combinator::None {
        debug_assert_eq!(
            components[0].combinator,
            Combinator::None,
            "the first component must not have a combinator"
        );

        (None, tokenizer.stream.pos())
    } else {
        (Some(Selector { components }), tokenizer.stream.pos())
    }
}

/// Compound selectors separated by top-level commas.
fn parse_compound_list(text: &str) -> Option<Vec<SimpleSelector<'_>>> {
    let mut depth = 0u32;
    let mut start = 0;
    let mut list = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                list.push(parse_compound(text.get(start..i)?)?);
                start = i + 1;
            }
            _ => {}
        }
    }
    list.push(parse_compound(text.get(start..)?)?);
    Some(list)
}

fn parse_compound(text: &str) -> Option<SimpleSelector<'_>> {
    let text = text.trim();
    let (selector, consumed) = parse(text);
    let mut components = selector?.components;
    let component = components.pop()?;
    (consumed == text.len() && components.is_empty()).then_some(component.selector)
}

impl fmt::Display for Selector<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for component in &self.components {
            match component.combinator {
                Combinator::Descendant => write!(f, " ")?,
                Combinator::Child => write!(f, " > ")?,
                Combinator::AdjacentSibling => write!(f, " + ")?,
                Combinator::GeneralSibling => write!(f, " ~ ")?,
                Combinator::None => {}
            }

            match component.selector.kind {
                SimpleSelectorType::Universal => write!(f, "*")?,
                SimpleSelectorType::Type(ident) => write!(f, "{ident}")?,
            }

            for sel in &component.selector.subselectors {
                match sel {
                    SubSelector::Attribute(name, operator, _) => match operator {
                        AttributeOperator::Exists => {
                            write!(f, "[{name}]")?;
                        }
                        AttributeOperator::Matches(value) => {
                            write!(f, "[{name}='{value}']")?;
                        }
                        AttributeOperator::Contains(value) => {
                            write!(f, "[{name}~='{value}']")?;
                        }
                        AttributeOperator::StartsWith(value) => {
                            write!(f, "[{name}|='{value}']")?;
                        }
                        AttributeOperator::Prefix(value) => {
                            write!(f, "[{name}^='{value}']")?;
                        }
                        AttributeOperator::Suffix(value) => {
                            write!(f, "[{name}$='{value}']")?;
                        }
                        AttributeOperator::Substring(value) => {
                            write!(f, "[{name}*='{value}']")?;
                        }
                    },
                    SubSelector::PseudoClass(class) => write!(f, ":{class}")?,
                    SubSelector::Match(..) => write!(f, ":is(..)")?,
                    SubSelector::NthOf(..) => write!(f, ":nth-child(.. of ..)")?,
                }
            }
        }

        Ok(())
    }
}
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
    stream: Stream<'a>,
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
