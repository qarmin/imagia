use crate::error::{Error, ErrorKind};

/// Error of the dependency-free decompressors (xz, zstd): a static message with the kind of damage.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fail {
    message: &'static str,
    kind: ErrorKind,
}

impl Fail {
    pub(crate) const fn truncated(message: &'static str) -> Self {
        Self {
            message,
            kind: ErrorKind::Truncated,
        }
    }

    pub(crate) const fn checksum(message: &'static str) -> Self {
        Self {
            message,
            kind: ErrorKind::BadChecksum,
        }
    }

    pub(crate) fn into_error(self, codec: &'static str) -> Error {
        Error::corrupt(codec, self.message).with_kind(self.kind)
    }
}

impl From<&'static str> for Fail {
    fn from(message: &'static str) -> Self {
        Self {
            message,
            kind: ErrorKind::Corrupt,
        }
    }
}
