//! WebP: own container parser, VP8L codec (`vp8l.rs`, `vp8l_enc.rs`) and the vendored VP8 decoder (`webp_lossy`); stills and animation (composed frames).

use alloc::sync::Arc;

use super::{
    DecodeOptions,
    webp_lossy::{ColorType as EncoderColor, UpsamplingMethod, Vp8Decoder, encoder::encode_frame_lossy},
};
use crate::{ColorType, Error, Image, Result, prelude::*};

const CODEC: &str = "webp";

type Chunks<'a> = Vec<([u8; 4], &'a [u8])>;

fn corrupt(message: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, message)
}

const KNOWN_CHUNKS: [&[u8; 4]; 6] = [b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANMF", b"ANIM"];

fn plausible_fourcc(tag: &[u8]) -> bool {
    tag.iter().all(|b| b.is_ascii_alphanumeric() || *b == b' ')
}

fn next_known_chunk(bytes: &[u8], from: usize) -> Option<usize> {
    (from..bytes.len().saturating_sub(7)).find(|&i| KNOWN_CHUNKS.iter().any(|k| bytes[i..].starts_with(*k)))
}

/// Chunks of a RIFF/WEBP file; the last one may be cut short, the image decoders then report the damage.
/// With `partial`, a chunk header that is no `FourCC` or a size that runs past the file is resynchronised at the next known chunk.
fn riff_chunks(bytes: &[u8], partial: bool) -> Result<Chunks<'_>> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WEBP") {
        return Err(corrupt("not a RIFF/WEBP file").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut chunks = Vec::new();
    let mut at = 12;
    while let Some(head) = bytes.get(at..at + 8) {
        if partial && !plausible_fourcc(&head[..4]) {
            match next_known_chunk(bytes, at + 1) {
                Some(next) => {
                    at = next;
                    continue;
                }
                None => break,
            }
        }
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let mut end = (at + 8).saturating_add(size).min(bytes.len());
        let data_chunk = matches!(&head[..4], b"VP8 " | b"VP8L" | b"ALPH" | b"ANMF");
        let overruns = (at + 8).saturating_add(size) > bytes.len();
        if partial
            && overruns
            && !data_chunk
            && let Some(next) = next_known_chunk(bytes, at + 8)
        {
            end = next;
            chunks.push(([head[0], head[1], head[2], head[3]], &bytes[at + 8..end]));
            at = next;
            continue;
        }
        chunks.push(([head[0], head[1], head[2], head[3]], &bytes[at + 8..end]));
        at = (at + 8).saturating_add(size).saturating_add(size & 1).min(bytes.len());
    }
    Ok(chunks)
}

fn u24(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], 0])
}

/// An RGBA picture decoded from one VP8 or VP8L bitstream; `rgba` holds packed RGB when `packed_rgb` is set (opaque stills only).
struct Bitstream {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    has_alpha: bool,
    packed_rgb: bool,
}

fn unfilter_alpha(rgba: &mut [u8], plane: &[u8], width: usize, filter: u8) {
    for (i, &residual) in plane.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let at = |rgba: &[u8], j: usize| rgba[j * 4 + 3];
        let predictor = if filter == 0 || i == 0 {
            0
        } else if filter == 1 {
            at(rgba, if x == 0 { i - width } else { i - 1 })
        } else if filter == 2 {
            at(rgba, if y == 0 { i - 1 } else { i - width })
        } else if x == 0 {
            at(rgba, i - width)
        } else if y == 0 {
            at(rgba, i - 1)
        } else {
            let (l, t, tl) = (at(rgba, i - 1), at(rgba, i - width), at(rgba, i - width - 1));
            (i16::from(l) + i16::from(t) - i16::from(tl)).clamp(0, 255) as u8
        };
        rgba[i * 4 + 3] = predictor.wrapping_add(residual);
    }
}

