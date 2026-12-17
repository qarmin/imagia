use std::path::PathBuf;

use clap::{Args, ValueEnum};
use imagia::{Decode, FillMode, Format};

use crate::error::{CliError, Result};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FillArg {
    Zeros,
    Gray,
    PreviousRow,
    Transparent,
}

impl From<FillArg> for FillMode {
    fn from(fill: FillArg) -> Self {
        match fill {
            FillArg::Zeros => Self::Zeros,
            FillArg::Gray => Self::Gray,
            FillArg::PreviousRow => Self::PreviousRow,
            FillArg::Transparent => Self::Transparent,
        }
    }
}

#[derive(Debug, Clone, Args)]
pub struct RepairArgs {
    pub input: PathBuf,
    pub output: PathBuf,
    /// What replaces the rows that could not be read
    #[arg(long, value_enum, default_value = "gray")]
    fill: FillArg,
    /// Format of the input when its start is destroyed (extension such as png, tga, qoi)
    #[arg(long)]
    format: Option<String>,
}

pub fn run(args: &RepairArgs) -> Result<()> {
    let bytes = std::fs::read(&args.input).map_err(|source| CliError::Read {
        path: args.input.clone(),
        source,
    })?;
    let mut decode = Decode::new(&bytes);
    if let Some(ext) = &args.format {
        let format = Format::from_extension(ext).ok_or_else(|| CliError::UnknownExtension { ext: ext.clone() })?;
        decode = decode.format(format);
    }
    let fixed = decode.repair(args.fill.into()).map_err(CliError::Decode)?;
    std::fs::write(&args.output, &fixed.bytes).map_err(|source| CliError::Write {
        path: args.output.clone(),
        source,
    })?;
    let recovered = fixed.extent.map_or_else(
        || "unknown share".to_owned(),
        |e| format!("{:.0} % of the rows", e.fraction() * 100.0),
    );
    eprintln!(
        "{}: {:?}, {recovered}, {}",
        args.input.display(),
        fixed.verdict,
        if fixed.lossless {
            "lossless rewrite"
        } else {
            "lossy rewrite"
        }
    );
    Ok(())
}
