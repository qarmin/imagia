//! `ImageMagick` MIFF: a text header of `key=value` pairs ended by `:` and Ctrl-Z, then uncompressed `DirectClass`
//! samples (8 or 16 bit, big-endian, interleaved gray, gray-alpha, RGB or RGBA; CMYK(A) is converted to RGB(A)), optionally RLE, Zip, `BZip` (via `bzip2.rs`) or LZMA (xz, via `lzma.rs`), and `PseudoClass` colour-mapped images.
//! Multi-image files are refused. Encodes 8 and 16-bit images the same way.

use imagia::{ColorType, Error, Image, Pixels, Result};

use crate::{Options, support::unsupported};

const CODEC: &str = "miff";

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
}

fn header_end(bytes: &[u8]) -> Option<usize> {
    let mut in_comment = false;
    let mut at = 0;
    while at + 1 < bytes.len() {
        match bytes[at] {
            b'{' => in_comment = true,
            b'}' => in_comment = false,
            b':' if !in_comment && bytes[at + 1] == 0x1a => return Some(at + 2),
            _ => {}
        }
        at += 1;
    }
    None
}

fn pairs(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = header.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        match chars.peek() {
            None => return out,
            Some('{') => {
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                }
                continue;
            }
            _ => {}
        }
        let mut key = String::new();
        while let Some(c) = chars.next_if(|&c| c != '=' && !c.is_whitespace()) {
            key.push(c);
        }
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            if chars.next_if_eq(&'{').is_some() {
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    value.push(c);
                }
            } else {
                while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                    value.push(c);
                }
            }
        }
        out.push((key, value));
    }
}

/// Packets of one pixel and a run length minus one, until `pixels` pixels are filled.
fn expand_runs(data: &[u8], pixels: usize, pixel_bytes: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(pixels * pixel_bytes);
    let mut at = 0;
    while out.len() < pixels * pixel_bytes {
        let packet = data
            .get(at..at + pixel_bytes + 1)
            .ok_or_else(|| corrupt("truncated run-length data"))?;
        at += pixel_bytes + 1;
        let run = usize::from(packet[pixel_bytes]) + 1;
        let run = run.min(pixels - out.len() / pixel_bytes);
        for _ in 0..run {
            out.extend_from_slice(&packet[..pixel_bytes]);
        }
    }
    Ok(out)
}

/// Zip: length-prefixed (big-endian) pieces of one zlib stream that ends in a sync flush, not in a final block.
fn inflate_pieces(data: &[u8], size: usize) -> Result<Vec<u8>> {
    let stream = join_pieces(data)?;
    let out = match miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&stream, size) {
        Ok(v) => v,
        Err(e) => e.output,
    };
    if out.len() < size {
        return Err(corrupt("compressed data ends early"));
    }
    Ok(out)
}

/// `BZip`: the same length-prefixed pieces of one bzip2 stream; a stream without prefixes is accepted too.
fn bunzip_pieces(data: &[u8], size: usize) -> Result<Vec<u8>> {
    let stream = join_pieces(data).ok().filter(|s| s.starts_with(b"BZh"));
    let stream = stream.as_deref().unwrap_or(data);
    let mut out = crate::compress::bzip2::decompress(stream, size).map_err(corrupt)?;
    if out.len() < size {
        return Err(corrupt("compressed data ends early"));
    }
    out.truncate(size);
    Ok(out)
}

/// LZMA: length-prefixed pieces of one xz stream.
fn unxz_pieces(data: &[u8], size: usize) -> Result<Vec<u8>> {
    let stream = join_pieces(data)?;
    let mut out = crate::compress::lzma::decompress(&stream, size).map_err(|why| why.into_error(CODEC))?;
    if out.len() < size {
        return Err(corrupt("compressed data ends early"));
    }
    out.truncate(size);
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stored {
    Plain,
    Rle,
    Zip,
    BZip,
    Lzma,
}

impl Stored {
    fn parse(compression: Option<&str>) -> Result<Self> {
        Ok(match compression {
            None | Some("None") => Self::Plain,
            Some("RLE" | "RunlengthEncoded") => Self::Rle,
            Some("Zip") => Self::Zip,
            Some("BZip") => Self::BZip,
            Some("LZMA") => Self::Lzma,
            Some(_) => {
                return Err(unsupported(CODEC, "compression other than RLE, Zip, BZip and LZMA"));
            }
        })
    }

    /// The `size` bytes of pixel data of `pixels` pixels of `pixel_bytes` each.
    fn expand(self, data: &[u8], pixels: usize, pixel_bytes: usize) -> Result<std::borrow::Cow<'_, [u8]>> {
        let size = pixels * pixel_bytes;
        Ok(match self {
            Self::Plain => data.get(..size).ok_or_else(|| corrupt("truncated pixel data"))?.into(),
            Self::Rle => expand_runs(data, pixels, pixel_bytes)?.into(),
            Self::Zip => inflate_pieces(data, size)?.into(),
            Self::BZip => bunzip_pieces(data, size)?.into(),
            Self::Lzma => unxz_pieces(data, size)?.into(),
        })
    }
}

