use crate::prelude::*;

#[expect(clippy::error_impl_error, reason = "conventional crate-level error name")]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown or unsupported image format")]
    UnknownFormat,
    #[error("{what} needs the `{feature}` feature of imagia")]
    FeatureDisabled { what: &'static str, feature: &'static str },
    #[error("{codec}: corrupt or invalid data: {message}")]
    Corrupt {
        codec: &'static str,
        message: String,
        /// What kind of damage; [`ErrorKind::Corrupt`] when the codec does not say.
        kind: ErrorKind,
    },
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
    #[cfg(feature = "std")]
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

pub type Result<T> = core::result::Result<T, Error>;

impl Error {
    /// Classifies the error; a codec that does not name the kind of damage gives [`ErrorKind::Corrupt`].
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::UnknownFormat => ErrorKind::UnknownFormat,
            Self::FeatureDisabled { .. } | Self::Unsupported { .. } => ErrorKind::Unsupported,
            Self::LimitExceeded { .. } => ErrorKind::LimitExceeded,
            Self::InvalidArgument(_) => ErrorKind::InvalidArgument,
            #[cfg(feature = "std")]
            Self::Io(_) => ErrorKind::Io,
            Self::Panic { .. } => ErrorKind::Internal,
            Self::File { kind, .. } | Self::Corrupt { kind, .. } => *kind,
        }
    }

    pub(crate) fn corrupt(codec: &'static str, message: impl core::fmt::Display) -> Self {
        Self::Corrupt {
            codec,
            message: message.to_string(),
            kind: ErrorKind::Corrupt,
        }
    }

    /// Sets the damage kind of a corrupt-data error; other errors are returned unchanged.
    #[must_use]
    pub(crate) fn with_kind(mut self, damage: ErrorKind) -> Self {
        if let Self::Corrupt { kind, .. } = &mut self {
            *kind = damage;
        }
        self
    }

    pub(crate) fn unsupported(codec: &'static str, message: impl core::fmt::Display) -> Self {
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
    std::panic::catch_unwind(core::panic::AssertUnwindSafe(f)).unwrap_or_else(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(Error::Panic { codec, message })
    })
}
