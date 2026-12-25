//! GIF: `decode` returns the first frame, `decode_frames` all of them composed onto the screen. Decodes into the logical screen (87a and 89a, global and local palettes, interlacing,
//! transparency); the result is RGBA when the frame is transparent or does not cover the screen, gray when
//! the palette is gray, RGB otherwise. Encodes one frame of at most 256 colours (exactly, no quantisation).

use alloc::sync::Arc;

use repair::{Control, Frame};

use super::{
    DecodeOptions, neuquant,
    quantize::{NearestSearch, median_cut},
};
use crate::{ColorType, Error, Image, Pixels, Quantizer, Result, collections::HashMap, prelude::*};

mod repair;

const CODEC: &str = "gif";
const SIGNATURE_LEN: usize = 6;
/// First bytes of the blocks after the screen descriptor.
const EXTENSION: u8 = 0x21;
const IMAGE: u8 = 0x2C;
const TRAILER: u8 = 0x3B;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
    partial: bool,
    /// Steps left for the searches in a damaged file.
    budget: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8], partial: bool) -> Self {
        Self {
            b,
            at: SIGNATURE_LEN,
            partial,
            budget: repair::search_budget(b),
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .b
            .get(self.at..self.at + n)
            .ok_or_else(|| corrupt("truncated data").with_kind(crate::ErrorKind::Truncated))?;
        self.at += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<usize> {
        let s = self.take(2)?;
        Ok(usize::from(u16::from_le_bytes([s[0], s[1]])))
    }

    /// With `partial`, a table cut by the end of the file is padded with black entries.
    fn palette(&mut self, packed: u8) -> Result<Vec<[u8; 3]>> {
        let n = 2usize << (packed & 7);
        if self.partial && self.b.len().saturating_sub(self.at) < n * 3 {
            let mut table: Vec<[u8; 3]> = self.b[self.at.min(self.b.len())..].as_chunks::<3>().0.to_vec();
            table.resize(n, [0; 3]);
            self.at = self.b.len();
            return Ok(table);
        }
        Ok(self.take(n * 3)?.as_chunks::<3>().0.to_vec())
    }

    /// Concatenated data sub-blocks up to the zero-length terminator.
    fn blocks(&mut self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            let n = usize::from(self.u8()?);
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(self.take(n)?);
        }
    }
}

/// The colour indices of a frame in the order they are stored.
struct Indices {
    values: Vec<u8>,
    /// How many of `values` were read; the others are zero.
    read: usize,
    /// Something of the damaged file had to be guessed to read them.
    repaired: bool,
}