fn join_pieces(data: &[u8]) -> Result<Vec<u8>> {
    let mut stream = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let len = data
            .get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| corrupt("truncated compressed data"))?;
        let piece = data
            .get(at + 4..)
            .and_then(|rest| rest.get(..len))
            .ok_or_else(|| corrupt("truncated compressed data"))?;
        stream.extend_from_slice(piece);
        at += 4 + len;
    }
    Ok(stream)
}

struct Pseudo {
    width: u32,
    height: u32,
    depth: u32,
    colors: u32,
    matte: bool,
    stored: Stored,
}

/// `PseudoClass`: a colour map of `colors` RGB entries, then one index per pixel of `depth` bits (as `ImageMagick` reads
/// it, whatever the number of colours) followed by an alpha sample when there is a matte channel.
fn decode_pseudo(data: &[u8], p: &Pseudo, options: &Options) -> Result<Image> {
    let sample_bytes = match p.depth {
        8 => 1,
        16 => 2,
        _ => return Err(unsupported(CODEC, format!("{}-bit samples", p.depth))),
    };
    if p.colors == 0 || p.colors > 65536 {
        return Err(corrupt("bad number of colours"));
    }
    let channels = 3 + usize::from(p.matte);
    options.limits.check(p.width, p.height, channels, sample_bytes)?;
    let colors = p.colors as usize;
    let index_bytes = sample_bytes;
    let map_bytes = colors * 3 * sample_bytes;
    let map = data.get(..map_bytes).ok_or_else(|| corrupt("truncated colour map"))?;
    let pixels = p.width as usize * p.height as usize;
    let pixel_bytes = index_bytes + if p.matte { sample_bytes } else { 0 };
    let packed = p.stored.expand(&data[map_bytes..], pixels, pixel_bytes)?;
    let sample = |bytes: &[u8]| -> u16 {
        if sample_bytes == 1 {
            u16::from(bytes[0])
        } else {
            u16::from_be_bytes([bytes[0], bytes[1]])
        }
    };
    let gray = map
        .chunks_exact(3 * sample_bytes)
        .all(|e| e[..sample_bytes] == e[sample_bytes..2 * sample_bytes] && e[..sample_bytes] == e[2 * sample_bytes..]);
    let mut out: Vec<u16> = Vec::with_capacity(pixels * channels);
    for pixel in packed.chunks_exact(pixel_bytes) {
        let index = if index_bytes == 1 {
            usize::from(pixel[0])
        } else {
            usize::from(u16::from_be_bytes([pixel[0], pixel[1]]))
        };
        if index >= colors {
            return Err(corrupt("colour index outside the map"));
        }
        for c in 0..if gray { 1 } else { 3 } {
            out.push(sample(&map[(index * 3 + c) * sample_bytes..]));
        }
        if p.matte {
            out.push(sample(&pixel[index_bytes..]));
        }
    }
    let color = match (gray, p.matte) {
        (true, false) => ColorType::Gray,
        (true, true) => ColorType::GrayAlpha,
        (false, false) => ColorType::Rgb,
        (false, true) => ColorType::Rgba,
    };
    Image::from_samples(p.width, p.height, p.depth as u8, color, out)
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let end = header_end(bytes).ok_or_else(|| corrupt("no end of header"))?;
    let header = String::from_utf8_lossy(&bytes[..end - 2]);
    let get = |name: &str| pairs(&header).into_iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let number = |name: &str| -> Result<u32> {
        get(name)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| corrupt(&format!("missing or bad {name}")))
    };
    let (width, height) = (number("columns")?, number("rows")?);
    let depth = number("depth")?;
    if width == 0 || height == 0 {
        return Err(corrupt("empty image"));
    }
    let stored = Stored::parse(get("compression").as_deref())?;
    if get("class").is_some_and(|c| c == "PseudoClass") {
        let matte = get("matte").is_some_and(|m| m == "True")
            || get("alpha-trait").is_some_and(|a| a == "Blend" || a == "True");
        let layout = Pseudo {
            width,
            height,
            depth,
            colors: number("colors")?,
            matte,
            stored,
        };
        return decode_pseudo(&bytes[end..], &layout, options);
    }
    if get("class").is_some_and(|c| c != "DirectClass") {
        return Err(unsupported(CODEC, "colour class"));
    }
    let cmyk = get("colorspace").is_some_and(|c| c.eq_ignore_ascii_case("CMYK"));
    if get("scene").is_some_and(|s| s != "0") || get("iterations").is_some() && get("delay").is_some() {
        return Err(unsupported(CODEC, "image sequences"));
    }
    let channels = number("number-channels").unwrap_or(0) as usize;
    let color = match (cmyk, channels) {
        (false, 1) => ColorType::Gray,
        (false, 2) => ColorType::GrayAlpha,
        (false, 3) | (true, 4) => ColorType::Rgb,
        (false, 4) | (true, 5) => ColorType::Rgba,
        _ => return Err(unsupported(CODEC, "channel layout")),
    };
    let wide = match depth {
        8 => false,
        16 => true,
        _ => return Err(unsupported(CODEC, format!("{depth}-bit samples"))),
    };
    options.limits.check(width, height, channels, 1 + usize::from(wide))?;
    let count = width as usize * height as usize * channels;
    let data = stored.expand(&bytes[end..], count / channels, channels * (1 + usize::from(wide)))?;
    if wide {
        let samples: Vec<u16> = data.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect();
        let samples = if cmyk {
            cmyk_to_rgb(&samples, channels, 65535)
        } else {
            samples
        };
        Image::from_samples(width, height, 16, color, samples)
    } else if cmyk {
        let wide: Vec<u16> = data.iter().map(|&v| u16::from(v)).collect();
        let rgb = cmyk_to_rgb(&wide, channels, 255).into_iter().map(|v| v as u8).collect();
        Image::from_u8(width, height, color, rgb)
    } else {
        Image::from_u8(width, height, color, data.into_owned())
    }
}

