//! `feTurbulence`: the Perlin noise of the SVG 1.1 reference code, sampled at the corner of each pixel with the
//! smallest noise coordinates.

use super::{Area, Turbulence};

const MAX_OCTAVES: i32 = 24;
const B_SIZE: usize = 0x100;
const PERLIN_N: f64 = 4096.0;
const RAND_M: i64 = 2_147_483_647;
const RAND_A: i64 = 16807;
const RAND_Q: i64 = 127_773;
const RAND_R: i64 = 2836;
const CHANNELS: usize = 4;

struct Lattice {
    selector: [u8; B_SIZE],
    gradients: [[[f32; CHANNELS]; 2]; B_SIZE],
}

fn setup_seed(seed: i64) -> i64 {
    let seed = if seed <= 0 { -(seed % (RAND_M - 1)) + 1 } else { seed };
    seed.min(RAND_M - 1)
}

fn random(seed: i64) -> i64 {
    let result = RAND_A * (seed % RAND_Q) - RAND_R * (seed / RAND_Q);
    if result <= 0 { result + RAND_M } else { result }
}

impl Lattice {
    fn new(seed: i64) -> Self {
        let mut seed = setup_seed(seed);
        let mut next = || {
            seed = random(seed);
            seed
        };
        let mut component = || ((next() % (2 * B_SIZE as i64)) - B_SIZE as i64) as f64 / B_SIZE as f64;
        let mut gradients = [[[0.0; CHANNELS]; 2]; B_SIZE];
        for channel in 0..CHANNELS {
            for gradient in &mut gradients {
                let [x, y] = [component(), component()];
                let length = (x * x + y * y).sqrt();
                let [x, y] = if length > 0.0 { [x / length, y / length] } else { [x, y] };
                gradient[0][channel] = x as f32;
                gradient[1][channel] = y as f32;
            }
        }
        let mut selector: [u8; B_SIZE] = std::array::from_fn(|i| i as u8);
        for i in (1..B_SIZE).rev() {
            let j = (next() % B_SIZE as i64) as usize;
            selector.swap(i, j);
        }
        Self { selector, gradients }
    }
}

#[derive(Clone, Copy)]
struct Stitch {
    width: i64,
    height: i64,
    wrap_x: i64,
    wrap_y: i64,
}

#[derive(Clone, Copy)]
struct Column {
    i: u8,
    j: u8,
    rx0: f32,
    sx: f32,
}

fn stitch_frequency(frequency: f64, size: f64) -> f64 {
    if frequency == 0.0 {
        return frequency;
    }
    let low = (size * frequency).floor() / size;
    let high = (size * frequency).ceil() / size;
    if frequency / low < high / frequency { low } else { high }
}

fn lattice_cell(t: f64) -> (i64, f32) {
    let cell = t.trunc();
    (cell as i64, if t.is_finite() { (t - cell) as f32 } else { 0.0 })
}