/// First row and row distance of the four passes of an interlaced frame.
const PASSES: [(usize, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];

/// The picture row of every stored row.
fn stored_rows(h: usize, interlaced: bool) -> Vec<usize> {
    if interlaced {
        PASSES
            .iter()
            .flat_map(|&(start, step)| (start..h).step_by(step))
            .collect()
    } else {
        (0..h).collect()
    }
}

/// Gives the missing rows of a cut interlaced frame the row of an earlier pass above them, so that the picture is
/// coarse instead of striped, and returns how many leading picture rows show something read from the file.
fn conceal_missing_rows(indices: &mut Indices, w: usize, h: usize, interlaced: bool) -> usize {
    let read_rows = indices.read / w;
    if !interlaced || read_rows >= h {
        return read_rows.min(h);
    }
    let mut stored_at = vec![0; h];
    let mut stored = 0;
    for (start, step) in PASSES {
        for y in (start..h).step_by(step) {
            stored_at[y] = stored;
            if stored >= read_rows && start > 0 {
                let from = stored_at[y - start] * w;
                indices.values.copy_within(from..from + w, stored * w);
            }
            stored += 1;
        }
    }
    (read_rows * PASSES[0].1).min(h)
}

/// How the image data ended.
enum LzwEnd {
    /// With as many pixels as asked for.
    Full,
    /// With an end code, before the last `unread` bytes.
    Code { unread: usize },
}

/// Appends at most `pixels` pixels. With `lenient`, a code that cannot be right repeats the one before it: the codes after it are read correctly again from the next clear code on.
fn lzw_fill(data: &[u8], min_code: u8, pixels: usize, out: &mut Vec<u8>, lenient: bool) -> Result<LzwEnd> {
    if !(1..=11).contains(&min_code) {
        return Err(corrupt("bad LZW code size"));
    }
    let clear = 1u16 << min_code;
    let end = clear + 1;
    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    let mut length = vec![0u16; 4096];
    for i in 0..clear {
        suffix[usize::from(i)] = i as u8;
        length[usize::from(i)] = 1;
    }
    let (mut width, mut next, mut previous) = (u32::from(min_code) + 1, end + 1, None::<u16>);
    let (mut bits, mut nbits) = (0u32, 0u32);
    let mut bytes = data.iter();
    while out.len() < pixels {
        while nbits < width {
            let Some(&b) = bytes.next() else {
                return Err(corrupt("truncated LZW data").with_kind(crate::ErrorKind::Truncated));
            };
            bits |= u32::from(b) << nbits;
            nbits += 8;
        }
        let mut code = (bits & ((1 << width) - 1)) as u16;
        bits >>= width;
        nbits -= width;
        if code == clear {
            width = u32::from(min_code) + 1;
            next = end + 1;
            previous = None;
            continue;
        }
        if code == end {
            if !lenient || bytes.len() <= 1 {
                return Ok(LzwEnd::Code { unread: bytes.len() });
            }
            code = previous.unwrap_or(0);
        }
        let first_of = |mut c: u16, prefix: &[u16]| {
            while c >= clear {
                c = prefix[usize::from(c)];
            }
            c as u8
        };
        let Some(prev) = previous else {
            if code >= clear {
                if !lenient {
                    return Err(corrupt("bad first LZW code"));
                }
                code = 0;
            }
            out.push(code as u8);
            previous = Some(code);
            continue;
        };
        let start = match code.cmp(&next) {
            core::cmp::Ordering::Less => code,
            core::cmp::Ordering::Equal => prev,
            core::cmp::Ordering::Greater if lenient => {
                code = prev;
                prev
            }
            core::cmp::Ordering::Greater => return Err(corrupt("LZW code out of range")),
        };
        let first = first_of(start, &prefix);
        if next < 4096 {
            prefix[usize::from(next)] = prev;
            suffix[usize::from(next)] = first;
            length[usize::from(next)] = length[usize::from(prev)] + 1;
        }
        let len = usize::from(length[usize::from(code)]);
        let base = out.len();
        out.resize(base + len, 0);
        let mut c = code;
        for slot in out[base..].iter_mut().rev() {
            *slot = suffix[usize::from(c)];
            c = prefix[usize::from(c)];
        }
        if next < 4096 {
            next += 1;
            if next == 1 << width && width < 12 {
                width += 1;
            }
        }
        previous = Some(code);
    }
    out.truncate(pixels);
    Ok(LzwEnd::Full)
}

/// The pixels of an undamaged image.
fn lzw_decode(data: &[u8], min_code: u8, pixels: usize) -> Result<Indices> {
    let mut values = Vec::with_capacity(pixels);
    lzw_fill(data, min_code, pixels, &mut values, false)?;
    if values.len() < pixels {
        return Err(corrupt("LZW data ends early").with_kind(crate::ErrorKind::Truncated));
    }
    Ok(Indices {
        values,
        read: pixels,
        repaired: false,
    })
}

/// An image descriptor with its colour table (or the global one).
struct ImageHeader {
    /// What the descriptor says; `frame` is another place when this one cannot be right.
    stated: Frame,
    frame: Frame,
    flags: u8,
    palette: Vec<[u8; 3]>,
}

impl Reader<'_> {
    fn image_header(&mut self, screen: (usize, usize), global: &[[u8; 3]]) -> Result<ImageHeader> {
        let (left, top, w, h) = (self.u16()?, self.u16()?, self.u16()?, self.u16()?);
        let flags = self.u8()?;
        let stated = Frame {
            left,
            top,
            w,
            h,
            interlaced: flags & INTERLACED != 0,
        };
        let table_flags = self.repaired_table_flags(flags);
        let palette = if table_flags & 0x80 != 0 {
            self.palette(table_flags)?
        } else {
            global.to_vec()
        };
        Ok(ImageHeader {
            stated,
            frame: if self.partial {
                repaired_frame(screen, stated)
            } else {
                stated
            },
            flags,
            palette,
        })
    }

    /// The pixels after the code size `min_code`; with `partial`, the frame and the palette of `header` may be repaired.
    fn indices(&mut self, min_code: u8, header: &mut ImageHeader, screen: (usize, usize)) -> Result<Indices> {
        let min_code = repaired_palette_and_code(self.partial, &mut header.palette, min_code);
        let data = self.image_blocks()?;
        if self.partial {
            repair::decode_indices(&data, min_code, header, screen)
        } else {
            lzw_decode(&data, min_code, header.frame.w * header.frame.h)
        }
    }
}

