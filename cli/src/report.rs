use std::fmt::Write as _;

use crate::error::{ReportError, Result};

pub const MARKER: &str = "# imagia-bench v1";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub encode_ms: Option<f64>,
    pub decode_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub encoder: String,
    pub bytes: u64,
    /// Short hash of the encoded file, equal on every machine when the encoder is deterministic.
    pub out_hash: String,
    /// One entry per thread count of the run.
    pub timings: Vec<Timing>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub build: String,
    pub machine: String,
    pub source: String,
    pub source_hash: String,
    pub threads: Vec<usize>,
    pub iterations: String,
    pub rows: Vec<Row>,
    pub failed: Vec<String>,
    pub total: String,
}

pub fn format_ms(ms: Option<f64>) -> String {
    match ms {
        None => "-".to_owned(),
        Some(v) if v < 1.0 => format!("{v:.3}"),
        Some(v) if v < 10.0 => format!("{v:.2}"),
        Some(v) if v < 100.0 => format!("{v:.1}"),
        Some(v) => format!("{v:.0}"),
    }
}

fn parse_ms(s: &str) -> Result<Option<f64>, std::num::ParseFloatError> {
    Ok(if s == "-" { None } else { Some(s.parse()?) })
}

fn value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_whitespace()
        .find_map(|t| t.strip_prefix(key)?.strip_prefix('='))
}

impl Report {
    fn columns(&self) -> Vec<String> {
        let mut columns = vec!["encoder".to_owned(), "bytes".to_owned(), "out".to_owned()];
        for t in &self.threads {
            columns.push(format!("enc_t{t}"));
            columns.push(format!("dec_t{t}"));
        }
        columns
    }

    pub fn header(&self) -> String {
        let threads: Vec<String> = self.threads.iter().map(ToString::to_string).collect();
        let mut out = String::new();
        let _ = writeln!(out, "{MARKER}");
        let _ = writeln!(out, "# build: {}", self.build);
        let _ = writeln!(out, "# machine: {}", self.machine);
        let _ = writeln!(out, "# source: {} hash={}", self.source, self.source_hash);
        let _ = writeln!(
            out,
            "# run: threads={} iters={} (times in ms, medians)",
            threads.join(","),
            self.iterations
        );
        let columns = self.columns();
        let _ = write!(out, "{:<9} {:<28} {:>9} {:>8}", "n", columns[0], columns[1], columns[2]);
        for c in &columns[3..] {
            let _ = write!(out, " {c:>8}");
        }
        out.push('\n');
        out
    }

    /// Position of an item as `[007/113]`, the first token of row and failure lines.
    pub fn position(index: usize, total: usize) -> String {
        let width = total.to_string().len();
        format!("[{:0width$}/{total}]", index + 1)
    }

    pub fn row_line(row: &Row, position: &str) -> String {
        let mut line = format!("{position:<9} {:<28} {:>9} {:>8}", row.encoder, row.bytes, row.out_hash);
        for t in &row.timings {
            let _ = write!(line, " {:>8} {:>8}", format_ms(t.encode_ms), format_ms(t.decode_ms));
        }
        line
    }

    pub fn failed_line(failure: &str) -> String {
        format!("# failed: {failure}")
    }

    pub fn footer(&self) -> String {
        format!("# end: {}\n", self.total)
    }

    #[cfg(test)]
    pub fn render(&self) -> String {
        let total = self.rows.len() + self.failed.len();
        let mut out = self.header();
        for (i, row) in self.rows.iter().enumerate() {
            out.push_str(&Self::row_line(row, &Self::position(i, total)));
            out.push('\n');
        }
        for f in &self.failed {
            out.push_str(&Self::failed_line(f));
            out.push('\n');
        }
        out.push_str(&self.footer());
        out
    }

