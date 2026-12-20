//! WebP lossless (VP8L, RFC 9649): prefix codes with meta prefix images, the colour cache, LZ77 backward references
//! and the four transforms. Returns RGBA; `webp.rs` uses it for simple lossless files and VP8X files with a VP8L chunk.

use crate::{Error, Limits, Result, prelude::*};

const CODEC: &str = "webp";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, format!("VP8L: {m}"))
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u64,
    count: u32,
    overrun: bool,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            acc: 0,
            count: 0,
            overrun: false,
        }
    }

    #[inline(always)]
    fn fill(&mut self) {
        if let Some(chunk) = self.data.get(self.pos..self.pos + 8) {
            let word = u64::from_le_bytes(chunk.try_into().unwrap_or([0; 8]));
            self.acc |= word << self.count;
            let taken = (63 - self.count) >> 3;
            self.pos += taken as usize;
            self.count += taken * 8;
            return;
        }
        while self.count <= 56 {
            let Some(&b) = self.data.get(self.pos) else { break };
            self.acc |= u64::from(b) << self.count;
            self.count += 8;
            self.pos += 1;
        }
    }

    #[inline(always)]
    fn peek(&mut self, n: u32) -> u32 {
        self.fill();
        (self.acc & ((1u64 << n) - 1)) as u32
    }

    #[inline(always)]
    fn skip(&mut self, n: u32) {
        if n > self.count {
            self.overrun = true;
            self.acc = 0;
            self.count = 0;
        } else {
            self.acc >>= n;
            self.count -= n;
        }
    }

    fn read(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.skip(n);
        v
    }

    fn check(&self) -> Result<()> {
        if self.overrun {
            Err(corrupt("truncated data").with_kind(crate::ErrorKind::Truncated))
        } else {
            Ok(())
        }
    }
}

const FAST_BITS: u32 = 10;

struct Code {
    fast: Vec<(u16, u8)>,
    limit: [u32; 16],
    offset: [i32; 16],
    symbols: Vec<u16>,
    single: Option<u16>,
}

impl Code {
    fn new(lengths: &[u8]) -> Result<Self> {
        let used: Vec<usize> = (0..lengths.len()).filter(|&i| lengths[i] != 0).collect();
        if used.is_empty() {
            return Err(corrupt("empty prefix code"));
        }
        if used.len() == 1 {
            return Ok(Self {
                fast: Vec::new(),
                limit: [0; 16],
                offset: [0; 16],
                symbols: Vec::new(),
                single: Some(used[0] as u16),
            });
        }
        let mut counts = [0u16; 16];
        for &i in &used {
            counts[usize::from(lengths[i])] += 1;
        }
        let mut left = 1i32;
        for &c in &counts[1..] {
            left = (left << 1) - i32::from(c);
            if left < 0 {
                return Err(corrupt("oversubscribed prefix code"));
            }
        }
        if left != 0 {
            return Err(corrupt("incomplete prefix code"));
        }
        let mut offsets = [0u16; 17];
        for len in 1..16 {
            offsets[len + 1] = offsets[len] + counts[len];
        }
        let mut symbols = vec![0u16; used.len()];
        let mut next = offsets;
        for &i in &used {
            let len = usize::from(lengths[i]);
            symbols[usize::from(next[len])] = i as u16;
            next[len] += 1;
        }
        let mut fast = vec![(0u16, 0u8); 1 << FAST_BITS];
        let mut code = 0u32;
        let mut index = 0usize;
        let mut limit = [0u32; 16];
        let mut offset = [0i32; 16];
        for len in 1..=15u32 {
            offset[len as usize] = index as i32 - code as i32;
            for _ in 0..counts[len as usize] {
                if len <= FAST_BITS {
                    let reversed = code.reverse_bits() >> (32 - len);
                    for fill in 0..1u32 << (FAST_BITS - len) {
                        fast[(reversed | fill << len) as usize] = (symbols[index], len as u8);
                    }
                }
                code += 1;
                index += 1;
            }
            limit[len as usize] = code << (15 - len);
            code <<= 1;
        }
        Ok(Self {
            fast,
            limit,
            offset,
            symbols,
            single: None,
        })
    }

