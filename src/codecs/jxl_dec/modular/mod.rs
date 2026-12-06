//! Modular mode: MA trees, predictors and channel decoding. Transforms (RCT, palette, squeeze), stream decoding and the global/group split are in `image.rs`; the frame level wiring (channel list of a frame, stream indices) follows.

pub(crate) mod image;
pub(crate) mod ma;
pub(crate) mod predictor;
pub(crate) mod transform;
