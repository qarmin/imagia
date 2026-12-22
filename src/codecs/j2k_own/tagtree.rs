//! Tag trees of JPEG 2000 packet headers (T.800 B.10.2), and the bit reader of those headers (bit stuffing after 0xFF).

use crate::prelude::*;

/// Bits of a packet header: after a 0xFF byte the next byte carries only seven bits.
pub(crate) struct HeaderBits<'a> {
    data: &'a [u8],
    pos: usize,
    current: u8,
    left: u8,
}

impl<'a> HeaderBits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            current: 0,
            left: 0,
        }
    }

    pub(crate) fn bit(&mut self) -> Option<bool> {
        if self.left == 0 {
            let stuffed = self.current == 0xFF;
            self.current = *self.data.get(self.pos)?;
            self.pos += 1;
            self.left = if stuffed { 7 } else { 8 };
        }
        self.left -= 1;
        Some((self.current >> self.left) & 1 == 1)
    }

    pub(crate) fn bits(&mut self, count: u32) -> Option<u32> {
        let mut v = 0;
        for _ in 0..count {
            v = (v << 1) | u32::from(self.bit()?);
        }
        Some(v)
    }

    /// Ends the header: skips the rest of the current byte, and one more byte when the last one was 0xFF.
    /// Returns the number of bytes the header used.
    pub(crate) fn align(&mut self) -> usize {
        if self.current == 0xFF && self.pos < self.data.len() {
            self.pos += 1;
        }
        self.left = 0;
        self.current = 0;
        self.pos
    }
}

struct Node {
    parent: Option<usize>,
    value: u32,
    low: u32,
    known: bool,
}

/// A tag tree over `width` x `height` leaves, decoded progressively.
pub(crate) struct TagTree {
    nodes: Vec<Node>,
    width: usize,
}

impl TagTree {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let mut levels = vec![(width.max(1), height.max(1))];
        while let Some(&(w, h)) = levels.last() {
            if w == 1 && h == 1 {
                break;
            }
            levels.push((w.div_ceil(2), h.div_ceil(2)));
        }
        let mut nodes = Vec::new();
        let mut starts = Vec::new();
        for &(w, h) in &levels {
            starts.push(nodes.len());
            for _ in 0..w * h {
                nodes.push(Node {
                    parent: None,
                    value: u32::MAX,
                    low: 0,
                    known: false,
                });
            }
        }
        for (level, &(w, h)) in levels.iter().enumerate().take(levels.len() - 1) {
            let parent_w = levels[level + 1].0;
            for y in 0..h {
                for x in 0..w {
                    nodes[starts[level] + y * w + x].parent = Some(starts[level + 1] + (y / 2) * parent_w + x / 2);
                }
            }
        }
        Self {
            nodes,
            width: width.max(1),
        }
    }

    /// Decodes until it is known whether the value of leaf (`x`, `y`) is below `threshold`; returns that answer.
    /// `None` when the header ends first.
    pub(crate) fn decode(&mut self, bits: &mut HeaderBits<'_>, x: usize, y: usize, threshold: u32) -> Option<bool> {
        let mut path = [0usize; 40];
        let mut depth = 1;
        path[0] = y * self.width + x;
        while let Some(parent) = self.nodes[path[depth - 1]].parent {
            path[depth] = parent;
            depth += 1;
        }
        let mut low = 0;
        for &node in path[..depth].iter().rev() {
            let n = &mut self.nodes[node];
            if n.low < low {
                n.low = low;
            }
            while !n.known && n.low < threshold {
                if bits.bit()? {
                    n.known = true;
                    n.value = n.low;
                } else {
                    n.low += 1;
                }
            }
            low = n.low;
        }
        Some(self.nodes[path[0]].known && self.nodes[path[0]].value < threshold)
    }

    /// The decoded value of a leaf once `decode` has answered true for some threshold above it.
    pub(crate) fn value(&self, x: usize, y: usize) -> Option<u32> {
        let n = &self.nodes[y * self.width + x];
        n.known.then_some(n.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes the leaf values the way the standard's encoder does (T.800 B.10.2) for the test.
    fn encode(values: &[u32], width: usize, height: usize, thresholds: &[(usize, usize, u32)]) -> Vec<bool> {
        let mut levels = vec![(width, height, values.to_vec())];
        while levels.last().is_some_and(|l| l.0 > 1 || l.1 > 1) {
            let (w, h, v) = levels.last().unwrap().clone();
            let (pw, ph) = (w.div_ceil(2), h.div_ceil(2));
            let mut parent = vec![u32::MAX; pw * ph];
            for y in 0..h {
                for x in 0..w {
                    let p = &mut parent[(y / 2) * pw + x / 2];
                    *p = (*p).min(v[y * w + x]);
                }
            }
            levels.push((pw, ph, parent));
        }
        let mut low: Vec<Vec<u32>> = levels.iter().map(|l| vec![0; l.2.len()]).collect();
        let mut known: Vec<Vec<bool>> = levels.iter().map(|l| vec![false; l.2.len()]).collect();
        let mut out = Vec::new();
        for &(x, y, threshold) in thresholds {
            let mut min_low = 0;
            for level in (0..levels.len()).rev() {
                let (w, _, v) = &levels[level];
                let (lx, ly) = (x >> level, y >> level);
                let i = ly * w + lx;
                if low[level][i] < min_low {
                    low[level][i] = min_low;
                }
                while !known[level][i] && low[level][i] < threshold {
                    if low[level][i] >= v[i] {
                        out.push(true);
                        known[level][i] = true;
                    } else {
                        out.push(false);
                        low[level][i] += 1;
                    }
                }
                min_low = low[level][i];
            }
        }
        out
    }

    fn pack(bits: &[bool]) -> Vec<u8> {
        let mut out = Vec::new();
        let (mut cur, mut left) = (0u8, 8u8);
        for &b in bits {
            if left == 0 {
                out.push(cur);
                cur = 0;
                left = if out.last() == Some(&0xFF) { 7 } else { 8 };
            }
            left -= 1;
            cur |= u8::from(b) << left;
        }
        out.push(cur);
        out
    }

    #[test]
    fn decoder_follows_the_encoder() {
        let (w, h) = (5usize, 3usize);
        let values: Vec<u32> = (0..w * h).map(|i| ((i * 7) % 5) as u32).collect();
        let thresholds: Vec<(usize, usize, u32)> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .flat_map(|(x, y)| [(x, y, 1u32), (x, y, 3), (x, y, 6)])
            .collect();
        let bits = encode(&values, w, h, &thresholds);
        let bytes = pack(&bits);
        let mut reader = HeaderBits::new(&bytes);
        let mut tree = TagTree::new(w, h);
        for &(x, y, t) in &thresholds {
            let answer = tree.decode(&mut reader, x, y, t).unwrap();
            assert_eq!(answer, values[y * w + x] < t, "leaf {x},{y} threshold {t}");
        }
        for y in 0..h {
            for x in 0..w {
                assert_eq!(tree.value(x, y), Some(values[y * w + x]));
            }
        }
    }

    #[test]
    fn header_bits_skip_the_stuffed_bit_after_ff() {
        let mut r = HeaderBits::new(&[0xFF, 0x7F, 0x80]);
        assert_eq!(r.bits(8), Some(0xFF));
        assert_eq!(r.bits(7), Some(0x7F));
        assert_eq!(r.bits(1), Some(1));
        assert_eq!(r.bits(8), None);
    }
}
