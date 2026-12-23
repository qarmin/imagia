//! Photoshop PSD and PSB: the flattened composite (merged image data), raw, `PackBits` or ZIP (with and without
//! prediction); bitmap, 8, 16 and 32-bit gray and RGB, indexed (with a transparent index) and CMYK (converted to RGB).
//! Layers are skipped, Lab is refused. The encoder writes the merged image only (`PackBits` or raw).

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result, prelude::*};

const CODEC: &str = "psd";
/// Depth of the integer picture a 32-bit float file decodes to.
const FLOAT_BITS: u8 = 16;

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .b
            .get(
                self.at
                    ..self
                        .at
                        .checked_add(n)
                        .ok_or_else(|| Error::corrupt(CODEC, "length overflows"))?,
            )
            .ok_or_else(|| Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated))?;
        self.at += n;
        Ok(s)
    }

    fn take_u32_section(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()?;
        self.take(n)
    }

    fn u16(&mut self) -> Result<usize> {
        let s = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([s[0], s[1]])))
    }

    fn u32(&mut self) -> Result<usize> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
}

fn packbits(src: &[u8], out: &mut Vec<u8>, wanted: usize) -> Result<()> {
    let start = out.len();
    let mut at = 0;
    while out.len() - start < wanted {
        let n = *src
            .get(at)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?
            as i8;
        at += 1;
        if n >= 0 {
            let run = src
                .get(at..at + n as usize + 1)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?;
            out.extend_from_slice(run);
            at += n as usize + 1;
        } else if n != -128 {
            let v = *src
                .get(at)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?;
            at += 1;
            out.resize(out.len() + (1 - i16::from(n)) as usize, v);
        }
    }
    out.truncate(start + wanted);
    Ok(())
}