    #[inline(always)]
    fn read(&self, bits: &mut Bits) -> u16 {
        bits.fill();
        self.read_filled(bits)
    }

    #[inline(always)]
    fn read_filled(&self, bits: &mut Bits) -> u16 {
        if let Some(s) = self.single {
            return s;
        }
        let window = (bits.acc & 0x7FFF) as u32;
        let (symbol, len) = self.fast[(window & ((1 << FAST_BITS) - 1)) as usize];
        if len != 0 {
            bits.skip(u32::from(len));
            return symbol;
        }
        let msb_first = (window as u16).reverse_bits() >> 1;
        for len in FAST_BITS as usize + 1..16 {
            if u32::from(msb_first) < self.limit[len] {
                bits.skip(len as u32);
                let index = i32::from(msb_first >> (15 - len)) + self.offset[len];
                return self.symbols[index as usize];
            }
        }
        bits.skip(15);
        self.symbols.first().copied().unwrap_or(0)
    }
}

const CODE_LENGTH_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

fn read_lengths(bits: &mut Bits, alphabet: usize) -> Result<Vec<u8>> {
    let mut lengths = vec![0u8; alphabet];
    if bits.read(1) == 1 {
        let two = bits.read(1) == 1;
        let first_wide = bits.read(1) == 1;
        let s0 = bits.read(if first_wide { 8 } else { 1 }) as usize;
        *lengths.get_mut(s0).ok_or_else(|| corrupt("symbol out of range"))? = 1;
        if two {
            let s1 = bits.read(8) as usize;
            *lengths.get_mut(s1).ok_or_else(|| corrupt("symbol out of range"))? = 1;
        }
        bits.check()?;
        return Ok(lengths);
    }
    let count = 4 + bits.read(4) as usize;
    let mut meta = [0u8; 19];
    for &slot in CODE_LENGTH_ORDER.iter().take(count) {
        meta[slot] = bits.read(3) as u8;
    }
    bits.check()?;
    let length_code = Code::new(&meta)?;
    let mut max_symbol = if bits.read(1) == 1 {
        let nbits = 2 + 2 * bits.read(3);
        2 + bits.read(nbits) as usize
    } else {
        alphabet
    };
    let (mut symbol, mut previous) = (0usize, 8u8);
    while symbol < alphabet && max_symbol > 0 {
        max_symbol -= 1;
        let value = length_code.read(bits);
        bits.check()?;
        if value < 16 {
            lengths[symbol] = value as u8;
            symbol += 1;
            if value != 0 {
                previous = value as u8;
            }
        } else {
            let (repeat, fill) = match value {
                16 => (3 + bits.read(2) as usize, previous),
                17 => (3 + bits.read(3) as usize, 0),
                _ => (11 + bits.read(7) as usize, 0),
            };
            if symbol + repeat > alphabet {
                return Err(corrupt("code length run past the alphabet"));
            }
            lengths[symbol..symbol + repeat].fill(fill);
            symbol += repeat;
        }
    }
    bits.check()?;
    Ok(lengths)
}

struct Group {
    green: Code,
    red: Code,
    blue: Code,
    alpha: Code,
    distance: Code,
}

