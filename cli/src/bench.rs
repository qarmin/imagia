use std::io::{IsTerminal as _, Write as _};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Args;
use imgalifier::{Encode, Image};

use crate::Selection;
use crate::encoder::Encoder;
use crate::fit::{decode, fit_and_encode};
use crate::machine::Machine;
use crate::report::{Report, Row, Timing};
use crate::source::{Source, hash};

const BUDGET: Duration = Duration::from_millis(300);
const SLOW_BUDGET: Duration = Duration::from_secs(2);
const MIN_SAMPLES: usize = 3;

#[derive(Debug, Clone, Args)]
pub struct BenchArgs {
    /// Image to benchmark with; the builtin photo when omitted
    pub input: Option<PathBuf>,
    /// Shrink the image first so its longer side is at most this (0 = keep)
    #[arg(long, default_value_t = 1024)]
    pub size: u32,
    /// Thread counts to measure (comma separated)
    #[arg(long, value_delimiter = ',', default_value = "1,4")]
    pub threads: Vec<usize>,
    /// Fixed number of timed runs instead of running each step for about 0.3 s (at least 3 runs, at most 2 s)
    #[arg(long)]
    pub iterations: Option<usize>,
    #[command(flatten)]
    pub selection: Selection,
}

fn median(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    let mid = samples.len() / 2;
    if samples.len().is_multiple_of(2) {
        f64::midpoint(samples[mid - 1], samples[mid])
    } else {
        samples[mid]
    }
}

/// Median time of `step` in milliseconds, `None` when it failed.
fn measure(iterations: Option<usize>, mut step: impl FnMut() -> bool) -> Option<f64> {
    let mut samples = Vec::new();
    let started = Instant::now();
    loop {
        let t = Instant::now();
        if !step() {
            return None;
        }
        samples.push(t.elapsed().as_secs_f64() * 1000.0);
        let elapsed = started.elapsed();
        let done = match iterations {
            Some(n) => samples.len() >= n.max(1),
            None => elapsed >= SLOW_BUDGET || (elapsed >= BUDGET && samples.len() >= MIN_SAMPLES),
        };
        if done {
            return Some(median(samples));
        }
    }
}

fn progress(text: &str) {
    let mut err = std::io::stderr();
    if !err.is_terminal() {
        return;
    }
    let _ = write!(err, "\r\x1b[2K{text}");
    let _ = err.flush();
}

fn bench_encoder(image: &Image, encoder: Encoder, args: &BenchArgs) -> Result<Row, String> {
    let how: Encode = encoder.default_encode();
    let fitted = fit_and_encode(image, encoder, how, 1).map_err(|e| format!("{e:#}"))?;
    decode(&fitted, encoder, 1).map_err(|e| format!("decode: {e}"))?;
    let timings = args
        .threads
        .iter()
        .map(|&threads| Timing {
            encode_ms: measure(args.iterations, || fitted.image.encode_threaded(how, threads).is_ok()),
            decode_ms: measure(args.iterations, || decode(&fitted, encoder, threads).is_ok()),
        })
        .collect();
    Ok(Row {
        encoder: encoder.name(),
        bytes: fitted.bytes.len() as u64,
        out_hash: format!("{:08x}", hash(&fitted.bytes) as u32),
        timings,
    })
}

fn groups() -> String {
    let groups: Vec<&str> = [
        ("common", cfg!(feature = "common")),
        ("professional", cfg!(feature = "professional")),
        ("uncommon", cfg!(feature = "uncommon")),
        ("retro", cfg!(feature = "retro")),
        ("raw", cfg!(feature = "raw")),
    ]
    .into_iter()
    .filter_map(|(name, on)| on.then_some(name))
    .collect();
    if groups.len() == 5 {
        "all".to_owned()
    } else {
        groups.join(",")
    }
}

fn duration(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 60 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{:.1}s", d.as_secs_f64())
    }
}

pub fn run(args: &BenchArgs) -> Result<()> {
    let started = Instant::now();
    let source = Source::load(args.input.as_deref(), Some(args.size))?;
    let machine = Machine::detect();
    let mut report = Report {
        build: format!(
            "imgalifier-cli {} git={} profile={} groups={}",
            env!("CARGO_PKG_VERSION"),
            env!("IMGALIFIER_GIT"),
            env!("IMGALIFIER_PROFILE"),
            groups()
        ),
        machine: machine.line(),
        source: format!("{} {}", source.label, source.describe()),
        source_hash: format!("{:016x}", hash(&source.image.to_le_bytes())),
        threads: args.threads.clone(),
        iterations: args.iterations.map_or_else(|| "auto".to_owned(), |n| n.to_string()),
        rows: Vec::new(),
        failed: Vec::new(),
        total: String::new(),
    };
    print!("{}", report.header());
    let encoders = args.selection.encoders();
    for (i, &encoder) in encoders.iter().enumerate() {
        let position = Report::position(i, encoders.len());
        progress(&format!(
            "{position} {} ({})",
            encoder.name(),
            duration(started.elapsed())
        ));
        let result = bench_encoder(&source.image, encoder, args);
        progress("");
        match result {
            Ok(row) => {
                println!("{}", Report::row_line(&row, &position));
                report.rows.push(row);
            }
            Err(e) => {
                let failure = format!("{position} {}: {}", encoder.name(), e.replace('\n', " "));
                println!("{}", Report::failed_line(&failure));
                report.failed.push(failure);
            }
        }
    }
    report.total = duration(started.elapsed());
    print!("{}", report.footer());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_of_odd_and_even() {
        assert!((median(vec![3.0, 1.0, 2.0]) - 2.0).abs() < 1e-9);
        assert!((median(vec![4.0, 1.0, 2.0, 3.0]) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn fixed_iterations_run_exactly() {
        let mut calls = 0;
        assert!(
            measure(Some(5), || {
                calls += 1;
                true
            })
            .is_some()
        );
        assert_eq!(calls, 5);
    }
}
