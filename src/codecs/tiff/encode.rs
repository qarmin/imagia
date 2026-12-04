use crate::{Error, FloatImage, Image, Pixels, Result};

const STRIP_TARGET: usize = 1 << 16;

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

/// Little-endian classic TIFF with Deflate strips and the horizontal predictor.
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let spp = image.channels();
    let bytes_per_sample = match image.pixels() {
        Pixels::U8(_) if image.bits() == 8 => 1,
        Pixels::U16(_) if image.bits() == 16 => 2,
        _ => return Err(Error::unsupported("tiff", "only 8 and 16-bit samples")),
    };
    let row_bytes = w * spp * bytes_per_sample;
    let rows_per_strip = (STRIP_TARGET / row_bytes.max(1)).clamp(1, h);
    let raw = image.to_le_bytes();
    let mut strips = Vec::new();
    for rows in raw.chunks(row_bytes * rows_per_strip) {
        let mut data = rows.to_vec();
        for row in data.chunks_exact_mut(row_bytes).rev() {
            if bytes_per_sample == 1 {
                for i in (spp..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - spp]);
                }
            } else {
                for i in (spp..w * spp).rev() {
                    let cur = u16::from_le_bytes([row[2 * i], row[2 * i + 1]]);
                    let prev = u16::from_le_bytes([row[2 * (i - spp)], row[2 * (i - spp) + 1]]);
                    row[2 * i..2 * i + 2].copy_from_slice(&cur.wrapping_sub(prev).to_le_bytes());
                }
            }
        }
        strips.push(miniz_oxide::deflate::compress_to_vec_zlib(&data, 6));
    }
    let strip_count = strips.len();
    let has_alpha = image.color().has_alpha();
    let photometric = if image.color().is_gray() { 1 } else { 2 };
    let entry_count: u16 = 11 + u16::from(has_alpha);
    let ifd_len = 2 + usize::from(entry_count) * 12 + 4;
    let mut extra = Vec::new();
    let extra_at = 8 + ifd_len;
    let sample_bits = 8 * bytes_per_sample as u32;
    let bits_value = if spp == 1 {
        sample_bits
    } else if spp == 2 {
        sample_bits | (sample_bits << 16)
    } else {
        for _ in 0..spp {
            extra.extend_from_slice(&(8 * bytes_per_sample as u16).to_le_bytes());
        }
        extra_at as u32
    };
    let offsets_value = if strip_count == 1 {
        0
    } else {
        (extra_at + extra.len()) as u32
    };
    let counts_at = extra_at + extra.len() + if strip_count == 1 { 0 } else { strip_count * 4 };
    let counts_value = if strip_count == 1 {
        strips[0].len() as u32
    } else {
        counts_at as u32
    };
    let data_at = counts_at + if strip_count == 1 { 0 } else { strip_count * 4 };
    let mut offsets = Vec::new();
    let mut at = data_at;
    for s in &strips {
        offsets.push(at as u32);
        at += s.len();
    }
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&entry_count.to_le_bytes());
    entry(&mut out, 256, 4, 1, w as u32);
    entry(&mut out, 257, 4, 1, h as u32);
    entry(&mut out, 258, 3, spp as u32, bits_value);
    entry(&mut out, 259, 3, 1, 8);
    entry(&mut out, 262, 3, 1, photometric);
    entry(
        &mut out,
        273,
        4,
        strip_count as u32,
        if strip_count == 1 { offsets[0] } else { offsets_value },
    );
    entry(&mut out, 277, 3, 1, spp as u32);
    entry(&mut out, 278, 4, 1, rows_per_strip as u32);
    entry(&mut out, 279, 4, strip_count as u32, counts_value);
    entry(&mut out, 284, 3, 1, 1);
    entry(&mut out, 317, 3, 1, 2);
    if has_alpha {
        entry(&mut out, 338, 3, 1, 2);
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&extra);
    if strip_count > 1 {
        for o in &offsets {
            out.extend_from_slice(&o.to_le_bytes());
        }
        for s in &strips {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        }
    }
    for s in &strips {
        out.extend_from_slice(s);
    }
    Ok(out)
}

