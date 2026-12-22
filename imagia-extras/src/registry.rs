use std::sync::{Arc, Once};

use imagia::{CustomContext, CustomDecoder, CustomInfo, FloatImage, Frame, Image, Result};

use crate::Format;

const NAME: &str = "imagia-extras";

/// The decoder of every format of the enabled features, as one imagia [`CustomDecoder`].
#[derive(Debug, Default, Clone, Copy)]
pub struct Extras;

impl CustomDecoder for Extras {
    fn name(&self) -> &str {
        NAME
    }

    fn decode(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Image>> {
        let format = known(bytes)?;
        Some(format.decode(bytes, context))
    }

    fn format_name(&self, bytes: &[u8]) -> Option<String> {
        known(bytes).map(|format| format.name().to_owned())
    }

    fn info(&self, bytes: &[u8]) -> Option<Result<CustomInfo>> {
        let format = known(bytes)?;
        let options = crate::default_options();
        if let Some(info) = format.info(bytes, &options) {
            return Some(info);
        }
        Some(format.decode(bytes, &options).map(|image| CustomInfo {
            width: image.width(),
            height: image.height(),
            bits: image.bits(),
            channels: image.channels(),
        }))
    }

    fn frame_count(&self, bytes: &[u8]) -> Option<Result<usize>> {
        let format = known(bytes)?;
        let options = crate::default_options();
        Some(match format.decode_frames(bytes, &options) {
            Some(frames) => frames.map(|frames| frames.len()),
            None => format.decode(bytes, &options).map(|_| 1),
        })
    }

    fn frames(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Vec<Frame>>> {
        known(bytes)?.decode_frames(bytes, context)
    }

    fn decode_float(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<FloatImage>> {
        known(bytes)?.decode_float(bytes, context)
    }
}

/// imagia asks custom decoders first, so the formats without a signature must not take over what imagia itself knows.
fn known(bytes: &[u8]) -> Option<Format> {
    if imagia::Format::detect(bytes).is_some() {
        return None;
    }
    Format::detect(bytes)
}

/// Registers [`Extras`] with imagia for the whole process, once, so `imagia::decode` reads the formats of the enabled features; after `imagia::unregister_decoder("imagia-extras")` register [`Extras`] again by hand.
pub fn register_all() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| imagia::register_decoder(Arc::new(Extras)));
}
