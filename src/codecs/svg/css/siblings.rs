//! What selectors learn about the siblings of an element, kept so that a rule does not walk over all of them again for every element of a long list.

use core::cell::RefCell;
use std::collections::HashMap;

use super::selector::Element;

/// Walks up to this length are repeated rather than remembered.
const SHORT_WALK: u32 = 16;
const MAX_REMEMBERED: usize = 1 << 16;

/// 1-based positions of an element among the element children of its parent.
#[derive(Clone, Copy, Debug)]
pub struct SiblingPosition {
    pub index: u32,
    pub count: u32,
    /// The same among the siblings of the same name.
    pub type_index: u32,
    pub type_count: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Direction {
    Backward,
    Forward,
}

impl Direction {
    fn step<E: Element>(self, element: &E) -> Option<E> {
        match self {
            Self::Backward => element.prev_sibling_element(),
            Self::Forward => element.next_sibling_element(),
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::Backward => Self::Forward,
            Self::Forward => Self::Backward,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Outcome {
    Matched,
    /// Another sibling or ancestor in place of this element may still match.
    TryNextCandidate,
    /// No sibling can match, only another ancestor.
    TryNextAncestor,
    /// The elements to choose from ran out: no other choice further right leaves more of them.
    Hopeless,
}

/// A part of a selector, known by its address in the style sheet, applied to the children of one parent.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    part: usize,
    parent: u32,
}

impl Key {
    fn new<T>(part: *const T, element: &impl Element) -> Self {
        Self {
            part: part.addr(),
            parent: element.parent_id(),
        }
    }
}

/// A walk that starts at any sibling from `first` to `last` ends with `outcome`.
#[derive(Clone, Copy, Debug)]
struct Run {
    first: u32,
    last: u32,
    outcome: Outcome,
}

/// `matching` siblings match among the first `rank` ones, counted in the direction of the selector.
#[derive(Clone, Copy, Debug)]
struct Count {
    rank: u32,
    matching: i64,
}

/// Valid for one style sheet and one document.
#[derive(Debug, Default)]
pub struct SiblingCache {
    positions: RefCell<HashMap<u32, SiblingPosition>>,
    runs: RefCell<HashMap<Key, Run>>,
    counts: RefCell<HashMap<Key, Count>>,
}

fn remember<V>(map: &RefCell<HashMap<Key, V>>, key: Key, value: V) {
    let mut map = map.borrow_mut();
    if map.len() >= MAX_REMEMBERED {
        map.clear();
    }
    map.insert(key, value);
}

impl SiblingCache {
    /// The position of the element `id`; `index_siblings` lists all children of its parent with their positions.
    pub fn position(
        &self,
        id: u32,
        index_siblings: impl FnOnce(&mut HashMap<u32, SiblingPosition>),
    ) -> SiblingPosition {
        let mut positions = self.positions.borrow_mut();
        if !positions.contains_key(&id) {
            index_siblings(&mut positions);
        }
        positions[&id]
    }

    /// Tries the siblings of `element` one after the other until `test` settles the outcome; `exhausted` is the outcome when none does.
    pub(super) fn walk<E: Element, T>(
        part: *const T,
        element: &E,
        direction: Direction,
        exhausted: Outcome,
        mut test: impl FnMut(&E) -> Option<Outcome>,
    ) -> Outcome {
        let mut candidate = direction.step(element);
        for _ in 0..SHORT_WALK {
            let Some(e) = candidate else { return exhausted };
            if let Some(outcome) = test(&e) {
                return outcome;
            }
            candidate = direction.step(&e);
        }
        let Some(mut e) = candidate else { return exhausted };
        let cache = element.siblings();
        let key = Key::new(part, element);
        let known = cache.runs.borrow().get(&key).copied();
        let start = e.position().index;
        let mut at = start;
        let run = loop {
            if let Some(run) = known.filter(|run| (run.first..=run.last).contains(&at)) {
                break Run {
                    first: run.first.min(start),
                    last: run.last.max(start),
                    outcome: run.outcome,
                };
            }
            let settled = test(&e);
            let next = direction.step(&e);
            if let (None, Some(next)) = (settled, next) {
                e = next;
                match direction {
                    Direction::Backward => at -= 1,
                    Direction::Forward => at += 1,
                }
                continue;
            }
            break Run {
                first: at.min(start),
                last: at.max(start),
                outcome: settled.unwrap_or(exhausted),
            };
        };
        remember(&cache.runs, key, run);
        run.outcome
    }

    /// The 1-based position of `element`, which passes `test` itself, among the siblings that do, counted from the end that `direction` leads to.
    pub(super) fn position_among<E: Element, T>(
        part: *const T,
        element: &E,
        direction: Direction,
        test: impl Fn(&E) -> bool,
    ) -> i64 {
        let cache = element.siblings();
        let key = Key::new(part, element);
        let position = element.position();
        let rank = match direction {
            Direction::Backward => position.index,
            Direction::Forward => position.count + 1 - position.index,
        };
        let known = cache.counts.borrow().get(&key).copied();
        let from = known
            .filter(|known| known.rank.abs_diff(rank) < rank)
            .unwrap_or(Count { rank: 0, matching: 0 });
        let matching_beyond = |direction: Direction, steps: u32| {
            core::iter::successors(direction.step(element), |e| direction.step(e))
                .take(steps as usize)
                .filter(&test)
                .count() as i64
        };
        let matching = if from.rank < rank {
            from.matching + 1 + matching_beyond(direction, rank - from.rank - 1)
        } else {
            from.matching - matching_beyond(direction.opposite(), from.rank - rank)
        };
        remember(&cache.counts, key, Count { rank, matching });
        matching
    }
}
