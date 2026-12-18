//! A decoder of the caller's own: the toy format `TINY` (magic, width and height as little-endian `u16`, one byte per
//! gray pixel) is registered for the whole process, and another decoder is given to a single call.
//!
//! A decoder gets every input that imagia is asked to decode and answers with `None` to ignore it. `Some(Ok(image))`
//! takes the picture, `Some(Err(error))` claims it and fails, so a damaged file of the own format is reported instead of
//! being passed on as unknown data.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::sync::Arc;

use imagia::{
    ColorType, CustomContext, CustomDecoder, Decode, Error, ErrorKind, Image, Result, register_decoder,
    unregister_decoder,
};

const MAGIC: &[u8] = b"TINY";
const HEADER_LEN: usize = 8;

struct TinyDecoder;

impl CustomDecoder for TinyDecoder {
    fn name(&self) -> &'static str {
        "tiny"
    }

    fn decode(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Image>> {
        let rest = bytes.strip_prefix(MAGIC)?;
        Some(decode_tiny(rest, context))
    }
}

fn decode_tiny(rest: &[u8], context: &CustomContext) -> Result<Image> {
    let corrupt = |message: &str| Error::Corrupt {
        codec: "tiny",
        message: message.into(),
        kind: ErrorKind::Corrupt,
    };
    let header = rest
        .get(..HEADER_LEN - MAGIC.len())
        .ok_or_else(|| corrupt("truncated header"))?;
    let width = u32::from(u16::from_le_bytes([header[0], header[1]]));
    let height = u32::from(u16::from_le_bytes([header[2], header[3]]));
    context.limits.check(width, height, 1, 1)?;
    let pixels = &rest[header.len()..];
    if pixels.len() != (width * height) as usize {
        return Err(corrupt("pixel data does not match the size"));
    }
    Image::from_u8(width, height, ColorType::Gray, pixels.to_vec())
}

fn tiny_file(width: u16, height: u16, pixels: &[u8]) -> Vec<u8> {
    let mut file = MAGIC.to_vec();
    file.extend_from_slice(&width.to_le_bytes());
    file.extend_from_slice(&height.to_le_bytes());
    file.extend_from_slice(pixels);
    file
}

fn main() {
    let file = tiny_file(2, 2, &[0, 85, 170, 255]);

    // unknown to imagia until a decoder is registered
    imagia::decode(&file).unwrap_err();
    register_decoder(Arc::new(TinyDecoder));
    let image = imagia::decode(&file).unwrap();
    println!(
        "{}x{} {:?} {:?}",
        image.width(),
        image.height(),
        image.color(),
        image.pixels()
    );

    // a decoder that does not recognise the bytes is skipped, so the built-in formats keep working
    assert!(matches!(Decode::new(b"\x89PNG\r\n\x1a\n").run(), Err(e) if !matches!(e, Error::UnknownFormat)));

    // a damaged file of the own format fails with the decoder's error
    let damaged = tiny_file(2, 2, &[0, 85]);
    println!("{}", imagia::decode(&damaged).unwrap_err());

    // `Decode::format` skips custom decoders, `Decode::decoder` adds one for this call only
    assert!(unregister_decoder("tiny"));
    imagia::decode(&file).unwrap_err();
    let image = Decode::new(&file).decoder(Arc::new(TinyDecoder)).run().unwrap();
    println!("per call: {}x{}", image.width(), image.height());
}
