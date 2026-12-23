//! The elements of the document as the selector matcher sees them.

use std::collections::HashMap;

use roxmltree::Node;

use super::css::{AttributeCase, AttributeOperator, Element, PseudoClass, SiblingCache, SiblingPosition};

#[derive(Clone, Copy)]
pub(super) struct XmlElement<'s, 'a> {
    pub node: Node<'a, 'a>,
    pub cache: &'s SiblingCache,
}

impl Element for XmlElement<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.node.parent_element().map(|node| self.at(node))
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.node
            .prev_siblings()
            .skip(1)
            .find(Node::is_element)
            .map(|node| self.at(node))
    }

    fn next_sibling_element(&self) -> Option<Self> {
        self.node
            .next_siblings()
            .skip(1)
            .find(Node::is_element)
            .map(|node| self.at(node))
    }

    fn first_child_element(&self) -> Option<Self> {
        self.node.children().find(Node::is_element).map(|node| self.at(node))
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.node.tag_name().name() == name
    }

    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>, case: AttributeCase) -> bool {
        self.node
            .attribute(local_name)
            .is_some_and(|v| operator.matches(v, case))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        match class {
            PseudoClass::FirstChild => self.prev_sibling_element().is_none(),
            PseudoClass::LastChild => self.next_sibling_element().is_none(),
            PseudoClass::OnlyChild => self.prev_sibling_element().is_none() && self.next_sibling_element().is_none(),
            PseudoClass::Empty => self
                .node
                .children()
                .all(|c| c.is_comment() || c.is_text() && c.text().is_some_and(str::is_empty)),
            PseudoClass::Root => self.node.parent_element().is_none(),
            PseudoClass::NthChild(nth) => nth.matches(self.position().index.into()),
            PseudoClass::NthLastChild(nth) => {
                let at = self.position();
                nth.matches(i64::from(at.count + 1 - at.index))
            }
            PseudoClass::NthOfType(nth) => nth.matches(self.position().type_index.into()),
            PseudoClass::NthLastOfType(nth) => {
                let at = self.position();
                nth.matches(i64::from(at.type_count + 1 - at.type_index))
            }
            PseudoClass::OnlyOfType => self.position().type_count == 1,
            _ => false,
        }
    }

    fn parent_id(&self) -> u32 {
        self.node.parent().map_or(0, |parent| parent.id().get())
    }

    fn position(&self) -> SiblingPosition {
        self.cache.position(self.node.id().get(), |positions| {
            let siblings: Vec<_> = self.node.parent().map_or_else(
                || vec![self.node],
                |parent| parent.children().filter(Node::is_element).collect(),
            );
            let mut of_type = HashMap::new();
            for (node, index) in siblings.iter().zip(1..) {
                let type_index = of_type.entry(type_of(node)).or_insert(0);
                *type_index += 1;
                positions.insert(
                    node.id().get(),
                    SiblingPosition {
                        index,
                        count: siblings.len() as u32,
                        type_index: *type_index,
                        type_count: 0,
                    },
                );
            }
            for node in &siblings {
                if let Some(position) = positions.get_mut(&node.id().get()) {
                    position.type_count = of_type[&type_of(node)];
                }
            }
        })
    }

    fn siblings(&self) -> &SiblingCache {
        self.cache
    }
}

fn type_of<'a>(node: &Node<'a, 'a>) -> (Option<&'a str>, &'a str) {
    (node.tag_name().namespace(), node.tag_name().name())
}