fn alpha_plane(chunk: &[u8], width: usize, height: usize, options: &DecodeOptions) -> Result<(Vec<u8>, u8)> {
    let (&info, data) = chunk.split_first().ok_or_else(|| corrupt("empty ALPH chunk"))?;
    let filter = (info >> 2) & 3;
    let plane = match info & 3 {
        0 => data
            .get(..width * height)
            .ok_or_else(|| corrupt("ALPH chunk too short").with_kind(crate::ErrorKind::Truncated))?
            .to_vec(),
        1 => super::vp8l::decode_alpha_plane(data, width, height, &options.limits)?,
        _ => return Err(corrupt("unknown ALPH compression")),
    };
    Ok((plane, filter))
}

/// The smallest [`crate::Scale`] divisor at which a lossy picture is decoded without the loop filter.
const UNFILTERED_MIN_FACTOR: u32 = 8;

fn decode_lossy(vp8: &[u8], alpha: Option<&[u8]>, options: &DecodeOptions, rgb_ok: bool) -> Result<Bitstream> {
    // the VP8 decoder allocates from the header sizes, so the limits must be applied before it runs
    let head = vp8
        .get(6..10)
        .ok_or_else(|| corrupt("short VP8 chunk").with_kind(crate::ErrorKind::Truncated))?;
    let (w, h) = (
        u32::from(u16::from_le_bytes([head[0], head[1]]) & 0x3FFF),
        u32::from(u16::from_le_bytes([head[2], head[3]]) & 0x3FFF),
    );
    options.limits.check(w, h, 4, 1)?;
    // the caller averages 8 x 8 blocks, so a 16 x 16 macroblock edge the loop filter would smooth spans 2 pixels
    let shrunk = options
        .scale
        .integer_factor()
        .is_some_and(|f| f >= UNFILTERED_MIN_FACTOR);
    let frame = Vp8Decoder::decode_frame_with(vp8, options.partial, !shrunk).map_err(corrupt)?;
    let (width, height) = (u32::from(frame.width), u32::from(frame.height));
    options.limits.check(width, height, 4, 1)?;
    if alpha.is_none() && rgb_ok {
        let mut rgb = vec![0; width as usize * height as usize * 3];
        frame.fill_rgb(&mut rgb, UpsamplingMethod::Bilinear);
        return Ok(Bitstream {
            width,
            height,
            rgba: rgb,
            has_alpha: false,
            packed_rgb: true,
        });
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    frame.fill_rgba(&mut rgba, UpsamplingMethod::Bilinear);
    for px in rgba.as_chunks_mut::<4>().0.iter_mut() {
        px[3] = 255;
    }
    if let Some(chunk) = alpha {
        match alpha_plane(chunk, width as usize, height as usize, options) {
            Ok((plane, filter)) => unfilter_alpha(&mut rgba, &plane, width as usize, filter),
            Err(_) if options.partial => {}
            Err(e) => return Err(e),
        }
    }
    Ok(Bitstream {
        width,
        height,
        rgba,
        has_alpha: alpha.is_some(),
        packed_rgb: false,
    })
}

fn decode_bitstream(
    kind: [u8; 4],
    chunk: &[u8],
    alpha: Option<&[u8]>,
    options: &DecodeOptions,
    rgb_ok: bool,
) -> Result<Bitstream> {
    if &kind == b"VP8L" {
        let image = super::vp8l::decode(chunk, &options.limits, options.partial, rgb_ok)?;
        Ok(Bitstream {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            has_alpha: image.has_alpha,
            packed_rgb: image.packed_rgb,
        })
    } else {
        decode_lossy(chunk, alpha, options, rgb_ok)
    }
}

fn into_image(width: u32, height: u32, rgba: Vec<u8>, has_alpha: bool) -> Result<Image> {
    if has_alpha {
        Image::from_u8(width, height, ColorType::Rgba, rgba)
    } else {
        let rgb = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        Image::from_u8(width, height, ColorType::Rgb, rgb)
    }
}

/// The still image of a non-animated file: a VP8L chunk, or a VP8 chunk with its ALPH chunk.
fn still_bitstream(chunks: &Chunks, options: &DecodeOptions, rgb_ok: bool) -> Result<Bitstream> {
    let find = |kind: &[u8; 4]| chunks.iter().find(|c| &c.0 == kind).map(|c| c.1);
    if let Some(lossless) = find(b"VP8L") {
        return decode_bitstream(*b"VP8L", lossless, None, options, rgb_ok);
    }
    let lossy = find(b"VP8 ").ok_or_else(|| corrupt("no image data"))?;
    decode_bitstream(*b"VP8 ", lossy, find(b"ALPH"), options, rgb_ok)
}

/// With `partial`, ANMF chunks make the file animated even when the VP8X header is missing or its animation flag is damaged.
fn animated(chunks: &Chunks, partial: bool) -> bool {
    let flagged = chunks
        .first()
        .is_some_and(|(kind, body)| kind == b"VP8X" && body.first().is_some_and(|f| f & 2 != 0));
    flagged || (partial && chunks.iter().any(|c| &c.0 == b"ANMF"))
}

/// Smallest canvas holding every frame rectangle of the ANMF headers.
/// Frames whose rectangle exceeds the limits are taken as damaged and ignored.
fn frame_bounds(bodies: &[&[u8]], options: &DecodeOptions) -> (usize, usize) {
    bodies.iter().filter(|b| b.len() >= 12).fold((1, 1), |(w, h), b| {
        let x = u24(b) as usize * 2 + u24(&b[6..]) as usize + 1;
        let y = u24(&b[3..]) as usize * 2 + u24(&b[9..]) as usize + 1;
        if options.limits.check(x as u32, y as u32, 4, 1).is_err() {
            return (w, h);
        }
        (w.max(x), h.max(y))
    })
}

/// Size and layout from the headers alone, the same as [`decode`] gives; `None` for irregular files, which the caller decodes instead.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    const VP8_START_CODE: [u8; 3] = [0x9D, 0x01, 0x2A];
    const VP8L_SIGNATURE: u8 = 0x2F;
    let chunks = riff_chunks(bytes, false).ok()?;
    if animated(&chunks, false) {
        let head = chunks.first().filter(|c| &c.0 == b"VP8X" && c.1.len() >= 10)?.1;
        chunks.iter().find(|c| &c.0 == b"ANMF")?;
        return Some(crate::Info {
            format: crate::Format::Webp,
            width: u24(&head[4..]) + 1,
            height: u24(&head[7..]) + 1,
            bits: 8,
            channels: if head[0] & 0x10 != 0 { 4 } else { 3 },
        });
    }
    let find = |kind: &[u8; 4]| chunks.iter().find(|c| &c.0 == kind).map(|c| c.1);
    let (width, height, bitstream_alpha) = if let Some(lossless) = find(b"VP8L") {
        let head = lossless.get(..5).filter(|head| head[0] == VP8L_SIGNATURE)?;
        let bits = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
        if bits >> 29 != 0 {
            return None;
        }
        ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1, bits >> 28 & 1 == 1)
    } else {
        let head = find(b"VP8 ")?.get(..10).filter(|head| head[3..6] == VP8_START_CODE)?;
        let side = |at: usize| u32::from(u16::from_le_bytes([head[at], head[at + 1]]) & 0x3FFF);
        (side(6), side(8), find(b"ALPH").is_some())
    };
    let extended_alpha = match chunks.first() {
        Some((kind, body)) if kind == b"VP8X" && body.len() >= 10 => Some(body[0] & 0x10 != 0),
        _ => None,
    };
    let alpha = extended_alpha.unwrap_or(bitstream_alpha);
    Some(crate::Info {
        format: crate::Format::Webp,
        width,
        height,
        bits: 8,
        channels: if alpha { 4 } else { 3 },
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let chunks = riff_chunks(bytes, options.partial)?;
    if animated(&chunks, options.partial) {
        return Frames::open_animated(bytes, &chunks, options)?
            .next_frame()?
            .map(|f| f.image)
            .ok_or_else(|| corrupt("no frames"));
    }
    let extended_alpha = match chunks.first() {
        Some((kind, body)) if kind == b"VP8X" && body.len() >= 10 => Some(body[0] & 0x10 != 0),
        _ => None,
    };
    let image = still_bitstream(&chunks, options, extended_alpha != Some(true))?;
    if image.packed_rgb {
        return Image::from_u8(image.width, image.height, ColorType::Rgb, image.rgba);
    }
    let has_alpha = extended_alpha.unwrap_or(image.has_alpha);
    into_image(image.width, image.height, image.rgba, has_alpha)
}

pub(super) fn argb_of(image: &Image) -> Result<(Vec<u32>, bool)> {
    let data = image
        .as_u8()
        .filter(|_| image.bits() == 8)
        .ok_or_else(|| Error::unsupported(CODEC, "WebP takes 8-bit images"))?;
    if image.width() > 1 << 14 || image.height() > 1 << 14 {
        return Err(Error::unsupported(CODEC, "VP8L is limited to 16384 pixels per side"));
    }
    let has_alpha = matches!(image.color(), ColorType::GrayAlpha | ColorType::Rgba);
    let argb = match image.color() {
        ColorType::Gray => data
            .iter()
            .map(|&g| 0xFF00_0000 | (u32::from(g) * 0x0001_0101))
            .collect(),
        ColorType::GrayAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| (u32::from(p[1]) << 24) | (u32::from(p[0]) * 0x0001_0101))
            .collect(),
        ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
            .collect(),
        ColorType::Rgba | ColorType::Cmyk => data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]) << 24 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
            .collect(),
    };
    Ok((argb, has_alpha))
}

