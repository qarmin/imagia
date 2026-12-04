//! Softimage PIC (magic `53 80 F6 34`, big-endian): an 88-byte preamble (magic, version, 80-byte comment), `PICT`, size, aspect
//! ratio, fields, then channel packets (8 bits per channel, uncompressed, pure RLE or mixed RLE) repeated for every row.
//! 8-bit RGB with an optional alpha channel.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "softimage";
const MAGIC: [u8; 4] = [0x53, 0x80, 0xF6, 0x34];
const PICT_AT: usize = 88;
const HEADER: usize = 104;
const MAX_PACKETS: usize = 10;
const CHANNEL_MASKS: [u8; 4] = [0x80, 0x40, 0x20, 0x10];
const KIND_UNCOMPRESSED: u8 = 0;
const KIND_PURE_RLE: u8 = 1;
const KIND_MIXED_RLE: u8 = 2;

pub(crate) fn is_softimage(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER && bytes[..4] == MAGIC && &bytes[PICT_AT..PICT_AT + 4] == b"PICT"
}

struct Packet {
    kind: u8,
    mask: u8,
}

impl Packet {
    fn pixel_len(&self) -> usize {
        (self.mask & 0xF0).count_ones() as usize
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<usize> {
        let b = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([b[0], b[1]])))
    }
}

fn store(row: &mut [u8], channels: usize, x: usize, mask: u8, value: &[u8]) {
    let slots = CHANNEL_MASKS
        .iter()
        .enumerate()
        .filter(|&(_, &m)| mask & m != 0)
        .map(|(i, _)| i);
    for (slot, &v) in slots.zip(value) {
        row[x * channels + slot] = v;
    }
}

fn decode_packet(r: &mut Reader, packet: &Packet, row: &mut [u8], channels: usize, w: usize) -> Result<()> {
    let n = packet.pixel_len();
    match packet.kind {
        KIND_UNCOMPRESSED => {
            for x in 0..w {
                store(row, channels, x, packet.mask, r.take(n)?);
            }
        }
        KIND_PURE_RLE | KIND_MIXED_RLE => {
            let mut x = 0;
            while x < w {
                let code = usize::from(r.u8()?);
                let (count, literal) = match (packet.kind, code) {
                    (KIND_PURE_RLE, _) => (code, false),
                    (_, 128) => (r.u16()?, false),
                    (_, 129..) => (code - 127, false),
                    _ => (code + 1, true),
                };
                if count > w - x {
                    return Err(Error::corrupt(CODEC, "run past the end of the row"));
                }
                if literal {
                    for i in 0..count {
                        store(row, channels, x + i, packet.mask, r.take(n)?);
                    }
                } else {
                    let value = r.take(n)?;
                    for i in 0..count {
                        store(row, channels, x + i, packet.mask, value);
                    }
                }
                x += count;
            }
        }
        kind => return Err(Error::unsupported(CODEC, format!("packet type {kind}"))),
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_softimage(bytes) {
        return Err(Error::corrupt(CODEC, "missing magic number"));
    }
    let mut r = Reader { bytes, at: PICT_AT + 4 };
    let (w, h) = (r.u16()?, r.u16()?);
    r.take(8)?;
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, format!("size {w}x{h}")));
    }
    let mut packets = Vec::new();
    let mut union = 0u8;
    loop {
        let [chained, size, kind, mask] = <[u8; 4]>::try_from(r.take(4)?).unwrap_or_default();
        if size != 8 {
            return Err(Error::unsupported(CODEC, format!("{size} bits per channel")));
        }
        union |= mask;
        packets.push(Packet { kind, mask });
        if chained == 0 {
            break;
        }
        if packets.len() == MAX_PACKETS {
            return Err(Error::corrupt(CODEC, "too many channel packets"));
        }
    }
    if union & 0xE0 != 0xE0 {
        return Err(Error::unsupported(CODEC, "images without red, green and blue channels"));
    }
    let (color, channels) = if union & 0x10 != 0 {
        (ColorType::Rgba, 4)
    } else {
        (ColorType::Rgb, 3)
    };
    options.limits.check(w as u32, h as u32, channels, 1)?;
    let mut out = vec![0u8; w * h * channels];
    for row in out.chunks_exact_mut(w * channels) {
        for packet in &packets {
            decode_packet(&mut r, packet, row, channels, w)?;
        }
    }
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

fn push_run(out: &mut Vec<u8>, count: usize, value: &[u8]) {
    out.push((count + 127) as u8);
    out.extend_from_slice(value);
}

fn encode_row(out: &mut Vec<u8>, row: &[u8], channels: usize) {
    let pixels: Vec<&[u8]> = row.chunks_exact(channels).collect();
    let mut i = 0;
    while i < pixels.len() {
        let run = pixels[i..].iter().take(128).take_while(|&&p| p == pixels[i]).count();
        if run >= 2 {
            push_run(out, run, pixels[i]);
            i += run;
            continue;
        }
        let mut end = i + 1;
        while end < pixels.len() && end - i < 128 && !(end + 1 < pixels.len() && pixels[end] == pixels[end + 1]) {
            end += 1;
        }
        out.push((end - i - 1) as u8);
        for p in &pixels[i..end] {
            out.extend_from_slice(p);
        }
        i = end;
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8) = (image.pixels(), image.bits()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit samples"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let channels = image.channels();
    let mask = match image.color() {
        ColorType::Rgb => 0xE0,
        ColorType::Rgba => 0xF0,
        ColorType::Gray | ColorType::GrayAlpha => return Err(Error::unsupported(CODEC, "gray images")),
    };
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&3.71f32.to_be_bytes());
    out.extend_from_slice(&[0; 80]);
    out.extend_from_slice(b"PICT");
    out.extend_from_slice(&(w as u16).to_be_bytes());
    out.extend_from_slice(&(h as u16).to_be_bytes());
    out.extend_from_slice(&1.0f32.to_be_bytes());
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&[0, 8, KIND_MIXED_RLE, mask]);
    for row in samples.chunks_exact(w * channels) {
        encode_row(&mut out, row, channels);
    }
    Ok(out)
}
