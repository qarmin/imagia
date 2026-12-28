//! Merges the histograms of contexts into the clusters that share a code, always the pair that saves the most bits next.

use super::entropy::{MAX_LEN, code_lengths};
use crate::prelude::*;

/// `n * log2(n)` for the counts of histograms, small ones from a table.
pub(super) struct WeightedLog(Vec<f64>);

impl WeightedLog {
    const TABLE: u64 = 4096;

    fn new(largest: u64) -> Self {
        Self((0..=largest.min(Self::TABLE)).map(Self::exact).collect())
    }

    pub(super) fn exact(n: u64) -> f64 {
        if n == 0 { 0.0 } else { n as f64 * (n as f64).log2() }
    }

    fn of(&self, n: u64) -> f64 {
        self.0.get(n as usize).copied().unwrap_or_else(|| Self::exact(n))
    }
}

pub(super) fn merged(a: &[u64], b: &[u64]) -> Vec<u64> {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let mut sums = long.to_vec();
    for (sum, count) in sums.iter_mut().zip(short) {
        *sum += count;
    }
    sums
}

/// Approximate size in bits of a cluster of both histograms: its symbols plus the description of its code.
fn cluster_cost(a: &[u64], b: &[u64], ans: bool, logs: &WeightedLog) -> f64 {
    let (mut symbols, mut total, mut weighted) = (0, 0, 0.0);
    let mut add = |count: u64| {
        symbols += u32::from(count > 0);
        total += count;
        weighted += logs.of(count);
    };
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let (shared, rest) = long.split_at(short.len());
    for (x, y) in short.iter().zip(shared) {
        add(x + y);
    }
    for &count in rest {
        add(count);
    }
    let payload = if symbols <= 1 {
        0.0
    } else if ans {
        logs.of(total) - weighted
    } else {
        let counts = merged(a, b);
        let lengths = code_lengths(&counts, MAX_LEN);
        counts
            .iter()
            .zip(&lengths)
            .map(|(&c, &l)| c as f64 * f64::from(l))
            .sum()
    };
    payload + 14.0 + 4.5 * f64::from(symbols)
}

const MAX_CLUSTERS: usize = 255;

/// Parts of a bit in which mergers are compared, so that rounding errors decide nothing.
pub(super) const COST_STEPS: f64 = 1024.0;

/// Contexts that share a code, and the sum of their histograms.
pub(super) struct Group {
    pub(super) counts: Vec<u64>,
    pub(super) contexts: Vec<usize>,
    cost: f64,
    /// Number in the order of creation, which decides between mergers that save the same.
    id: usize,
}

/// What the merger of the groups in the slots `row` and `column` costs in [`COST_STEPS`]; the least one is done next.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Merger {
    delta: i64,
    first_id: usize,
    second_id: usize,
    row: usize,
    column: usize,
}

/// The costs of all mergers as a triangle (`column < row`) and the best one of every row.
struct Mergers<'a> {
    slots: Vec<Option<Group>>,
    deltas: Vec<i64>,
    best: Vec<Option<Merger>>,
    ans: bool,
    logs: &'a WeightedLog,
}

impl<'a> Mergers<'a> {
    fn new(groups: Vec<Group>, ans: bool, logs: &'a WeightedLog) -> Self {
        let count = groups.len();
        let mut mergers = Self {
            slots: groups.into_iter().map(Some).collect(),
            deltas: vec![0; count * count.saturating_sub(1) / 2],
            best: vec![None; count],
            ans,
            logs,
        };
        for row in 1..count {
            for column in 0..row {
                mergers.measure(row, column);
            }
            mergers.find_best(row);
        }
        mergers
    }

    fn index(row: usize, column: usize) -> usize {
        row * (row - 1) / 2 + column
    }

    fn measure(&mut self, row: usize, column: usize) {
        let (Some(a), Some(b)) = (&self.slots[row], &self.slots[column]) else {
            return;
        };
        let (a, b) = if a.id < b.id { (a, b) } else { (b, a) };
        let delta = cluster_cost(&a.counts, &b.counts, self.ans, self.logs) - a.cost - b.cost;
        self.deltas[Self::index(row, column)] = (delta * COST_STEPS).round() as i64;
    }

    fn merger(&self, row: usize, column: usize) -> Option<Merger> {
        let (a, b) = (self.slots[row].as_ref()?.id, self.slots[column].as_ref()?.id);
        Some(Merger {
            delta: self.deltas[Self::index(row, column)],
            first_id: a.min(b),
            second_id: a.max(b),
            row,
            column,
        })
    }

    fn find_best(&mut self, row: usize) {
        self.best[row] = (0..row).filter_map(|column| self.merger(row, column)).min();
    }

