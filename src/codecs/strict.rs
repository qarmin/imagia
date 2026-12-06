//! `Decode::strict`: container checks run before the decoder, for the formats where the decoders tolerate damage that a tool looking for broken files wants reported.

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
        Format::Png => png(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg(bytes),
        #[cfg(feature = "gif")]
        Format::Gif => gif(bytes),
        #[cfg(feature = "webp")]
        Format::Webp => webp(bytes),
        #[cfg(feature = "bmp")]
        Format::Bmp => bmp(bytes),
        #[cfg(feature = "tiff")]
        Format::Tiff => tiff(bytes),
        #[cfg(feature = "qoi")]
        Format::Qoi => qoi(bytes),
        #[cfg(feature = "farbfeld")]
        Format::Farbfeld => farbfeld(bytes),
        #[cfg(feature = "pnm")]
        Format::Pnm => pnm(bytes),
        #[cfg(feature = "dds")]
        Format::Dds => dds(bytes),
        #[cfg(feature = "psd")]
        Format::Psd => psd(bytes),
        #[cfg(feature = "tga")]
        Format::Tga => super::tga::strict(bytes),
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
        Format::Png => png_anomalies(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg_anomalies(bytes),
        #[cfg(feature = "tiff")]
        Format::Tiff => tiff_anomalies(bytes),
        _ => check(format, bytes).err().into_iter().collect(),
    }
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
        return Err(bad("bad signature box"));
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
                let large = bytes.get(at + 8..at + 16).ok_or_else(|| bad("truncated box header"))?;
                let len = u64::from_be_bytes(large.try_into().map_err(|_| bad("truncated box header"))?);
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
            let index = payload.get(..4).ok_or_else(|| bad("jxlp box too short"))?;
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
        return Err(bad("codestream signature missing"));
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
        let head = bytes.get(at..at + 8).ok_or_else(|| bad("truncated box header"))?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
        let kind = &head[4..8];
        if first && matches!(format, Format::Avif | Format::Heif) && kind != b"ftyp" {
            return Err(bad("first box is not ftyp"));
        }
        first = false;
        let (len, header) = match size {
            0 => ((bytes.len() - at) as u64, 8),
            1 => {
                let large = bytes.get(at + 8..at + 16).ok_or_else(|| bad("truncated box header"))?;
                (
                    u64::from_be_bytes(large.try_into().map_err(|_| bad("truncated box header"))?),
                    16,
                )
            }
            n => (n, 8),
        };
        if len < header {
            return Err(bad("box smaller than its header"));
        }
        if len > (bytes.len() - at) as u64 {
            return Err(bad("box extends past the end of the file"));
        }
        let end = at + len as usize;
        if let Some(skip) = child_offset(format, kind)
            && depth < 8
        {
            let inner = bytes
                .get(at + header as usize + skip..end)
                .ok_or_else(|| bad("box too short for its children"))?;
            walk(format, inner, false, depth + 1)?;
        }
        at = end;
    }
    Ok(())
}

/// Every chunk (ancillary ones too) has a valid CRC, the file ends with IEND and nothing follows it.
#[cfg(feature = "png")]
fn png(bytes: &[u8]) -> Result<()> {
    png_anomalies(bytes).into_iter().next().map_or(Ok(()), Err)
}

/// Every bad CRC (with its chunk offset), then a cut chunk, a missing IEND or data after it; stops at a chunk that does not fit in the file.
#[cfg(feature = "png")]
fn png_anomalies(bytes: &[u8]) -> Vec<Error> {
    let bad = |m: &str| broken("png", m);
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return vec![bad("bad signature")];
    }
    let mut found = Vec::new();
    let mut at = 8;
    loop {
        let Some(head) = bytes.get(at..at + 8) else {
            found.push(bad("missing IEND chunk"));
            return found;
        };
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let (Some(body), Some(crc)) = (bytes.get(at + 8..at + 8 + len), bytes.get(at + 8 + len..at + 12 + len)) else {
            found.push(bad("truncated chunk"));
            return found;
        };
        if u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) != super::png::crc32(&[kind, body]) {
            found.push(bad(&format!(
                "bad CRC in {} at offset {at}",
                String::from_utf8_lossy(kind)
            )));
        }
        at += 12 + len;
        if kind == b"IEND" {
            if at != bytes.len() {
                found.push(bad("data after IEND"));
            }
            return found;
        }
    }
}

/// Walks the markers: the entropy-coded data of every scan ends at a marker and the last marker is EOI; bytes after EOI are reported.
#[cfg(feature = "jpeg")]
fn jpeg(bytes: &[u8]) -> Result<()> {
    jpeg_anomalies(bytes).into_iter().next().map_or(Ok(()), Err)
}

