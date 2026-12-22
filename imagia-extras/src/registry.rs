use std::sync::{Arc, Once};

use imagia::{CustomContext, CustomDecoder, Image, Result};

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
        // imagia asks custom decoders first; the formats without a signature must not take over what it knows
        if imagia::Format::detect(bytes).is_some() {
            return None;
        }
        let format = Format::detect(bytes)?;
        Some(format.decode(bytes, context))
    }
}

/// Registers [`Extras`] with imagia for the whole process, once, so `imagia::decode` reads the formats of the enabled features; after `imagia::unregister_decoder("imagia-extras")` register [`Extras`] again by hand.
pub fn register_all() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| imagia::register_decoder(Arc::new(Extras)));
}