pub(super) fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&kind);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() & 1 == 1 {
        out.push(0);
    }
}

pub(super) fn riff(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(body);
    out
}

pub(crate) fn encode(image: &Image, threads: usize, fast: bool) -> Result<Vec<u8>> {
    let (argb, has_alpha) = argb_of(image)?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let payload = if fast {
        super::vp8l_enc::encode_fast_owned(width, height, argb, has_alpha, threads)
    } else {
        super::vp8l_enc::encode(width, height, &argb, has_alpha, threads, false)
    };
    let mut body = Vec::with_capacity(payload.len() + 9);
    push_chunk(&mut body, *b"VP8L", &payload);
    Ok(riff(&body))
}

pub(crate) fn encode_lossy(image: &Image, quality: u8, threads: usize) -> Result<Vec<u8>> {
    let data = image
        .as_u8()
        .filter(|_| image.bits() == 8)
        .ok_or_else(|| Error::unsupported(CODEC, "WebP takes 8-bit images"))?;
    let (width, height) = (image.width(), image.height());
    if width > 1 << 14 || height > 1 << 14 {
        return Err(Error::unsupported(CODEC, "VP8 is limited to 16384 pixels per side"));
    }
    if quality > 100 {
        return Err(Error::unsupported(CODEC, "quality is 0 to 100"));
    }
    let (color, alpha) = match image.color() {
        ColorType::Gray => (EncoderColor::L8, None),
        ColorType::GrayAlpha => (
            EncoderColor::La8,
            Some(data.iter().skip(1).step_by(2).copied().collect::<Vec<_>>()),
        ),
        ColorType::Rgb => (EncoderColor::Rgb8, None),
        ColorType::Rgba | ColorType::Cmyk => (
            EncoderColor::Rgba8,
            Some(data.iter().skip(3).step_by(4).copied().collect()),
        ),
    };
    let mut frame = Vec::new();
    encode_frame_lossy(&mut frame, data, width, height, color, quality)
        .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))?;
    let mut body = Vec::new();
    match alpha.filter(|a| a.iter().any(|&v| v != 255)) {
        None => push_chunk(&mut body, *b"VP8 ", &frame),
        Some(alpha) => {
            let mut vp8x = vec![0x10, 0, 0, 0];
            vp8x.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
            vp8x.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
            push_chunk(&mut body, *b"VP8X", &vp8x);
            let compressed = super::vp8l_enc::encode_alpha_plane(width as usize, height as usize, &alpha, threads);
            let mut alph = vec![1u8];
            alph.extend_from_slice(&compressed);
            push_chunk(&mut body, *b"ALPH", &alph);
            push_chunk(&mut body, *b"VP8 ", &frame);
        }
    }
    Ok(riff(&body))
}

