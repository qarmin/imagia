//! Premultiplied RGBA8 pictures and 8-bit masks.

use core::cell::RefCell;

use super::{blend::BlendMode, geom::IRect};

const BYTES_PER_PIXEL: usize = 4;

#[derive(Clone, Debug)]
pub struct Pixmap {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

const MAX_KEPT_BYTES: usize = 1 << 26;
const MAX_KEPT_BUFFERS: usize = 6;

thread_local! {
    static KEPT: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Zeroed bytes from a buffer kept per thread: fresh large allocations are mapped and zeroed by the kernel on every call.
fn take_buffer(len: usize) -> Vec<u8> {
    let kept = KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let best = kept.iter().position(|b| b.capacity() >= len);
        best.map(|i| kept.swap_remove(i))
    });
    match kept {
        Some(mut buffer) => {
            buffer.clear();
            buffer.resize(len, 0);
            buffer
        }
        None => vec![0; len],
    }
}

fn keep_buffer(buffer: Vec<u8>) {
    if buffer.capacity() >= MIN_KEPT_BYTES && buffer.capacity() <= MAX_KEPT_BYTES {
        KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if kept.len() < MAX_KEPT_BUFFERS {
                kept.push(buffer);
            }
        });
    }
}

impl Drop for Pixmap {
    fn drop(&mut self) {
        keep_buffer(core::mem::take(&mut self.data));
    }
}

impl Drop for Mask {
    fn drop(&mut self) {
        keep_buffer(core::mem::take(&mut self.data));
    }
}

/// Smaller buffers are cheap to allocate.
const MIN_KEPT_BYTES: usize = 1 << 16;

const ALPHA_SHIFT: u32 = 24;

/// Pixels whose alpha is checked together for being all 0 or all 255 (nothing to convert).
const STRAIGHT_CHUNK: usize = 16;