impl<'a> XmlElement<'_, 'a> {
    fn at(&self, node: Node<'a, 'a>) -> Self {
        Self { node, ..*self }
    }
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::{super::css::StyleSheet, XmlElement};

    const NAMES: [&str; 3] = ["a", "b", "c"];
    const COUNT: usize = 211;

    /// Names in no regular order; `x` occurs only at places the tests choose.
    fn names(x_at: &[usize]) -> Vec<&'static str> {
        (0..COUNT)
            .map(|i| {
                if x_at.contains(&i) {
                    "x"
                } else {
                    NAMES[(i * i + i / 7) % NAMES.len()]
                }
            })
            .collect()
    }

    /// Checks `selector` against `expected` for every child, asking in several orders with one cache.
    fn check(names: &[&str], selector: &str, expected: impl Fn(usize) -> bool) {
        let children = names
            .iter()
            .map(|name| format!("<{name}/><!-- -->text"))
            .collect::<Vec<_>>()
            .concat();
        let text = format!("<svg><g><a/><x/></g><g>{children}</g><g><b/></g></svg>");
        let doc = Document::parse(&text).unwrap();
        let css = format!("{selector} {{ fill: red }}");
        let parent = doc.root_element().children().nth(1).unwrap();
        let elements: Vec<_> = parent.children().filter(roxmltree::Node::is_element).collect();
        let orders: [fn(usize) -> usize; 4] = [
            |i| i,
            |i| COUNT - 1 - i,
            |i| i * 97 % COUNT,
            |i| if i % 2 == 0 { i } else { COUNT - i },
        ];
        for (number, order) in orders.iter().enumerate() {
            let mut sheet = StyleSheet::new();
            sheet.parse_more(&css);
            assert_eq!(sheet.rules.len(), 1, "{selector}");
            for i in (0..COUNT).map(order) {
                let element = XmlElement {
                    node: elements[i],
                    cache: &sheet.siblings,
                };
                assert_eq!(
                    sheet.rules[0].selector.matches(&element),
                    expected(i),
                    "{selector}, child {i}, order {number}"
                );
            }
        }
    }

    #[test]
    fn positions_do_not_depend_on_the_order_of_the_questions() {
        let names = names(&[]);
        let odd = |n: usize| n % 2 == 1;
        let of_type = |range: &[&str], i: usize| range.iter().filter(|n| **n == names[i]).count();
        check(&names, "g > :nth-child(odd)", |i| odd(i + 1));
        check(&names, "g > :nth-last-child(3n)", |i| (COUNT - i).is_multiple_of(3));
        check(&names, "g > :nth-of-type(odd)", |i| odd(of_type(&names[..=i], i)));
        check(&names, "g > :nth-last-of-type(odd)", |i| odd(of_type(&names[i..], i)));
        check(&names, "g > :only-of-type", |_| false);
        let in_list = |range: &[&str]| range.iter().filter(|n| **n != "c").count();
        check(&names, "g > :nth-child(odd of a, b)", |i| {
            names[i] != "c" && odd(in_list(&names[..=i]))
        });
        check(&names, "g > :nth-last-child(odd of a, b)", |i| {
            names[i] != "c" && odd(in_list(&names[i..]))
        });
    }

    #[test]
    fn sibling_combinators_do_not_depend_on_the_order_of_the_questions() {
        for x_at in [&[][..], &[0], &[COUNT - 1], &[40, 90, 91, 170]] {
            let names = names(x_at);
            check(&names, "x ~ *", |i| names[..i].contains(&"x"));
            check(&names, "g:first-child ~ g > x ~ *", |i| names[..i].contains(&"x"));
            check(&names, "x ~ a ~ b", |i| {
                let after_x = names.iter().position(|n| *n == "x").map_or(COUNT, |x| x + 1);
                names[i] == "b" && (after_x..i).any(|k| names[k] == "a")
            });
            check(&names, "x + * ~ a", |i| {
                names[i] == "a" && (1..i).any(|k| names[k - 1] == "x")
            });
            check(&names, "a:has(~ x)", |i| names[i] == "a" && names[i..].contains(&"x"));
        }
    }

    /// Unrelated rules about the same children keep their answers apart.
    #[test]
    fn rules_do_not_share_what_they_learned() {
        let names = names(&[60]);
        check(&names, "b ~ c:not(:nth-child(2n of b, c))", |i| {
            names[i] == "c"
                && names[..i].contains(&"b")
                && names[..=i].iter().filter(|n| ["b", "c"].contains(n)).count() % 2 == 1
        });
    }
}