const DISTANCE_MAP: [(i8, i8); 120] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, 2),
    (2, 0),
    (1, 2),
    (-1, 2),
    (2, 1),
    (-2, 1),
    (2, 2),
    (-2, 2),
    (0, 3),
    (3, 0),
    (1, 3),
    (-1, 3),
    (3, 1),
    (-3, 1),
    (2, 3),
    (-2, 3),
    (3, 2),
    (-3, 2),
    (0, 4),
    (4, 0),
    (1, 4),
    (-1, 4),
    (4, 1),
    (-4, 1),
    (3, 3),
    (-3, 3),
    (2, 4),
    (-2, 4),
    (4, 2),
    (-4, 2),
    (0, 5),
    (3, 4),
    (-3, 4),
    (4, 3),
    (-4, 3),
    (5, 0),
    (1, 5),
    (-1, 5),
    (5, 1),
    (-5, 1),
    (2, 5),
    (-2, 5),
    (5, 2),
    (-5, 2),
    (4, 4),
    (-4, 4),
    (3, 5),
    (-3, 5),
    (5, 3),
    (-5, 3),
    (0, 6),
    (6, 0),
    (1, 6),
    (-1, 6),
    (6, 1),
    (-6, 1),
    (2, 6),
    (-2, 6),
    (6, 2),
    (-6, 2),
    (4, 5),
    (-4, 5),
    (5, 4),
    (-5, 4),
    (3, 6),
    (-3, 6),
    (6, 3),
    (-6, 3),
    (0, 7),
    (7, 0),
    (1, 7),
    (-1, 7),
    (5, 5),
    (-5, 5),
    (7, 1),
    (-7, 1),
    (4, 6),
    (-4, 6),
    (6, 4),
    (-6, 4),
    (2, 7),
    (-2, 7),
    (7, 2),
    (-7, 2),
    (3, 7),
    (-3, 7),
    (7, 3),
    (-7, 3),
    (5, 6),
    (-5, 6),
    (6, 5),
    (-6, 5),
    (8, 0),
    (4, 7),
    (-4, 7),
    (7, 4),
    (-7, 4),
    (8, 1),
    (8, 2),
    (6, 6),
    (-6, 6),
    (8, 3),
    (5, 7),
    (-5, 7),
    (7, 5),
    (-7, 5),
    (8, 4),
    (6, 7),
    (-6, 7),
    (7, 6),
    (-7, 6),
    (8, 5),
    (7, 7),
    (-7, 7),
    (8, 6),
    (8, 7),
];

fn prefix_value(prefix: u32, bits: &mut Bits) -> u32 {
    if prefix < 4 {
        return prefix + 1;
    }
    let extra = (prefix - 2) >> 1;
    let offset = (2 + (prefix & 1)) << extra;
    offset + bits.read(extra) + 1
}

fn cache_key(argb: u32, cache_bits: u32) -> usize {
    (argb.wrapping_mul(0x1e35_a7bd) >> (32 - cache_bits)) as usize
}

