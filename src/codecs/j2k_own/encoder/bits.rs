//! Bit-level writing of packet headers and the tag trees that code inclusion and zero bit planes.

use crate::prelude::*;

pub(super) struct BitWriter {
    out: Vec<u8>,
    current: u8,
    free: u8,
}

impl BitWriter {
    pub(super) fn new() -> Self {
        Self {
            out: Vec::new(),
            current: 0,
            free: 8,
        }
    }

    pub(super) fn bit(&mut self, bit: bool) {
        self.free -= 1;
        self.current |= u8::from(bit) << self.free;
        if self.free == 0 {
            self.flush();
        }
    }

    pub(super) fn bits(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            self.bit((value >> shift) & 1 == 1);
        }
    }

    pub(super) fn flush(&mut self) {
        self.out.push(self.current);
        self.free = if self.current == 0xFF { 7 } else { 8 };
        self.current = 0;
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        let capacity = if self.out.last() == Some(&0xFF) { 7 } else { 8 };
        if self.free != capacity {
            self.flush();
        }
        if self.out.last() == Some(&0xFF) {
            self.out.push(0);
        }
        self.out
    }
}

struct EncNode {
    parent: Option<usize>,
    value: u32,
    low: u32,
    known: bool,
}

/// Encoder side of the tag tree of `tagtree.rs`.
pub(super) struct TagTreeEncoder {
    nodes: Vec<EncNode>,
    width: usize,
}

impl TagTreeEncoder {
    pub(super) fn new(width: usize, height: usize, values: &[u32]) -> Self {
        let mut nodes: Vec<EncNode> = values
            .iter()
            .map(|&value| EncNode {
                parent: None,
                value,
                low: 0,
                known: false,
            })
            .collect();
        let (mut w, mut h, mut first) = (width, height, 0);
        while w * h > 1 {
            let (pw, ph) = (w.div_ceil(2), h.div_ceil(2));
            let next = nodes.len();
            for _ in 0..pw * ph {
                nodes.push(EncNode {
                    parent: None,
                    value: u32::MAX,
                    low: 0,
                    known: false,
                });
            }
            for y in 0..h {
                for x in 0..w {
                    let child = first + y * w + x;
                    let parent = next + (y / 2) * pw + x / 2;
                    nodes[child].parent = Some(parent);
                    nodes[parent].value = nodes[parent].value.min(nodes[child].value);
                }
            }
            first = next;
            w = pw;
            h = ph;
        }
        Self {
            nodes,
            width: width.max(1),
        }
    }

    pub(super) fn encode(&mut self, bits: &mut BitWriter, x: usize, y: usize, threshold: u32) {
        let mut path = vec![y * self.width + x];
        while let Some(parent) = self.nodes[*path.last().unwrap_or(&0)].parent {
            path.push(parent);
        }
        let mut low = 0;
        for &node in path.iter().rev() {
            let n = &mut self.nodes[node];
            if n.low < low {
                n.low = low;
            }
            while n.low < threshold {
                if n.low >= n.value {
                    if !n.known {
                        bits.bit(true);
                        n.known = true;
                    }
                    break;
                }
                bits.bit(false);
                n.low += 1;
            }
            low = n.low;
        }
    }
}