/// 32-bit IEEE samples (SampleFormat 3), Deflate, no predictor; gray, gray+alpha, RGB or RGBA.
pub(crate) fn encode_float(image: &FloatImage) -> Vec<u8> {
    let (w, h, spp) = (image.width() as usize, image.height() as usize, image.channels());
    let row_bytes = w * spp * 4;
    let rows_per_strip = (STRIP_TARGET / row_bytes.max(1)).clamp(1, h);
    let raw: Vec<u8> = image.data().iter().flat_map(|v| v.to_le_bytes()).collect();
    let strips: Vec<Vec<u8>> = raw
        .chunks(row_bytes * rows_per_strip)
        .map(|rows| miniz_oxide::deflate::compress_to_vec_zlib(rows, 6))
        .collect();
    let has_alpha = image.color().has_alpha();
    let photometric = if image.color().is_gray() { 1 } else { 2 };
    let entry_count: u16 = 11 + u16::from(has_alpha);
    let ifd_len = 2 + usize::from(entry_count) * 12 + 4;
    let mut extra = Vec::new();
    let mut place = |bytes: &[u8]| -> u32 {
        let at = 8 + ifd_len + extra.len();
        extra.extend_from_slice(bytes);
        at as u32
    };
    let per_sample = |v: u16| -> Vec<u8> { (0..spp).flat_map(|_| v.to_le_bytes()).collect() };
    let bits_at = if spp <= 2 { 0 } else { place(&per_sample(32)) };
    let format_at = if spp <= 2 { 0 } else { place(&per_sample(3)) };
    let multi = strips.len() > 1;
    let offsets_at = if multi { place(&vec![0u8; strips.len() * 4]) } else { 0 };
    let counts_at = if multi {
        place(
            &strips
                .iter()
                .flat_map(|s| (s.len() as u32).to_le_bytes())
                .collect::<Vec<u8>>(),
        )
    } else {
        0
    };
    let data_at = 8 + ifd_len + extra.len();
    let mut offsets = Vec::new();
    let mut at = data_at;
    for s in &strips {
        offsets.push(at as u32);
        at += s.len();
    }
    if multi {
        let start = offsets_at as usize - (8 + ifd_len);
        for (i, o) in offsets.iter().enumerate() {
            extra[start + 4 * i..start + 4 * i + 4].copy_from_slice(&o.to_le_bytes());
        }
    }
    let inline = |v: u32| {
        if spp == 1 {
            v
        } else if spp == 2 {
            v | (v << 16)
        } else {
            0
        }
    };
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&entry_count.to_le_bytes());
    entry(&mut out, 256, 4, 1, w as u32);
    entry(&mut out, 257, 4, 1, h as u32);
    entry(
        &mut out,
        258,
        3,
        spp as u32,
        if spp <= 2 { inline(32) } else { bits_at },
    );
    entry(&mut out, 259, 3, 1, 8);
    entry(&mut out, 262, 3, 1, photometric);
    entry(
        &mut out,
        273,
        4,
        strips.len() as u32,
        if multi { offsets_at } else { offsets[0] },
    );
    entry(&mut out, 277, 3, 1, spp as u32);
    entry(&mut out, 278, 4, 1, rows_per_strip as u32);
    entry(
        &mut out,
        279,
        4,
        strips.len() as u32,
        if multi { counts_at } else { strips[0].len() as u32 },
    );
    entry(&mut out, 284, 3, 1, 1);
    if has_alpha {
        entry(&mut out, 338, 3, 1, 2);
    }
    entry(
        &mut out,
        339,
        3,
        spp as u32,
        if spp <= 2 { inline(3) } else { format_at },
    );
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&extra);
    for s in &strips {
        out.extend_from_slice(s);
    }
    out
}