fn decode_image(
    bits: &mut Bits,
    width: usize,
    height: usize,
    level0: bool,
    partial: bool,
    limits: &Limits,
) -> Result<Vec<u32>> {
    let total = width.checked_mul(height).ok_or_else(|| corrupt("image too large"))?;
    limits.check(width as u32, height as u32, 4, 1)?;
    let cache_bits = if bits.read(1) == 1 {
        let n = bits.read(4);
        if !(1..=11).contains(&n) {
            return Err(corrupt("bad colour cache size"));
        }
        n
    } else {
        0
    };
    let mut prefix_bits = 0u32;
    let mut meta: Vec<u32> = Vec::new();
    let mut groups_count = 1usize;
    if level0 && bits.read(1) == 1 {
        prefix_bits = bits.read(3) + 2;
        let (mw, mh) = (width.div_ceil(1 << prefix_bits), height.div_ceil(1 << prefix_bits));
        meta = decode_image(bits, mw, mh, false, false, limits)?;
        groups_count = meta.iter().map(|&p| ((p >> 8) & 0xFFFF) as usize).max().unwrap_or(0) + 1;
        if groups_count > 1 << 16 {
            return Err(corrupt("too many prefix groups"));
        }
    }
    let cache_size = if cache_bits > 0 { 1usize << cache_bits } else { 0 };
    let mut referenced = vec![meta.is_empty(); groups_count];
    for &p in &meta {
        referenced[((p >> 8) & 0xFFFF) as usize] = true;
    }
    let tables = referenced.iter().filter(|&&r| r).count() as u64 * 5 * (1 << FAST_BITS) * 4;
    if tables > limits.max_bytes {
        return Err(Error::LimitExceeded {
            what: "prefix tables",
            value: tables,
            limit: limits.max_bytes,
        });
    }
    let mut groups: Vec<Option<Group>> = Vec::with_capacity(groups_count);
    for &used in &referenced {
        let lengths = [256 + 24 + cache_size, 256, 256, 256, 40]
            .into_iter()
            .map(|alphabet| read_lengths(bits, alphabet))
            .collect::<Result<Vec<_>>>()?;
        groups.push(if used {
            Some(Group {
                green: Code::new(&lengths[0])?,
                red: Code::new(&lengths[1])?,
                blue: Code::new(&lengths[2])?,
                alpha: Code::new(&lengths[3])?,
                distance: Code::new(&lengths[4])?,
            })
        } else {
            None
        });
    }
    let mut cache = vec![0u32; cache_size];
    let mut out = vec![0u32; total];
    let mut n = 0usize;
    // pixels whose bits were all inside the data; the last symbol read before a failed check is not among them
    let mut valid = 0usize;
    let mut cached_until = 0usize;
    let mut group_end = 0usize;
    let mut group = groups[0].as_ref();
    let mut local = Bits {
        data: bits.data,
        pos: bits.pos,
        acc: bits.acc,
        count: bits.count,
        overrun: bits.overrun,
    };
    let decoded: Result<()> = (|| {
        let bits = &mut local;
        while n < total {
            if n >= group_end {
                let (x, y) = (n % width, n / width);
                let group_index;
                if meta.is_empty() {
                    group_index = 0;
                    group_end = total;
                } else {
                    let tile = meta[(y >> prefix_bits) * width.div_ceil(1 << prefix_bits) + (x >> prefix_bits)];
                    group_index = ((tile >> 8) & 0xFFFF) as usize;
                    group_end = n + ((1 << prefix_bits) - (x & ((1 << prefix_bits) - 1))).min(width - x);
                }
                group = groups[group_index].as_ref();
            }
            let group = group.ok_or_else(|| corrupt("bad prefix group"))?;
            bits.fill();
            let s = usize::from(group.green.read_filled(bits));
            if s < 256 {
                let red = u32::from(group.red.read_filled(bits));
                bits.fill();
                let blue = u32::from(group.blue.read_filled(bits));
                let alpha = u32::from(group.alpha.read_filled(bits));
                out[n] = alpha << 24 | red << 16 | (s as u32) << 8 | blue;
                n += 1;
                if partial {
                    bits.check()?;
                }
                valid = n;
                continue;
            } else if s < 280 {
                let length = prefix_value(s as u32 - 256, bits) as usize;
                let distance_symbol = u32::from(group.distance.read(bits));
                let code = prefix_value(distance_symbol, bits) as usize;
                let distance = if code > 120 {
                    code - 120
                } else {
                    let (dx, dy) = DISTANCE_MAP[code - 1];
                    let d = i64::from(dx) + i64::from(dy) * width as i64;
                    usize::try_from(d.max(1)).unwrap_or(1)
                };
                if distance > n || n + length > total {
                    return Err(corrupt("backward reference out of range"));
                }
                let from = n - distance;
                if distance >= length {
                    out.copy_within(from..from + length, n);
                } else {
                    for k in 0..length {
                        out[n + k] = out[from + k];
                    }
                }
                n += length;
            } else {
                let index = s - 280;
                if index >= cache_size {
                    return Err(corrupt("colour cache index out of range"));
                }
                for pixel in &out[cached_until..n] {
                    cache[cache_key(*pixel, cache_bits)] = *pixel;
                }
                cached_until = n;
                out[n] = cache[index];
                n += 1;
            }
            bits.check()?;
            valid = n;
        }
        bits.check()
    })();
    *bits = local;
    if let Err(e) = decoded {
        if !(partial && n > 0) {
            return Err(e);
        }
        crate::report::record_rows(valid / width, height);
    }
    Ok(out)
}

