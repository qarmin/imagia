//! Selector tokens to [`Selector`].

use super::{
    selector::{
        AttributeCase, AttributeOperator, Combinator, Component, HasRelation, MatchList, Nth, NthKind, PseudoClass,
        Selector, SimpleSelector, SimpleSelectorType, SubSelector,
    },
    tokenizer::{SelectorToken, SelectorTokenizer},
};

/// Functional pseudo-classes can hold others; deeper ones make the selector invalid.
const MAX_NESTING: u32 = 16;

/// Whether a selector of the list looks through other elements; such selectors cannot be nested, the work would multiply.
fn scans_elements(list: &[SimpleSelector<'_>]) -> bool {
    list.iter().flat_map(|s| &s.subselectors).any(|sub| match sub {
        SubSelector::Has(..) | SubSelector::NthOf(..) => true,
        SubSelector::Match(_, inner) => scans_elements(inner),
        SubSelector::Id(_) | SubSelector::Attribute(..) | SubSelector::PseudoClass(_) => false,
    })
}

fn split_of(argument: &str) -> Option<(&str, &str)> {
    let lower = argument.to_ascii_lowercase();
    let at = lower.find(" of ")?;
    let (nth, rest) = argument.split_at_checked(at)?;
    Some((nth, rest.get(" of ".len()..)?))
}

pub(crate) fn parse(text: &str) -> (Option<Selector<'_>>, usize) {
    parse_nested(text, 0)
}

fn parse_nested(text: &str, depth: u32) -> (Option<Selector<'_>>, usize) {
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
                add_sub(SubSelector::Id(id));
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
                    let (Some(nth), Some(list)) = (Nth::parse(nth_text), parse_compound_list(list_text, depth + 1))
                    else {
                        return (None, tokenizer.stream.pos());
                    };
                    if scans_elements(&list) {
                        return (None, tokenizer.stream.pos());
                    }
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
                let (relation, argument) = match kind {
                    MatchList::Has => HasRelation::split(argument),
                    _ => (HasRelation::Descendant, argument),
                };
                let Some(list) = parse_compound_list(argument, depth + 1) else {
                    return (None, tokenizer.stream.pos());
                };
                if kind == MatchList::Has && scans_elements(&list) {
                    return (None, tokenizer.stream.pos());
                }
                add_sub(if kind == MatchList::Has {
                    SubSelector::Has(relation, list)
                } else {
                    SubSelector::Match(kind, list)
                });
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
fn parse_compound_list(text: &str, nesting: u32) -> Option<Vec<SimpleSelector<'_>>> {
    if nesting > MAX_NESTING {
        return None;
    }
    let mut depth = 0u32;
    let mut start = 0;
    let mut list = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                list.push(parse_compound(text.get(start..i)?, nesting)?);
                start = i + 1;
            }
            _ => {}
        }
    }
    list.push(parse_compound(text.get(start..)?, nesting)?);
    Some(list)
}

fn parse_compound(text: &str, nesting: u32) -> Option<SimpleSelector<'_>> {
    let text = text.trim();
    let (selector, consumed) = parse_nested(text, nesting);
    let mut components = selector?.components;
    let component = components.pop()?;
    (consumed == text.len() && components.is_empty()).then_some(component.selector)
}