type Rect4 = (usize, usize, usize, usize);

fn baseline_canvas(previous: &[u32], width: usize, disposed: Option<Rect4>) -> alloc::borrow::Cow<'_, [u32]> {
    let Some((x0, y0, x1, y1)) = disposed else {
        return alloc::borrow::Cow::Borrowed(previous);
    };
    let mut cleared = previous.to_vec();
    for y in y0..y1 {
        cleared[y * width + x0..y * width + x1].fill(0);
    }
    alloc::borrow::Cow::Owned(cleared)
}

fn changed_rect(width: usize, height: usize, before: &[u32], canvas: &[u32]) -> Rect4 {
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if before[y * width + x] != canvas[y * width + x] {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 == 0 {
        (x0, y0, x1, y1) = (0, 0, 1, 1);
    }
    (x0 & !1, y0 & !1, x1, y1)
}

fn plan_rects(canvases: &[Vec<u32>], width: usize, height: usize) -> (Vec<Rect4>, Vec<bool>) {
    let area = |r: Rect4| (r.2 - r.0) * (r.3 - r.1);
    let mut rects = vec![(0, 0, width, height)];
    let mut disposes = vec![false; canvases.len()];
    for n in 1..canvases.len() {
        let plain = changed_rect(width, height, &canvases[n - 1], &canvases[n]);
        let cleared = baseline_canvas(&canvases[n - 1], width, Some(rects[n - 1]));
        let after_dispose = changed_rect(width, height, &cleared, &canvases[n]);
        if area(after_dispose) < area(plain) {
            disposes[n - 1] = true;
            rects.push(after_dispose);
        } else {
            rects.push(plain);
        }
    }
    (rects, disposes)
}

pub(super) fn push_lossy_frame(
    anmf: &mut Vec<u8>,
    pixels: &[u32],
    (fw, fh): (usize, usize),
    frame_alpha: bool,
    quality: u8,
) -> Result<()> {
    if fw > 1 << 14 || fh > 1 << 14 {
        return Err(Error::unsupported(CODEC, "VP8 is limited to 16384 pixels per side"));
    }
    let rgba: Vec<u8> = pixels
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8])
        .collect();
    let mut vp8 = Vec::new();
    encode_frame_lossy(&mut vp8, &rgba, fw as u32, fh as u32, EncoderColor::Rgba8, quality)
        .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))?;
    if frame_alpha {
        let alpha: Vec<u8> = pixels.iter().map(|p| (p >> 24) as u8).collect();
        let mut alph = vec![1u8];
        alph.extend_from_slice(&super::vp8l_enc::encode_alpha_plane(fw, fh, &alpha, 1));
        push_chunk(anmf, *b"ALPH", &alph);
    }
    push_chunk(anmf, *b"VP8 ", &vp8);
    Ok(())
}

