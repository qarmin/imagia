use crate::{Error, FloatImage, Image, Pixels, Result, TiffCompression};

const STRIP_TARGET: usize = 1 << 16;

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

fn tag_value(compression: TiffCompression) -> u32 {
    match compression {
        TiffCompression::None => 1,
        TiffCompression::Lzw => 5,
        TiffCompression::Deflate => 8,
        TiffCompression::PackBits => 32773,
    }
}

fn uses_predictor(compression: TiffCompression) -> bool {
    matches!(compression, TiffCompression::Lzw | TiffCompression::Deflate)
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    count: u32,
}

impl BitWriter {
    fn put(&mut self, code: u32, width: u32) {
        self.acc = (self.acc << width) | code;
        self.count += width;
        while self.count >= 8 {
            self.count -= 8;
            self.out.push((self.acc >> self.count) as u8);
        }
        self.acc &= (1 << self.count) - 1;
    }
}

/// TIFF LZW, the same code stream libtiff writes (width grows one code early, clear code when the table holds 4093 entries).
fn lzw_encode(data: &[u8]) -> Vec<u8> {
    use std::collections::HashMap;
    let mut w = BitWriter {
        out: Vec::new(),
        acc: 0,
        count: 0,
    };
    let (mut width, mut free) = (9u32, 258u32);
    let mut table: HashMap<(u32, u8), u32> = HashMap::new();
    w.put(256, width);
    let Some((&first, rest)) = data.split_first() else {
        w.put(257, width);
        return w.out;
    };
    let mut current = u32::from(first);
    for &c in rest {
        if let Some(&code) = table.get(&(current, c)) {
            current = code;
            continue;
        }
        w.put(current, width);
        table.insert((current, c), free);
        free += 1;
        current = u32::from(c);
        if free == 4094 {
            w.put(256, width);
            table.clear();
            (width, free) = (9, 258);
        } else if free > (1 << width) - 1 {
            width += 1;
        }
    }
    w.put(current, width);
    free += 1;
    if free == 4094 {
        w.put(256, width);
        width = 9;
    } else if free > (1 << width) - 1 {
        width += 1;
    }
    w.put(257, width);
    if w.count > 0 {
        w.out.push((w.acc << (8 - w.count)) as u8);
    }
    w.out
}

fn packbits_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 64 + 2);
    let mut i = 0;
    while i < data.len() {
        let mut run = 1;
        while i + run < data.len() && run < 128 && data[i + run] == data[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(data[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < data.len() && i - start < 128 && !(i + 1 < data.len() && data[i] == data[i + 1]) {
            i += 1;
        }
        if i == start {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&data[start..i]);
    }
    out
}

fn compress_strip(
    rows: &[u8],
    row_bytes: usize,
    spp: usize,
    bytes_per_sample: usize,
    compression: TiffCompression,
) -> Vec<u8> {
    let mut data = rows.to_vec();
    if uses_predictor(compression) {
        for row in data.chunks_exact_mut(row_bytes).rev() {
            if bytes_per_sample == 1 {
                for i in (spp..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - spp]);
                }
            } else {
                for i in (spp..row_bytes / 2).rev() {
                    let cur = u16::from_le_bytes([row[2 * i], row[2 * i + 1]]);
                    let prev = u16::from_le_bytes([row[2 * (i - spp)], row[2 * (i - spp) + 1]]);
                    row[2 * i..2 * i + 2].copy_from_slice(&cur.wrapping_sub(prev).to_le_bytes());
                }
            }
        }
    }
    match compression {
        TiffCompression::None => data,
        TiffCompression::Lzw => lzw_encode(&data),
        TiffCompression::PackBits => packbits_encode(&data),
        TiffCompression::Deflate => miniz_oxide::deflate::compress_to_vec_zlib(&data, 6),
    }
}