/// Flag of the image descriptor.
const INTERLACED: u8 = 0x40;

/// An empty frame or one entirely outside the screen is taken to cover the whole screen.
fn repaired_frame(screen: (usize, usize), frame: Frame) -> Frame {
    if screen.0 > 0 && screen.1 > 0 && (frame.w == 0 || frame.h == 0 || frame.left >= screen.0 || frame.top >= screen.1)
    {
        Frame {
            left: 0,
            top: 0,
            w: screen.0,
            h: screen.1,
            ..frame
        }
    } else {
        frame
    }
}

/// With `partial`, a missing colour table becomes a gray ramp and a bad minimum code size is guessed from the table.
fn repaired_palette_and_code(partial: bool, palette: &mut Vec<[u8; 3]>, min_code: u8) -> u8 {
    if !partial {
        return min_code;
    }
    if palette.is_empty() {
        *palette = (0..=255u8).map(|v| [v; 3]).collect();
    }
    if (1..=11).contains(&min_code) {
        min_code
    } else {
        (palette.len().max(4).ilog2() as u8).clamp(2, 8)
    }
}

/// With `partial`, a file cut inside or right after a colour table has no pixels: the screen is filled with the first
/// table entry.
fn blank_screen(w: usize, h: usize, palette: &[[u8; 3]], options: &DecodeOptions) -> Result<Image> {
    if !options.partial || w == 0 || h == 0 {
        return Err(corrupt("truncated data").with_kind(crate::ErrorKind::Truncated));
    }
    options.limits.check(w as u32, h as u32, 3, 1)?;
    crate::report::record_rows(0, h);
    let fill = palette.first().copied().unwrap_or([0; 3]);
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, fill.repeat(w * h))
}

/// A screen of size zero takes the size of the first frame.
fn screen_or_frame(screen: (usize, usize), (left, top, w, h): (usize, usize, usize, usize)) -> (usize, usize) {
    if screen.0 == 0 || screen.1 == 0 {
        (left + w, top + h)
    } else {
        screen
    }
}

/// RGBA when the first frame is transparent or does not cover the screen, gray for a gray palette, RGB otherwise.
fn first_frame_channels(
    (screen_w, screen_h): (usize, usize),
    (left, top, w, h): (usize, usize, usize, usize),
    palette: &[[u8; 3]],
    transparent: Option<u8>,
) -> usize {
    let covers = left == 0 && top == 0 && w >= screen_w && h >= screen_h;
    if transparent.is_some() || !covers {
        4
    } else if palette.iter().all(|c| c[0] == c[1] && c[1] == c[2]) {
        1
    } else {
        3
    }
}

