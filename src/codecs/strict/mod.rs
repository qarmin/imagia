//! `Decode::strict`: container checks run before the decoder, for the formats where the decoders tolerate damage that a tool looking for broken files wants reported.

#[cfg(any(feature = "icns", feature = "ico"))]
mod icon;
#[cfg(any(feature = "avif", feature = "heif"))]
mod iloc;
#[cfg(feature = "jpeg2000")]
mod jp2;
#[cfg(any(feature = "jpeg", feature = "jpeg-lossless", feature = "jpeg-ls"))]
mod jpeg;
#[cfg(feature = "png")]
mod png;
#[cfg(feature = "tiff")]
mod tiff;

use crate::{Error, Format, Result};

#[allow(dead_code, reason = "only the enabled formats use it")]
fn broken(codec: &'static str, message: &str) -> Error {
    Error::corrupt(codec, message)
}

#[allow(unused_variables, reason = "only the enabled formats read the bytes")]
#[allow(clippy::unnecessary_wraps, reason = "only the enabled formats can fail")]
pub(crate) fn check(format: Format, bytes: &[u8]) -> Result<()> {
    match format {
        #[cfg(feature = "png")]
        Format::Png => png::check(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::check(bytes),
        #[cfg(feature = "jpeg-lossless")]
        Format::JpegLossless => jpeg::check(bytes),
        #[cfg(feature = "jpeg-ls")]
        Format::JpegLs => jpeg::check_jpeg_ls(bytes),
        #[cfg(feature = "gif")]
        Format::Gif => gif(bytes),
        #[cfg(feature = "webp")]
        Format::Webp => webp(bytes),
        #[cfg(feature = "bmp")]
        Format::Bmp => bmp(bytes),
        #[cfg(feature = "tiff")]
        Format::Tiff => tiff::check(bytes),
        #[cfg(feature = "qoi")]
        Format::Qoi => qoi(bytes),
        #[cfg(feature = "pnm")]
        Format::Pnm => pnm(bytes),
        #[cfg(feature = "dds")]
        Format::Dds => dds(bytes),
        #[cfg(feature = "psd")]
        Format::Psd => psd(bytes),
        #[cfg(feature = "icns")]
        Format::Icns => icon::icns(bytes),
        #[cfg(feature = "ico")]
        Format::Ico => icon::ico(bytes),
        #[cfg(feature = "tga")]
        Format::Tga => super::tga::strict(bytes),
        #[cfg(feature = "dpx")]
        Format::Dpx => super::dpx::strict(bytes),
        #[cfg(any(feature = "avif", feature = "heif", feature = "jxl", feature = "jpeg2000"))]
        Format::Avif | Format::Heif | Format::Jxl | Format::Jpeg2000 => boxes(format, bytes),
        _ => Ok(()),
    }
}

/// Every anomaly `check` would stop at: all of them for PNG, JPEG and TIFF, the first one for the other formats.
#[allow(unused_variables, reason = "only the enabled formats read the bytes")]
pub(crate) fn anomalies(format: Format, bytes: &[u8]) -> Vec<Error> {
    match format {
        #[cfg(feature = "png")]
        Format::Png => png::anomalies(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::anomalies(bytes),
        #[cfg(feature = "tiff")]
        Format::Tiff => tiff::anomalies(bytes),
        _ => check(format, bytes).err().into_iter().collect(),
    }
}

/// HEIF/AVIF: the decoded picture has the size the container declares (`ispe` with `clap` and `irot` applied).
#[cfg(any(feature = "avif", feature = "heif"))]
pub(crate) fn declared_size(
    options: &crate::codecs::DecodeOptions,
    codec: &'static str,
    declared: (u32, u32),
    decoded: (u32, u32),
) -> Result<()> {
    if options.strict && declared != decoded {
        return Err(broken(codec, "decoded size differs from the declared image size"));
    }
    Ok(())
}

/// ISO BMFF style boxes (HEIF, AVIF, JPEG XL container, JPEG 2000 JP2): every box has a sane size inside its parent (nested ones of HEIF/AVIF `meta`, `moov` and friends and JP2 `jp2h` too) and the last top-level one ends at the end of the file; bare codestreams are not checked.
#[cfg(any(feature = "avif", feature = "heif", feature = "jxl", feature = "jpeg2000"))]
fn boxes(format: Format, bytes: &[u8]) -> Result<()> {
    let codec = format.feature();
    let bad = |m: &str| broken(codec, m);
    let is_codestream = bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(&[0xFF, 0x4F]);
    if is_codestream {
        return if format == Format::Jpeg2000 && bytes.starts_with(&[0xFF, 0x4F]) && !bytes.ends_with(&[0xFF, 0xD9]) {
            Err(bad("codestream does not end with EOC"))
        } else {
            Ok(())
        };
    }
    walk(format, bytes, true, 0)?;
    #[cfg(any(feature = "avif", feature = "heif"))]
    if matches!(format, Format::Avif | Format::Heif) {
        iloc::check(codec, bytes)?;
    }
    #[cfg(feature = "jpeg2000")]
    if format == Format::Jpeg2000 {
        jp2::check(codec, bytes)?;
    }
    #[cfg(feature = "jxl")]
    if format == Format::Jxl {
        jxl_container(bytes)?;
    }
    Ok(())
}

/// JPEG XL container: signature box, `ftyp` with the `jxl ` brand, then either one `jxlc` or numbered `jxlp` boxes (indices in order, the last one flagged) that together start with the codestream signature.
#[cfg(feature = "jxl")]
fn jxl_container(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("jxl", m);
    if !bytes.starts_with(&[0, 0, 0, 12, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A]) {
        return Err(bad("bad signature box").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut at = 12;
    let (mut seen_ftyp, mut whole, mut partial, mut next_index, mut finished) = (false, false, false, 0u32, false);
    let mut stream_start: Option<&[u8]> = None;
    while at < bytes.len() {
        let size = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let kind = &bytes[at + 4..at + 8];
        let (header, len) = match size {
            0 => (8, bytes.len() - at),
            1 => {
                let large = bytes
                    .get(at + 8..at + 16)
                    .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
                let len = u64::from_be_bytes(
                    large
                        .try_into()
                        .map_err(|_| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?,
                );
                (16, usize::try_from(len).map_err(|_| bad("box too large"))?)
            }
            n => (8, n),
        };
        let payload = &bytes[at + header..at + len];
        if !seen_ftyp {
            if kind != b"ftyp" || !payload.starts_with(b"jxl ") {
                return Err(bad("second box is not ftyp with the jxl brand"));
            }
            seen_ftyp = true;
        } else if kind == b"jxlc" {
            if partial || whole {
                return Err(bad("jxlc after other codestream boxes"));
            }
            whole = true;
            stream_start = Some(payload);
        } else if kind == b"jxlp" {
            if whole || finished {
                return Err(bad("jxlp after the last codestream box"));
            }
            let index = payload
                .get(..4)
                .ok_or_else(|| bad("jxlp box too short").with_kind(crate::ErrorKind::Truncated))?;
            let index = u32::from_be_bytes([index[0], index[1], index[2], index[3]]);
            if index & 0x7FFF_FFFF != next_index {
                return Err(bad("jxlp boxes out of order"));
            }
            next_index += 1;
            finished = index & 0x8000_0000 != 0;
            partial = true;
            if stream_start.is_none() && payload.len() > 4 {
                stream_start = Some(&payload[4..]);
            }
        }
        at += len;
    }
    if !seen_ftyp || !(whole || partial) {
        return Err(bad("no codestream box"));
    }
    if partial && !finished {
        return Err(bad("last jxlp box is not flagged as last"));
    }
    if !stream_start.is_some_and(|s| s.starts_with(&[0xFF, 0x0A])) {
        return Err(bad("codestream signature missing").with_kind(crate::ErrorKind::BadHeader));
    }
    Ok(())
}

/// Boxes whose payload is a list of boxes (`meta` has a 4 byte version and flags first).
#[cfg(any(feature = "avif", feature = "heif", feature = "jxl", feature = "jpeg2000"))]
fn child_offset(format: Format, kind: &[u8]) -> Option<usize> {
    match format {
        Format::Avif | Format::Heif => match kind {
            b"meta" => Some(4),
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"dinf" | b"iprp" | b"ipco" | b"edts" | b"grpl" => {
                Some(0)
            }
            _ => None,
        },
        Format::Jpeg2000 => (kind == b"jp2h").then_some(0),
        _ => None,
    }
}

#[cfg(any(feature = "avif", feature = "heif", feature = "jxl", feature = "jpeg2000"))]
fn walk(format: Format, bytes: &[u8], top: bool, depth: usize) -> Result<()> {
    let bad = |m: &str| broken(format.feature(), m);
    let mut at = 0usize;
    let mut first = top;
    while at < bytes.len() {
        let head = bytes
            .get(at..at + 8)
            .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
        let kind = &head[4..8];
        if first && matches!(format, Format::Avif | Format::Heif) && kind != b"ftyp" {
            return Err(bad("first box is not ftyp"));
        }
        first = false;
        let (len, header) = match size {
            0 => ((bytes.len() - at) as u64, 8),
            1 => {
                let large = bytes
                    .get(at + 8..at + 16)
                    .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
                (
                    u64::from_be_bytes(
                        large
                            .try_into()
                            .map_err(|_| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?,
                    ),
                    16,
                )
            }
            n => (n, 8),
        };
        if len < header {
            return Err(bad("box smaller than its header").with_kind(crate::ErrorKind::BadHeader));
        }
        if len > (bytes.len() - at) as u64 {
            return Err(bad("box extends past the end of the file").with_kind(crate::ErrorKind::Truncated));
        }
        let end = at + len as usize;
        if let Some(skip) = child_offset(format, kind)
            && depth < 8
        {
            let inner = bytes
                .get(at + header as usize + skip..end)
                .ok_or_else(|| bad("box too short for its children").with_kind(crate::ErrorKind::Truncated))?;
            walk(format, inner, false, depth + 1)?;
        }
        at = end;
    }
    Ok(())
}

/// Every block is complete, the stream ends with the trailer byte and nothing follows it.
#[cfg(feature = "gif")]
fn gif(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("gif", m);
    let sub_blocks = |mut at: usize| -> Result<usize> {
        loop {
            let size = usize::from(
                *bytes
                    .get(at)
                    .ok_or_else(|| bad("truncated data block").with_kind(crate::ErrorKind::Truncated))?,
            );
            at += 1 + size;
            if size == 0 {
                return Ok(at);
            }
        }
    };
    let flags = *bytes
        .get(10)
        .ok_or_else(|| bad("truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut at = 13 + table(flags);
    loop {
        match *bytes
            .get(at)
            .ok_or_else(|| bad("missing trailer").with_kind(crate::ErrorKind::Truncated))?
        {
            0x3B => {
                return if at + 1 == bytes.len() {
                    Ok(())
                } else {
                    Err(bad("data after the trailer"))
                };
            }
            0x21 => at = sub_blocks(at + 2)?,
            0x2C => {
                let flags = *bytes
                    .get(at + 9)
                    .ok_or_else(|| bad("truncated image descriptor").with_kind(crate::ErrorKind::Truncated))?;
                at = sub_blocks(at + 11 + table(flags))?;
            }
            _ => return Err(bad("unknown block")),
        }
        if at > bytes.len() {
            return Err(bad("truncated data block").with_kind(crate::ErrorKind::Truncated));
        }
    }
}

/// The RIFF size matches the file (one pad byte allowed).
#[cfg(feature = "webp")]
fn webp(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("webp", m);
    let size = bytes
        .get(4..8)
        .ok_or_else(|| bad("truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let end = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize + 8;
    if bytes.len() < end {
        return Err(bad("file is shorter than the RIFF size").with_kind(crate::ErrorKind::Truncated));
    }
    if bytes.len() > end + (end & 1) {
        return Err(bad("data after the RIFF chunk"));
    }
    Ok(())
}

/// The file size field (0 means "not set") matches the file.
#[cfg(feature = "bmp")]
fn bmp(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("bmp", m);
    if !bytes.starts_with(b"BM") {
        return Err(bad("bad signature").with_kind(crate::ErrorKind::BadHeader));
    }
    let size = bytes
        .get(2..6)
        .ok_or_else(|| bad("truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
    if size == 0 || size == bytes.len() {
        Ok(())
    } else if size > bytes.len() {
        Err(bad("file is shorter than the size field").with_kind(crate::ErrorKind::Truncated))
    } else {
        Err(bad("data after the size given in the header").with_kind(crate::ErrorKind::BadHeader))
    }
}

/// The stream ends with the 8-byte end marker (seven zero bytes and a one) and nothing follows it.
#[cfg(feature = "qoi")]
fn qoi(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 22 || !bytes.ends_with(&[0, 0, 0, 0, 0, 0, 0, 1]) {
        return Err(broken("qoi", "missing end marker").with_kind(crate::ErrorKind::Truncated));
    }
    Ok(())
}

/// The four length-prefixed sections fit in the file; raw image data has exactly `channels * height * row` bytes and RLE data ends where its byte counts say. ZIP data is not checked.
#[cfg(feature = "psd")]
fn psd(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("psd", m);
    let head = bytes
        .get(..26)
        .ok_or_else(|| bad("truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let big = match u16::from_be_bytes([head[4], head[5]]) {
        1 => false,
        2 => true,
        _ => return Err(bad("bad version")),
    };
    let channels = u64::from(u16::from_be_bytes([head[12], head[13]]));
    let height = u64::from(u32::from_be_bytes([head[14], head[15], head[16], head[17]]));
    let width = u64::from(u32::from_be_bytes([head[18], head[19], head[20], head[21]]));
    let depth = u64::from(u16::from_be_bytes([head[22], head[23]]));
    let be = |at: usize, len: usize| -> Option<u64> {
        bytes
            .get(at..at.checked_add(len)?)
            .map(|b| b.iter().fold(0, |n, &x| n << 8 | u64::from(x)))
    };
    let mut at = 26_u64;
    for (index, width_of_length) in [(0, 4), (1, 4), (2, if big { 8 } else { 4 })] {
        let length = be(at as usize, width_of_length)
            .ok_or_else(|| bad("truncated section length").with_kind(crate::ErrorKind::Truncated))?;
        at = at.saturating_add(width_of_length as u64).saturating_add(length);
        if at > bytes.len() as u64 {
            return Err(bad(["color mode data", "image resources", "layer and mask info"][index]));
        }
    }
    let at = at as usize;
    let compression = be(at, 2).ok_or_else(|| bad("missing image data"))?;
    let body = at + 2;
    let expected = match compression {
        0 => body as u64 + channels * height * (width * depth).div_ceil(8),
        1 => {
            let count_size = if big { 4 } else { 2 };
            let table = channels * height;
            let mut total = body as u64 + table * count_size as u64;
            for row in 0..table {
                let count = be(body + (row as usize) * count_size, count_size)
                    .ok_or_else(|| bad("truncated row counts").with_kind(crate::ErrorKind::Truncated))?;
                total += count;
            }
            total
        }
        _ => return Ok(()),
    };
    match (bytes.len() as u64).cmp(&expected) {
        std::cmp::Ordering::Less => {
            Err(bad("file is shorter than the image data").with_kind(crate::ErrorKind::Truncated))
        }
        std::cmp::Ordering::Greater => Err(bad("data after the image data")),
        std::cmp::Ordering::Equal => Ok(()),
    }
}

#[cfg(feature = "pnm")]
struct PnmTokens<'a> {
    bytes: &'a [u8],
    at: usize,
}

#[cfg(feature = "pnm")]
impl<'a> PnmTokens<'a> {
    fn token(&mut self) -> Option<&'a [u8]> {
        loop {
            match *self.bytes.get(self.at)? {
                b'#' => {
                    while *self.bytes.get(self.at)? != b'\n' {
                        self.at += 1;
                    }
                }
                b if b.is_ascii_whitespace() => self.at += 1,
                _ => break,
            }
        }
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(|b| !b.is_ascii_whitespace()) {
            self.at += 1;
        }
        Some(&self.bytes[start..self.at])
    }

    fn number(&mut self) -> Option<u64> {
        std::str::from_utf8(self.token()?).ok()?.parse().ok()
    }
}

/// Binary PNM, PAM and PFM files hold exactly the header and the raster; ASCII files may only end in white space.
#[cfg(feature = "pnm")]
fn pnm(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("pnm", m);
    let mut tokens = PnmTokens { bytes, at: 0 };
    let magic = tokens
        .token()
        .ok_or_else(|| bad("missing magic").with_kind(crate::ErrorKind::BadHeader))?;
    let missing = || bad("truncated header").with_kind(crate::ErrorKind::Truncated);
    let expected = match magic {
        b"P1" | b"P2" | b"P3" => {
            let width = tokens.number().ok_or_else(missing)?;
            let height = tokens.number().ok_or_else(missing)?;
            if magic != b"P1" {
                tokens.number().ok_or_else(missing)?;
            }
            let channels = if magic == b"P3" { 3 } else { 1 };
            let mut count = 0;
            while let Some(token) = tokens.token() {
                count += if magic == b"P1" { token.len() as u64 } else { 1 };
            }
            return match count.cmp(&(width * height * channels)) {
                std::cmp::Ordering::Less => {
                    Err(bad("fewer samples than the header says").with_kind(crate::ErrorKind::BadHeader))
                }
                std::cmp::Ordering::Greater => {
                    Err(bad("more samples than the header says").with_kind(crate::ErrorKind::BadHeader))
                }
                std::cmp::Ordering::Equal => Ok(()),
            };
        }
        b"P4" => {
            let width = tokens.number().ok_or_else(missing)?;
            let height = tokens.number().ok_or_else(missing)?;
            width.div_ceil(8) * height
        }
        b"P5" | b"P6" => {
            let width = tokens.number().ok_or_else(missing)?;
            let height = tokens.number().ok_or_else(missing)?;
            let maxval = tokens.number().ok_or_else(missing)?;
            let channels = if magic == b"P5" { 1 } else { 3 };
            width * height * channels * if maxval > 255 { 2 } else { 1 }
        }
        b"Pf" | b"PF" => {
            let width = tokens.number().ok_or_else(missing)?;
            let height = tokens.number().ok_or_else(missing)?;
            tokens.token().ok_or_else(missing)?;
            width * height * if magic == b"Pf" { 4 } else { 12 }
        }
        b"P7" => {
            let (mut width, mut height, mut depth, mut maxval) = (0, 0, 0, 0);
            loop {
                match tokens.token().ok_or_else(missing)? {
                    b"ENDHDR" => break,
                    b"WIDTH" => width = tokens.number().ok_or_else(missing)?,
                    b"HEIGHT" => height = tokens.number().ok_or_else(missing)?,
                    b"DEPTH" => depth = tokens.number().ok_or_else(missing)?,
                    b"MAXVAL" => maxval = tokens.number().ok_or_else(missing)?,
                    b"TUPLTYPE" => {
                        while bytes.get(tokens.at).is_some_and(|b| *b != b'\n') {
                            tokens.at += 1;
                        }
                    }
                    _ => {}
                }
            }
            width * height * depth * if maxval > 255 { 2 } else { 1 }
        }
        _ => return Ok(()),
    };
    let data = bytes.len().saturating_sub(tokens.at + 1) as u64;
    match data.cmp(&expected) {
        std::cmp::Ordering::Less => Err(bad("file is shorter than the raster").with_kind(crate::ErrorKind::Truncated)),
        std::cmp::Ordering::Greater => Err(bad("data after the raster")),
        std::cmp::Ordering::Equal => Ok(()),
    }
}

/// DDS: the file holds exactly the mip chain, faces and array slices the header announces.
#[cfg(feature = "dds")]
fn dds(bytes: &[u8]) -> Result<()> {
    match super::dds::expected_len(bytes)? {
        Some(expected) if expected > bytes.len() => Err(broken(
            "dds",
            &format!(
                "file is shorter than the mip chain ({} of {expected} bytes)",
                bytes.len()
            ),
        )
        .with_kind(crate::ErrorKind::Truncated)),
        Some(expected) if expected < bytes.len() => Err(broken(
            "dds",
            &format!("data after the mip chain ({} of {expected} bytes)", bytes.len()),
        )),
        _ => Ok(()),
    }
}