/// Appends one image (IFD, extra values, strips) at the end of `out`; `last` closes the IFD chain.
fn write_page(
    out: &mut Vec<u8>,
    image: &Image,
    compression: TiffCompression,
    tile: Option<usize>,
    last: bool,
) -> Result<()> {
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
    let strips: Vec<Vec<u8>> = if let Some(t) = tile {
        let tile_row = t * spp * bytes_per_sample;
        let pixel = spp * bytes_per_sample;
        let mut tiles = Vec::new();
        for ty in 0..h.div_ceil(t) {
            for tx in 0..w.div_ceil(t) {
                let mut data = vec![0u8; tile_row * t];
                for row in 0..t.min(h - ty * t) {
                    let copy = t.min(w - tx * t) * pixel;
                    let from = (ty * t + row) * row_bytes + tx * t * pixel;
                    data[row * tile_row..row * tile_row + copy].copy_from_slice(&raw[from..from + copy]);
                }
                tiles.push(compress_strip(&data, tile_row, spp, bytes_per_sample, compression));
            }
        }
        tiles
    } else {
        raw.chunks(row_bytes * rows_per_strip)
            .map(|rows| compress_strip(rows, row_bytes, spp, bytes_per_sample, compression))
            .collect()
    };
    let strip_count = strips.len();
    let has_alpha = image.color().has_alpha();
    let photometric = if image.color().is_gray() { 1 } else { 2 };
    let entry_count: u16 =
        10 + u16::from(tile.is_some()) + u16::from(uses_predictor(compression)) + u16::from(has_alpha);
    let ifd_len = 2 + usize::from(entry_count) * 12 + 4;
    let base = out.len();
    let mut extra = Vec::new();
    let extra_at = base + ifd_len;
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
    let multi = strip_count > 1;
    let offsets_table_at = extra_at + extra.len();
    let counts_table_at = offsets_table_at + if multi { strip_count * 4 } else { 0 };
    let data_at = counts_table_at + if multi { strip_count * 4 } else { 0 };
    let mut offsets = Vec::with_capacity(strip_count);
    let mut at = data_at;
    for strip in &strips {
        offsets.push(at as u32);
        at += strip.len();
    }
    let page_end = at + (at & 1);
    let offsets_value = if multi { offsets_table_at as u32 } else { offsets[0] };
    let counts_value = if multi {
        counts_table_at as u32
    } else {
        strips[0].len() as u32
    };
    let mut entries: Vec<(u16, u16, u32, u32)> = vec![
        (256, 4, 1, w as u32),
        (257, 4, 1, h as u32),
        (258, 3, spp as u32, bits_value),
        (259, 3, 1, tag_value(compression)),
        (262, 3, 1, photometric),
        (277, 3, 1, spp as u32),
        (284, 3, 1, 1),
    ];
    if let Some(t) = tile {
        entries.extend([
            (322, 4, 1, t as u32),
            (323, 4, 1, t as u32),
            (324, 4, strip_count as u32, offsets_value),
            (325, 4, strip_count as u32, counts_value),
        ]);
    } else {
        entries.extend([
            (273, 4, strip_count as u32, offsets_value),
            (278, 4, 1, rows_per_strip as u32),
            (279, 4, strip_count as u32, counts_value),
        ]);
    }
    if uses_predictor(compression) {
        entries.push((317, 3, 1, 2));
    }
    if has_alpha {
        entries.push((338, 3, 1, 2));
    }
    entries.sort_by_key(|e| e.0);
    out.extend_from_slice(&entry_count.to_le_bytes());
    for (tag, kind, count, value) in entries {
        entry(out, tag, kind, count, value);
    }
    out.extend_from_slice(&(if last { 0 } else { page_end as u32 }).to_le_bytes());
    out.extend_from_slice(&extra);
    if multi {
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
    out.resize(page_end, 0);
    Ok(())
}

/// Little-endian classic TIFF, one directory per image.
pub(crate) fn encode_pages(images: &[&Image], compression: TiffCompression) -> Result<Vec<u8>> {
    encode_pages_tiled(images, compression, None)
}

/// `tile` is the side of square tiles (a multiple of 16), `None` writes strips.
pub(crate) fn encode_pages_tiled(
    images: &[&Image],
    compression: TiffCompression,
    tile: Option<usize>,
) -> Result<Vec<u8>> {
    if tile.is_some_and(|t| t == 0 || t % 16 != 0) {
        return Err(Error::unsupported("tiff", "tile sides must be a multiple of 16"));
    }
    if images.is_empty() {
        return Err(Error::unsupported("tiff", "no images"));
    }
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    for (n, image) in images.iter().enumerate() {
        write_page(&mut out, image, compression, tile, n + 1 == images.len())?;
    }
    if out.len() > u32::MAX as usize {
        return Err(Error::unsupported("tiff", "classic TIFF is limited to 4 GiB"));
    }
    Ok(out)
}

pub(crate) fn encode(image: &Image, compression: TiffCompression) -> Result<Vec<u8>> {
    encode_pages(&[image], compression)
}

pub(crate) fn encode_tiled(image: &Image, compression: TiffCompression, tile: usize) -> Result<Vec<u8>> {
    encode_pages_tiled(&[image], compression, Some(tile))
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