/// A bad restart count of a scan does not stop the walk, so every scan is listed; a structural error or data after EOI ends the list.
#[cfg(feature = "jpeg")]
fn jpeg_anomalies(bytes: &[u8]) -> Vec<Error> {
    let mut found = Vec::new();
    let bad = |m: &str| broken("jpeg", m);
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return vec![bad("no SOI marker")];
    }
    let mut at = 2;
    let mut frame: Option<Frame> = None;
    let mut interval = 0usize;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if bytes.get(at) != Some(&0xFF) || at + 1 >= bytes.len() {
            let message = if at >= bytes.len() || at + 1 >= bytes.len() {
                "missing EOI marker"
            } else {
                "garbage between markers"
            };
            found.push(bad(message));
            return found;
        }
        let marker = bytes[at + 1];
        at += 2;
        match marker {
            0xD9 => {
                if !bytes[at..].iter().all(|&b| b == 0) {
                    found.push(bad("data after EOI"));
                }
                return found;
            }
            0x01 | 0xD0..=0xD8 => {}
            _ => {
                let Some(len) = bytes.get(at..at + 2) else {
                    found.push(bad("truncated segment"));
                    return found;
                };
                let len = usize::from(u16::from_be_bytes([len[0], len[1]]));
                if len < 2 || at + len > bytes.len() {
                    found.push(bad("truncated segment"));
                    return found;
                }
                let segment = &bytes[at + 2..at + len];
                match marker {
                    0xC0 | 0xC1 | 0xC2 | 0xC9 | 0xCA => frame = Frame::parse(segment),
                    0xDD if segment.len() >= 2 => interval = usize::from(u16::from_be_bytes([segment[0], segment[1]])),
                    _ => {}
                }
                at += len;
                if marker == 0xDA {
                    let Some((end, restarts)) = scan_end(bytes, at) else {
                        found.push(bad("restart markers out of sequence"));
                        return found;
                    };
                    let expected = frame.as_ref().and_then(|f| f.restarts(segment, interval));
                    if expected.is_some_and(|e| e != restarts) {
                        found.push(bad("restart marker count does not match the restart interval"));
                    }
                    at = end;
                }
            }
        }
    }
}

#[cfg(feature = "jpeg")]
struct Frame {
    width: usize,
    height: usize,
    components: Vec<(u8, usize, usize)>,
}

#[cfg(feature = "jpeg")]
impl Frame {
    fn parse(segment: &[u8]) -> Option<Self> {
        let count = usize::from(*segment.get(5)?);
        let height = usize::from(u16::from_be_bytes([segment[1], segment[2]]));
        let width = usize::from(u16::from_be_bytes([segment[3], segment[4]]));
        let mut components = Vec::new();
        for c in segment.get(6..6 + 3 * count)?.as_chunks::<3>().0 {
            let (h, v) = (usize::from(c[1] >> 4), usize::from(c[1] & 15));
            if h == 0 || v == 0 {
                return None;
            }
            components.push((c[0], h, v));
        }
        (width > 0 && height > 0 && !components.is_empty()).then_some(Self {
            width,
            height,
            components,
        })
    }

    /// Restart markers a complete scan holds; `None` when the layout is unclear.
    fn restarts(&self, scan: &[u8], interval: usize) -> Option<usize> {
        if interval == 0 {
            return Some(0);
        }
        let count = usize::from(*scan.first()?);
        let h_max = self.components.iter().map(|c| c.1).max()?;
        let v_max = self.components.iter().map(|c| c.2).max()?;
        let units = if count == 1 {
            let id = *scan.get(1)?;
            let &(_, h, v) = self.components.iter().find(|c| c.0 == id)?;
            (self.width * h).div_ceil(h_max).div_ceil(8) * (self.height * v).div_ceil(v_max).div_ceil(8)
        } else {
            self.width.div_ceil(8 * h_max) * self.height.div_ceil(8 * v_max)
        };
        Some(units.div_ceil(interval) - 1)
    }
}

/// End of the entropy-coded data at `at` and its restart marker count; `None` when the markers do not count 0 to 7 in order.
#[cfg(feature = "jpeg")]
fn scan_end(bytes: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut expected = 0u8;
    let mut restarts = 0usize;
    while let Some(&b) = bytes.get(at) {
        if b == 0xFF {
            match bytes.get(at + 1) {
                Some(0x00) => at += 2,
                Some(&m @ 0xD0..=0xD7) => {
                    if m - 0xD0 != expected {
                        return None;
                    }
                    expected = (expected + 1) % 8;
                    restarts += 1;
                    at += 2;
                }
                _ => return Some((at, restarts)),
            }
        } else {
            at += 1;
        }
    }
    Some((at, restarts))
}

