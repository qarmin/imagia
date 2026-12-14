use std::{fmt::Debug, io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum BenchError {
    #[error("{0}")]
    Imagia(#[from] imagia::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("{0}")]
    ParseInt(#[from] std::num::ParseIntError),
    #[error("{0}")]
    IntRange(#[from] std::num::TryFromIntError),
    #[error("{0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("{0}")]
    FromUtf8(#[from] std::string::FromUtf8Error),
    #[error("{0}")]
    Fmt(#[from] std::fmt::Error),
    #[error("{0}")]
    Tiff(#[from] tiff::TiffError),
    #[error("{0}")]
    Png(#[from] png::DecodingError),
    #[error("{0}")]
    PngEncode(#[from] png::EncodingError),
    #[error("{0}")]
    Webp(#[from] image_webp::DecodingError),
    #[error("{0}")]
    WebpEncode(#[from] image_webp::EncodingError),
    #[error("{0}")]
    JpegDecoder(#[from] jpeg_decoder::Error),
    #[error("{0}")]
    JpegEncoder(#[from] jpeg_encoder::EncodingError),
    #[error("{0}")]
    ZuneJpeg(#[from] zune_jpeg::errors::DecodeErrors),
    #[error("{0}")]
    Image(#[from] ::image::ImageError),
    #[error("{0}")]
    JpegLs(#[from] codecsls::jpegls::Error),
    #[error("{0}")]
    DicomAccess(#[from] dicom_object::AccessError),
    #[error("{0}")]
    DicomRead(#[from] dicom_object::ReadError),
    #[error("{0}")]
    Resize(#[from] fast_image_resize::ResizeError),
    #[error("{0}")]
    ImageBuffer(#[from] fast_image_resize::ImageBufferError),
    #[error("{0}")]
    ParseFloat(#[from] std::num::ParseFloatError),
    #[error("{0}")]
    JpegLsEncode(#[from] dcmnorm_jpegls::CodecError),
    #[error("{0}")]
    DicomPixel(#[from] dicom_pixeldata::Error),
    #[error("{what}: {source}")]
    Context { what: String, source: Box<Self> },
    #[error("{codec}: {message}")]
    Codec { codec: &'static str, message: String },
    #[error("{0}")]
    Decoder(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Missing(&'static str),
    #[error("{flag} needs a value")]
    MissingValue { flag: String },
    #[error("unknown {kind} {name}")]
    Unknown { kind: &'static str, name: String },
    #[error("usage: {0}")]
    Usage(&'static str),
    #[error("PANIC: {0}")]
    Panic(String),
}

pub type Result<T, E = BenchError> = std::result::Result<T, E>;

impl BenchError {
    pub fn codec(codec: &'static str, error: &impl std::fmt::Display) -> Self {
        Self::Codec {
            codec,
            message: error.to_string(),
        }
    }

    pub fn codec_debug(codec: &'static str, error: &impl Debug) -> Self {
        Self::Codec {
            codec,
            message: format!("{error:?}"),
        }
    }

    pub fn decoder(error: &impl std::fmt::Display) -> Self {
        Self::Decoder(error.to_string())
    }

    pub fn decoder_debug(error: &impl Debug) -> Self {
        Self::Decoder(format!("{error:?}"))
    }

    pub fn file(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        |source| Self::File { path, source }
    }

    pub fn context(what: impl Into<String>) -> impl FnOnce(Self) -> Self {
        let what = what.into();
        |source| Self::Context {
            what,
            source: Box::new(source),
        }
    }
}

macro_rules! bail {
    ($($arg:tt)+) => {
        return Err($crate::error::BenchError::Invalid(format!($($arg)+)))
    };
}

macro_rules! ensure {
    ($cond:expr, $($arg:tt)+) => {
        if !$cond {
            $crate::error::bail!($($arg)+);
        }
    };
}

pub(crate) use bail;
pub(crate) use ensure;
