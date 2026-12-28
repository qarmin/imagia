//! Samples of a modular channel in raster order with the properties the nodes of an MA tree test.

use super::modular::Channel;
use crate::codecs::jxl_dec::modular::predictor::{
    Neighbours, Weighted, WpHeader, WpPrediction, neighbours, previous_channel_property,
};

/// The channel index.
pub(crate) const PROPERTY_CHANNEL: u32 = 0;
const PROPERTY_ROW: u32 = 2;
const PROPERTY_COLUMN: u32 = 3;
/// The largest recent error of the weighted predictor.
pub(crate) const PROPERTY_MAX_ERROR: u32 = 15;
const FIRST_CHANNEL_PROPERTY: u32 = 16;

/// A sample in raster order with what the decoder knows before it.
pub(crate) struct Sample<'a> {
    pub value: i32,
    pub around: Neighbours,
    pub weighted: Option<WpPrediction>,
    channel: usize,
    x: usize,
    y: usize,
    width: usize,
    gradient_before: i32,
    previous: Option<&'a [i32]>,
}

impl Sample<'_> {
    pub(crate) fn property(&self, number: u32) -> i32 {
        match number {
            PROPERTY_CHANNEL => self.channel as i32,
            PROPERTY_ROW => self.y as i32,
            PROPERTY_COLUMN => self.x as i32,
            PROPERTY_MAX_ERROR => self.weighted.as_ref().map_or(0, WpPrediction::max_error),
            FIRST_CHANNEL_PROPERTY.. => self.previous.map_or(0, |previous| {
                previous_channel_property(previous, self.width, self.x, self.y, number - FIRST_CHANNEL_PROPERTY)
            }),
            _ => self.around.property(number, self.gradient_before),
        }
    }
}

/// The samples of one of the channels of a stream; `weighted` runs the weighted predictor along.
pub(crate) struct Walk<'a> {
    channel: &'a Channel<'a>,
    index: usize,
    previous: Option<&'a [i32]>,
    weighted: bool,
}

impl<'a> Walk<'a> {
    pub(crate) fn new(channels: &'a [Channel], index: usize, weighted: bool) -> Self {
        let channel = &channels[index];
        let alike = |c: &&Channel| !c.meta && c.width == channel.width && c.height == channel.height;
        Self {
            channel,
            index,
            previous: channels[..index].iter().rev().find(alike).map(|c| c.data),
            weighted,
        }
    }

    pub(crate) fn run(&self, mut visit: impl FnMut(&Sample)) {
        let Channel {
            width, height, data, ..
        } = *self.channel;
        let mut state = self.weighted.then(|| Weighted::new(width, WpHeader::default_params()));
        for y in 0..height {
            let mut gradient_before = 0;
            for x in 0..width {
                let around = neighbours(data, width, x, y);
                let sample = Sample {
                    value: data[y * width + x],
                    weighted: state.as_ref().map(|s| s.predict_at(&around)),
                    around,
                    channel: self.index,
                    x,
                    y,
                    width,
                    gradient_before,
                    previous: self.previous,
                };
                visit(&sample);
                if let (Some(state), Some(prediction)) = (state.as_mut(), sample.weighted.as_ref()) {
                    state.record(prediction, sample.value);
                }
                gradient_before = sample.around.unclamped_gradient();
            }
        }
    }
}
