use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use imgalifier::Image;

use crate::Selection;
use crate::encoder::Encoder;
use crate::fit::{decode, fit_and_encode};
use crate::source::{Source, describe};

#[derive(Debug, Clone, Args)]
pub struct RoundtripArgs {
    /// Image to encode; the builtin photo when omitted
    pub input: Option<PathBuf>,
    /// Shrink the image first so its longer side is at most this (0 = keep)
    #[arg(long, default_value_t = 512)]
    pub size: u32,
    #[command(flatten)]
    pub selection: Selection,
    /// Encoder and decoder threads (0 = library default)
    #[arg(long, default_value_t = 0)]
    pub threads: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Exact,
    Psnr(f64),
    /// A lossless encoder gave back other samples.
    Mismatch(f64),
    Failed(String),
}

impl Outcome {
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Mismatch(_) | Self::Failed(_))
    }
}

/// Peak signal to noise ratio of `decoded` against `original` after bringing it to the same layout; infinite when equal.
fn psnr(original: &Image, decoded: &Image) -> Result<f64, String> {
    if (original.width(), original.height()) != (decoded.width(), decoded.height()) {
        return Err(format!("size {} became {}", describe(original), describe(decoded)));
    }
    let decoded = decoded
        .to_color(original.color())
        .convert_bits(original.bits())
        .map_err(|e| e.to_string())?;
    let (a, b) = (original.samples_u16(), decoded.samples_u16());
    let sum: f64 = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum();
    if sum == 0.0 {
        return Ok(f64::INFINITY);
    }
    let max = f64::from(original.max_value());
    Ok(10.0 * (max * max / (sum / a.len() as f64)).log10())
}

pub fn check(image: &Image, encoder: Encoder, threads: usize) -> (usize, String, Outcome) {
    let fitted = match fit_and_encode(image, encoder, encoder.default_encode(), threads) {
        Ok(f) => f,
        Err(e) => return (0, String::new(), Outcome::Failed(format!("encode: {e:#}"))),
    };
    let size = fitted.bytes.len();
    let decoded = match decode(&fitted, encoder, threads) {
        Ok(d) => d,
        Err(e) => return (size, fitted.note, Outcome::Failed(format!("decode: {e}"))),
    };
    let outcome = match psnr(&fitted.image, &decoded) {
        Err(e) => Outcome::Failed(e),
        Ok(p) if p.is_infinite() => Outcome::Exact,
        Ok(p) if encoder.is_lossless() => Outcome::Mismatch(p),
        Ok(p) => Outcome::Psnr(p),
    };
    (size, fitted.note, outcome)
}

pub fn run(args: &RoundtripArgs) -> Result<bool> {
    let source = Source::load(args.input.as_deref(), Some(args.size))?;
    eprintln!("{} {}", source.label, source.describe());
    let mut failures = 0;
    let encoders = args.selection.encoders();
    for &encoder in &encoders {
        let (size, note, outcome) = check(&source.image, encoder, args.threads);
        let result = match &outcome {
            Outcome::Exact => "exact".to_owned(),
            Outcome::Psnr(p) => format!("psnr {p:.2} dB"),
            Outcome::Mismatch(p) => format!("MISMATCH psnr {p:.2} dB"),
            Outcome::Failed(e) => format!("FAIL {e}"),
        };
        if outcome.is_failure() {
            failures += 1;
        }
        let note = if note.is_empty() {
            String::new()
        } else {
            format!("  [{note}]")
        };
        println!("{:<28} {size:>10}  {result}{note}", encoder.name());
    }
    println!("# {} encoders, {failures} failed", encoders.len());
    Ok(failures == 0)
}