/// Size and layout of the first frame from the blocks before its pixels, the same as [`decode`] gives; `None` where
/// the decoder would have to repair the file.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return None;
    }
    let mut r = Reader::new(bytes, false);
    let screen = (r.u16().ok()?, r.u16().ok()?);
    let packed = r.u8().ok()?;
    r.take(2).ok()?;
    let global = if packed & 0x80 != 0 {
        r.palette(packed).ok()?
    } else {
        Vec::new()
    };
    let mut transparent = None;
    loop {
        match r.u8().ok()? {
            0x21 => {
                let label = r.u8().ok()?;
                let data = r.blocks().ok()?;
                if label == 0xF9 && data.len() >= 4 {
                    transparent = (data[0] & 1 != 0).then_some(data[3]);
                }
            }
            0x2C => break,
            _ => return None,
        }
    }
    let frame = (r.u16().ok()?, r.u16().ok()?, r.u16().ok()?, r.u16().ok()?);
    if frame.2 == 0 || frame.3 == 0 {
        return None;
    }
    let local_packed = r.u8().ok()?;
    let palette = if local_packed & 0x80 != 0 {
        r.palette(local_packed).ok()?
    } else {
        global
    };
    let (width, height) = screen_or_frame(screen, frame);
    Some(crate::Info {
        format: crate::Format::Gif,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        bits: 8,
        channels: first_frame_channels((width, height), frame, &palette, transparent),
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Err(corrupt("missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut r = Reader::new(bytes, options.partial);
    let (screen_w, screen_h) = (r.u16()?, r.u16()?);
    let packed = r.u8()?;
    r.take(2)?;
    let global = if packed & 0x80 != 0 {
        r.palette(packed)?
    } else {
        Vec::new()
    };
    let control = match r.seek_image((screen_w, screen_h), true) {
        Ok(control) => control,
        Err(_) if options.partial && r.at >= bytes.len() => {
            return blank_screen(screen_w, screen_h, &global, options);
        }
        Err(e) => return Err(e),
    };
    let mut header = r.image_header((screen_w, screen_h), &global)?;
    let Frame { left, top, w, h, .. } = header.frame;
    let (screen_w, screen_h) = screen_or_frame((screen_w, screen_h), (left, top, w, h));
    if w == 0 || h == 0 {
        return Err(corrupt("empty frame"));
    }
    options.limits.check(screen_w as u32, screen_h as u32, 4, 1)?;
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let Ok(min_code) = r.u8() else {
        return blank_screen(screen_w, screen_h, &header.palette, options);
    };
    let mut indices = r.indices(min_code, &mut header, (screen_w, screen_h))?;
    let palette = header.palette;
    let Frame {
        left,
        top,
        w,
        h,
        interlaced,
    } = header.frame;
    let transparent = control.transparent;
    let channels = first_frame_channels((screen_w, screen_h), (left, top, w, h), &palette, transparent);
    let mut out = vec![0u8; screen_w * screen_h * channels];
    if indices.read < w * h {
        let rows = conceal_missing_rows(&mut indices, w, h, interlaced);
        crate::report::record_rows((top + rows).min(screen_h), screen_h);
    } else if indices.repaired {
        crate::report::record_rows(screen_h, screen_h);
    }
    let rows = stored_rows(h, interlaced);
    for (stored, &y) in rows.iter().enumerate() {
        let (dy, src) = (y + top, &indices.values[stored * w..][..w]);
        if dy >= screen_h {
            continue;
        }
        for (x, &i) in src.iter().enumerate() {
            let dx = x + left;
            if dx >= screen_w {
                break;
            }
            let c = palette.get(usize::from(i)).copied().unwrap_or([0; 3]);
            let dst = &mut out[(dy * screen_w + dx) * channels..][..channels];
            match channels {
                1 => dst[0] = c[0],
                3 => dst.copy_from_slice(&c),
                _ => dst.copy_from_slice(&[c[0], c[1], c[2], if transparent == Some(i) { 0 } else { 255 }]),
            }
        }
    }
    let color = match channels {
        1 => ColorType::Gray,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    Image::from_u8(screen_w as u32, screen_h as u32, color, out)
}

/// Frames composed onto an RGBA screen one at a time (disposal methods 0-3, transparency keeps the pixels below), with
/// the delay in milliseconds. A file that breaks after the first frame ends the iteration without an error.
pub(crate) struct Frames {
    bytes: Arc<[u8]>,
    at: usize,
    options: DecodeOptions,
    screen_w: usize,
    screen_h: usize,
    global: Vec<[u8; 3]>,
    canvas: Vec<u8>,
    search_budget: usize,
    produced: usize,
    done: bool,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
            return Err(corrupt("missing header").with_kind(crate::ErrorKind::BadHeader));
        }
        let mut r = Reader::new(bytes, options.partial);
        let (mut screen_w, mut screen_h) = (r.u16()?, r.u16()?);
        let packed = r.u8()?;
        r.take(2)?;
        let global = if packed & 0x80 != 0 {
            r.palette(packed)?
        } else {
            Vec::new()
        };
        if screen_w == 0 || screen_h == 0 {
            let first = info(bytes).ok_or_else(|| corrupt("empty screen"))?;
            (screen_w, screen_h) = (first.width as usize, first.height as usize);
        }
        options.limits.check(screen_w as u32, screen_h as u32, 4, 1)?;
        Ok(Self {
            bytes: Arc::from(bytes),
            at: r.at,
            options: *options,
            screen_w,
            screen_h,
            global,
            canvas: vec![0u8; screen_w * screen_h * 4],
            search_budget: r.budget,
            produced: 0,
            done: false,
        })
    }

    /// With `partial`, a file cut before its first image gives one screen of the first global table entry.
    fn blank_frame(&self) -> Option<(Image, u32)> {
        if !self.options.partial || self.at < self.bytes.len() {
            return None;
        }
        let fill = self.global.first()?;
        let pixel = [fill[0], fill[1], fill[2], 255];
        let canvas = pixel.repeat(self.screen_w * self.screen_h);
        let image = Image::from_u8(self.screen_w as u32, self.screen_h as u32, ColorType::Rgba, canvas).ok()?;
        Some((image, 0))
    }

    fn frame_bytes(&self) -> u64 {
        (self.screen_w * self.screen_h * 4) as u64
    }

    fn read_next(&mut self, r: &mut Reader) -> Result<(Image, u32)> {
        let screen = (self.screen_w, self.screen_h);
        let (screen_w, screen_h) = screen;
        let Control {
            disposal,
            delay,
            transparent,
        } = r.seek_image(screen, self.produced == 0)?;
        let mut header = r.image_header(screen, &self.global)?;
        let frame = header.frame;
        if frame.w == 0 || frame.h == 0 {
            return Err(corrupt("empty frame"));
        }
        self.options.limits.check(frame.w as u32, frame.h as u32, 1, 1)?;
        let min_code = r.u8()?;
        let mut indices = r.indices(min_code, &mut header, screen)?;
        let palette = header.palette;
        let Frame {
            left,
            top,
            w,
            h,
            interlaced,
        } = header.frame;
        let previous = (disposal == 3).then(|| self.canvas.clone());
        if interlaced {
            conceal_missing_rows(&mut indices, w, h, interlaced);
        }
        // the rows a later frame lacks keep what the frames before it show
        let shown = if interlaced || self.produced == 0 {
            w * h
        } else {
            indices.read
        };
        for (stored, &y) in stored_rows(h, interlaced).iter().enumerate() {
            let dy = y + top;
            if dy >= screen_h {
                continue;
            }
            let row = stored * w..(stored * w + w).min(shown).max(stored * w);
            for (x, &i) in indices.values[row].iter().enumerate() {
                let dx = x + left;
                if dx >= screen_w {
                    break;
                }
                if transparent == Some(i) {
                    continue;
                }
                let c = palette.get(usize::from(i)).copied().unwrap_or([0; 3]);
                self.canvas[(dy * screen_w + dx) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let frame = (
            Image::from_u8(screen_w as u32, screen_h as u32, ColorType::Rgba, self.canvas.clone())?,
            delay,
        );
        if let Some(previous) = previous {
            self.canvas = previous;
        } else if disposal == 2 {
            for y in top..(top + h).min(screen_h) {
                let row = &mut self.canvas
                    [(y * screen_w + left.min(screen_w)) * 4..(y * screen_w + (left + w).min(screen_w)) * 4];
                row.fill(0);
            }
        }
        Ok(frame)
    }
}

impl Iterator for Frames {
    type Item = Result<(Image, u32)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let bytes = Arc::clone(&self.bytes);
        let mut r = Reader {
            b: &bytes,
            at: self.at,
            partial: self.options.partial,
            budget: self.search_budget,
        };
        let result = crate::error::guard(CODEC, || self.read_next(&mut r));
        (self.at, self.search_budget) = (r.at, r.budget);
        match result {
            Ok(frame) => {
                self.produced += 1;
                Some(Ok(frame))
            }
            Err(e) => {
                self.done = true;
                if self.produced > 0 {
                    return None;
                }
                Some(self.blank_frame().ok_or(e))
            }
        }
    }
}

/// Every frame composed onto an RGBA screen; see [`Frames`].
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<(Image, u32)>> {
    let frames = Frames::open(bytes, options)?;
    let frame_bytes = frames.frame_bytes();
    let mut out = Vec::new();
    for frame in frames {
        out.push(frame?);
        if (out.len() as u64).saturating_mul(frame_bytes) > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "animation bytes",
                value: out.len() as u64 * frame_bytes,
                limit: options.limits.max_bytes,
            });
        }
    }
    Ok(out)
}

struct BitWriter {
    out: Vec<u8>,
    bits: u32,
    count: u32,
}

impl BitWriter {
    fn put(&mut self, code: u16, width: u32) {
        self.bits |= u32::from(code) << self.count;
        self.count += width;
        while self.count >= 8 {
            self.out.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }
}

pub(super) fn lzw_encode(indices: &[u8], min_code: u8) -> Vec<u8> {
    let clear = 1u16 << min_code;
    let end = clear + 1;
    let mut w = BitWriter {
        out: Vec::new(),
        bits: 0,
        count: 0,
    };
    let mut dict: HashMap<(u16, u8), u16> = HashMap::new();
    let (mut width, mut next) = (u32::from(min_code) + 1, end + 1);
    w.put(clear, width);
    let mut prefix = u16::from(indices[0]);
    for &c in &indices[1..] {
        if let Some(&code) = dict.get(&(prefix, c)) {
            prefix = code;
            continue;
        }
        w.put(prefix, width);
        if next < 4096 {
            dict.insert((prefix, c), next);
            if u32::from(next) == 1 << width {
                width += 1;
            }
            next += 1;
        } else {
            w.put(clear, width);
            dict.clear();
            width = u32::from(min_code) + 1;
            next = end + 1;
        }
        prefix = u16::from(c);
    }
    w.put(prefix, width);
    w.put(end, width);
    if w.count > 0 {
        w.out.push(w.bits as u8);
    }
    w.out
}

/// Alpha below this is transparent in a GIF, which has no partial transparency.
const GIF_ALPHA_THRESHOLD: u8 = 128;

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 || image.width() > 65535 || image.height() > 65535 {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples and sides up to 65535"));
    }
    let channels = image.channels();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut lookup: HashMap<[u8; 3], u8> = HashMap::new();
    let mut transparent = None;
    let mut indices = Vec::with_capacity(image.pixel_count());
    for p in samples.chunks_exact(channels) {
        let (rgb, alpha) = match channels {
            1 => ([p[0]; 3], 255),
            2 => ([p[0]; 3], p[1]),
            3 => ([p[0], p[1], p[2]], 255),
            _ => ([p[0], p[1], p[2]], p[3]),
        };
        let index = if alpha < GIF_ALPHA_THRESHOLD {
            *transparent.get_or_insert_with(|| {
                palette.push([0; 3]);
                (palette.len() - 1) as u8
            })
        } else if let Some(&i) = lookup.get(&rgb) {
            i
        } else {
            let i = u8::try_from(palette.len()).map_err(|_| Error::unsupported(CODEC, "more than 256 colours"))?;
            palette.push(rgb);
            lookup.insert(rgb, i);
            i
        };
        if palette.len() > 256 {
            return Err(Error::unsupported(CODEC, "more than 256 colours"));
        }
        indices.push(index);
    }
    let size_bits = (palette.len().max(2) - 1).ilog2() as u8 + 1;
    palette.resize(1 << size_bits, [0; 3]);
    let min_code = size_bits.max(2);
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&(image.width() as u16).to_le_bytes());
    out.extend_from_slice(&(image.height() as u16).to_le_bytes());
    out.extend_from_slice(&[0x80 | ((size_bits - 1) << 4) | (size_bits - 1), 0, 0]);
    out.extend(palette.iter().flatten());
    if let Some(t) = transparent {
        out.extend_from_slice(&[0x21, 0xF9, 4, 1, 0, 0, t, 0]);
    }
    out.push(0x2C);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(image.width() as u16).to_le_bytes());
    out.extend_from_slice(&(image.height() as u16).to_le_bytes());
    out.extend_from_slice(&[0, min_code]);
    for block in lzw_encode(&indices, min_code).chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&[0, 0x3B]);
    Ok(out)
}

