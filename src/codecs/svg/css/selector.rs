// Copyright 2019 the SimpleCSS Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use alloc::borrow::Cow;
use core::fmt;

use super::stream::{ESCAPE, MAX_HEX_DIGITS};

const ID: &str = "id";

/// The text of a name or a string with its escapes (`\:`, `\31 `) replaced.
fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains(ESCAPE) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != ESCAPE {
            out.push(c);
            continue;
        }
        let (mut code, mut digits) = (0, 0);
        while digits < MAX_HEX_DIGITS
            && let Some(digit) = chars.peek().and_then(|c| c.to_digit(16))
        {
            code = code * 16 + digit;
            digits += 1;
            chars.next();
        }
        if digits == 0 {
            out.extend(chars.next().filter(|c| *c != '\n'));
            continue;
        }
        out.push(
            char::from_u32(code)
                .filter(|c| *c != '\0')
                .unwrap_or(char::REPLACEMENT_CHARACTER),
        );
        chars.next_if(char::is_ascii_whitespace);
    }
    Cow::Owned(out)
}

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
        let fold = |text| fold_case(text, case);
        let wanted = |v| fold(unescape(v));
        let value = fold(Cow::Borrowed(value));
        match *self {
            AttributeOperator::Exists => true,
            AttributeOperator::Matches(v) => value == wanted(v),
            AttributeOperator::Contains(v) => {
                let v = wanted(v);
                value.split(' ').any(|s| s == v)
            }
            AttributeOperator::StartsWith(v) => {
                let v = wanted(v);
                value == v || value.strip_prefix(&*v).is_some_and(|rest| rest.starts_with('-'))
            }
            AttributeOperator::Prefix(v) => !v.is_empty() && value.starts_with(&*wanted(v)),
            AttributeOperator::Suffix(v) => !v.is_empty() && value.ends_with(&*wanted(v)),
            AttributeOperator::Substring(v) => !v.is_empty() && value.contains(&*wanted(v)),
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

fn fold_case(text: Cow<'_, str>, case: AttributeCase) -> Cow<'_, str> {
    match case {
        AttributeCase::Sensitive => text,
        AttributeCase::Insensitive => Cow::Owned(text.to_ascii_lowercase()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nth {
    pub step: i32,
    pub offset: i32,
}

impl Nth {
    pub(super) const FIRST: Self = Self { step: 0, offset: 1 };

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
    fn first_child_element(&self) -> Option<Self>;
    fn has_local_name(&self, name: &str) -> bool;
    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>, case: AttributeCase) -> bool;
    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool;
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum SimpleSelectorType<'a> {
    Type(&'a str),
    Universal,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum SubSelector<'a> {
    Id(&'a str),
    Attribute(&'a str, AttributeOperator<'a>, AttributeCase),
    PseudoClass(PseudoClass<'a>),
    Match(MatchList, Vec<SimpleSelector<'a>>),
    /// `:nth-child(an+b of S)` and `:nth-last-child(an+b of S)`: the position counts only the siblings matching S.
    NthOf(NthKind, Nth, Vec<SimpleSelector<'a>>),
    /// `:has(S)`: some element in the given relation to the subject matches S.
    Has(HasRelation, Vec<SimpleSelector<'a>>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HasRelation {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

impl HasRelation {
    pub(super) fn split(text: &str) -> (Self, &str) {
        let text = text.trim_start();
        [
            ('>', Self::Child),
            ('+', Self::AdjacentSibling),
            ('~', Self::GeneralSibling),
        ]
        .into_iter()
        .find_map(|(symbol, relation)| text.strip_prefix(symbol).map(|rest| (relation, rest)))
        .unwrap_or((Self::Descendant, text))
    }

    fn matches<E: Element>(self, list: &[SimpleSelector<'_>], element: &E) -> bool {
        let any = |e: &E| list.iter().any(|inner| match_selector(inner, e));
        match self {
            Self::Child => children(element).any(|c| any(&c)),
            Self::AdjacentSibling => element.next_sibling_element().is_some_and(|e| any(&e)),
            Self::GeneralSibling => {
                core::iter::successors(element.next_sibling_element(), Element::next_sibling_element).any(|e| any(&e))
            }
            Self::Descendant => {
                let mut open: Vec<E> = element.first_child_element().into_iter().collect();
                while let Some(e) = open.pop() {
                    if any(&e) {
                        return true;
                    }
                    open.extend(e.next_sibling_element());
                    open.extend(e.first_child_element());
                }
                false
            }
        }
    }
}

fn children<E: Element>(element: &E) -> impl Iterator<Item = E> {
    core::iter::successors(element.first_child_element(), Element::next_sibling_element)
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
    Has,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct SimpleSelector<'a> {
    pub kind: SimpleSelectorType<'a>,
    pub subselectors: Vec<SubSelector<'a>>,
}

impl SimpleSelector<'_> {
    fn add_specificity(&self, spec: &mut [u8; 3]) {
        if matches!(self.kind, SimpleSelectorType::Type(_)) {
            spec[2] = spec[2].saturating_add(1);
        }

        for sub in &self.subselectors {
            match sub {
                SubSelector::Id(_) => spec[0] = spec[0].saturating_add(1),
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
                SubSelector::Match(_, list) | SubSelector::Has(_, list) => {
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
pub(super) enum Combinator {
    None,
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Clone, Debug)]
pub(super) struct Component<'a> {
    pub combinator: Combinator,
    pub selector: SimpleSelector<'a>,
}
#[derive(Clone, Debug)]
pub struct Selector<'a> {
    pub(super) components: Vec<Component<'a>>,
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

        self.outcome(self.components.len() - 1, element) == Outcome::Matched
    }

    /// Matches the components up to `idx` from right to left. A failure says how far back another try can help, so chains of combinators do not try every combination of ancestors and siblings.
    fn outcome<E: Element>(&self, idx: usize, element: &E) -> Outcome {
        let component = &self.components[idx];
        if !match_selector(&component.selector, element) {
            return Outcome::TryNextCandidate;
        }
        let step: fn(&E) -> Option<E> = match component.combinator {
            Combinator::None => return Outcome::Matched,
            Combinator::Descendant | Combinator::Child => E::parent_element,
            Combinator::AdjacentSibling | Combinator::GeneralSibling => E::prev_sibling_element,
        };
        let mut candidate = step(element);
        while let Some(e) = candidate {
            let outcome = self.outcome(idx - 1, &e);
            match (outcome, component.combinator) {
                (Outcome::Matched | Outcome::Hopeless, _) | (_, Combinator::AdjacentSibling) => return outcome,
                (_, Combinator::Child) | (Outcome::TryNextAncestor, Combinator::GeneralSibling) => {
                    return Outcome::TryNextAncestor;
                }
                _ => {}
            }
            candidate = step(&e);
        }
        match component.combinator {
            Combinator::AdjacentSibling | Combinator::GeneralSibling => Outcome::TryNextAncestor,
            _ => Outcome::Hopeless,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Matched,
    /// Another sibling or ancestor in place of this element may still match.
    TryNextCandidate,
    /// No sibling can match, only another ancestor.
    TryNextAncestor,
    /// The elements to choose from ran out: no other choice further right leaves more of them.
    Hopeless,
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
            SubSelector::Id(id) => {
                if !element.attribute_matches(ID, AttributeOperator::Matches(id), AttributeCase::Sensitive) {
                    return false;
                }
            }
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
            SubSelector::Has(relation, list) => {
                if !relation.matches(list, element) {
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
                    SubSelector::Id(id) => write!(f, "#{id}")?,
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
                    SubSelector::Has(..) => write!(f, ":has(..)")?,
                }
            }
        }

        Ok(())
    }
}
