//! ISO base media box writers shared by the HEIF and AVIF encoders.

use crate::prelude::*;
pub(crate) fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

pub(crate) fn full_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut versioned = vec![0, 0, 0, 0];
    versioned.extend_from_slice(body);
    boxed(kind, &versioned)
}

pub(crate) fn ispe(width: u32, height: u32) -> Vec<u8> {
    let mut body = width.to_be_bytes().to_vec();
    body.extend_from_slice(&height.to_be_bytes());
    full_box(*b"ispe", &body)
}
