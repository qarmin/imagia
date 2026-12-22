//! Decoders and encoders of rare image formats for [imagia](https://crates.io/crates/imagia): PCX, SGI, Sun, XPM, FITS, NRRD, MIFF, retro computer formats and more. Every format has its own cargo feature and module (`pcx::decode`, `pcx::encode`); [`register_all`] teaches imagia's `decode` the formats of the enabled features.

mod compress;
mod detect;
mod format;
pub mod formats;
mod palette;
mod registry;
mod support;

pub use format::Format;
pub use formats::*;
pub use registry::{Extras, register_all};
pub use support::{Options, default_options};