/// `ImageMagick` stores CMYK(A) with 0 meaning no ink: R = (max - C) * (max - K) / max, alpha is kept.
fn cmyk_to_rgb(samples: &[u16], channels: usize, max: u32) -> Vec<u16> {
    let mut out = Vec::with_capacity(samples.len() / channels * (channels - 1));
    for px in samples.chunks_exact(channels) {
        let k = max - u32::from(px[3]).min(max);
        for &c in &px[..3] {
            let c = max - u32::from(c).min(max);
            out.push(((c * k + max / 2) / max) as u16);
        }
        if channels == 5 {
            out.push(px[4]);
        }
    }
    out
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, Compression::None)
}

pub fn encode_rle(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, Compression::Rle)
}

pub fn encode_zip(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, Compression::Zip)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Compression {
    None,
    Rle,
    Zip,
}

fn zip_rows(raw: &[u8], row_bytes: usize) -> Result<Vec<u8>> {
    use miniz_oxide::deflate::{
        CompressionLevel,
        core::{CompressorOxide, TDEFLFlush, TDEFLStatus, compress, create_comp_flags_from_zip_params},
    };
    let flags = create_comp_flags_from_zip_params(CompressionLevel::DefaultLevel as i32, 1, 0);
    let mut compressor = CompressorOxide::new(flags);
    let mut out = Vec::new();
    for row in raw.chunks(row_bytes.max(1)) {
        let mut piece = Vec::new();
        let mut input = row;
        loop {
            let mut buffer = [0u8; 4096];
            let (status, used, written) = compress(&mut compressor, input, &mut buffer, TDEFLFlush::Sync);
            piece.extend_from_slice(&buffer[..written]);
            input = &input[used..];
            if status != TDEFLStatus::Okay {
                return Err(corrupt("deflate failed"));
            }
            if input.is_empty() && written < buffer.len() {
                break;
            }
        }
        out.extend_from_slice(&(piece.len() as u32).to_be_bytes());
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

fn encode_with(image: &Image, compression: Compression) -> Result<Vec<u8>> {
    let rle = compression == Compression::Rle;
    if image.bits() != 8 && image.bits() != 16 {
        return Err(unsupported(CODEC, "only 8 and 16-bit images"));
    }
    let (kind, space, alpha) = match image.color() {
        ColorType::Gray => ("Grayscale", "Gray", "Undefined"),
        ColorType::GrayAlpha => ("GrayscaleAlpha", "Gray", "Blend"),
        ColorType::Rgb => ("TrueColor", "sRGB", "Undefined"),
        ColorType::Rgba => ("TrueColorAlpha", "sRGB", "Blend"),
        ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
    };
    let header = format!(
        "id=ImageMagick version=1.0\nclass=DirectClass colors=0 alpha-trait={alpha}{compression}\nnumber-channels={} number-meta-channels=0\ncolumns={} rows={} depth={}\ntype={kind}\ncolorspace={space}\n:\x1a",
        image.channels(),
        image.width(),
        image.height(),
        image.bits(),
        compression = match compression {
            Compression::None => "",
            Compression::Rle => " compression=RLE",
            Compression::Zip => " compression=Zip",
        },
    );
    let mut out = header.into_bytes();
    let raw: Vec<u8> = match image.pixels() {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) => v.iter().flat_map(|s| s.to_be_bytes()).collect(),
    };
    if compression == Compression::Zip {
        out.extend_from_slice(&zip_rows(
            &raw,
            image.width() as usize * image.channels() * (image.bits() / 8) as usize,
        )?);
        return Ok(out);
    }
    if !rle {
        out.extend_from_slice(&raw);
        return Ok(out);
    }
    let pixel_bytes = image.channels() * (image.bits() / 8) as usize;
    let mut pixels = raw.chunks_exact(pixel_bytes).peekable();
    while let Some(pixel) = pixels.next() {
        let mut run = 1u8;
        while run < u8::MAX && pixels.next_if_eq(&pixel).is_some() {
            run += 1;
        }
        out.extend_from_slice(pixel);
        out.push(run - 1);
    }
    Ok(out)
}
