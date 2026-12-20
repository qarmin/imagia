//! `NeuQuant`: a Kohonen network trained on a subsample of the pixels (Dekker, 1994) that yields a palette of up to 256 colours.

use crate::prelude::*;

const CYCLES: usize = 100;
const INITIAL_RADIUS_DIVISOR: usize = 8;
const RADIUS_DECAY: f32 = 30.0;
const ALPHA_DECAY: f32 = 30.0;
const FREQ_DECAY: f32 = 1.0 / 1024.0;
const BIAS_GAIN: f32 = 1.0;
const BIAS_PENALTY: f32 = 1.0;
const STEPS: [usize; 4] = [499, 491, 487, 503];

struct Network {
    neurons: Vec<[f32; 3]>,
    bias: Vec<f32>,
    freq: Vec<f32>,
}

impl Network {
    fn new(size: usize) -> Self {
        let neurons = (0..size)
            .map(|i| {
                let v = i as f32 * 255.0 / (size - 1) as f32;
                [v; 3]
            })
            .collect();
        Self {
            neurons,
            bias: vec![0.0; size],
            freq: vec![1.0 / size as f32; size],
        }
    }

    fn winner(&mut self, px: [f32; 3]) -> usize {
        let (mut best, mut best_biased, mut best_plain) = (0, f32::MAX, f32::MAX);
        let mut plain_idx = 0;
        for (i, n) in self.neurons.iter().enumerate() {
            let dist = (n[0] - px[0]).abs() + (n[1] - px[1]).abs() + (n[2] - px[2]).abs();
            if dist < best_plain {
                best_plain = dist;
                plain_idx = i;
            }
            let biased = dist - self.bias[i];
            if biased < best_biased {
                best_biased = biased;
                best = i;
            }
        }
        for (f, b) in self.freq.iter_mut().zip(&mut self.bias) {
            *b += *f * BIAS_GAIN;
            *f -= *f * FREQ_DECAY;
        }
        self.freq[plain_idx] += FREQ_DECAY;
        self.bias[plain_idx] -= BIAS_PENALTY;
        best
    }

    fn pull(&mut self, i: usize, px: [f32; 3], factor: f32) {
        for (n, p) in self.neurons[i].iter_mut().zip(px) {
            *n -= factor * (*n - p);
        }
    }

    fn train_step(&mut self, px: [f32; 3], alpha: f32, radius: usize) {
        let best = self.winner(px);
        self.pull(best, px, alpha);
        if radius == 0 {
            return;
        }
        let r2 = (radius * radius) as f32;
        for q in 1..radius {
            let factor = alpha * (r2 - (q * q) as f32) / r2;
            if best + q < self.neurons.len() {
                self.pull(best + q, px, factor);
            }
            if best >= q {
                self.pull(best - q, px, factor);
            }
        }
    }
}

/// Palette of at most `colors` (2 to 256) entries learnt from every `sample_factor`-th pixel of `pixels` (1 is the best and slowest, 30 the fastest).
pub(super) fn palette(pixels: &[[u8; 3]], colors: usize, sample_factor: u8) -> Vec<[u8; 3]> {
    let mut net = Network::new(colors);
    let count = pixels.len();
    if count == 0 {
        return vec![[0; 3]];
    }
    let samples = (count / usize::from(sample_factor.max(1))).max(1);
    let step = STEPS.iter().copied().find(|&s| !count.is_multiple_of(s)).unwrap_or(1);
    let per_cycle = (samples / CYCLES).max(1);
    let (mut alpha, mut radius) = (1.0f32, (colors / INITIAL_RADIUS_DIVISOR) as f32);
    let mut pos = 0;
    for i in 0..samples {
        pos = (pos + step) % count;
        let p = pixels[pos];
        net.train_step(
            [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])],
            alpha,
            if radius <= 1.0 { 0 } else { radius as usize },
        );
        if (i + 1) % per_cycle == 0 {
            alpha -= alpha / ALPHA_DECAY;
            radius -= radius / RADIUS_DECAY;
        }
    }
    net.neurons
        .iter()
        .map(|n| core::array::from_fn(|c| n[c].round().clamp(0.0, 255.0) as u8))
        .collect()
}
