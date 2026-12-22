//! Conversion of premultiplied RGBA8 between sRGB and linear light with one exact table per direction.

use crate::sync::LazyLock;

const SRGB_KNEE: f32 = 0.04045;
const LINEAR_KNEE: f32 = 0.003_130_8;
const LEVELS: usize = 256;
/// Transparent runs are skipped in blocks of this many bytes (layers are mostly empty).
const BLOCK_BYTES: usize = 256;

type Table = Box<[[u8; LEVELS]; LEVELS]>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Space {
    Srgb,
    Linear,
}

pub(super) fn srgb_to_linear(c: f32) -> f32 {
    if c <= SRGB_KNEE {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= LINEAR_KNEE {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// One result for every alpha (outer index) and premultiplied value (inner index).
fn build(convert: fn(f32) -> f32) -> Table {
    let mut table: Table = vec![[0; LEVELS]; LEVELS].try_into().unwrap_or_else(|_| unreachable!());
    for (alpha, row) in table.iter_mut().enumerate().skip(1) {
        let (inside, clamped) = row.split_at_mut(alpha);
        for (value, out) in inside.iter_mut().enumerate() {
            *out = (convert(value as f32 / alpha as f32) * alpha as f32 + 0.5) as u8;
        }
        clamped.fill(alpha as u8);
    }
    table
}

static TO_LINEAR: LazyLock<Table> = LazyLock::new(|| build(srgb_to_linear));
static TO_SRGB: LazyLock<Table> = LazyLock::new(|| build(linear_to_srgb));

pub(super) fn convert(data: &mut [u8], to: Space) {
    let table: &Table = match to {
        Space::Linear => &TO_LINEAR,
        Space::Srgb => &TO_SRGB,
    };
    let (blocks, rest) = data.as_chunks_mut::<BLOCK_BYTES>();
    for block in blocks {
        if is_blank(block) {
            continue;
        }
        convert_pixels(block, table);
    }
    convert_pixels(rest, table);
}

fn is_blank(block: &[u8; BLOCK_BYTES]) -> bool {
    block
        .as_chunks::<8>()
        .0
        .iter()
        .fold(0u64, |any, c| any | u64::from_ne_bytes(*c))
        == 0
}

#[inline(always)]
fn convert_pixels(data: &mut [u8], table: &Table) {
    for px in data.as_chunks_mut::<4>().0 {
        let row = &table[usize::from(px[3])];
        for c in &mut px[..3] {
            *c = row[usize::from(*c)];
        }
    }
}