/// Every block is complete, the stream ends with the trailer byte and nothing follows it.
#[cfg(feature = "gif")]
fn gif(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("gif", m);
    let sub_blocks = |mut at: usize| -> Result<usize> {
        loop {
            let size = usize::from(*bytes.get(at).ok_or_else(|| bad("truncated data block"))?);
            at += 1 + size;
            if size == 0 {
                return Ok(at);
            }
        }
    };
    let flags = *bytes.get(10).ok_or_else(|| bad("truncated header"))?;
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut at = 13 + table(flags);
    loop {
        match *bytes.get(at).ok_or_else(|| bad("missing trailer"))? {
            0x3B => {
                return if at + 1 == bytes.len() {
                    Ok(())
                } else {
                    Err(bad("data after the trailer"))
                };
            }
            0x21 => at = sub_blocks(at + 2)?,
            0x2C => {
                let flags = *bytes.get(at + 9).ok_or_else(|| bad("truncated image descriptor"))?;
                at = sub_blocks(at + 11 + table(flags))?;
            }
            _ => return Err(bad("unknown block")),
        }
        if at > bytes.len() {
            return Err(bad("truncated data block"));
        }
    }
}

/// The RIFF size matches the file (one pad byte allowed).
#[cfg(feature = "webp")]
fn webp(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("webp", m);
    let size = bytes.get(4..8).ok_or_else(|| bad("truncated header"))?;
    let end = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize + 8;
    if bytes.len() < end {
        return Err(bad("file is shorter than the RIFF size"));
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
        return Err(bad("bad signature"));
    }
    let size = bytes.get(2..6).ok_or_else(|| bad("truncated header"))?;
    let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
    if size == 0 || size == bytes.len() {
        Ok(())
    } else if size > bytes.len() {
        Err(bad("file is shorter than the size field"))
    } else {
        Err(bad("data after the size given in the header"))
    }
}

/// The IFD chain stays inside the file and has no loop, every entry's out-of-line value lies inside the file, and so does every strip and tile (offset plus byte count).
#[cfg(feature = "tiff")]
fn tiff(bytes: &[u8]) -> Result<()> {
    tiff_anomalies(bytes).into_iter().next().map_or(Ok(()), Err)
}

/// Every out-of-line value and every strip or tile list outside the file, then the structural error that ended the walk, if any.
#[cfg(feature = "tiff")]
fn tiff_anomalies(bytes: &[u8]) -> Vec<Error> {
    let mut found = Vec::new();
    if let Err(error) = tiff_walk(bytes, &mut found) {
        found.push(error);
    }
    found
}

#[cfg(feature = "tiff")]
fn tiff_walk(bytes: &[u8], found: &mut Vec<Error>) -> Result<()> {
    let bad = |m: &str| broken("tiff", m);
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(bad("bad byte order mark")),
    };
    let u16_at = |at: usize| -> Result<u64> {
        let b = bytes.get(at..at + 2).ok_or_else(|| bad("truncated IFD"))?;
        Ok(u64::from(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }))
    };
    let u32_at = |at: usize| -> Result<u64> {
        let b: [u8; 4] = bytes
            .get(at..at + 4)
            .ok_or_else(|| bad("truncated IFD"))?
            .try_into()
            .unwrap_or_default();
        Ok(u64::from(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }))
    };
    let u64_at = |at: usize| -> Result<u64> {
        let b: [u8; 8] = bytes
            .get(at..at + 8)
            .ok_or_else(|| bad("truncated IFD"))?
            .try_into()
            .unwrap_or_default();
        Ok(if little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    };
    let big = match u16_at(2)? {
        42 => false,
        43 => true,
        _ => return Err(bad("bad version")),
    };
    let (mut next, inline) = if big { (u64_at(8)?, 8) } else { (u32_at(4)?, 4) };
    let entry_len = if big { 20 } else { 12 };
    let mut seen = Vec::new();
    while next != 0 {
        if seen.contains(&next) {
            return Err(bad("loop in the IFD chain"));
        }
        seen.push(next);
        let at = usize::try_from(next).map_err(|_| bad("IFD offset out of range"))?;
        let (count, head) = if big { (u64_at(at)?, 8) } else { (u16_at(at)?, 2) };
        let entries = at + head;
        let mut chunks: [Vec<u64>; 4] = Default::default();
        for i in 0..usize::try_from(count).map_err(|_| bad("too many entries"))? {
            let entry = entries + i * entry_len;
            let kind = u16_at(entry + 2)?;
            let (n, value) = if big {
                (u64_at(entry + 4)?, entry + 12)
            } else {
                (u32_at(entry + 4)?, entry + 8)
            };
            let unit = match kind {
                1 | 2 | 6 | 7 | 16 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 | 17 | 18 => 8,
                _ => continue,
            };
            let total = n.checked_mul(unit).ok_or_else(|| bad("entry too large"))?;
            let data = if total > inline {
                let offset = if big { u64_at(value)? } else { u32_at(value)? };
                if offset.checked_add(total).is_none_or(|end| end > bytes.len() as u64) {
                    found.push(bad("entry value outside the file"));
                    continue;
                }
                usize::try_from(offset).map_err(|_| bad("entry offset out of range"))?
            } else {
                value
            };
            let slot = match u16_at(entry)? {
                273 => 0,
                279 => 1,
                324 => 2,
                325 => 3,
                _ => continue,
            };
            let width = usize::try_from(unit).unwrap_or(1);
            if !matches!(kind, 3 | 4 | 16) {
                continue;
            }
            for k in 0..usize::try_from(n).map_err(|_| bad("too many entries"))? {
                let at = data + k * width;
                chunks[slot].push(match width {
                    2 => u16_at(at)?,
                    4 => u32_at(at)?,
                    _ => u64_at(at)?,
                });
            }
        }
        for (offsets, lengths) in [(&chunks[0], &chunks[1]), (&chunks[2], &chunks[3])] {
            if offsets.len() == lengths.len()
                && offsets
                    .iter()
                    .zip(lengths)
                    .any(|(&o, &l)| o.checked_add(l).is_none_or(|end| end > bytes.len() as u64))
            {
                found.push(bad("strip or tile outside the file"));
            }
        }
        let link = entries + usize::try_from(count).map_err(|_| bad("too many entries"))? * entry_len;
        next = if big { u64_at(link)? } else { u32_at(link)? };
    }
    Ok(())
}