/// ZIP with prediction: every row holds differences to the sample on its left (bytes for 8 bits, big-endian words for
/// 16); 32-bit rows are byte differences over the whole row, whose bytes are stored as four planes (most significant
/// bytes of all samples first).
fn undo_prediction(planes: &mut [u8], width: usize, bps: usize) {
    let mut shuffled = vec![0u8; if bps == 4 { width * 4 } else { 0 }];
    for row in planes.chunks_exact_mut(width * bps) {
        match bps {
            1 => {
                for i in 1..width {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
            }
            2 => {
                for i in 1..width {
                    let sum = u16::from_be_bytes([row[2 * i], row[2 * i + 1]])
                        .wrapping_add(u16::from_be_bytes([row[2 * i - 2], row[2 * i - 1]]));
                    row[2 * i..2 * i + 2].copy_from_slice(&sum.to_be_bytes());
                }
            }
            _ => {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
                shuffled.copy_from_slice(row);
                for x in 0..width {
                    for byte in 0..4 {
                        row[4 * x + byte] = shuffled[byte * width + x];
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Bitmap,
    Gray,
    Indexed,
    Rgb,
    Cmyk,
    Duotone,
}

impl Mode {
    const fn colour_channels(self) -> usize {
        match self {
            Self::Bitmap | Self::Gray | Self::Indexed | Self::Duotone => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
        }
    }
}

/// What the layer and mask section says about the composite's channel after the colour ones.
#[derive(Clone, Copy, PartialEq)]
enum ExtraChannel {
    /// A negative layer count: transparency of the merged result, whose colours Photoshop blended with white.
    Transparency,
    /// Layers without that flag: the extra channels are saved selections.
    Selection,
    /// No layers at all: taken as straight alpha (Pillow does the same).
    Unknown,
}

const RESOURCE_ICC_PROFILE: u16 = 1039;
const RESOURCE_TRANSPARENCY_INDEX: u16 = 1047;

/// The data of the first image resource with the given id.
fn resource(resources: &[u8], wanted: u16) -> Option<&[u8]> {
    let mut at = 0;
    while crate::meta::RESOURCE_SIGNATURES
        .iter()
        .any(|s| resources.get(at..at + 4) == Some(&s[..]))
    {
        let id = u16::from_be_bytes([*resources.get(at + 4)?, *resources.get(at + 5)?]);
        let name = usize::from(*resources.get(at + 6)?);
        let size_at = at + 6 + ((name + 2) & !1);
        let size = u32::from_be_bytes(resources.get(size_at..size_at + 4)?.try_into().ok()?) as usize;
        let data = resources.get(size_at + 4..size_at + 4 + size)?;
        if id == wanted {
            return Some(data);
        }
        at = size_at + 4 + ((size + 1) & !1);
    }
    None
}

/// The transparent palette index of resource 1047, if any.
fn transparency_index(resources: &[u8]) -> Option<usize> {
    match resource(resources, RESOURCE_TRANSPARENCY_INDEX)? {
        &[hi, lo] => Some(usize::from(u16::from_be_bytes([hi, lo]))),
        _ => None,
    }
}

/// The layer count sign of the layer info, or of the `Lr16`/`Lr32` block that 16 and 32-bit files use instead.
fn extra_channel(section: &[u8], version: usize) -> ExtraChannel {
    let wide = if version == 2 { 8 } else { 4 };
    let length = |at: usize| -> usize {
        section
            .get(at..at + wide)
            .map_or(0, |b| b.iter().fold(0, |acc, &v| acc << 8 | usize::from(v)))
    };
    let count = |at: usize| section.get(at..at + 2).map(|b| i16::from_be_bytes([b[0], b[1]]));
    let found = if length(0) > 0 {
        count(wide)
    } else {
        [b"8BIMLr16", b"8BIMLr32", b"8B64Lr16", b"8B64Lr32"]
            .iter()
            .find_map(|key| {
                let at = section.windows(8).position(|w| w == *key)?;
                count(at + 8 + wide)
            })
    };
    match found {
        Some(n) if n < 0 => ExtraChannel::Transparency,
        Some(_) => ExtraChannel::Selection,
        None => ExtraChannel::Unknown,
    }
}

/// Offset of the compression field of the image data section when the sections before it are damaged: a raw
/// section is the exact file tail, an RLE one starts with a plausible row count table that ends at the file end.
fn find_image_data(
    bytes: &[u8],
    from: usize,
    channels: usize,
    h: usize,
    row_len: usize,
    version: usize,
) -> Option<usize> {
    let raw_len = row_len.checked_mul(h)?.checked_mul(channels)?;
    if let Some(p) = bytes.len().checked_sub(raw_len + 2).filter(|&p| p >= from)
        && bytes[p] == 0
        && bytes[p + 1] == 0
    {
        return Some(p);
    }
    let wide = if version == 2 { 4 } else { 2 };
    let table = channels.checked_mul(h)?.checked_mul(wide)?;
    let max_row = 2 * row_len + 2;
    let end_of_rle = |p: usize| -> Option<usize> {
        if bytes[p] != 0 || bytes[p + 1] != 1 {
            return None;
        }
        let mut sum = 0usize;
        for c in bytes[p + 2..p + 2 + table].chunks_exact(wide) {
            let count = c.iter().fold(0, |acc, &v| acc << 8 | usize::from(v));
            if !(2..=max_row).contains(&count) {
                return None;
            }
            sum += count;
        }
        Some(p + 2 + table + sum).filter(|&end| end <= bytes.len())
    };
    // layer data may hold a table of the same shape, so the one ending at the file end wins
    let mut candidates = (from..bytes.len().saturating_sub(2 + table)).filter_map(|p| Some((p, end_of_rle(p)?)));
    let exact = candidates.clone().find(|&(_, end)| end == bytes.len());
    if let Some((p, _)) = exact {
        return Some(p);
    }
    let raw_start = row_len
        .checked_mul(h)?
        .checked_mul(channels)?
        .checked_add(2)
        .and_then(|n| bytes.len().checked_sub(n))
        .filter(|&p| p >= from && bytes[p] == 0 && bytes[p + 1] == 0);
    raw_start.or_else(|| candidates.next_back().map(|(p, _)| p))
}

enum Decoded {
    Integer(Image),
    Float(FloatImage),
}

struct Header {
    version: usize,
    channels: usize,
    height: usize,
    width: usize,
    depth: usize,
    mode: Mode,
}

fn read_header(r: &mut Reader) -> Result<Header> {
    if r.take(4)? != b"8BPS" {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let version = r.u16()?;
    r.take(6)?;
    let (channels, h, w, depth, mode) = (r.u16()?, r.u32()?, r.u32()?, r.u16()?, r.u16()?);
    if !(1..=2).contains(&version) || w == 0 || h == 0 || channels == 0 || channels > 56 {
        return Err(Error::corrupt(CODEC, "bad header").with_kind(crate::ErrorKind::BadHeader));
    }
    let mode = match (mode, depth) {
        (0, 1) => Mode::Bitmap,
        (1, 8 | 16 | 32) => Mode::Gray,
        (2, 8) => Mode::Indexed,
        (3, 8 | 16 | 32) => Mode::Rgb,
        (4, 8 | 16) => Mode::Cmyk,
        (8, 8 | 16) => Mode::Duotone,
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("{depth}-bit samples in colour mode {mode}"),
            ));
        }
    };
    if channels < mode.colour_channels() {
        return Err(Error::corrupt(CODEC, "fewer channels than the colour mode needs"));
    }
    Ok(Header {
        version,
        channels,
        height: h,
        width: w,
        depth,
        mode,
    })
}

/// The sections between the header and the merged image.
struct Sections<'a> {
    palette: &'a [u8],
    resources: &'a [u8],
    extra: ExtraChannel,
}

fn read_sections<'a>(r: &mut Reader<'a>, version: usize) -> Result<Sections<'a>> {
    let palette = r.take_u32_section()?;
    let resources = r.take_u32_section()?;
    let layers = if version == 2 {
        let hi = r.u32()? as u64;
        let lo = r.u32()? as u64;
        usize::try_from((hi << 32) | lo).map_err(|_| Error::corrupt(CODEC, "layer section larger than memory"))?
    } else {
        r.u32()?
    };
    Ok(Sections {
        palette,
        resources,
        extra: extra_channel(r.take(layers)?, version),
    })
}

impl Header {
    fn has_alpha(&self, extra: ExtraChannel) -> bool {
        self.channels > self.mode.colour_channels() && extra != ExtraChannel::Selection && self.mode != Mode::Cmyk
    }

    /// Colour type of the decoded picture.
    fn color(&self, extra: ExtraChannel, resources: &[u8]) -> ColorType {
        match (self.mode, self.has_alpha(extra)) {
            (Mode::Bitmap, _) | (Mode::Gray | Mode::Duotone, false) => ColorType::Gray,
            (Mode::Gray | Mode::Duotone, true) => ColorType::GrayAlpha,
            (Mode::Indexed, _) if transparency_index(resources).is_some() => ColorType::Rgba,
            (Mode::Rgb, true) => ColorType::Rgba,
            _ => ColorType::Rgb,
        }
    }
}

/// Size and layout from the sections before the picture, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let mut r = Reader { b: bytes, at: 0 };
    let header = read_header(&mut r).ok()?;
    let sections = read_sections(&mut r, header.version).ok()?;
    Some(crate::Info {
        format: crate::Format::Psd,
        width: header.width as u32,
        height: header.height as u32,
        bits: (header.depth as u8).min(FLOAT_BITS),
        channels: header.color(sections.extra, sections.resources).channels(),
    })
}

