#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::sync::Arc;

use imagia::{Decode, Image, Result};
use imagia_extras::Extras;

pub fn try_decode(bytes: &[u8]) -> Result<Image> {
    Decode::new(bytes).decoder(Arc::new(Extras)).run()
}

pub fn decode(bytes: &[u8]) -> Image {
    try_decode(bytes).unwrap()
}
pub mod legacy;