/// Animated WebP: VP8X, ANIM and one ANMF per frame holding only the changed rectangle (even offsets, the previous frame is disposed to transparent when that shrinks the rectangle). Lossless frames use blending with the unchanged pixels transparent when that is smaller and no changed pixel is translucent.
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16, lossy: Option<u8>) -> Result<Vec<u8>> {
    if lossy.is_some_and(|q| q > 100) {
        return Err(Error::unsupported(CODEC, "quality is 0 to 100"));
    }
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let (w, h) = (first.image.width() as usize, first.image.height() as usize);
    let mut canvases = Vec::with_capacity(frames.len());
    for f in frames {
        if (f.image.width() as usize, f.image.height() as usize) != (w, h) {
            return Err(Error::unsupported(CODEC, "all frames need the same size"));
        }
        canvases.push(argb_of(&f.image.to_color(ColorType::Rgba))?.0);
    }
    let any_alpha = canvases.iter().flatten().any(|p| p >> 24 != 255);
    let mut body = Vec::new();
    let mut vp8x = vec![if any_alpha { 0x12 } else { 0x02 }, 0, 0, 0];
    vp8x.extend_from_slice(&(w as u32 - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(h as u32 - 1).to_le_bytes()[..3]);
    push_chunk(&mut body, *b"VP8X", &vp8x);
    let mut anim = vec![0u8; 4];
    anim.extend_from_slice(&loops.to_le_bytes());
    push_chunk(&mut body, *b"ANIM", &anim);
    let (rects, disposes) = plan_rects(&canvases, w, h);
    let mut blended = false;
    for (n, frame) in frames.iter().enumerate() {
        let canvas = &canvases[n];
        let (x0, y0, x1, y1) = rects[n];
        let baseline = (n > 0 && lossy.is_none())
            .then(|| baseline_canvas(&canvases[n - 1], w, disposes[n - 1].then_some(rects[n - 1])));
        let (fw, fh) = (x1 - x0, y1 - y0);
        let mut pixels = Vec::with_capacity(fw * fh);
        for y in y0..y1 {
            pixels.extend_from_slice(&canvas[y * w + x0..y * w + x1]);
        }
        let frame_alpha = pixels.iter().any(|p| p >> 24 != 255);
        let mut anmf = Vec::with_capacity(fw * fh / 4 + 32);
        for v in [x0 / 2, y0 / 2, fw - 1, fh - 1] {
            anmf.extend_from_slice(&(v as u32).to_le_bytes()[..3]);
        }
        anmf.extend_from_slice(&frame.delay_ms.min(0xFF_FFFF).to_le_bytes()[..3]);
        let flags_at = anmf.len();
        anmf.push(0b10 | u8::from(disposes[n]));
        match lossy {
            None => {
                let mut best = super::vp8l_enc::encode(fw, fh, &pixels, frame_alpha, 1, false);
                if let Some(previous) = &baseline {
                    let mut over = pixels.clone();
                    let mut valid = true;
                    for y in 0..fh {
                        for x in 0..fw {
                            let i = (y0 + y) * w + x0 + x;
                            if previous[i] == canvas[i] {
                                over[y * fw + x] = 0;
                            } else if canvas[i] >> 24 != 255 {
                                valid = false;
                            }
                        }
                    }
                    if valid {
                        let candidate = super::vp8l_enc::encode(fw, fh, &over, true, 1, false);
                        if candidate.len() < best.len() {
                            best = candidate;
                            anmf[flags_at] &= !0b10;
                            blended = true;
                        }
                    }
                }
                push_chunk(&mut anmf, *b"VP8L", &best);
            }
            Some(quality) => push_lossy_frame(&mut anmf, &pixels, (fw, fh), frame_alpha, quality)?,
        }
        push_chunk(&mut body, *b"ANMF", &anmf);
    }
    if blended {
        body[8] |= 0x10;
    }
    Ok(riff(&body))
}

/// All frames of a WebP; see [`Frames`].
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let mut frames = Frames::open(bytes, options)?;
    let mut out = Vec::new();
    loop {
        match frames.next_frame() {
            Ok(Some(frame)) => {
                out.push(frame);
                crate::animation::check_total(out.len(), frames.frame_bytes(), options)?;
            }
            Ok(None) => return Ok(out),
            Err(_) if options.partial && frames.skippable() => {}
            Err(_) if options.partial && !out.is_empty() => return Ok(out),
            Err(e) => return Err(e),
        }
    }
}

