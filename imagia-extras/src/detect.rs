//! Header checks shared by the detection in `format.rs` and the decoders.
#![allow(dead_code, reason = "which checks are used depends on the enabled features")]

pub(crate) fn looks_like_sgi(bytes: &[u8]) -> bool {
    bytes.len() >= 512 && bytes[..2] == [0x01, 0xDA] && bytes[2] <= 1 && matches!(bytes[3], 1 | 2)
}

pub(crate) fn looks_like_pcx(bytes: &[u8]) -> bool {
    bytes.len() > 128
        && bytes[0] == 0x0A
        && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
        && bytes[2] == 1
        && matches!(bytes[3], 1 | 2 | 4 | 8)
}

fn multibyte(b: &[u8], at: &mut usize) -> Option<usize> {
    let mut v = 0usize;
    for _ in 0..4 {
        let byte = *b.get(*at)?;
        *at += 1;
        v = (v << 7) | usize::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

pub(crate) fn wbmp_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    if b.len() < 4 || b[0] != 0 || b[1] != 0 {
        return None;
    }
    let mut at = 2;
    let (w, h) = (multibyte(b, &mut at)?, multibyte(b, &mut at)?);
    (w > 0 && h > 0).then_some((w, h, at))
}

pub(crate) fn looks_like_wbmp(bytes: &[u8]) -> bool {
    wbmp_header(bytes)
        .is_some_and(|(w, h, at)| w.div_ceil(8).checked_mul(h).and_then(|n| n.checked_add(at)) == Some(bytes.len()))
}

pub(crate) fn looks_like_xwd(bytes: &[u8]) -> bool {
    bytes.len() >= 100
        && bytes[4..8] == [0, 0, 0, 7]
        && u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) >= 100
}

pub(crate) fn looks_like_xbm(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    head.starts_with(b"#define ") && head.windows(7).any(|w| w == b"_width ")
}

pub(crate) fn avs_header(b: &[u8]) -> Option<(usize, usize)> {
    let h = b.get(..8)?;
    let w = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
    let ht = u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize;
    (w > 0 && ht > 0 && w.checked_mul(ht)?.checked_mul(4)?.checked_add(8)? == b.len()).then_some((w, ht))
}

/// Width, height and the offset of the pixels when the file is exactly an MTV image.
pub(crate) fn mtv_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let line_end = b.iter().take(24).position(|&c| c == b'\n')?;
    let text = std::str::from_utf8(&b[..line_end]).ok()?;
    let (w, h) = text.split_once(' ')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(w) || !digits(h) {
        return None;
    }
    let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0 && w.checked_mul(h)?.checked_mul(3)?.checked_add(line_end + 1)? == b.len()).then_some((
        w,
        h,
        line_end + 1,
    ))
}

/// The header is only checked loosely, so detection also requires a plausible pixel size, version and compression.
pub(crate) fn is_palm(bytes: &[u8]) -> bool {
    bytes.len() >= 16
        && matches!(bytes[8], 1 | 2 | 4 | 8 | 16)
        && bytes[9] <= 2
        && matches!(bytes[13], 0 | 1 | 2 | 0xff)
        && bytes[14..16] == [0, 0]
        && u16::from_be_bytes([bytes[0], bytes[1]]) > 0
        && u16::from_be_bytes([bytes[2], bytes[3]]) > 0
        && {
            let (w, bpp) = (
                usize::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                usize::from(bytes[8]),
            );
            usize::from(u16::from_be_bytes([bytes[4], bytes[5]])) == (w * bpp).div_ceil(16) * 2
        }
}

pub(crate) const RLA_HEADER: usize = 740;

#[allow(dead_code, reason = "the fields are read only with the rla feature")]
pub(crate) struct RlaHeader {
    pub width: usize,
    pub height: usize,
    pub colors: usize,
    pub mattes: usize,
    pub bits: usize,
    pub matte_bits: usize,
    pub storage: usize,
    pub matte_storage: usize,
}

