#![allow(dead_code, reason = "each container uses a different subset")]

use core::ops::Range;

use crate::{Error, prelude::*};

pub(super) fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(
        crate::slices::part(bytes, at, 2)?.try_into().ok()?,
    )))
}

pub(super) fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_be_bytes(crate::slices::part(bytes, at, 4)?.try_into().ok()?)).ok()
}

pub(super) fn le32(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(crate::slices::part(bytes, at, 4)?.try_into().ok()?)).ok()
}

pub(super) fn corrupt(codec: &'static str, message: &str) -> Error {
    Error::corrupt(codec, message)
}

/// Byte ranges that are still referenced, sorted and merged.
pub(super) struct Used(Vec<Range<usize>>);

impl Used {
    pub(super) fn new(mut ranges: Vec<Range<usize>>) -> Self {
        ranges.retain(|r| !r.is_empty());
        ranges.sort_unstable_by_key(|r| r.start);
        ranges.dedup_by(|next, kept| {
            let joins = next.start <= kept.end;
            if joins {
                kept.end = kept.end.max(next.end);
            }
            joins
        });
        Self(ranges)
    }

    pub(super) fn overlaps(&self, range: &Range<usize>) -> bool {
        let first = self.0.partition_point(|r| r.end <= range.start);
        self.0.get(first).is_some_and(|r| r.start < range.end)
    }

    /// Overwrites the `removed` ranges that nothing references any more with zeros and cuts them off the end of `data`.
    /// Writers may store equal values once, so a removed value can still belong to another tag.
    pub(super) fn erase(&self, data: &mut Vec<u8>, removed: impl IntoIterator<Item = Range<usize>>, truncate: bool) {
        let mut erased: Vec<Range<usize>> = removed
            .into_iter()
            .filter(|r| !r.is_empty() && r.end <= data.len() && !self.overlaps(r))
            .collect();
        for range in &erased {
            data[range.clone()].fill(0);
        }
        if truncate {
            erased.sort_unstable_by_key(|r| core::cmp::Reverse(r.end));
            for range in erased {
                if range.end >= data.len() {
                    data.truncate(range.start);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn referenced_ranges_survive_and_the_free_tail_is_cut() {
        let used = Used::new(vec![6..8, 0..4, 2..5, 20..20]);
        assert!(used.overlaps(&(4..6)) && used.overlaps(&(7..9)));
        assert!(!used.overlaps(&(5..6)) && !used.overlaps(&(8..30)));
        let mut data = vec![1; 16];
        used.erase(&mut data, vec![4..6, 5..6, 12..16, 8..12, 16..16, 14..99], true);
        assert_eq!(data, [1, 1, 1, 1, 1, 0, 1, 1]);
    }
}