    /// Reads the first report in `text`, ignoring whatever surrounds it (shell prompts, other output) and lines that
    /// do not parse (wrapped by a terminal while copying).
    pub fn parse(text: &str) -> Result<Self, ReportError> {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let Some(start) = lines.iter().position(|l| l.starts_with(MARKER)) else {
            return Err(ReportError::MissingMarker { marker: MARKER });
        };
        let mut report = Self {
            build: String::new(),
            machine: String::new(),
            source: String::new(),
            source_hash: String::new(),
            threads: Vec::new(),
            iterations: String::new(),
            rows: Vec::new(),
            failed: Vec::new(),
            total: String::new(),
        };
        for line in &lines[start + 1..] {
            if let Some(rest) = line.strip_prefix("# build: ") {
                rest.clone_into(&mut report.build);
            } else if let Some(rest) = line.strip_prefix("# machine: ") {
                rest.clone_into(&mut report.machine);
            } else if let Some(rest) = line.strip_prefix("# source: ") {
                let (source, hash) = rest.rsplit_once(" hash=").unwrap_or((rest, ""));
                source.clone_into(&mut report.source);
                hash.clone_into(&mut report.source_hash);
            } else if let Some(rest) = line.strip_prefix("# run: ") {
                if let Some(t) = value(rest, "threads") {
                    report.threads = t.split(',').filter_map(|v| v.parse().ok()).collect();
                }
                value(rest, "iters")
                    .unwrap_or_default()
                    .clone_into(&mut report.iterations);
            } else if let Some(rest) = line.strip_prefix("# failed: ") {
                report.failed.push(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("# end: ") {
                rest.clone_into(&mut report.total);
                break;
            } else if let Some(row) = report.parse_row(line) {
                report.rows.push(row);
            }
        }
        if report.threads.is_empty() {
            return Err(ReportError::MissingRunLine);
        }
        Ok(report)
    }

    fn parse_row(&self, line: &str) -> Option<Row> {
        let mut tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.first().is_some_and(|t| t.starts_with('[')) {
            tokens.remove(0);
        }
        if tokens.len() != 3 + 2 * self.threads.len() || tokens[0] == "encoder" || tokens[0].starts_with('#') {
            return None;
        }
        let timings = tokens[3..]
            .chunks(2)
            .map(|p| {
                Some(Timing {
                    encode_ms: parse_ms(p[0]).ok()?,
                    decode_ms: parse_ms(p[1]).ok()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Row {
            encoder: tokens[0].to_owned(),
            bytes: tokens[1].parse().ok()?,
            out_hash: tokens[2].to_owned(),
            timings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Report {
        Report {
            build: "imagia-cli 0.1.0 git=abc profile=release groups=all".to_owned(),
            machine: "target=x cpu=\"Some CPU\" cores=4 ram=1.0G simd=neon".to_owned(),
            source: "builtin 64x48 rgb8".to_owned(),
            source_hash: "0123456789abcdef".to_owned(),
            threads: vec![1, 4],
            iterations: "auto".to_owned(),
            rows: vec![
                Row {
                    encoder: "jpeg".to_owned(),
                    bytes: 1234,
                    out_hash: "deadbeef".to_owned(),
                    timings: vec![
                        Timing {
                            encode_ms: Some(1.25),
                            decode_ms: Some(0.5),
                        },
                        Timing {
                            encode_ms: Some(0.75),
                            decode_ms: None,
                        },
                    ],
                },
                Row {
                    encoder: "png".to_owned(),
                    bytes: 99,
                    out_hash: "01020304".to_owned(),
                    timings: vec![
                        Timing {
                            encode_ms: Some(120.0),
                            decode_ms: Some(15.5),
                        },
                        Timing {
                            encode_ms: Some(40.0),
                            decode_ms: Some(9.0),
                        },
                    ],
                },
            ],
            failed: vec!["hrz: needs 256x240".to_owned()],
            total: "1.2s".to_owned(),
        }
    }

    #[test]
    fn render_then_parse_gives_the_same_report() {
        let report = sample();
        assert_eq!(Report::parse(&report.render()).unwrap(), report);
    }

    #[test]
    fn parse_ignores_surrounding_and_wrapped_lines() {
        let text = format!(
            "user@board:~$ imagia bench\nprogress junk\n{}\nuser@board:~$ \n",
            sample()
                .render()
                .replace("png ", "  png ")
                .replace("# end", "garbage wrapped line\n# end")
        );
        let parsed = Report::parse(&text).unwrap();
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.failed.len(), 1);
    }

    #[test]
    fn missing_marker_is_an_error() {
        Report::parse("nothing here").unwrap_err();
    }
}