/// The active window and channel layout when the data starts with a consistent Wavefront RLA header and offset table.
pub(crate) fn rla_header(b: &[u8]) -> Option<RlaHeader> {
    if b.len() < RLA_HEADER + 4 {
        return None;
    }
    let word = |at: usize| usize::from(u16::from_be_bytes([b[at], b[at + 1]]));
    let signed = |at: usize| i32::from(i16::from_be_bytes([b[at], b[at + 1]]));
    let (width, height) = (signed(10) - signed(8) + 1, signed(14) - signed(12) + 1);
    if !(1..=32767).contains(&width) || !(1..=32767).contains(&height) {
        return None;
    }
    let (width, height) = (width as usize, height as usize);
    let (colors, mattes, auxiliaries) = (word(20), word(22), word(24));
    let storage_ok = |at| matches!(word(at), 0 | 1 | 2 | 4);
    if !matches!(word(26), 0xFFFE | 0xFFFD)
        || !matches!(colors, 1 | 3)
        || mattes > 3
        || auxiliaries > 8
        || !storage_ok(18)
        || (mattes > 0 && !storage_ok(660))
    {
        return None;
    }
    let table = RLA_HEADER + height * 4;
    if b.len() <= table {
        return None;
    }
    let all_inside = b[RLA_HEADER..table].as_chunks::<4>().0.iter().all(|c| {
        usize::try_from(i32::from_be_bytes([c[0], c[1], c[2], c[3]])).is_ok_and(|o| o >= table && o < b.len())
    });
    all_inside.then_some(RlaHeader {
        width,
        height,
        colors,
        mattes,
        bits: word(658),
        matte_bits: word(662),
        storage: word(18),
        matte_storage: word(660),
    })
}

/// Width, height and the offset of the first frame when the data starts like an FLI or FLC animation.
pub(crate) fn fli_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let word = |at: usize| usize::from(u16::from_le_bytes([b[at], b[at + 1]]));
    if b.len() < HEADER_FLI + 16 || !matches!(word(4), 0xAF11 | 0xAF12) || word(12) != 8 {
        return None;
    }
    let (w, h) = (word(8), word(10));
    let offset = if word(4) == 0xAF12 {
        u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize
    } else {
        0
    };
    let frame_at = if offset == 0 { HEADER_FLI } else { offset };
    let magic = b.get(frame_at + 4..frame_at + 6)?;
    let frame_ok = b.len() >= frame_at + 16 && u16::from_le_bytes([magic[0], magic[1]]) == 0xF1FA;
    (w != 0 && h != 0 && frame_ok).then_some((w, h, frame_at))
}

const HEADER_FLI: usize = 128;

/// Width, height and depth in bits when the file is exactly an Alias PIX image.
pub(crate) fn pix_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let word = |at: usize| usize::from(u16::from_be_bytes([b[at], b[at + 1]]));
    if b.len() < 12 {
        return None;
    }
    let (w, h, depth) = (word(0), word(2), word(8));
    if w == 0 || h == 0 || !matches!(depth, 8 | 24) {
        return None;
    }
    let step = 1 + depth / 8;
    let mut covered = 0usize;
    let mut rest = &b[10..];
    while let Some((run, tail)) = rest.split_at_checked(step) {
        if run[0] == 0 {
            return None;
        }
        covered += usize::from(run[0]);
        if covered > w * h {
            return None;
        }
        rest = tail;
    }
    (rest.is_empty() && covered == w * h).then_some((w, h, depth))
}

/// Offset of the first byte after the `q` of the introducer, if the data starts with one.
pub(crate) fn sixel_introducer(bytes: &[u8]) -> Option<usize> {
    let rest = if bytes.starts_with(&[0x1B, b'P']) {
        &bytes[2..]
    } else {
        bytes.strip_prefix(&[0x90])?
    };
    let skip = bytes.len() - rest.len();
    let end = rest.iter().take(32).position(|b| !(b.is_ascii_digit() || *b == b';'))?;
    (rest[end] == b'q').then_some(skip + end + 1)
}