fn read(bytes: &[u8], options: &DecodeOptions) -> Result<Decoded> {
    let mut r = Reader { b: bytes, at: 0 };
    let header = read_header(&mut r)?;
    let Header {
        version,
        channels,
        height: h,
        width: w,
        depth,
        mode,
    } = header;
    options.limits.check(w as u32, h as u32, 4, 4)?;
    let row_len = (w * depth).div_ceil(8);
    let sections = read_sections(&mut r, version).and_then(|s| Ok((s.palette, s.resources, s.extra, r.u16()?)));
    let none = &bytes[..0];
    let (palette, resources, extra, compression) = match sections {
        Ok(found) if found.3 <= 3 || !options.partial => found,
        _ if options.partial => {
            let mode_section = bytes
                .get(26..)
                .and_then(|b| b.get(..4))
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
            let palette = mode_section
                .and_then(|n| bytes.get(30..30usize.checked_add(n)?))
                .unwrap_or(none);
            r.at = find_image_data(bytes, 30, channels, h, row_len, version).unwrap_or(bytes.len());
            (palette, none, ExtraChannel::Unknown, r.u16().unwrap_or(0))
        }
        Ok(found) => found,
        Err(e) => return Err(e),
    };
    let bps = (depth / 8).max(1);
    let plane_len = row_len * h;
    let has_alpha = header.has_alpha(extra);
    let wanted = mode.colour_channels() + usize::from(has_alpha);
    let mut planes = Vec::with_capacity(plane_len * wanted);
    match compression {
        0 => match r.take(plane_len * wanted) {
            Ok(raw) => planes.extend_from_slice(raw),
            Err(_) if options.partial => planes.extend_from_slice(&bytes[r.at.min(bytes.len())..]),
            Err(e) => return Err(e),
        },
        1 => {
            let mut counts = Vec::with_capacity(channels * h);
            for _ in 0..channels * h {
                match if version == 2 { r.u32() } else { r.u16() } {
                    Ok(count) => counts.push(count),
                    Err(_) if options.partial => break,
                    Err(e) => return Err(e),
                }
            }
            if counts.len() < channels * h && !options.partial {
                return Err(Error::corrupt(CODEC, "truncated row counts").with_kind(crate::ErrorKind::Truncated));
            }
            let mut start = r.at;
            for (n, &count) in counts.iter().enumerate().take(wanted * h) {
                let packed = bytes
                    .get(start..start.saturating_add(count))
                    .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))
                    .and_then(|row| packbits(row, &mut planes, row_len));
                match packed {
                    Ok(()) => {}
                    Err(_) if options.partial => {
                        planes.truncate(n * row_len);
                        break;
                    }
                    Err(e) => return Err(e),
                }
                start += count;
                debug_assert_eq!(planes.len(), (n + 1) * row_len);
            }
        }
        2 | 3 => {
            let raw =
                match miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes[r.at..], plane_len * channels) {
                    Ok(raw) => raw,
                    Err(e) if options.partial => e.output,
                    Err(e) => {
                        return Err(Error::corrupt(CODEC, format!("zlib: {:?}", e.status))
                            .with_kind(crate::codecs::zlib_error_kind(e.status)));
                    }
                };
            if raw.len() < plane_len * wanted && !options.partial {
                return Err(Error::corrupt(CODEC, "short ZIP data").with_kind(crate::ErrorKind::Truncated));
            }
            planes.extend_from_slice(&raw[..raw.len().min(plane_len * wanted)]);
            if compression == 3 {
                planes.resize(plane_len * wanted, 0);
                undo_prediction(&mut planes, w, bps);
            }
        }
        other => return Err(Error::unsupported(CODEC, format!("compression {other}"))),
    }
    if planes.len() < plane_len * wanted {
        let last_plane = planes.len().saturating_sub(plane_len * (wanted - 1));
        crate::report::record_rows(last_plane / row_len.max(1), h);
    }
    planes.resize(plane_len * wanted, 0);
    let (w32, h32) = (w as u32, h as u32);
    let pixels = w * h;
    if mode == Mode::Bitmap {
        let out = (0..pixels)
            .map(|i| 1 - ((planes[(i / w) * row_len + (i % w) / 8] >> (7 - i % w % 8)) & 1))
            .collect();
        return Image::new(w32, h32, 1, ColorType::Gray, Pixels::U8(out)).map(Decoded::Integer);
    }
    let raw = |c: usize, i: usize| -> u32 {
        let at = (c * pixels + i) * bps;
        planes[at..at + bps].iter().fold(0, |acc, &b| acc << 8 | u32::from(b))
    };
    let color = header.color(extra, resources);
    let unmatte = extra == ExtraChannel::Transparency && has_alpha;
    if depth == 32 {
        let channels = color.channels();
        let mut out: Vec<f32> = (0..pixels)
            .flat_map(|i| (0..channels).map(move |c| (i, c)))
            .map(|(i, c)| f32::from_bits(raw(c, i)))
            .collect();
        let blended = |pixel: &[f32]| {
            pixel[..channels - 1]
                .iter()
                .all(|&v| v >= 1.0 - pixel[channels - 1] - 1e-3)
        };
        if unmatte && out.chunks_exact(channels).all(blended) {
            for pixel in out.chunks_exact_mut(channels) {
                let (colours, alpha) = pixel.split_at_mut(channels - 1);
                let a = alpha[0];
                for v in colours {
                    *v = if a > 0.0 { (*v - (1.0 - a)) / a } else { 0.0 };
                }
            }
        }
        return FloatImage::new(w32, h32, color, out).map(Decoded::Float);
    }
    let max = if bps == 1 { 255u32 } else { 65535 };
    let profiled = (mode == Mode::Cmyk && options.to_srgb)
        .then(|| resource(resources, RESOURCE_ICC_PROFILE))
        .flatten()
        .and_then(|icc| {
            let inks: Vec<u16> = (0..pixels)
                .flat_map(|i| (0..4).map(move |c| (c, i)))
                .map(|(c, i)| (max - raw(c, i)) as u16)
                .collect();
            crate::cmyk_to_srgb_with(w32, h32, depth as u8, &inks, icc, options.intent).ok()
        });
    if let Some(image) = profiled {
        return Ok(Decoded::Integer(image));
    }
    let out: Vec<u16> = match mode {
        Mode::Indexed => {
            if palette.len() < 768 {
                return Err(Error::corrupt(CODEC, "missing palette"));
            }
            let clear = transparency_index(resources);
            (0..pixels)
                .flat_map(|i| {
                    let v = raw(0, i) as usize;
                    let rgb = [palette[v], palette[256 + v], palette[512 + v]].map(u16::from);
                    match clear {
                        Some(index) if index == v => vec![0; 4],
                        Some(_) => vec![rgb[0], rgb[1], rgb[2], 255],
                        None => rgb.to_vec(),
                    }
                })
                .collect()
        }
        // Photoshop stores CMYK inverted: 255 means no ink
        Mode::Cmyk => (0..pixels)
            .flat_map(|i| {
                let k = raw(3, i);
                [0, 1, 2].map(|c| (raw(c, i) * k / max) as u16)
            })
            .collect(),
        _ => {
            let channels = color.channels();
            let mut out: Vec<u16> = (0..pixels)
                .flat_map(|i| (0..channels).map(move |c| raw(c, i) as u16))
                .collect();
            // ImageMagick writes straight colours with the transparency flag; a colour darker than the white matte
            // allows tells them apart from Photoshop's blended composites
            let blended = |pixel: &[u16]| {
                let floor = max.saturating_sub(u32::from(pixel[channels - 1]) + 1);
                pixel[..channels - 1].iter().all(|&v| u32::from(v) >= floor)
            };
            if unmatte && out.chunks_exact(channels).all(blended) {
                // as OpenImageIO: (stored - (1 - alpha) * white) / alpha, truncated
                let scale = 1.0 / max as f32;
                for pixel in out.chunks_exact_mut(channels) {
                    let alpha = f32::from(pixel[channels - 1]) * scale;
                    for v in &mut pixel[..channels - 1] {
                        *v = if alpha > 0.0 {
                            ((f32::from(*v) - (1.0 - alpha) / scale) / alpha).clamp(0.0, max as f32) as u16
                        } else {
                            0
                        };
                    }
                }
            }
            out
        }
    };
    let image = if bps == 1 {
        Image::from_u8(w32, h32, color, out.iter().map(|&v| v as u8).collect())
    } else {
        Image::from_u16(w32, h32, 16, color, out)
    };
    image.map(Decoded::Integer)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    match read(bytes, options)? {
        Decoded::Integer(image) => Ok(image),
        Decoded::Float(image) => image.to_image(FLOAT_BITS),
    }
}

