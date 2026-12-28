//! Replacement of av-scenechange: a still picture has one key frame and an animation needs no more, so no scene cut is ever reported and no intra costs are cached.

use crate::rav1e::frame::Frame;
use crate::rav1e::util::Pixel;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;

pub(crate) struct SceneChangeDetector<T: Pixel> {
  pub intra_costs: Option<BTreeMap<usize, Box<[u32]>>>,
  _pixel: PhantomData<T>,
}

impl<T: Pixel> SceneChangeDetector<T> {
  pub(crate) fn new() -> Self {
    Self { intra_costs: None, _pixel: PhantomData }
  }

  pub(crate) fn analyze_next_frame(
    &mut self, _lookahead_frames: &[&Arc<Frame<T>>], _input_frameno: usize,
    _previous_keyframe: usize,
  ) -> bool {
    false
  }
}
