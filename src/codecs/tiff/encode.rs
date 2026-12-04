use crate::{Error, FloatImage, Image, Pixels, Result, TiffCompression};

const STRIP_TARGET: usize = 1 << 16;

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    entry_wide(out, false, tag, kind, u64::from(count), u64::from(value));
}

fn entry_wide(out: &mut Vec<u8>, big: bool, tag: u16, kind: u16, count: u64, value: u64) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    if big {
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    } else {
        out.extend_from_slice(&(count as u32).to_le_bytes());
        out.extend_from_slice(&(value as u32).to_le_bytes());
    }
}

fn tag_value(compression: TiffCompression) -> u32 {
    match compression {
        TiffCompression::None => 1,
        TiffCompression::Lzw => 5,
        TiffCompression::Deflate => 8,
        TiffCompression::PackBits => 32773,
        TiffCompression::CcittG4 => 4,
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

/// Maps `items` in order; with the `threads` feature a large job (`total_bytes`) is split over the available CPUs.
fn map_parallel<T: Sync, R: Send>(items: &[T], total_bytes: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    #[cfg(feature = "threads")]
    {
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(items.len());
        if threads > 1 && total_bytes >= (1 << 20) {
            let per_thread = items.len().div_ceil(threads);
            let f = &f;
            return std::thread::scope(|scope| {
                let handles: Vec<_> = items
                    .chunks(per_thread)
                    .map(|part| scope.spawn(move || part.iter().map(f).collect::<Vec<R>>()))
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|handle| handle.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
                    .collect()
            });
        }
    }
    let _ = total_bytes;
    items.iter().map(f).collect()
}

fn compress_strip(
    rows: &[u8],
    row_bytes: usize,
    spp: usize,
    bytes_per_sample: usize,
    compression: TiffCompression,
    predictor: bool,
) -> Vec<u8> {
    let mut data = rows.to_vec();
    if predictor {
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
        TiffCompression::None | TiffCompression::CcittG4 => data,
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
    big: bool,
    last: bool,
) -> Result<()> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let spp = image.channels();
    let packed_bits =
        (image.color() == crate::ColorType::Gray && matches!(image.bits(), 1 | 2 | 4)).then_some(image.bits());
    let ccitt = compression == TiffCompression::CcittG4;
    if ccitt && (packed_bits != Some(1) || tile.is_some()) {
        return Err(Error::unsupported("tiff", "CCITT needs a 1-bit gray image and strips"));
    }
    if packed_bits.is_some() && tile.is_some() {
        return Err(Error::unsupported("tiff", "tiles with 1, 2 or 4-bit samples"));
    }
    let predictor = uses_predictor(compression) && packed_bits.is_none();
    let bytes_per_sample = match image.pixels() {
        Pixels::U8(_) if packed_bits.is_some() => 1,
        Pixels::U8(_) if image.bits() == 8 => 1,
        Pixels::U16(_) if image.bits() == 16 => 2,
        _ => return Err(Error::unsupported("tiff", "only 8 and 16-bit samples")),
    };
    let row_bytes = match packed_bits {
        Some(bits) => (w * usize::from(bits)).div_ceil(8),
        None => w * spp * bytes_per_sample,
    };
    let rows_per_strip = (STRIP_TARGET / row_bytes.max(1)).clamp(1, h);
    let raw = match (packed_bits, image.pixels()) {
        (Some(bits), Pixels::U8(samples)) => {
            let per_byte = 8 / usize::from(bits);
            let mut packed = Vec::with_capacity(row_bytes * h);
            for row in samples.chunks_exact(w) {
                for group in row.chunks(per_byte) {
                    packed.push(
                        group
                            .iter()
                            .enumerate()
                            .fold(0u8, |acc, (i, &v)| acc | (v << (8 - usize::from(bits) * (i + 1)))),
                    );
                }
            }
            packed
        }
        _ => image.to_le_bytes(),
    };
    let strips: Vec<Vec<u8>> = if let Some(t) = tile {
        let tile_row = t * spp * bytes_per_sample;
        let pixel = spp * bytes_per_sample;
        let positions: Vec<(usize, usize)> = (0..h.div_ceil(t))
            .flat_map(|ty| (0..w.div_ceil(t)).map(move |tx| (ty, tx)))
            .collect();
        map_parallel(&positions, raw.len(), |&(ty, tx)| {
            let mut data = vec![0u8; tile_row * t];
            for row in 0..t.min(h - ty * t) {
                let copy = t.min(w - tx * t) * pixel;
                let from = (ty * t + row) * row_bytes + tx * t * pixel;
                data[row * tile_row..row * tile_row + copy].copy_from_slice(&raw[from..from + copy]);
            }
            compress_strip(&data, tile_row, spp, bytes_per_sample, compression, predictor)
        })
    } else if ccitt {
        raw.chunks(row_bytes * rows_per_strip)
            .map(|rows| {
                let black: Vec<u8> = rows.iter().map(|b| !b).collect();
                super::ccitt::encode_g4(&black, w, rows.len() / row_bytes)
            })
            .collect()
    } else {
        let bands: Vec<&[u8]> = raw.chunks(row_bytes * rows_per_strip).collect();
        map_parallel(&bands, raw.len(), |rows| {
            compress_strip(rows, row_bytes, spp, bytes_per_sample, compression, predictor)
        })
    };
    let strip_count = strips.len();
    let has_alpha = image.color().has_alpha();
    let photometric = if ccitt {
        0
    } else if image.color().is_gray() {
        1
    } else {
        2
    };
    let entry_count: u16 = 10 + u16::from(tile.is_some()) + u16::from(predictor) + u16::from(has_alpha);
    let word = if big { 8 } else { 4 };
    let ifd_len = if big { 8 } else { 2 } + usize::from(entry_count) * if big { 20 } else { 12 } + word;
    let base = out.len();
    let mut extra = Vec::new();
    let extra_at = base + ifd_len;
    let sample_bits = packed_bits.map_or(8 * bytes_per_sample as u64, u64::from);
    let bits_value = if spp <= 2 || (big && spp <= 4) {
        (0..spp).fold(0, |acc, i| acc | sample_bits << (16 * i))
    } else {
        for _ in 0..spp {
            extra.extend_from_slice(&(8 * bytes_per_sample as u16).to_le_bytes());
        }
        extra_at as u64
    };
    let multi = strip_count > 1;
    let offsets_table_at = extra_at + extra.len();
    let counts_table_at = offsets_table_at + if multi { strip_count * word } else { 0 };
    let data_at = counts_table_at + if multi { strip_count * word } else { 0 };
    let mut offsets = Vec::with_capacity(strip_count);
    let mut at = data_at;
    for strip in &strips {
        offsets.push(at as u64);
        at += strip.len();
    }
    let page_end = at + (at & 1);
    let offsets_value = if multi { offsets_table_at as u64 } else { offsets[0] };
    let counts_value = if multi {
        counts_table_at as u64
    } else {
        strips[0].len() as u64
    };
    let table_kind = if big { 16 } else { 4 };
    let mut entries: Vec<(u16, u16, u64, u64)> = vec![
        (256, 4, 1, w as u64),
        (257, 4, 1, h as u64),
        (258, 3, spp as u64, bits_value),
        (259, 3, 1, u64::from(tag_value(compression))),
        (262, 3, 1, photometric),
        (277, 3, 1, spp as u64),
        (284, 3, 1, 1),
    ];
    if let Some(t) = tile {
        entries.extend([
            (322, 4, 1, t as u64),
            (323, 4, 1, t as u64),
            (324, table_kind, strip_count as u64, offsets_value),
            (325, table_kind, strip_count as u64, counts_value),
        ]);
    } else {
        entries.extend([
            (273, table_kind, strip_count as u64, offsets_value),
            (278, 4, 1, rows_per_strip as u64),
            (279, table_kind, strip_count as u64, counts_value),
        ]);
    }
    if predictor {
        entries.push((317, 3, 1, 2));
    }
    if has_alpha {
        entries.push((338, 3, 1, 2));
    }
    entries.sort_by_key(|e| e.0);
    if big {
        out.extend_from_slice(&u64::from(entry_count).to_le_bytes());
    } else {
        out.extend_from_slice(&entry_count.to_le_bytes());
    }
    for (tag, kind, count, value) in entries {
        entry_wide(out, big, tag, kind, count, value);
    }
    let next = if last { 0 } else { page_end as u64 };
    if big {
        out.extend_from_slice(&next.to_le_bytes());
    } else {
        out.extend_from_slice(&(next as u32).to_le_bytes());
    }
    out.extend_from_slice(&extra);
    if multi {
        let put = |out: &mut Vec<u8>, v: u64| {
            if big {
                out.extend_from_slice(&v.to_le_bytes());
            } else {
                out.extend_from_slice(&(v as u32).to_le_bytes());
            }
        };
        for &o in &offsets {
            put(out, o);
        }
        for s in &strips {
            put(out, s.len() as u64);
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
    encode_pages_tiled(images, compression, None, false)
}

/// `tile` is the side of square tiles (a multiple of 16), `None` writes strips.
pub(crate) fn encode_pages_tiled(
    images: &[&Image],
    compression: TiffCompression,
    tile: Option<usize>,
    big: bool,
) -> Result<Vec<u8>> {
    if tile.is_some_and(|t| t == 0 || t % 16 != 0) {
        return Err(Error::unsupported("tiff", "tile sides must be a multiple of 16"));
    }
    if images.is_empty() {
        return Err(Error::unsupported("tiff", "no images"));
    }
    let mut out = if big {
        b"II+\0\x08\0\0\0\x10\0\0\0\0\0\0\0".to_vec()
    } else {
        b"II*\0\x08\0\0\0".to_vec()
    };
    for (n, image) in images.iter().enumerate() {
        write_page(&mut out, image, compression, tile, big, n + 1 == images.len())?;
    }
    if !big && out.len() > u32::MAX as usize {
        return Err(Error::unsupported("tiff", "classic TIFF is limited to 4 GiB"));
    }
    Ok(out)
}

pub(crate) fn encode(image: &Image, compression: TiffCompression) -> Result<Vec<u8>> {
    encode_pages(&[image], compression)
}

pub(crate) fn encode_tiled(image: &Image, compression: TiffCompression, tile: usize) -> Result<Vec<u8>> {
    encode_pages_tiled(&[image], compression, Some(tile), false)
}

pub(crate) fn encode_big(image: &Image, compression: TiffCompression, tile: Option<usize>) -> Result<Vec<u8>> {
    encode_pages_tiled(&[image], compression, tile, true)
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
