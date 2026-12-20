//! GIF frames written as given by the caller: own rectangle, local palette, disposal 1 or 2, transparency index.

use super::{
    gif::{lzw_encode, write_ext_blocks},
    quantize::{NearestSearch, median_cut},
};
use crate::{BlendMode, ColorType, DisposeMode, Error, PlacedFrame, Result, collections::HashMap, prelude::*};

const CODEC: &str = "gif";
const ALPHA_THRESHOLD: u8 = 128;
const MAX_SIDE: u32 = 65535;
const MAX_COLOURS: usize = 256;
const DISPOSE_NONE: u8 = 1;
const DISPOSE_BACKGROUND: u8 = 2;

pub(super) fn encode(canvas: (u32, u32), frames: &[PlacedFrame], loops: u16) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(Error::unsupported(CODEC, "no frames"));
    }
    if canvas.0 == 0 || canvas.1 == 0 || canvas.0 > MAX_SIDE || canvas.1 > MAX_SIDE {
        return Err(Error::unsupported(CODEC, "sides must be 1..=65535"));
    }
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&(canvas.0 as u16).to_le_bytes());
    out.extend_from_slice(&(canvas.1 as u16).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    if frames.len() > 1 {
        out.extend_from_slice(&[0x21, 0xFF, 11]);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.extend_from_slice(&[3, 1]);
        out.extend_from_slice(&loops.to_le_bytes());
        out.push(0);
    }
    for frame in frames {
        write_frame(&mut out, canvas, frame)?;
    }
    out.push(0x3B);
    Ok(out)
}

fn write_frame(out: &mut Vec<u8>, canvas: (u32, u32), frame: &PlacedFrame) -> Result<()> {
    let (w, h) = (frame.image.width(), frame.image.height());
    let fits = |offset: u32, size: u32, limit: u32| offset.checked_add(size).is_some_and(|end| end <= limit);
    if w == 0 || h == 0 || !fits(frame.x, w, canvas.0) || !fits(frame.y, h, canvas.1) {
        return Err(Error::unsupported(CODEC, "a frame does not fit the canvas"));
    }
    if frame.image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples"));
    }
    let rgba = frame.image.to_color(ColorType::Rgba);
    let samples = rgba
        .as_u8()
        .ok_or_else(|| Error::unsupported(CODEC, "needs 8-bit samples"))?;
    let pixels: Vec<[u8; 4]> = samples.as_chunks::<4>().0.to_vec();
    let is_clear = |p: &[u8; 4]| p[3] < ALPHA_THRESHOLD;
    let has_clear = pixels.iter().any(is_clear);
    if has_clear && frame.blend == BlendMode::Source {
        return Err(Error::unsupported(
            CODEC,
            "GIF cannot replace pixels with transparent ones (BlendMode::Source)",
        ));
    }
    let mut counts: HashMap<[u8; 3], u32> = HashMap::new();
    for p in pixels.iter().filter(|p| !is_clear(p)) {
        *counts.entry([p[0], p[1], p[2]]).or_default() += 1;
    }
    let reserved = usize::from(has_clear);
    let mut palette: Vec<[u8; 3]> = if counts.len() + reserved <= MAX_COLOURS {
        let mut v: Vec<_> = counts.keys().copied().collect();
        v.sort_unstable();
        v
    } else {
        median_cut(&counts, MAX_COLOURS - reserved)
    };
    let exact: HashMap<[u8; 3], u8> = palette.iter().enumerate().map(|(i, &c)| (c, i as u8)).collect();
    let search = NearestSearch::new(&palette);
    let transparent = has_clear.then(|| {
        palette.push([0; 3]);
        (palette.len() - 1) as u8
    });
    let mut cache: HashMap<[u8; 3], u8> = HashMap::new();
    let indices: Vec<u8> = pixels
        .iter()
        .map(|p| {
            if is_clear(p) {
                return transparent.unwrap_or(0);
            }
            let c = [p[0], p[1], p[2]];
            *cache
                .entry(c)
                .or_insert_with(|| exact.get(&c).copied().unwrap_or_else(|| search.find(c)))
        })
        .collect();
    let size_bits = (palette.len().max(2) - 1).ilog2() as u8 + 1;
    palette.resize(1 << size_bits, [0; 3]);
    let min_code = size_bits.max(2);
    let disposal = match frame.dispose {
        DisposeMode::None => DISPOSE_NONE,
        DisposeMode::Background => DISPOSE_BACKGROUND,
    };
    let delay = (frame.delay_ms.saturating_add(5) / 10).min(65535) as u16;
    out.extend_from_slice(&[0x21, 0xF9, 4, (disposal << 2) | u8::from(transparent.is_some())]);
    out.extend_from_slice(&delay.to_le_bytes());
    out.extend_from_slice(&[transparent.unwrap_or(0), 0]);
    out.push(0x2C);
    for v in [frame.x, frame.y, w, h] {
        out.extend_from_slice(&(v as u16).to_le_bytes());
    }
    out.push(0x80 | (size_bits - 1));
    out.extend(palette.iter().flatten());
    out.push(min_code);
    write_ext_blocks(out, &lzw_encode(&indices, min_code));
    out.push(0);
    Ok(())
}