/// 32-bit files as stored; integer files divided by their largest value.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    match read(bytes, options)? {
        Decoded::Integer(image) => Ok(FloatImage::from_image(&image)),
        Decoded::Float(image) => Ok(image),
    }
}

fn packbits_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 && !(i + 1 < row.len() && row[i] == row[i + 1]) {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
}

/// Version 1 file with the merged image as `PackBits` planes; gray (mode 1) or RGB (mode 3), alpha as an extra channel.
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 30000 || h > 30000 {
        return Err(Error::unsupported(
            CODEC,
            "PSD sides are limited to 30000 pixels (use PSB)",
        ));
    }
    let bps = match image.bits() {
        8 => 1,
        16 => 2,
        bits => return Err(Error::unsupported(CODEC, format!("{bits}-bit samples"))),
    };
    let channels = image.channels();
    let mode: u16 = if image.color().is_gray() { 1 } else { 3 };
    let interleaved: Vec<u8> = match image.pixels() {
        crate::Pixels::U8(v) => v.clone(),
        crate::Pixels::U16(v) => v.iter().flat_map(|s| s.to_be_bytes()).collect(),
    };
    let mut out = Vec::with_capacity(interleaved.len() / 2 + 64);
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    out.extend_from_slice(&(channels as u16).to_be_bytes());
    out.extend_from_slice(&(h as u32).to_be_bytes());
    out.extend_from_slice(&(w as u32).to_be_bytes());
    out.extend_from_slice(&((bps * 8) as u16).to_be_bytes());
    out.extend_from_slice(&mode.to_be_bytes());
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&1u16.to_be_bytes());
    let mut counts = Vec::with_capacity(channels * h * 2);
    let mut rows = Vec::new();
    let mut row = vec![0u8; w * bps];
    for c in 0..channels {
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * channels + c) * bps;
                row[x * bps..(x + 1) * bps].copy_from_slice(&interleaved[at..at + bps]);
            }
            let before = rows.len();
            packbits_row(&row, &mut rows);
            let len = rows.len() - before;
            counts.extend_from_slice(
                &u16::try_from(len)
                    .map_err(|_| Error::unsupported(CODEC, "row too long"))?
                    .to_be_bytes(),
            );
        }
    }
    out.extend_from_slice(&counts);
    out.extend_from_slice(&rows);
    Ok(out)
}