impl Pixmap {
    /// `None` for an empty size or one that overflows.
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(BYTES_PER_PIXEL)?;
        (width > 0 && height > 0).then(|| Self {
            width,
            height,
            data: take_buffer(len),
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn bounds(&self) -> IRect {
        IRect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// Composites the picture over an opaque or translucent backdrop of straight RGBA `color`.
    pub fn put_over(&mut self, color: [u8; 4]) {
        let alpha = u32::from(color[3]);
        let backdrop = [0, 1, 2].map(|i| u32::from(color[i]) * alpha / 255);
        for p in self.data.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
            let rest = 255 - u32::from(p[3]);
            for i in 0..3 {
                p[i] = (u32::from(p[i]) + (backdrop[i] * rest + 127) / 255).min(255) as u8;
            }
            p[3] = (u32::from(p[3]) + (alpha * rest + 127) / 255).min(255) as u8;
        }
    }

    /// Like [`Pixmap::put_over`] but the picture is blended onto the backdrop with `blend`.
    pub fn put_blended(&mut self, color: [u8; 4], blend: BlendMode) {
        if blend == BlendMode::Normal {
            return self.put_over(color);
        }
        let Some(mut backdrop) = Self::new(self.width, self.height) else {
            return;
        };
        backdrop.put_over(color);
        backdrop.draw_pixmap(0, 0, self, 1.0, None, blend);
        self.data.copy_from_slice(backdrop.data());
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// The bytes as straight (not premultiplied) RGBA.
    pub fn into_straight(mut self) -> Vec<u8> {
        for chunk in self.data.chunks_mut(STRAIGHT_CHUNK * BYTES_PER_PIXEL) {
            let (mut all, mut any) = (u32::MAX, 0u32);
            for p in chunk.as_chunks::<BYTES_PER_PIXEL>().0 {
                let word = u32::from_le_bytes(*p);
                all &= word;
                any |= word;
            }
            if all >> ALPHA_SHIFT == u32::from(u8::MAX) || any >> ALPHA_SHIFT == 0 {
                continue;
            }
            for p in chunk.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
                let a = u32::from(p[3]);
                if a == 0 || a == 255 {
                    continue;
                }
                let (m, half) = (RECIPROCALS[a as usize], u64::from(a / 2));
                for c in &mut p[..3] {
                    *c = (((u64::from(*c) * 255 + half) * m) >> RECIPROCAL_SHIFT).min(255) as u8;
                }
            }
        }
        core::mem::take(&mut self.data)
    }

    /// `src` placed at (`x`, `y`) and blended, scaled by `opacity` and by the mask (same size as `src`).
    pub fn draw_pixmap(&mut self, x: i32, y: i32, src: &Self, opacity: f32, mask: Option<&Mask>, blend: BlendMode) {
        let src_rect = IRect {
            x,
            y,
            width: src.width,
            height: src.height,
        };
        let Some(area) = src_rect.intersect(&self.bounds()) else {
            return;
        };
        let whole = blend.affects_empty_source();
        let (width, count) = (area.width as usize, area.width as usize * BYTES_PER_PIXEL);
        let mut previous = RowMemo::default();
        for row in 0..area.height as i32 {
            let (dy, sy) = ((area.y + row) as usize, (area.y + row - y) as usize);
            let sx = (area.x - x) as usize;
            let src_row = &src.data[(sy * src.width as usize + sx) * BYTES_PER_PIXEL..][..count];
            let dst_row = &mut self.data[(dy * self.width as usize + area.x as usize) * BYTES_PER_PIXEL..][..count];
            let mask_row = mask.map(|m| &m.data[sy * m.width as usize + sx..][..width]);
            let memo = blend != BlendMode::Normal;
            if memo && previous.repeats(src_row, dst_row, mask_row) {
                dst_row.copy_from_slice(&previous.output);
                continue;
            }
            if memo {
                previous.remember(src_row, dst_row, mask_row);
            }
            for (col, (d, s)) in dst_row
                .as_chunks_mut::<BYTES_PER_PIXEL>()
                .0
                .iter_mut()
                .zip(src_row.as_chunks::<BYTES_PER_PIXEL>().0.iter())
                .enumerate()
            {
                if s[3] == 0 && !whole {
                    continue;
                }
                let mut k = opacity;
                if let Some(m) = mask_row {
                    k *= f32::from(m[col]) / 255.0;
                }
                let sa = f32::from(s[3]) / 255.0 * k;
                if sa <= 0.0 && !whole {
                    continue;
                }
                if blend == BlendMode::Normal {
                    if k >= 1.0 && s[3] == u8::MAX {
                        *d = *s;
                        continue;
                    }
                    let inverse = 1.0 - sa;
                    let mixed: [f32; BYTES_PER_PIXEL] =
                        core::array::from_fn(|c| f32::from(s[c]) * k + f32::from(d[c]) * inverse + 0.5);
                    *d = mixed.map(|v| v.min(255.0) as u8);
                    continue;
                }
                let unit = |p: &[u8; BYTES_PER_PIXEL], scale: f32| p.map(|v| f32::from(v) / 255.0 * scale);
                let mixed = blend.blend(unit(s, k), unit(d, 1.0));
                let alpha = mixed[3].clamp(0.0, 1.0);
                for c in 0..BYTES_PER_PIXEL {
                    let limit = if c == 3 { 1.0 } else { alpha };
                    d[c] = (mixed[c].clamp(0.0, limit) * 255.0 + 0.5) as u8;
                }
            }
            if memo {
                previous.output.clear();
                previous.output.extend_from_slice(dst_row);
            }
        }
    }
}

/// Inputs and result of the previous row of a non-normal blend: stacked shapes repeat whole rows.
#[derive(Default)]
struct RowMemo {
    src: Vec<u8>,
    dst: Vec<u8>,
    mask: Vec<u8>,
    output: Vec<u8>,
}

impl RowMemo {
    fn repeats(&self, src: &[u8], dst: &[u8], mask: Option<&[u8]>) -> bool {
        !self.output.is_empty() && self.src == src && self.dst == dst && self.mask == mask.unwrap_or_default()
    }

    fn remember(&mut self, src: &[u8], dst: &[u8], mask: Option<&[u8]>) {
        for (kept, new) in [
            (&mut self.src, src),
            (&mut self.dst, dst),
            (&mut self.mask, mask.unwrap_or_default()),
        ] {
            kept.clear();
            kept.extend_from_slice(new);
        }
        self.output.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaskType {
    Alpha,
    Luminance,
}

#[derive(Clone, Debug)]
pub struct Mask {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Mask {
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let len = (width as usize).checked_mul(height as usize)?;
        (width > 0 && height > 0).then(|| Self {
            width,
            height,
            data: take_buffer(len),
        })
    }

    pub fn from_pixmap(p: &Pixmap, kind: MaskType) -> Self {
        let data = match kind {
            MaskType::Alpha => p.data.as_chunks::<4>().0.iter().map(|px| px[3]).collect(),
            MaskType::Luminance => {
                let unit: [f32; 256] = core::array::from_fn(|c| c as f32 / 255.0);
                let mut previous = ([0u8; 4], 0u8);
                p.data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|px| {
                        if *px == previous.0 {
                            return previous.1;
                        }
                        let luma = if px[3] == 0 {
                            0
                        } else {
                            let un = |c: u8| {
                                if px[3] == u8::MAX {
                                    unit[usize::from(c)]
                                } else {
                                    unit[usize::from(c)] / unit[usize::from(px[3])]
                                }
                            };
                            let a = unit[usize::from(px[3])];
                            let luma = un(px[0]) * 0.2126 + un(px[1]) * 0.7152 + un(px[2]) * 0.0722;
                            (luma * a * 255.0).clamp(0.0, 255.0).ceil() as u8
                        };
                        previous = (*px, luma);
                        luma
                    })
                    .collect()
            }
        };
        Self {
            width: p.width,
            height: p.height,
            data,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn multiply(&mut self, other: &Self) {
        for (a, b) in self.data.iter_mut().zip(&other.data) {
            *a = ((u16::from(*a) * u16::from(*b) + 127) / 255) as u8;
        }
    }
}

const RECIPROCAL_SHIFT: u32 = 32;

/// `ceil(2^32 / a)`: exact for the numerators below 2^16 used by the un-premultiply division.
const fn reciprocal_table() -> [u64; 256] {
    let mut table = [0u64; 256];
    let mut a = 1;
    while a < table.len() {
        table[a] = (1u64 << RECIPROCAL_SHIFT).div_ceil(a as u64);
        a += 1;
    }
    table
}

const RECIPROCALS: [u64; 256] = reciprocal_table();

#[cfg(test)]
mod reciprocal_tests {
    use super::*;

    #[test]
    fn reciprocal_division_matches_integer_division() {
        let table = RECIPROCALS;
        for a in 1..=255u32 {
            for c in 0..=255u32 {
                let n = u64::from(c) * 255 + u64::from(a / 2);
                assert_eq!(
                    (n * table[a as usize]) >> RECIPROCAL_SHIFT,
                    n / u64::from(a),
                    "c {c} a {a}"
                );
            }
        }
    }

    fn filled(width: u32, color: [u8; 4]) -> Pixmap {
        let mut p = Pixmap::new(width, 1).unwrap();
        p.data.as_chunks_mut::<4>().0.iter_mut().for_each(|px| *px = color);
        p
    }

    #[test]
    fn porter_duff_modes() {
        let opaque = [200, 0, 0, 255];
        let cases = [
            (BlendMode::SourceIn, [[200, 0, 0, 255], [0; 4]]),
            (BlendMode::DestIn, [opaque, [0; 4]]),
            (BlendMode::DestOut, [[0; 4], opaque]),
            (BlendMode::Clear, [[0; 4], [0; 4]]),
        ];
        for (mode, expected) in cases {
            let mut target = filled(2, opaque);
            let source = filled(1, [200, 0, 0, 255]);
            if mode.affects_empty_source() {
                let mut whole = Pixmap::new(2, 1).unwrap();
                whole.draw_pixmap(0, 0, &source, 1.0, None, BlendMode::Source);
                target.draw_pixmap(0, 0, &whole, 1.0, None, mode);
            } else {
                target.draw_pixmap(0, 0, &source, 1.0, None, mode);
            }
            let pixels: Vec<[u8; 4]> = target.data.as_chunks::<4>().0.to_vec();
            assert_eq!(pixels, expected, "{mode:?}");
        }
    }
}