/// Resolution (0 to 2) and the packed flag when the data looks like a Degas picture.
pub(crate) fn degas_header(b: &[u8]) -> Option<(u16, bool)> {
    if b.len() < 36 {
        return None;
    }
    let word = u16::from_be_bytes([b[0], b[1]]);
    let (resolution, packed) = (word & 0x7FFF, word & 0x8000 != 0);
    let planes = match resolution {
        0 => 4,
        1 => 2,
        2 => 1,
        _ => return None,
    };
    if b[2..34].as_chunks::<2>().0.iter().any(|c| c[0] > 0x0F) {
        return None;
    }
    if packed {
        return (b.len() > 34 + 200 * planes && b.len() < 34 + 32000 + 1024).then_some((resolution, true));
    }
    matches!(b.len(), 32034 | 32066 | 32128).then_some((resolution, false))
}

/// Whether the data looks like a `NEOchrome` picture: 32128 bytes, zero flag, resolution 0 to 2, ST/STE palette, printable name.
pub(crate) fn neochrome_header(b: &[u8]) -> bool {
    b.len() == 32128
        && b[..2] == [0, 0]
        && b[2] == 0
        && b[3] <= 2
        && b[4..36].as_chunks::<2>().0.iter().all(|c| c[0] <= 0x0F)
        && b[36..48].iter().all(|&v| v == 0 || (0x20..0x7F).contains(&v))
}

/// Whether the data starts with a plausible GEM raster header (version 1, XIMG when longer than eight words).
pub(crate) fn gem_header(b: &[u8]) -> bool {
    if b.len() < 16 {
        return false;
    }
    let word = |i: usize| usize::from(u16::from_be_bytes([b[2 * i], b[2 * i + 1]]));
    let (header_words, planes, pattern, w, h) = (word(1), word(2), word(3), word(6), word(7));
    word(0) == 1
        && (1..=8).contains(&planes)
        && (1..=8).contains(&pattern)
        && w > 0
        && h > 0
        && header_words >= 8
        && header_words * 2 <= b.len()
        && (header_words == 8 || (header_words >= 11 && &b[16..20] == b"XIMG"))
}

/// Whether the data starts like a `PlayStation` TIM texture (magic 0x10, a flags word with only the known bits).
pub(crate) fn looks_like_tim(b: &[u8]) -> bool {
    b.len() >= 20 && b[..4] == [0x10, 0, 0, 0] && u32::from_le_bytes([b[4], b[5], b[6], b[7]]) & !0x0B == 0
}

/// Width and height when the file is exactly an OTB bitmap.
pub(crate) fn otb_header(b: &[u8]) -> Option<(usize, usize)> {
    let (w, h) = (usize::from(*b.get(1)?), usize::from(*b.get(2)?));
    (b[0] == 0 && b.get(3) == Some(&1) && w > 0 && h > 0 && 4 + w.div_ceil(8) * h == b.len()).then_some((w, h))
}

/// Appends the pixels of one Dr. Halo CUT row (counted runs `0x80 | n, value` and literals `n, bytes...`, ended by 0).
pub(crate) fn cut_row(data: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut at = 0;
    while let Some(&code) = data.get(at) {
        at += 1;
        let count = usize::from(code & 0x7F);
        if code == 0 {
            break;
        }
        if code & 0x80 != 0 {
            let value = *data.get(at)?;
            at += 1;
            out.resize(out.len() + count, value);
        } else {
            out.extend_from_slice(data.get(at..at + count)?);
            at += count;
        }
    }
    Some(())
}

/// Width and height when the file is exactly a Dr. Halo CUT image: `w:u16 h:u16 0:u16`, then `len:u16` and a row each.
pub(crate) fn cut_header(b: &[u8]) -> Option<(usize, usize)> {
    let word = |at: usize| Some(usize::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])));
    let (w, h) = (word(0)?, word(2)?);
    if w == 0 || h == 0 || word(4)? != 0 {
        return None;
    }
    let mut at = 6;
    let mut row = Vec::with_capacity(w);
    for _ in 0..h {
        let len = word(at)?;
        let data = b.get(at + 2..at + 2 + len)?;
        row.clear();
        cut_row(data, &mut row)?;
        if row.len() != w {
            return None;
        }
        at += 2 + len;
    }
    (at == b.len()).then_some((w, h))
}