fn s_curve(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn wrap(b: i64, at: i64, size: i64) -> i64 {
    if b >= at { b.wrapping_sub(size) } else { b }
}

#[inline(always)]
/// `tile` is the stitching tile `[x0, y0, x1, y1]` in pixels, `origin` the position of the user space origin.
pub(super) fn turbulence(
    dst: &mut [u8],
    width: usize,
    area: Area,
    t: &Turbulence,
    scale: [f32; 2],
    origin: [f32; 2],
    tile: Option<[i64; 4]>,
) {
    let lattice = Lattice::new(t.seed as i64);
    let mut frequency = if t.base_frequency[0] >= 0.0 && t.base_frequency[1] >= 0.0 {
        [t.base_frequency[0] / scale[0], t.base_frequency[1] / scale[1]].map(f64::from)
    } else {
        [0.0; 2]
    };
    let octaves = usize::try_from(t.octaves).unwrap_or(1).min(MAX_OCTAVES as usize);
    let mut origin = origin.map(f64::from);
    let mut stitches: Vec<Option<Stitch>> = vec![None; octaves];
    if let (true, Some(tile)) = (t.stitch, tile) {
        let edges = [[tile[0], tile[2]], [tile[1], tile[3]]].map(|e| e.map(|v| v as f64));
        let size = edges.map(|[a, b]| b - a);
        frequency = [0, 1].map(|axis| stitch_frequency(frequency[axis].abs(), size[axis]).copysign(frequency[axis]));
        let [x, y] = [0, 1].map(|axis| {
            let [a, b] = edges[axis].map(|edge| (edge - origin[axis]) * frequency[axis]);
            a.min(b)
        });
        let [w, h] = [0, 1].map(|axis| (size[axis] * frequency[axis].abs() + 0.5) as i64);
        let mut stitch = Stitch {
            width: w,
            height: h,
            wrap_x: (x + PERLIN_N + w as f64) as i64,
            wrap_y: (y + PERLIN_N + h as f64) as i64,
        };
        for octave in &mut stitches {
            *octave = Some(stitch);
            stitch = Stitch {
                width: stitch.width.wrapping_mul(2),
                height: stitch.height.wrapping_mul(2),
                wrap_x: stitch.wrap_x.wrapping_mul(2).wrapping_sub(PERLIN_N as i64),
                wrap_y: stitch.wrap_y.wrapping_mul(2).wrapping_sub(PERLIN_N as i64),
            };
        }
    }
    for (o, f) in origin.iter_mut().zip(frequency) {
        if f < 0.0 {
            *o -= 1.0;
        }
    }
    let select = |b: u8| lattice.selector[usize::from(b)];
    let points: Vec<f64> = (area.x0..area.x1)
        .map(|x| (x as f64 - origin[0]) * frequency[0])
        .collect();
    let columns: Vec<Vec<Column>> = stitches
        .iter()
        .enumerate()
        .map(|(octave, stitch)| {
            let factor = (octave as f64).exp2();
            points
                .iter()
                .map(|point_x| {
                    let (mut bx0, rx0) = lattice_cell(point_x * factor + PERLIN_N);
                    let mut bx1 = bx0.wrapping_add(1);
                    if let Some(s) = stitch {
                        bx0 = wrap(bx0, s.wrap_x, s.width);
                        bx1 = wrap(bx1, s.wrap_x, s.width);
                    }
                    Column {
                        i: select(bx0 as u8),
                        j: select(bx1 as u8),
                        rx0,
                        sx: s_curve(rx0),
                    }
                })
                .collect()
        })
        .collect();
    let mut sums = vec![[0.0f32; CHANNELS]; points.len()];
    for y in area.y0..area.y1 {
        sums.fill([0.0; CHANNELS]);
        let point_y = (y as f64 - origin[1]) * frequency[1];
        for (octave, stitch) in stitches.iter().enumerate() {
            let factor = (octave as f64).exp2();
            let (mut by0, ry0) = lattice_cell(point_y * factor + PERLIN_N);
            let mut by1 = by0.wrapping_add(1);
            if let Some(s) = stitch {
                by0 = wrap(by0, s.wrap_y, s.height);
                by1 = wrap(by1, s.wrap_y, s.height);
            }
            let (by0, by1) = (by0 as u8, by1 as u8);
            let (ry1, sy) = (ry0 - 1.0, s_curve(ry0));
            let weight = (1.0 / factor) as f32;
            for (column, sum) in columns[octave].iter().zip(sums.iter_mut()) {
                let rx1 = column.rx0 - 1.0;
                let corners = [
                    &lattice.gradients[usize::from(select(column.i.wrapping_add(by0)))],
                    &lattice.gradients[usize::from(select(column.j.wrapping_add(by0)))],
                    &lattice.gradients[usize::from(select(column.i.wrapping_add(by1)))],
                    &lattice.gradients[usize::from(select(column.j.wrapping_add(by1)))],
                ];
                let offsets = [(column.rx0, ry0), (rx1, ry0), (column.rx0, ry1), (rx1, ry1)];
                let d = |k: usize| -> [f32; CHANNELS] {
                    std::array::from_fn(|c| corners[k][0][c] * offsets[k].0 + corners[k][1][c] * offsets[k].1)
                };
                let (d00, d10, d01, d11) = (d(0), d(1), d(2), d(3));
                for c in 0..CHANNELS {
                    let a = d00[c] + (d10[c] - d00[c]) * column.sx;
                    let b = d01[c] + (d11[c] - d01[c]) * column.sx;
                    let v = a + (b - a) * sy;
                    sum[c] += (if t.fractal { v } else { v.abs() }) * weight;
                }
            }
        }
        let out = &mut dst[area.row(y, width)];
        for (px, sum) in out.as_chunks_mut::<4>().0.iter_mut().zip(&sums) {
            let channel = |c: usize| (if t.fractal { f32::midpoint(sum[c], 1.0) } else { sum[c] }).clamp(0.0, 1.0);
            let a = channel(3);
            *px = [channel(0) * a, channel(1) * a, channel(2) * a, a].map(|v| (v * 255.0 + 0.5) as u8);
        }
    }
}
