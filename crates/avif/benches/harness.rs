//! A tiny dependency-free benchmark harness (`harness = false`): warm-up, then as many timed runs as fit into the
//! time budget, reported as min / median / mean and megapixels per second of the median.
//!
//! Environment: `BENCH_SECS` seconds per case (default 2), `BENCH_JSON` file that receives one JSON line per case
//! (compare two runs with `scripts/bench_compare.py`). The first command line argument not starting with `-` is a
//! substring filter on the case names.

#![expect(clippy::print_stdout, reason = "benchmark output")]

use std::hint::black_box;
use std::io::Write as _;
use std::time::{Duration, Instant};

pub struct Bench {
    filter: Option<String>,
    budget: Duration,
    json: Option<std::path::PathBuf>,
}

impl Bench {
    pub fn from_env() -> Self {
        let secs = std::env::var("BENCH_SECS")
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(2.0);
        Self {
            filter: std::env::args().skip(1).find(|a| !a.starts_with('-')),
            budget: Duration::from_secs_f64(secs),
            json: std::env::var_os("BENCH_JSON").map(Into::into),
        }
    }

    pub fn wants(&self, name: &str) -> bool {
        self.filter.as_deref().is_none_or(|f| name.contains(f))
    }

    /// Times `f`; `megapixels` is the amount of picture data one call produces (0 when it is not a picture).
    pub fn run<T>(&self, name: &str, megapixels: f64, mut f: impl FnMut() -> T) {
        if !self.wants(name) {
            return;
        }
        black_box(f());
        let mut samples = Vec::new();
        let started = Instant::now();
        while samples.len() < 5 || (started.elapsed() < self.budget && samples.len() < 500) {
            let t = Instant::now();
            black_box(f());
            samples.push(t.elapsed().as_secs_f64());
        }
        samples.sort_by(f64::total_cmp);
        let min = samples.first().copied().unwrap_or(0.0);
        let median = samples.get(samples.len() / 2).copied().unwrap_or(0.0);
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        let rate = if megapixels > 0.0 {
            format!("{:>9.1} MP/s", megapixels / median)
        } else {
            String::new()
        };
        println!(
            "{name:<52} min {:>9.3} ms  median {:>9.3} ms  mean {:>9.3} ms  {rate}  ({} runs)",
            min * 1e3,
            median * 1e3,
            mean * 1e3,
            samples.len()
        );
        if let Some(path) = &self.json {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(
                    file,
                    "{{\"name\":\"{name}\",\"min\":{min},\"median\":{median},\"mean\":{mean}}}"
                );
            }
        }
    }
}