enum Transform {
    Predictor { bits: u32, data: Vec<u32> },
    CrossColor { bits: u32, data: Vec<u32> },
    SubtractGreen,
    ColorIndexing { table: Vec<u32>, bits: u32 },
}

fn average2(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xFEFE_FEFE) >> 1) + (a & b)
}

fn add_pixels(a: u32, b: u32) -> u32 {
    let alpha_green = (a & 0xFF00_FF00).wrapping_add(b & 0xFF00_FF00) & 0xFF00_FF00;
    let red_blue = (a & 0x00FF_00FF).wrapping_add(b & 0x00FF_00FF) & 0x00FF_00FF;
    alpha_green | red_blue
}

fn sum_abs_diff(a: u32, b: u32) -> u32 {
    a.to_le_bytes()
        .into_iter()
        .zip(b.to_le_bytes())
        .map(|(x, y)| u32::from(x.abs_diff(y)))
        .sum()
}

fn select(l: u32, t: u32, tl: u32) -> u32 {
    if sum_abs_diff(t, tl) < sum_abs_diff(l, tl) {
        l
    } else {
        t
    }
}

fn clamped_gradient(l: u32, t: u32, tl: u32) -> u32 {
    let (l, t, tl) = (l.to_le_bytes(), t.to_le_bytes(), tl.to_le_bytes());
    u32::from_le_bytes(core::array::from_fn(|i| {
        (i32::from(l[i]) + i32::from(t[i]) - i32::from(tl[i])).clamp(0, 255) as u8
    }))
}

fn clamped_add_subtract_half(avg: u32, tl: u32) -> u32 {
    let (a, b) = (avg.to_le_bytes(), tl.to_le_bytes());
    u32::from_le_bytes(core::array::from_fn(|i| {
        let a = i32::from(a[i]);
        (a + (a - i32::from(b[i])) / 2).clamp(0, 255) as u8
    }))
}

fn delta(t: u32, c: u32) -> i32 {
    (i32::from(t as u8 as i8) * i32::from(c as u8 as i8)) >> 5
}

