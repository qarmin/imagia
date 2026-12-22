//! Dependency free decompressors of the formats that carry compressed data.

#[cfg(any(feature = "miff", feature = "nrrd"))]
pub(crate) mod bzip2;
#[cfg(feature = "miff")]
pub(crate) mod fail;
#[cfg(feature = "nrrd")]
pub(crate) mod gzip;
#[cfg(feature = "miff")]
pub(crate) mod lzma;
