//! Writes an ICC profile into the header of a codestream: the profile is stored as a stream of header residuals and one literal data command (no tag table or predictor commands), prefix coded with the 41 contexts of the format.

use super::{bits::BitSink, entropy::Coder};
use crate::{
    Error, Result,
    codecs::jxl_dec::{
        bitreader::BitReader,
        headers::{ImageHeader, colour_space},
        icc::{context, predict_header},
    },
    prelude::*,
};

const CODEC: &str = "jxl";
const SIGNATURE: [u8; 2] = [0xFF, 0x0A];
const HEADER_SIZE: usize = 128;
const CONTEXTS: usize = 41;
const COMMAND_LITERAL: u8 = 1;
const GRAY: u64 = 1;
const RGB: u64 = 0;

fn varint(out: &mut Vec<u8>, mut value: usize) {
    while value >= 0x80 {
        out.push(value as u8 & 0x7F | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// The predictor stream of the specification for `profile`: sizes, commands, header residuals and the literal rest.
fn predictor_stream(profile: &[u8]) -> Vec<u8> {
    let size = profile.len();
    let mut commands = vec![0, COMMAND_LITERAL];
    varint(&mut commands, size - HEADER_SIZE);
    let mut stream = Vec::with_capacity(size + 16);
    varint(&mut stream, size);
    varint(&mut stream, commands.len());
    stream.extend_from_slice(&commands);
    stream.extend((0..HEADER_SIZE).map(|i| profile[i].wrapping_sub(predict_header(i, size as u32, profile))));
    stream.extend_from_slice(&profile[HEADER_SIZE..]);
    stream
}

fn write_stream(out: &mut BitSink, stream: &[u8]) {
    let (mut b1, mut b2) = (0u8, 0u8);
    let mut tokens = Vec::with_capacity(stream.len());
    for (idx, &byte) in stream.iter().enumerate() {
        tokens.push((context(idx, b1, b2) as u32, u32::from(byte)));
        (b2, b1) = (b1, byte);
    }
    out.u64_value(stream.len() as u64);
    let mut coder = Coder::build(CONTEXTS, [&tokens[..]]);
    coder.write_header(out);
    for &(ctx, value) in &tokens {
        coder.put(out, ctx, value);
    }
}

/// The codestream with `profile` embedded; the codestream must not have a profile already.
pub(crate) fn embed(codestream: &[u8], profile: &[u8]) -> Result<Vec<u8>> {
    if profile.len() <= HEADER_SIZE {
        return Err(Error::unsupported(CODEC, "ICC profile shorter than its header"));
    }
    let body = codestream
        .strip_prefix(&SIGNATURE)
        .ok_or_else(|| Error::corrupt(CODEC, "missing codestream signature").with_kind(crate::ErrorKind::BadHeader))?;
    let mut reader = BitReader::new(body);
    let header = ImageHeader::parse(&mut reader)?;
    let header_end = reader.bit_position();
    reader.zero_pad_to_byte()?;
    let span = header.metadata.colour_span.clone();
    let mut out = BitSink::new();
    out.copy_bits(body, 0..span.start);
    out.flag(false);
    out.flag(true);
    let gray = header.metadata.colour.colour_space == colour_space::GRAY;
    out.put(2, if gray { GRAY } else { RGB });
    out.copy_bits(body, span.end..header_end);
    write_stream(&mut out, &predictor_stream(profile));
    let mut bytes = SIGNATURE.to_vec();
    bytes.extend_from_slice(&out.finish());
    bytes.extend_from_slice(reader.remaining_bytes());
    Ok(bytes)
}