fn inverse(transform: &Transform, pixels: Vec<u32>, width: usize, out_width: usize) -> Vec<u32> {
    match transform {
        Transform::SubtractGreen => {
            let mut pixels = pixels;
            for p in &mut pixels {
                let g = (*p >> 8) & 255;
                let red_blue = ((*p & 0x00FF_00FF).wrapping_add(g << 16 | g)) & 0x00FF_00FF;
                *p = *p & 0xFF00_FF00 | red_blue;
            }
            pixels
        }
        Transform::ColorIndexing { table, bits } => {
            let height = pixels.len() / width;
            let mut out = vec![0u32; out_width * height];
            let lookup = |index: u32| table.get(index as usize).copied().unwrap_or(0);
            if *bits == 0 {
                for (o, p) in out.iter_mut().zip(&pixels) {
                    *o = lookup((*p >> 8) & 255);
                }
            } else {
                let index_bits = 8 >> bits;
                let mask = (1u32 << index_bits) - 1;
                let per = 1usize << bits;
                for (out_row, packed_row) in out.chunks_exact_mut(out_width).zip(pixels.chunks_exact(width)) {
                    for (out_chunk, packed) in out_row.chunks_mut(per).zip(packed_row) {
                        let mut packed = (*packed >> 8) & 255;
                        for o in out_chunk {
                            *o = lookup(packed & mask);
                            packed >>= index_bits;
                        }
                    }
                }
            }
            out
        }
        Transform::CrossColor { bits, data } => {
            let tiles = width.div_ceil(1 << bits);
            let mut pixels = pixels;
            if width == 0 {
                return pixels;
            }
            for (y, row) in pixels.chunks_mut(width).enumerate() {
                for (tile, segment) in row.chunks_mut(1 << bits).enumerate() {
                    let t = data[(y >> bits) * tiles + tile];
                    let (green_to_red, green_to_blue, red_to_blue) = (t & 255, (t >> 8) & 255, (t >> 16) & 255);
                    for p in segment {
                        let green = (*p >> 8) & 255;
                        let mut red = ((*p >> 16) & 255) as i32;
                        let mut blue = (*p & 255) as i32;
                        red = (red + delta(green_to_red, green)) & 255;
                        blue = (blue + delta(green_to_blue, green) + delta(red_to_blue, red as u32)) & 255;
                        *p = *p & 0xFF00_FF00 | (red as u32) << 16 | blue as u32;
                    }
                }
            }
            pixels
        }
        Transform::Predictor { bits, data } => {
            let tiles = width.div_ceil(1 << bits);
            let mut out = pixels;
            if width == 0 || out.is_empty() {
                return out;
            }
            out[0] = add_pixels(out[0], 0xFF00_0000);
            for x in 1..width {
                out[x] = add_pixels(out[x], out[x - 1]);
            }
            for y in 1..out.len() / width {
                let row = y * width;
                out[row] = add_pixels(out[row], out[row - width]);
                let mut x = 1;
                while x < width {
                    let tile = x >> bits;
                    let end = ((tile + 1) << bits).min(width);
                    let mode = (data[(y >> bits) * tiles + tile] >> 8) & 15;
                    predict_run(mode, &mut out, row, width, x, end);
                    x = end;
                }
            }
            out
        }
    }
}

/// Adds the prediction of `mode` to the residuals of pixels `from..to` of the row starting at `row`.
fn predict_run(mode: u32, out: &mut [u32], row: usize, width: usize, from: usize, to: usize) {
    macro_rules! run {
        (|$l:ident, $t:ident, $tr:ident, $tl:ident| $e:expr) => {{
            let (above, current) = out.split_at_mut(row);
            let above = &above[row - width..];
            let current = &mut current[..width];
            let inner_end = to.min(width - 1);
            let mut last = current[from - 1];
            if from < inner_end {
                for (neighbours, c) in above[from - 1..=inner_end]
                    .windows(3)
                    .zip(&mut current[from..inner_end])
                {
                    let ($l, $t, $tr, $tl) = (last, neighbours[1], neighbours[2], neighbours[0]);
                    last = add_pixels(*c, $e);
                    *c = last;
                }
            }
            if to == width && from < width {
                let x = width - 1;
                let ($l, $t, $tr, $tl) = (last, above[x], current[0], above[x - 1]);
                current[x] = add_pixels(current[x], $e);
            }
        }};
    }
    match mode {
        1 => run!(|l, _t, _tr, _tl| l),
        2 => run!(|_l, t, _tr, _tl| t),
        3 => run!(|_l, _t, tr, _tl| tr),
        4 => run!(|_l, _t, _tr, tl| tl),
        5 => run!(|l, t, tr, _tl| average2(average2(l, tr), t)),
        6 => run!(|l, _t, _tr, tl| average2(l, tl)),
        7 => run!(|l, t, _tr, _tl| average2(l, t)),
        8 => run!(|_l, t, _tr, tl| average2(tl, t)),
        9 => run!(|_l, t, tr, _tl| average2(t, tr)),
        10 => run!(|l, t, tr, tl| average2(average2(l, tl), average2(t, tr))),
        11 => run!(|l, t, _tr, tl| select(l, t, tl)),
        12 => run!(|l, t, _tr, tl| clamped_gradient(l, t, tl)),
        13 => run!(|l, t, _tr, tl| clamped_add_subtract_half(average2(l, t), tl)),
        _ => run!(|_l, _t, _tr, _tl| 0xFF00_0000),
    }
}

