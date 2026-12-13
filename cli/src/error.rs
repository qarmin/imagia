use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("no `{marker}` line")]
    MissingMarker { marker: &'static str },
    #[error("the report has no `# run: threads=...` line")]
    MissingRunLine,
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Imagia(#[from] imagia::Error),
    #[error("reading {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("writing {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("creating {}: {source}", path.display())]
    CreateDir { path: PathBuf, source: io::Error },
    #[error("decoding: {0}")]
    Decode(#[source] imagia::Error),
    #[error("decoding {}: {source}", path.display())]
    DecodeFile { path: PathBuf, source: imagia::Error },
    #[error("decoding the builtin image: {0}")]
    DecodeBuiltin(#[source] imagia::Error),
    #[error("decoding frames: {0}")]
    DecodeFrames(#[source] imagia::Error),
    #[error("encoding: {0}")]
    Encode(#[source] imagia::Error),
    #[error("encoding as {encoder}: {source}")]
    EncodeAs { encoder: String, source: imagia::Error },
    #[error("encoding frames: {0}")]
    EncodeFrames(#[source] imagia::Error),
    #[error("embedding metadata: {0}")]
    EmbedMetadata(#[source] imagia::Error),
    #[error("frame {index} requested, the file has {count}")]
    FrameOutOfRange { index: usize, count: usize },
    #[error("{} has no extension, choose an encoder with --encoder", path.display())]
    NoExtension { path: PathBuf },
    #[error("unknown extension .{ext}, choose an encoder with --encoder")]
    UnknownExtension { ext: String },
    #[error("no encoder writes {format} (.{ext})")]
    NoEncoderForFormat { format: String, ext: String },
    #[error("encoder {encoder} does not take {params}")]
    UnusedParams { encoder: String, params: String },
    #[error("parsing {}: {source}", path.display())]
    ParseReport { path: PathBuf, source: ReportError },
    #[error("give at least two reports")]
    TooFewReports,
}

pub type Result<T, E = CliError> = std::result::Result<T, E>;