fn rgba_of(image: &Image) -> Result<Vec<[u8; 4]>> {
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples"));
    }
    let rgba = image.to_color(ColorType::Rgba);
    let samples = rgba
        .as_u8()
        .ok_or_else(|| Error::unsupported(CODEC, "needs 8-bit samples"))?;
    Ok(samples
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2], if p[3] < 128 { 0 } else { 255 }])
        .collect())
}

pub(super) fn write_ext_blocks(out: &mut Vec<u8>, data: &[u8]) {
    for block in data.chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
}

/// Animated GIF: every frame is a rectangle covering what changed (unchanged pixels transparent); a frame that is
/// followed by one turning visible pixels transparent covers the whole canvas and is disposed to background. Frames
/// over 256 colours are quantised.
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    encode_frames_with(frames, loops, false, Quantizer::MedianCut)
}

/// Any image as a one-frame GIF: more than 256 colours are quantised (median cut), optionally with Floyd-Steinberg
/// error diffusion; alpha below 128 becomes transparent.
pub(crate) fn encode_quantized(image: &Image, dither: bool, quantizer: Quantizer) -> Result<Vec<u8>> {
    let frame = crate::Frame {
        image: image.clone(),
        delay_ms: 0,
    };
    encode_frames_with(&[frame], 0, dither, quantizer)
}

