#![allow(clippy::print_stdout, clippy::print_stderr)]
// clap prints doc comments as the help text, so backticks would show up in `--help`
#![allow(clippy::doc_markdown)]

mod bench;
mod compare;
mod convert;
mod encoder;
mod error;
mod export;
mod fit;
mod info;
mod machine;
mod process;
mod repair;
mod report;
mod roundtrip;
mod source;
#[cfg(feature = "svg")]
mod svg_args;

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};

use crate::encoder::Encoder;

#[derive(Parser)]
#[command(
    name = "imagia",
    version,
    about = "Convert, inspect and benchmark images with imagia"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Decode a file and write it in another format
    Convert(Box<convert::ConvertArgs>),
    /// Read as much of a damaged file as possible and write it back as a valid file
    Repair(repair::RepairArgs),
    /// Crop, rotate, flip, gray, levels, blur and resize a file
    Process(process::ProcessArgs),
    /// Show format, size, pixel layout and metadata of files
    Info {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// List formats and encoders compiled into this binary
    Formats,
    /// Write the image with every encoder into a directory
    ExportAll(export::ExportArgs),
    /// Encode with every encoder, decode back and compare with what was encoded
    Roundtrip(roundtrip::RoundtripArgs),
    /// Time encoding and decoding of every encoder; prints a report to copy and compare
    Bench(bench::BenchArgs),
    /// Compare reports printed by `bench` (pasted into text files)
    BenchCompare(compare::CompareArgs),
}

/// Which encoders a command runs.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Selection {
    /// Only these encoders (comma separated)
    #[arg(long, value_enum, value_delimiter = ',')]
    only: Vec<Encoder>,
    /// Skip these encoders (comma separated)
    #[arg(long, value_enum, value_delimiter = ',')]
    skip: Vec<Encoder>,
}

impl Selection {
    pub fn encoders(&self) -> Vec<Encoder> {
        Encoder::enabled()
            .filter(|e| self.only.is_empty() || self.only.contains(e))
            .filter(|e| !self.skip.contains(e))
            .collect()
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Convert(args) => convert::run(&args).map(|()| true),
        Command::Repair(args) => repair::run(&args).map(|()| true),
        Command::Process(args) => process::run(&args).map(|()| true),
        Command::Info { files } => Ok(info::run(&files)),
        Command::Formats => {
            info::formats();
            Ok(true)
        }
        Command::ExportAll(args) => export::run(&args),
        Command::Roundtrip(args) => roundtrip::run(&args),
        Command::Bench(args) => bench::run(&args).map(|()| true),
        Command::BenchCompare(args) => compare::run(&args).map(|()| true),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
