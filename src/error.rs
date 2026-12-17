#[expect(clippy::error_impl_error, reason = "conventional crate-level error name")]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown or unsupported image format")]
    UnknownFormat,
    #[error("{what} needs the `{feature}` feature of imagia")]
    FeatureDisabled { what: &'static str, feature: &'static str },
    #[error("{codec}: corrupt or invalid data: {message}")]
    Corrupt { codec: &'static str, message: String },
    #[error("{codec}: unsupported: {message}")]
    Unsupported { codec: &'static str, message: String },
    #[error("{what} {value} exceeds the limit {limit}")]
    LimitExceeded { what: &'static str, value: u64, limit: u64 },
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("{path}: {message}")]
    File {
        path: String,
        message: String,
        kind: ErrorKind,
    },
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{codec}: internal error (panic caught): {message}")]
    Panic { codec: &'static str, message: String },
}

/// Stable classification of an [`Error`] for tools that sort files (see [`Error::kind`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    UnknownFormat,
    Unsupported,
    /// The data ends before the structure is complete.
    Truncated,
    /// A CRC, Adler or other checksum does not match.
    BadChecksum,
    /// The signature or the header is missing or invalid.
    BadHeader,
    /// Other damaged data.
    Corrupt,
    LimitExceeded,
    InvalidArgument,
    Io,
    /// A panic inside a codec, caught by the `catch-panics` feature.
    Internal,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Classifies the error; damage kinds are derived from the codec's message, so a codec that words its error differently gives [`ErrorKind::Corrupt`].
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::UnknownFormat => ErrorKind::UnknownFormat,
            Self::FeatureDisabled { .. } | Self::Unsupported { .. } => ErrorKind::Unsupported,
            Self::LimitExceeded { .. } => ErrorKind::LimitExceeded,
            Self::InvalidArgument(_) => ErrorKind::InvalidArgument,
            Self::File { kind, .. } => *kind,
            Self::Io(_) => ErrorKind::Io,
            Self::Panic { .. } => ErrorKind::Internal,
            Self::Corrupt { message, .. } => {
                let message = message.to_ascii_lowercase();
                let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
                if has(&[
                    "truncated",
                    "unexpected end",
                    "unexpected eof",
                    "ends early",
                    "too short",
                    "past the end",
                    "shorter than",
                    "outside the file",
                    "missing eoi",
                    "missing iend",
                    "missing trailer",
                    "missing end",
                    "unterminated",
                ]) {
                    ErrorKind::Truncated
                } else if has(&["crc", "checksum", "adler"]) {
                    ErrorKind::BadChecksum
                } else if has(&["magic", "signature", "header", "not a "]) {
                    ErrorKind::BadHeader
                } else {
                    ErrorKind::Corrupt
                }
            }
        }
    }

    pub(crate) fn corrupt(codec: &'static str, message: impl std::fmt::Display) -> Self {
        Self::Corrupt {
            codec,
            message: message.to_string(),
        }
    }

    pub(crate) fn unsupported(codec: &'static str, message: impl std::fmt::Display) -> Self {
        Self::Unsupported {
            codec,
            message: message.to_string(),
        }
    }
}

/// Runs codec code so that a panic in it comes back as an error; only with the `catch-panics` feature, otherwise a panic propagates.
#[cfg(not(feature = "catch-panics"))]
pub(crate) fn guard<T>(_codec: &'static str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    f()
}

/// Runs codec code so that a panic in it comes back as an error.
#[cfg(feature = "catch-panics")]
pub(crate) fn guard<T>(codec: &'static str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(Error::Panic { codec, message })
    })
}
