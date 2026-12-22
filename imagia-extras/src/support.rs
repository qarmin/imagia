use imagia::{Error, ErrorKind};

/// What a decoder is told about its call: limits, threads and the strict and partial switches (imagia's `CustomContext`).
pub type Options = imagia::CustomContext;

pub(crate) fn corrupt(codec: &'static str, message: impl core::fmt::Display) -> Error {
    Error::Corrupt {
        codec,
        message: message.to_string(),
        kind: ErrorKind::Corrupt,
    }
}

pub(crate) fn unsupported(codec: &'static str, message: impl core::fmt::Display) -> Error {
    Error::Unsupported {
        codec,
        message: message.to_string(),
    }
}

/// The options of a call that has no imagia `Decode` behind it: imagia's default limits, one thread, no strict or partial decoding.
#[must_use]
pub fn default_options() -> Options {
    Options {
        limits: imagia::Limits::default(),
        threads: 1,
        strict: false,
        partial: false,
    }
}