struct Rect {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

fn blend_channel(src: u32, src_a: u32, dst: u32, dst_a: u32, scale: u32) -> u8 {
    ((src * src_a + dst * dst_a).wrapping_mul(scale) >> 24) as u8
}

fn div_by_255(v: u32) -> u32 {
    (((v + 0x80) >> 8) + v + 0x80) >> 8
}

fn blend_pixel(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let src_a = u32::from(src[3]);
    if src_a == 255 {
        return src;
    }
    if src_a == 0 {
        return dst;
    }
    let dst_factor = div_by_255(u32::from(dst[3]) * (255 - src_a));
    let blend_a = src_a + dst_factor;
    let scale = (1u32 << 24) / blend_a + 1;
    let channel = |i: usize| blend_channel(u32::from(src[i]), src_a, u32::from(dst[i]), dst_factor, scale);
    [channel(0), channel(1), channel(2), blend_a as u8]
}

/// Frames of an animated WebP composed one per call; a non-animated file gives its still picture.
pub(crate) struct Frames {
    bytes: Arc<[u8]>,
    bodies: alloc::vec::IntoIter<(usize, usize)>,
    options: DecodeOptions,
    width: usize,
    height: usize,
    has_alpha: bool,
    canvas: Vec<u8>,
    previous: Option<Rect>,
    dispose_previous: bool,
    still: Option<crate::Frame>,
    produced: usize,
    done: bool,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let chunks = riff_chunks(bytes, options.partial)?;
        if !animated(&chunks, options.partial) {
            let image = decode(bytes, options)?;
            let mut frames = Self::empty(bytes, options, 0, 0, false);
            frames.still = Some(crate::Frame { image, delay_ms: 0 });
            return Ok(frames);
        }
        Self::open_animated(bytes, &chunks, options)
    }