fn decode_body(bits: &mut Bits, width: usize, height: usize, partial: bool, limits: &Limits) -> Result<Vec<u32>> {
    let mut transforms: Vec<(Transform, usize)> = Vec::new();
    let mut coded_width = width;
    let mut seen = [false; 4];
    while bits.read(1) == 1 {
        let kind = bits.read(2);
        if core::mem::replace(&mut seen[kind as usize], true) {
            return Err(corrupt("transform used twice"));
        }
        let transform = match kind {
            0 | 1 => {
                let size_bits = bits.read(3) + 2;
                let data = decode_image(
                    bits,
                    coded_width.div_ceil(1 << size_bits),
                    height.div_ceil(1 << size_bits),
                    false,
                    false,
                    limits,
                )?;
                if kind == 0 {
                    Transform::Predictor { bits: size_bits, data }
                } else {
                    Transform::CrossColor { bits: size_bits, data }
                }
            }
            2 => Transform::SubtractGreen,
            _ => {
                let size = bits.read(8) as usize + 1;
                let mut table = decode_image(bits, size, 1, false, false, limits)?;
                for i in 1..table.len() {
                    table[i] = add_pixels(table[i], table[i - 1]);
                }
                let pack_bits = match size {
                    0..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                let before = coded_width;
                coded_width = coded_width.div_ceil(1 << pack_bits);
                transforms.push((Transform::ColorIndexing { table, bits: pack_bits }, before));
                continue;
            }
        };
        transforms.push((transform, coded_width));
        bits.check()?;
    }
    let mut pixels = decode_image(bits, coded_width, height, true, partial, limits)?;
    let mut current = coded_width;
    for (transform, out_width) in transforms.iter().rev() {
        pixels = inverse(transform, pixels, current, *out_width);
        current = *out_width;
    }
    Ok(pixels)
}

pub(crate) struct Decoded {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub rgba: Vec<u8>,
    pub packed_rgb: bool,
}

/// With `partial`, damaged or truncated pixel data keeps the pixels decoded so far and zeroes the rest.
pub(crate) fn decode(chunk: &[u8], limits: &Limits, partial: bool, rgb_ok: bool) -> Result<Decoded> {
    if chunk.first() != Some(&0x2F) {
        return Err(corrupt("bad signature").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut bits = Bits::new(&chunk[1..]);
    let width = bits.read(14) as usize + 1;
    let height = bits.read(14) as usize + 1;
    let has_alpha = bits.read(1) == 1;
    if bits.read(3) != 0 {
        return Err(Error::unsupported(CODEC, "VP8L version"));
    }
    limits.check(width as u32, height as u32, 4, 1)?;
    let pixels = decode_body(&mut bits, width, height, partial, limits)?;
    let packed_rgb = rgb_ok && !has_alpha;
    let rgba = if packed_rgb {
        let mut rgb = vec![0u8; pixels.len() * 3];
        for (out, p) in rgb.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
            out.copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
        rgb
    } else {
        let mut rgba = vec![0u8; pixels.len() * 4];
        let alpha_mask = if has_alpha { 0 } else { 0xFF00_0000 };
        for (out, p) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            let argb = p | alpha_mask;
            out.copy_from_slice(&[(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8]);
        }
        rgba
    };
    Ok(Decoded {
        width: width as u32,
        height: height as u32,
        has_alpha,
        rgba,
        packed_rgb,
    })
}

/// The green channel of a headerless VP8L stream (the compressed form of the WebP `ALPH` chunk).
pub(crate) fn decode_alpha_plane(data: &[u8], width: usize, height: usize, limits: &Limits) -> Result<Vec<u8>> {
    let mut bits = Bits::new(data);
    let pixels = decode_body(&mut bits, width, height, false, limits)?;
    Ok(pixels.into_iter().map(|p| (p >> 8) as u8).collect())
}