/// The stream ends with the 8-byte end marker (seven zero bytes and a one) and nothing follows it.
#[cfg(feature = "qoi")]
fn qoi(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 22 || !bytes.ends_with(&[0, 0, 0, 0, 0, 0, 0, 1]) {
        return Err(broken("qoi", "missing end marker"));
    }
    Ok(())
}

/// The file holds exactly the header and `width * height` 8-byte pixels.
#[cfg(feature = "farbfeld")]
fn farbfeld(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("farbfeld", m);
    let head = bytes.get(8..16).ok_or_else(|| bad("truncated header"))?;
    let width = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
    let height = u64::from(u32::from_be_bytes([head[4], head[5], head[6], head[7]]));
    let expected = 16 + width * height * 8;
    match (bytes.len() as u64).cmp(&expected) {
        std::cmp::Ordering::Less => Err(bad("file is shorter than the pixel data")),
        std::cmp::Ordering::Greater => Err(bad("data after the pixels")),
        std::cmp::Ordering::Equal => Ok(()),
    }
}

/// The four length-prefixed sections fit in the file; raw image data has exactly `channels * height * row` bytes and RLE data ends where its byte counts say. ZIP data is not checked.
#[cfg(feature = "psd")]
fn psd(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("psd", m);
    let head = bytes.get(..26).ok_or_else(|| bad("truncated header"))?;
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
        let length = be(at as usize, width_of_length).ok_or_else(|| bad("truncated section length"))?;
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
                let count =
                    be(body + (row as usize) * count_size, count_size).ok_or_else(|| bad("truncated row counts"))?;
                total += count;
            }
            total
        }
        _ => return Ok(()),
    };
    match (bytes.len() as u64).cmp(&expected) {
        std::cmp::Ordering::Less => Err(bad("file is shorter than the image data")),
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
    let magic = tokens.token().ok_or_else(|| bad("missing magic"))?;
    let missing = || bad("truncated header");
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
                std::cmp::Ordering::Less => Err(bad("fewer samples than the header says")),
                std::cmp::Ordering::Greater => Err(bad("more samples than the header says")),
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
        std::cmp::Ordering::Less => Err(bad("file is shorter than the raster")),
        std::cmp::Ordering::Greater => Err(bad("data after the raster")),
        std::cmp::Ordering::Equal => Ok(()),
    }
}

/// DDS: the file holds exactly the mip chain, faces and array slices the header announces.
#[cfg(feature = "dds")]
fn dds(bytes: &[u8]) -> Result<()> {
    match super::dds::expected_len(bytes)? {
        Some(expected) if expected != bytes.len() => Err(broken(
            "dds",
            &format!("file is {} bytes, the header describes {expected}", bytes.len()),
        )),
        _ => Ok(()),
    }
}