    fn empty(bytes: &[u8], options: &DecodeOptions, width: usize, height: usize, has_alpha: bool) -> Self {
        Self {
            bytes: Arc::from(bytes),
            bodies: Vec::new().into_iter(),
            options: *options,
            width,
            height,
            has_alpha,
            canvas: Vec::new(),
            previous: None,
            dispose_previous: false,
            still: None,
            produced: 0,
            done: false,
        }
    }

    fn open_animated(bytes: &[u8], chunks: &Chunks, options: &DecodeOptions) -> Result<Self> {
        let head = chunks
            .first()
            .filter(|c| &c.0 == b"VP8X")
            .map(|c| c.1)
            .unwrap_or_default();
        let anmf: Vec<&[u8]> = chunks.iter().filter(|c| &c.0 == b"ANMF").map(|c| c.1).collect();
        if anmf.is_empty() {
            return Err(corrupt("no frames"));
        }
        let has_alpha_chunk = anmf.iter().any(|b| {
            b.get(16..)
                .is_some_and(|inner| riff_sub_chunks(inner).iter().any(|c| &c.0 == b"ALPH"))
        });
        let (mut has_alpha, mut width, mut height) = (has_alpha_chunk, 0, 0);
        if head.len() >= 10 {
            has_alpha = head[0] & 0x10 != 0;
            (width, height) = (u24(&head[4..]) as usize + 1, u24(&head[7..]) as usize + 1);
        } else if !options.partial {
            return Err(corrupt("short VP8X chunk").with_kind(crate::ErrorKind::Truncated));
        }
        if options.partial {
            let (bound_w, bound_h) = frame_bounds(&anmf, options);
            width = width.max(bound_w);
            height = height.max(bound_h);
        }
        options.limits.check(width as u32, height as u32, 4, 1)?;
        let base = bytes.as_ptr() as usize;
        let mut bodies = Vec::with_capacity(anmf.len());
        for c in &anmf {
            let start = c.as_ptr() as usize - base;
            bodies.push((start, start + c.len()));
        }
        let mut frames = Self::empty(bytes, options, width, height, has_alpha);
        frames.canvas = vec![0u8; width * height * 4];
        frames.bodies = bodies.into_iter();
        Ok(frames)
    }

    fn skippable(&self) -> bool {
        self.bodies.len() > 0
    }

