use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;

use crate::Selection;
use crate::fit::fit_and_encode;
use crate::source::{Source, output_path};

#[derive(Debug, Clone, Args)]
pub struct ExportArgs {
    /// Image to export; the builtin photo when omitted
    pub input: Option<PathBuf>,
    /// Directory for the files (created when missing)
    #[arg(short, long)]
    pub output: PathBuf,
    /// Shrink the image first so its longer side is at most this
    #[arg(long)]
    pub size: Option<u32>,
    #[command(flatten)]
    pub selection: Selection,
    /// Encoder threads (0 = library default)
    #[arg(long, default_value_t = 0)]
    pub threads: usize,
}

/// `false` when an encoder failed even on the adapted picture.
pub fn run(args: &ExportArgs) -> Result<bool> {
    let source = Source::load(args.input.as_deref(), args.size)?;
    std::fs::create_dir_all(&args.output).with_context(|| format!("creating {}", args.output.display()))?;
    eprintln!("{} {}", source.label, source.describe());
    let stem = source.stem();
    let mut failed = 0;
    let encoders = args.selection.encoders();
    for &encoder in &encoders {
        let name = encoder.name();
        match fit_and_encode(&source.image, encoder, encoder.default_encode(), args.threads) {
            Ok(fitted) => {
                let path = output_path(&args.output, &stem, &name, encoder.extension());
                std::fs::write(&path, &fitted.bytes).with_context(|| format!("writing {}", path.display()))?;
                println!("{name:<28} {:>10}  {}", fitted.bytes.len(), fitted.note);
            }
            Err(e) => {
                failed += 1;
                println!("{name:<28} {:>10}  error: {e:#}", "-");
            }
        }
    }
    eprintln!(
        "{} files in {}, {failed} failed",
        encoders.len() - failed,
        args.output.display()
    );
    Ok(failed == 0)
}