    /// Replaces both groups of `merger` by their union with the number `id`.
    fn apply(&mut self, merger: Merger, id: usize) {
        let Merger { row, column, .. } = merger;
        let (Some(a), Some(b)) = (self.slots[row].take(), self.slots[column].take()) else {
            return;
        };
        let contexts = a.contexts.into_iter().chain(b.contexts).collect();
        let union = Group::new(merged(&a.counts, &b.counts), contexts, id, self.ans, self.logs);
        self.slots[column] = Some(union);
        self.best[row] = None;
        for other in 0..column {
            self.measure(column, other);
        }
        self.find_best(column);
        for other in column + 1..self.slots.len() {
            if self.slots[other].is_none() {
                continue;
            }
            self.measure(other, column);
            match self.best[other] {
                Some(best) if best.column != row && best.column != column => {
                    self.best[other] = self.merger(other, column).into_iter().chain([best]).min();
                }
                _ => self.find_best(other),
            }
        }
    }
}

impl Group {
    fn new(counts: Vec<u64>, contexts: Vec<usize>, id: usize, ans: bool, logs: &WeightedLog) -> Self {
        let cost = cluster_cost(&counts, &[], ans, logs);
        Self {
            counts,
            contexts,
            cost,
            id,
        }
    }
}

/// Clusters of the contexts with these histograms in the order of their first contexts, at least one; contexts without symbols are in none.
pub(super) fn cluster(histograms: &[Vec<u64>], ans: bool) -> Vec<Group> {
    let logs = WeightedLog::new(histograms.iter().flatten().sum());
    let mut groups: Vec<Group> = histograms
        .iter()
        .enumerate()
        .filter(|(_, counts)| !counts.is_empty())
        .enumerate()
        .map(|(id, (context, counts))| Group::new(counts.clone(), vec![context], id, ans, &logs))
        .collect();
    if groups.is_empty() {
        groups.push(Group::new(vec![1], Vec::new(), 0, ans, &logs));
    }
    let initial = groups.len();
    let mut alive = initial;
    let mut mergers = Mergers::new(groups, ans, &logs);
    while let Some(merger) = mergers.best.iter().copied().flatten().min() {
        // a merger that saves nothing is only done while there are too many clusters
        if merger.delta >= 0 && alive <= MAX_CLUSTERS {
            break;
        }
        mergers.apply(merger, 2 * initial - alive);
        alive -= 1;
    }
    let mut groups: Vec<Group> = mergers.slots.into_iter().flatten().collect();
    groups.sort_by_key(|group| group.contexts.iter().copied().min());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same greedy search without any bookkeeping: every pair is measured again before every merger.
    fn by_measuring_everything(histograms: &[Vec<u64>], ans: bool) -> Vec<Vec<usize>> {
        let logs = WeightedLog::new(histograms.iter().flatten().sum());
        let mut groups: Vec<(Vec<u64>, Vec<usize>)> = histograms
            .iter()
            .enumerate()
            .filter(|(_, h)| !h.is_empty())
            .map(|(context, h)| (h.clone(), vec![context]))
            .collect();
        loop {
            let cost = |a: &[u64], b: &[u64]| cluster_cost(a, b, ans, &logs);
            let mut best: Option<(i64, usize, usize)> = None;
            for j in 1..groups.len() {
                for i in 0..j {
                    let (a, b) = (&groups[i].0, &groups[j].0);
                    let delta = ((cost(a, b) - cost(a, &[]) - cost(b, &[])) * COST_STEPS).round() as i64;
                    let pair = (delta, i, j);
                    best = Some(best.map_or(pair, |best| best.min(pair)));
                }
            }
            match best {
                Some((delta, i, j)) if delta < 0 || groups.len() > MAX_CLUSTERS => {
                    // the later one first, and the union last: the order stays that of creation
                    let (b, a) = (groups.remove(j), groups.remove(i));
                    groups.push((merged(&a.0, &b.0), [a.1, b.1].concat()));
                }
                _ => break,
            }
        }
        let mut contexts: Vec<Vec<usize>> = groups.into_iter().map(|(_, c)| c).collect();
        for c in &mut contexts {
            c.sort_unstable();
        }
        contexts.sort();
        contexts
    }

    #[test]
    fn always_the_cheapest_merger_is_done_next() {
        let mut seed = 11u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        // the last case has contexts so different that only the limit of the clusters makes them merge
        for (contexts, spread, weight, ans) in [
            (2, 3, 5, true),
            (60, 6, 9, true),
            (60, 6, 9, false),
            (262, 40, 90_000, true),
        ] {
            let histograms: Vec<Vec<u64>> = (0..contexts)
                .map(|_| {
                    if next(9) == 0 && contexts < MAX_CLUSTERS {
                        return Vec::new();
                    }
                    let mut h: Vec<u64> = (0..=next(spread)).map(|_| next(weight) * next(2)).collect();
                    h.push(1 + next(weight));
                    h
                })
                .collect();
            let found: Vec<Vec<usize>> = cluster(&histograms, ans)
                .into_iter()
                .map(|group| {
                    let mut contexts = group.contexts;
                    contexts.sort_unstable();
                    contexts
                })
                .collect();
            assert!(found.len() <= MAX_CLUSTERS);
            assert_eq!(found, by_measuring_everything(&histograms, ans), "{contexts} contexts");
        }
    }

    #[test]
    fn contexts_without_symbols_get_one_empty_cluster() {
        let groups = cluster(&[Vec::new(), Vec::new()], true);
        assert_eq!(groups.len(), 1);
        assert!(groups[0].contexts.is_empty());
    }
}
