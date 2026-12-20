//! Animated WebP from frames the caller placed (offset, dispose and blend flags) instead of full canvas frames.

use super::webp::{argb_of, push_chunk, push_lossy_frame, riff};
use crate::{BlendMode, ColorType, DisposeMode, Error, PlacedFrame, Result, prelude::*};

const CODEC: &str = "webp";
const MAX_SIDE: u32 = 1 << 24;
const MAX_DELAY: u32 = 0xFF_FFFF;
const FLAG_DISPOSE_BACKGROUND: u8 = 0b01;
const FLAG_NO_BLEND: u8 = 0b10;
const VP8X_ALPHA: u8 = 0x10;
const VP8X_ANIMATION: u8 = 0x02;

pub(crate) fn encode(canvas: (u32, u32), frames: &[PlacedFrame], loops: u16, lossy: Option<u8>) -> Result<Vec<u8>> {
    let (cw, ch) = canvas;
    if cw == 0 || ch == 0 || cw > MAX_SIDE || ch > MAX_SIDE {
        return Err(Error::unsupported(CODEC, "canvas sides must be 1..=16777216"));
    }
    if frames.is_empty() {
        return Err(Error::unsupported(CODEC, "no frames"));
    }
    if lossy.is_some_and(|q| q > 100) {
        return Err(Error::unsupported(CODEC, "quality is 0 to 100"));
    }
    let mut any_alpha = false;
    let mut chunks = Vec::new();
    for frame in frames {
        let (fw, fh) = (frame.image.width(), frame.image.height());
        if fw == 0
            || fh == 0
            || u64::from(frame.x) + u64::from(fw) > u64::from(cw)
            || u64::from(frame.y) + u64::from(fh) > u64::from(ch)
        {
            return Err(Error::unsupported(CODEC, "a frame leaves the canvas"));
        }
        if frame.x % 2 != 0 || frame.y % 2 != 0 {
            return Err(Error::unsupported(CODEC, "frame offsets must be even"));
        }
        let (pixels, _) = argb_of(&frame.image.to_color(ColorType::Rgba))?;
        let frame_alpha = pixels.iter().any(|p| p >> 24 != 255);
        any_alpha |= frame_alpha || frame.blend == BlendMode::Over;
        let mut anmf = Vec::new();
        for v in [frame.x / 2, frame.y / 2, fw - 1, fh - 1] {
            anmf.extend_from_slice(&v.to_le_bytes()[..3]);
        }
        anmf.extend_from_slice(&frame.delay_ms.min(MAX_DELAY).to_le_bytes()[..3]);
        let mut flags = 0;
        if frame.dispose == DisposeMode::Background {
            flags |= FLAG_DISPOSE_BACKGROUND;
        }
        if frame.blend == BlendMode::Source {
            flags |= FLAG_NO_BLEND;
        }
        anmf.push(flags);
        match lossy {
            None => push_chunk(
                &mut anmf,
                *b"VP8L",
                &super::vp8l_enc::encode(fw as usize, fh as usize, &pixels, frame_alpha, 1, false),
            ),
            Some(quality) => push_lossy_frame(&mut anmf, &pixels, (fw as usize, fh as usize), frame_alpha, quality)?,
        }
        push_chunk(&mut chunks, *b"ANMF", &anmf);
    }
    let mut body = Vec::new();
    let mut vp8x = vec![VP8X_ANIMATION | if any_alpha { VP8X_ALPHA } else { 0 }, 0, 0, 0];
    vp8x.extend_from_slice(&(cw - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(ch - 1).to_le_bytes()[..3]);
    push_chunk(&mut body, *b"VP8X", &vp8x);
    let mut anim = vec![0u8; 4];
    anim.extend_from_slice(&loops.to_le_bytes());
    push_chunk(&mut body, *b"ANIM", &anim);
    body.extend_from_slice(&chunks);
    Ok(riff(&body))
}