pub(crate) fn encode_frames_with(
    frames: &[crate::Frame],
    loops: u16,
    dither: bool,
    quantizer: Quantizer,
) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let (w, h) = (first.image.width() as usize, first.image.height() as usize);
    if w == 0 || h == 0 || w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "sides must be 1..=65535"));
    }
    let mut canvases = Vec::with_capacity(frames.len());
    for f in frames {
        if (f.image.width() as usize, f.image.height() as usize) != (w, h) {
            return Err(Error::unsupported(CODEC, "all frames need the same size"));
        }
        canvases.push(rgba_of(&f.image)?);
    }
    let clear_before: Vec<bool> = (0..canvases.len())
        .map(|n| {
            n > 0
                && canvases[n - 1]
                    .iter()
                    .zip(&canvases[n])
                    .any(|(a, b)| a[3] != 0 && b[3] == 0)
        })
        .collect();
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    if frames.len() > 1 {
        out.extend_from_slice(&[0x21, 0xFF, 11]);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.extend_from_slice(&[3, 1]);
        out.extend_from_slice(&loops.to_le_bytes());
        out.push(0);
    }
    for (n, frame) in frames.iter().enumerate() {
        let canvas = &canvases[n];
        let previous = (n > 0 && !clear_before[n]).then(|| &canvases[n - 1]);
        let clears_after = clear_before.get(n + 1).copied().unwrap_or(false);
        let changed = |i: usize| match previous {
            Some(p) => p[i] != canvas[i] && (p[i][3] != 0 || canvas[i][3] != 0),
            None => canvas[i][3] != 0,
        };
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if changed(y * w + x) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if clears_after {
            (x0, y0, x1, y1) = (0, 0, w, h);
        } else if x1 == 0 {
            (x0, y0, x1, y1) = (0, 0, 1, 1);
        }
        let (fw, fh) = (x1 - x0, y1 - y0);
        let rect = |f: &mut dyn FnMut(usize)| {
            for y in y0..y1 {
                for x in x0..x1 {
                    f(y * w + x);
                }
            }
        };
        let mut counts: HashMap<[u8; 3], u32> = HashMap::new();
        let mut opaque_pixels: Vec<[u8; 3]> = Vec::new();
        // A frame disposed to background carries a transparent index: Pillow fills the disposed area with it (and
        // with the opaque background colour otherwise), browsers and FFmpeg clear to transparent anyway.
        let mut needs_transparent = clears_after;
        rect(&mut |i| {
            let p = canvas[i];
            if p[3] == 0 || !changed(i) {
                needs_transparent = true;
            } else {
                *counts.entry([p[0], p[1], p[2]]).or_default() += 1;
                if matches!(quantizer, Quantizer::NeuQuant { .. }) {
                    opaque_pixels.push([p[0], p[1], p[2]]);
                }
            }
        });
        let reserved = usize::from(needs_transparent);
        let mut palette: Vec<[u8; 3]> = if counts.len() + reserved <= 256 {
            let mut v: Vec<_> = counts.keys().copied().collect();
            v.sort_unstable();
            v
        } else {
            match quantizer {
                Quantizer::MedianCut => median_cut(&counts, 256 - reserved),
                Quantizer::NeuQuant { sample_factor } => {
                    neuquant::palette(&opaque_pixels, 256 - reserved, sample_factor)
                }
            }
        };
        let exact: HashMap<[u8; 3], u8> = palette.iter().enumerate().map(|(i, &c)| (c, i as u8)).collect();
        let transparent = needs_transparent.then(|| {
            palette.push([0; 3]);
            (palette.len() - 1) as u8
        });
        let mut cache: HashMap<[u8; 3], u8> = HashMap::new();
        let search = NearestSearch::new(&palette[..palette.len() - reserved]);
        let mut indices = Vec::with_capacity(fw * fh);
        if dither && counts.len() + reserved > 256 {
            let colours = &palette[..palette.len() - reserved];
            let search = NearestSearch::new(colours);
            let (mut row, mut next) = (vec![[0i32; 3]; fw + 2], vec![[0i32; 3]; fw + 2]);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (i, k) = (y * w + x, x - x0 + 1);
                    let p = canvas[i];
                    if p[3] == 0 || !changed(i) {
                        indices.push(transparent.unwrap_or(0));
                        continue;
                    }
                    let want: [u8; 3] =
                        core::array::from_fn(|c| (i32::from(p[c]) + row[k][c] / 16).clamp(0, 255) as u8);
                    let index = search.find(want);
                    let got = colours[usize::from(index)];
                    for c in 0..3 {
                        let diff = i32::from(want[c]) - i32::from(got[c]);
                        row[k + 1][c] += diff * 7;
                        next[k - 1][c] += diff * 3;
                        next[k][c] += diff * 5;
                        next[k + 1][c] += diff;
                    }
                    indices.push(index);
                }
                core::mem::swap(&mut row, &mut next);
                next.fill([0; 3]);
            }
        } else {
            rect(&mut |i| {
                let p = canvas[i];
                let index = if p[3] == 0 || !changed(i) {
                    transparent.unwrap_or(0)
                } else {
                    let c = [p[0], p[1], p[2]];
                    *cache
                        .entry(c)
                        .or_insert_with(|| exact.get(&c).copied().unwrap_or_else(|| search.find(c)))
                };
                indices.push(index);
            });
        }
        let size_bits = (palette.len().max(2) - 1).ilog2() as u8 + 1;
        palette.resize(1 << size_bits, [0; 3]);
        let min_code = size_bits.max(2);
        let disposal = if clears_after { 2 } else { 1 };
        let delay = (frame.delay_ms.saturating_add(5) / 10).min(65535) as u16;
        out.extend_from_slice(&[0x21, 0xF9, 4, (disposal << 2) | u8::from(transparent.is_some())]);
        out.extend_from_slice(&delay.to_le_bytes());
        out.extend_from_slice(&[transparent.unwrap_or(0), 0]);
        out.push(0x2C);
        for v in [x0, y0, fw, fh] {
            out.extend_from_slice(&(v as u16).to_le_bytes());
        }
        out.push(0x80 | (size_bits - 1));
        out.extend(palette.iter().flatten());
        out.push(min_code);
        write_ext_blocks(&mut out, &lzw_encode(&indices, min_code));
        out.push(0);
    }
    out.push(0x3B);
    Ok(out)
}
