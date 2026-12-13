use std::{fmt::Write as _, path::PathBuf};

use clap::Args;

use crate::{
    error::{CliError, Result},
    report::{Report, Row, format_ms},
};

#[derive(Debug, Clone, Args)]
pub struct CompareArgs {
    /// Text files with a pasted `bench` report each; the first is the baseline
    #[arg(required = true, num_args = 2..)]
    pub reports: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Encode,
    Decode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Metric {
    step: Step,
    threads: usize,
}

impl Metric {
    fn name(self) -> String {
        match self.step {
            Step::Encode => format!("enc_t{}", self.threads),
            Step::Decode => format!("dec_t{}", self.threads),
        }
    }

    fn of(self, report: &Report, row: &Row) -> Option<f64> {
        let i = report.threads.iter().position(|&t| t == self.threads)?;
        let t = row.timings.get(i)?;
        match self.step {
            Step::Encode => t.encode_ms,
            Step::Decode => t.decode_ms,
        }
    }
}

fn label(i: usize) -> char {
    char::from(b'A' + (i % 26) as u8)
}

fn short_machine(machine: &str) -> String {
    let target = machine
        .split_whitespace()
        .find_map(|t| t.strip_prefix("target="))
        .unwrap_or("?");
    let cpu = machine
        .split_once("cpu=\"")
        .and_then(|(_, r)| r.split_once('"'))
        .map_or("?", |(c, _)| c);
    format!("{target}, {cpu}")
}

pub fn compare(reports: &[Report]) -> String {
    let mut out = String::new();
    let base = &reports[0];
    for (i, r) in reports.iter().enumerate() {
        let _ = writeln!(
            out,
            "{}: {} | {} | {}",
            label(i),
            short_machine(&r.machine),
            r.build,
            r.source
        );
    }
    for (i, r) in reports.iter().enumerate().skip(1) {
        if r.source_hash != base.source_hash {
            let _ = writeln!(
                out,
                "warning: {} measured another source image than A, the times are not comparable",
                label(i)
            );
        }
    }
    let metrics: Vec<Metric> = base
        .threads
        .iter()
        .filter(|t| reports.iter().all(|r| r.threads.contains(t)))
        .flat_map(|&threads| [Step::Encode, Step::Decode].map(|step| Metric { step, threads }))
        .collect();
    let mut differing = Vec::new();
    for metric in metrics {
        let _ = writeln!(out, "\n{} (ms; B/A means times slower than A)", metric.name());
        let _ = write!(out, "{:<28} {:>9}", "encoder", "A");
        for i in 1..reports.len() {
            let _ = write!(out, " {:>9} {:>7}", label(i), format!("{}/A", label(i)));
        }
        out.push('\n');
        let mut log_ratios = vec![(0.0_f64, 0_u32); reports.len()];
        for row in &base.rows {
            let a = metric.of(base, row);
            let _ = write!(out, "{:<28} {:>9}", row.encoder, format_ms(a));
            for (i, other) in reports.iter().enumerate().skip(1) {
                let other_row = other.rows.iter().find(|r| r.encoder == row.encoder);
                let b = other_row.and_then(|r| metric.of(other, r));
                if let Some(o) = other_row
                    && o.out_hash != row.out_hash
                    && !differing.contains(&(i, row.encoder.clone()))
                {
                    differing.push((i, row.encoder.clone()));
                }
                let ratio = match (a, b) {
                    (Some(a), Some(b)) if a > 0.0 => {
                        log_ratios[i].0 += (b / a).ln();
                        log_ratios[i].1 += 1;
                        format!("{:.2}x", b / a)
                    }
                    _ => "-".to_owned(),
                };
                let _ = write!(out, " {:>9} {ratio:>7}", format_ms(b));
            }
            out.push('\n');
        }
        let _ = write!(out, "{:<28} {:>9}", "geomean", "");
        for &(sum, n) in log_ratios.iter().skip(1) {
            let mean = if n > 0 {
                format!("{:.2}x", (sum / f64::from(n)).exp())
            } else {
                "-".to_owned()
            };
            let _ = write!(out, " {:>9} {mean:>7}", "");
        }
        out.push('\n');
    }
    if !differing.is_empty() {
        let _ = writeln!(out, "\noutput differs from A (same source, other encoded bytes):");
        for (i, encoder) in differing {
            let _ = writeln!(out, "  {}: {encoder}", label(i));
        }
    }
    out
}

pub fn run(args: &CompareArgs) -> Result<()> {
    let reports = args
        .reports
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).map_err(|source| CliError::Read {
                path: p.clone(),
                source,
            })?;
            Report::parse(&text).map_err(|source| CliError::ParseReport {
                path: p.clone(),
                source,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if reports.len() < 2 {
        return Err(CliError::TooFewReports);
    }
    print!("{}", compare(&reports));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Timing;

    fn report(cpu: &str, ms: f64, out_hash: &str) -> Report {
        Report {
            build: "b".to_owned(),
            machine: format!("target=t cpu=\"{cpu}\" cores=1"),
            source: "builtin 8x8 rgb8".to_owned(),
            source_hash: "h".to_owned(),
            threads: vec![1],
            iterations: "auto".to_owned(),
            rows: vec![Row {
                encoder: "png".to_owned(),
                bytes: 10,
                out_hash: out_hash.to_owned(),
                timings: vec![Timing {
                    encode_ms: Some(ms),
                    decode_ms: Some(ms / 2.0),
                }],
            }],
            failed: Vec::new(),
            total: "1s".to_owned(),
        }
    }

    #[test]
    fn ratios_and_differing_outputs() {
        let text = compare(&[report("fast", 10.0, "aa"), report("slow", 40.0, "bb")]);
        assert!(text.contains("4.00x"), "{text}");
        assert!(text.contains("B: png"), "{text}");
        assert!(text.contains("A: t, fast"), "{text}");
    }
}