    fn frame_bytes(&self) -> u64 {
        (self.width * self.height * 4) as u64
    }

    fn next_frame(&mut self) -> Result<Option<crate::Frame>> {
        if let Some(frame) = self.still.take() {
            return Ok(Some(frame));
        }
        let Some((start, end)) = self.bodies.next() else {
            return Ok(None);
        };
        let bytes = Arc::clone(&self.bytes);
        let body = &bytes[start..end];
        if body.len() < 24 {
            return Err(corrupt("short ANMF chunk").with_kind(crate::ErrorKind::Truncated));
        }
        let (width, height) = (self.width, self.height);
        let mut rect = Rect {
            x: u24(body) as usize * 2,
            y: u24(&body[3..]) as usize * 2,
            width: u24(&body[6..]) as usize + 1,
            height: u24(&body[9..]) as usize + 1,
        };
        if !self.options.partial && (rect.x + rect.width > width || rect.y + rect.height > height) {
            return Err(corrupt("frame outside the canvas"));
        }
        let delay_ms = u24(&body[12..]);
        let flags = body[15];
        let blend = flags & 2 == 0;
        let dispose = flags & 1 != 0;
        let inner = riff_sub_chunks(&body[16..]);
        let find = |kind: &[u8; 4]| inner.iter().find(|c| &c.0 == kind).map(|c| c.1);
        let options = self.options;
        let frame = match (find(b"VP8L"), find(b"VP8 ")) {
            (Some(lossless), _) => decode_bitstream(*b"VP8L", lossless, None, &options, false)?,
            (None, Some(lossy)) => decode_bitstream(*b"VP8 ", lossy, find(b"ALPH"), &options, false)?,
            _ => return Err(corrupt("frame without image data")),
        };
        if self.options.partial {
            rect.width = frame.width as usize;
            rect.height = frame.height as usize;
        }
        if rect.x + rect.width > width || rect.y + rect.height > height {
            return Err(corrupt("frame outside the canvas"));
        }
        if frame.width as usize != rect.width || frame.height as usize != rect.height {
            return Err(corrupt("frame size differs from its header").with_kind(crate::ErrorKind::BadHeader));
        }
        let canvas = &mut self.canvas;
        if self.dispose_previous
            && let Some(p) = &self.previous
        {
            for y in p.y..p.y + p.height {
                canvas[(y * width + p.x) * 4..(y * width + p.x + p.width) * 4].fill(0);
            }
        }
        for y in 0..rect.height {
            for x in 0..rect.width {
                let src = &frame.rgba[(y * rect.width + x) * 4..][..4];
                let at = ((rect.y + y) * width + rect.x + x) * 4;
                let src = [src[0], src[1], src[2], src[3]];
                let out = if blend && frame.has_alpha {
                    blend_pixel(src, [canvas[at], canvas[at + 1], canvas[at + 2], canvas[at + 3]])
                } else {
                    src
                };
                canvas[at..at + 4].copy_from_slice(&out);
            }
        }
        self.previous = Some(rect);
        self.dispose_previous = dispose;
        self.produced += 1;
        Ok(Some(crate::Frame {
            image: into_image(width as u32, height as u32, self.canvas.clone(), self.has_alpha)?,
            delay_ms,
        }))
    }
}

impl Iterator for Frames {
    type Item = Result<crate::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match crate::error::guard(CODEC, || self.next_frame()) {
            Ok(Some(frame)) => Some(Ok(frame)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(e) => {
                self.done = true;
                (self.produced == 0).then_some(Err(e))
            }
        }
    }
}

fn riff_sub_chunks(mut bytes: &[u8]) -> Chunks<'_> {
    let mut chunks = Vec::new();
    while let Some(head) = bytes.get(..8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = &bytes[8..];
        chunks.push(([head[0], head[1], head[2], head[3]], &body[..size.min(body.len())]));
        bytes = body
            .get(size..)
            .and_then(|rest| rest.get(size & 1..))
            .unwrap_or_default();
    }
    chunks
}
