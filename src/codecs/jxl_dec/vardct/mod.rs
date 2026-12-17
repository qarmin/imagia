//! `VarDCT` mode: block transforms, dequantisation matrices, HF metadata, LF global parameters, coefficient decoding, LF image and per group dequantisation and inverse transform done; frame glue, Gaborish/EPF and XYB to RGB follow.

pub(crate) mod dequant;
pub(crate) mod frame;
pub(crate) mod global;
pub(crate) mod groups;
pub(crate) mod hf_coeff;
pub(crate) mod hf_dequant;
pub(crate) mod hf_metadata;
pub(crate) mod hf_pass;
pub(crate) mod lf;
pub(crate) mod lf_image;
pub(crate) mod restoration;
pub(crate) mod transform;
