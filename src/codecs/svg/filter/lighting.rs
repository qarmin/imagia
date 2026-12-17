//! `feDiffuseLighting` and `feSpecularLighting`: the alpha of the input as a height map lit by a distant, point
//! or spot light.

use super::{
    Area, Light, Lighting, Reflection,
    color_space::{Space, srgb_to_linear},
};

const CHANNELS: usize = 4;
const ALPHA: usize = 3;

type Vec3 = [f32; 3];

const POWER_TABLE_SIZE: usize = 4096;
/// Below this many pixels the table costs more to fill than `powf` calls.
const POWER_TABLE_MIN_PIXELS: usize = 12_000;

/// `x^exponent` for `x` in 0..=1 by linear interpolation in a table, or `powf` for small areas.
struct Power {
    exponent: f32,
    table: Vec<f32>,
}

impl Power {
    fn new(exponent: f32, pixels: usize) -> Self {
        let table = if pixels >= POWER_TABLE_MIN_PIXELS {
            let mut table: Vec<f32> = (0..=POWER_TABLE_SIZE)
                .map(|i| (i as f32 / POWER_TABLE_SIZE as f32).powf(exponent))
                .collect();
            table.push(table[POWER_TABLE_SIZE]);
            table
        } else {
            Vec::new()
        };
        Self { exponent, table }
    }

    #[inline(always)]
    fn apply(&self, x: f32) -> f32 {
        if self.table.is_empty() {
            return x.powf(self.exponent);
        }
        let position = x.clamp(0.0, 1.0) * POWER_TABLE_SIZE as f32;
        let index = position as usize;
        let fraction = position - index as f32;
        let (a, b) = (self.table[index], self.table[index + 1]);
        a + (b - a) * fraction
    }
}

/// Per-row work arrays: the stages below are plain loops over them so they compile to vector code.
struct Lanes {
    normal: [Vec<f32>; 3],
    to_light: [Vec<f32>; 3],
    intensity: Vec<f32>,
    color: [Vec<f32>; 4],
}

impl Lanes {
    fn new(n: usize) -> Self {
        let lane = || vec![0.0; n];
        Self {
            normal: [lane(), lane(), lane()],
            to_light: [lane(), lane(), lane()],
            intensity: lane(),
            color: [lane(), lane(), lane(), lane()],
        }
    }
}

/// The direction to the light and its intensity along a row of the surface; one type per kind of light.
trait Lamp {
    /// `x` and `z` are the user space position and height of each pixel of the row at `y`.
    fn directions(&self, x: &[f32], y: f32, z: &[f32], lanes: &mut Lanes);
}

struct Distant(Vec3);
struct Point(Vec3);
struct Spot {
    position: Vec3,
    direction: Vec3,
    power: Power,
    cone: Option<f32>,
    scale: [f32; 2],
}

impl Lamp for Distant {
    #[inline(always)]
    fn directions(&self, _: &[f32], _: f32, _: &[f32], lanes: &mut Lanes) {
        for (lane, v) in lanes.to_light.iter_mut().zip(self.0) {
            lane.fill(v);
        }
        lanes.intensity.fill(1.0);
    }
}

impl Lamp for Point {
    #[inline(always)]
    fn directions(&self, x: &[f32], y: f32, z: &[f32], lanes: &mut Lanes) {
        let n = x.len();
        let [tx, ty, tz] = &mut lanes.to_light;
        let (tx, ty, tz) = (&mut tx[..n], &mut ty[..n], &mut tz[..n]);
        let z = &z[..n];
        for i in 0..n {
            let (dx, dy, dz) = (self.0[0] - x[i], self.0[1] - y, self.0[2] - z[i]);
            let inverse = 1.0 / (dx * dx + dy * dy + dz * dz).sqrt();
            (tx[i], ty[i], tz[i]) = (dx * inverse, dy * inverse, dz * inverse);
        }
        lanes.intensity.fill(1.0);
    }
}

impl Lamp for Spot {
    #[inline(always)]
    fn directions(&self, x: &[f32], y: f32, z: &[f32], lanes: &mut Lanes) {
        let n = x.len();
        let [tx, ty, tz] = &mut lanes.to_light;
        let (tx, ty, tz) = (&mut tx[..n], &mut ty[..n], &mut tz[..n]);
        let (z, k) = (&z[..n], &mut lanes.intensity[..n]);
        let direction = self.direction;
        for i in 0..n {
            let (dx, dy, dz) = (self.position[0] - x[i], self.position[1] - y, self.position[2] - z[i]);
            let inverse_distance = 1.0 / (dx * dx + dy * dy + dz * dz).sqrt();
            let to = [dx * inverse_distance, dy * inverse_distance, dz * inverse_distance];
            let cosine = -(to[0] * direction[0] + to[1] * direction[1] + to[2] * direction[2]);
            let lit = if cosine > 0.0 { self.power.apply(cosine) } else { 0.0 };
            k[i] = match self.cone {
                Some(limit) => {
                    let cx = (cosine * to[0] + direction[0]) * inverse_distance / self.scale[0];
                    let cy = (cosine * to[1] + direction[1]) * inverse_distance / self.scale[1];
                    let change = cx.hypot(cy);
                    lit * ((cosine - limit) / change + 0.5).clamp(0.0, 1.0)
                }
                None => lit,
            };
            tx[i] = to[0];
            ty[i] = to[1];
            tz[i] = to[2];
        }
    }
}

fn spot(position: Vec3, points_at: Vec3, power: Power, cone: Option<f32>, scale: [f32; 2]) -> Spot {
    let axis = [
        points_at[0] - position[0],
        points_at[1] - position[1],
        points_at[2] - position[2],
    ];
    let length = axis.iter().map(|v| v * v).sum::<f32>().sqrt();
    Spot {
        position,
        direction: if length == 0.0 {
            [0.0; 3]
        } else {
            axis.map(|v| v / length)
        },
        power,
        cone: cone.map(|a| a.to_radians().cos()),
        scale,
    }
}

/// The colour of the lit pixels of a row as floats, from the normals and light directions in `lanes`.
trait Surface {
    fn colors(&self, color: Vec3, lanes: &mut Lanes);
}

struct Diffuse(f32);
struct Specular {
    constant: f32,
    power: Power,
}

impl Surface for Diffuse {
    #[inline(always)]
    fn colors(&self, color: Vec3, lanes: &mut Lanes) {
        let n = lanes.intensity.len();
        let [nx, ny, nz] = &lanes.normal;
        let [lx, ly, lz] = &lanes.to_light;
        let [r, g, b, a] = &mut lanes.color;
        for i in 0..n {
            let factor = (nx[i] * lx[i] + ny[i] * ly[i] + nz[i] * lz[i]) * lanes.intensity[i] * self.0;
            r[i] = (factor * color[0]).clamp(0.0, 1.0);
            g[i] = (factor * color[1]).clamp(0.0, 1.0);
            b[i] = (factor * color[2]).clamp(0.0, 1.0);
            a[i] = 1.0;
        }
    }
}

impl Surface for Specular {
    #[inline(always)]
    fn colors(&self, color: Vec3, lanes: &mut Lanes) {
        let n = lanes.intensity.len();
        let [nx, ny, nz] = &lanes.normal;
        let [lx, ly, lz] = &lanes.to_light;
        let [r, g, b, a] = &mut lanes.color;
        for i in 0..n {
            let hz = lz[i] + 1.0;
            let inverse = 1.0 / (lx[i] * lx[i] + ly[i] * ly[i] + hz * hz).sqrt();
            let cosine = (nx[i] * lx[i] + ny[i] * ly[i] + nz[i] * hz) * inverse;
            let factor = self.power.apply(cosine.max(0.0)) * lanes.intensity[i] * self.constant;
            r[i] = (factor * color[0]).clamp(0.0, 1.0);
            g[i] = (factor * color[1]).clamp(0.0, 1.0);
            b[i] = (factor * color[2]).clamp(0.0, 1.0);
            a[i] = r[i].max(g[i]).max(b[i]);
        }
    }
}

/// The slopes of the alpha with the Sobel kernels of the specification and its one-sided forms at the edges.
fn slopes(alpha: &[f32], w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
    let padded = |y: usize| -> Vec<f32> {
        let row = &alpha[y * w..(y + 1) * w];
        let mut out = vec![0.0; w + 2];
        out[1..=w].copy_from_slice(row);
        if w > 1 {
            out[0] = 2.0 * row[0] - row[1];
            out[w + 1] = 2.0 * row[w - 1] - row[w - 2];
        } else {
            out[0] = row[0];
            out[2] = row[0];
        }
        out
    };
    let (mut slope_x, mut slope_y) = (vec![0.0; w * h], vec![0.0; w * h]);
    for y in 0..h {
        let center = padded(y);
        let above = (y > 0).then(|| padded(y - 1));
        let below = (y + 1 < h).then(|| padded(y + 1));
        let (aw, bw) = (
            f32::from(u8::from(above.is_some())),
            f32::from(u8::from(below.is_some())),
        );
        let rows_scale = 1.0 / (aw + 2.0 + bw);
        let span = aw + bw;
        let difference_scale = if span > 0.0 { 2.0 / span } else { 0.0 };
        let above = above.as_deref().unwrap_or(&center);
        let below = below.as_deref().unwrap_or(&center);
        let horizontal = |row: &[f32], x: usize| row[x + 2] - row[x];
        let vertical = |x: usize, offset: usize| (below[x + offset] - above[x + offset]) * difference_scale;
        for x in 0..w {
            let sum = horizontal(above, x) * aw + horizontal(&center, x) * 2.0 + horizontal(below, x) * bw;
            slope_x[y * w + x] = sum * rows_scale;
            slope_y[y * w + x] = (vertical(x, 0) + vertical(x, 1) * 2.0 + vertical(x, 2)) * 0.25;
        }
        let column = |x: usize| difference_scale * (below[x + 1] - above[x + 1]);
        if w == 1 {
            slope_y[y * w] = column(0);
        } else {
            slope_y[y * w] = (2.0 * column(0) + column(1)) / 3.0;
            slope_y[y * w + w - 1] = (2.0 * column(w - 1) + column(w - 2)) / 3.0;
        }
    }
    (slope_x, slope_y)
}

/// What the pixel loop needs besides the light and the surface.
struct Frame<'a> {
    area: Area,
    width: usize,
    alpha: &'a [f32],
    slope_x: &'a [f32],
    slope_y: &'a [f32],
    normal_scale: [f32; 2],
    surface_scale: f32,
    scale: [f32; 2],
    origin: [f32; 2],
    color: Vec3,
}

#[inline(always)]
fn shade<L: Lamp, S: Surface>(f: &Frame, lamp: &L, surface: &S, dst: &mut [u8]) {
    let (w, h) = (f.area.width(), f.area.height());
    let inverse_scale = f.scale.map(|s| 1.0 / s);
    let user_x: Vec<f32> = (0..w)
        .map(|col| ((f.area.x0 + col) as f32 - f.origin[0]) * inverse_scale[0])
        .collect();
    let mut lanes = Lanes::new(w);
    let mut height = vec![0.0; w];
    for row in 0..h {
        let user_y = ((f.area.y0 + row) as f32 - f.origin[1]) * inverse_scale[1];
        let line = row * w..(row + 1) * w;
        let (alpha, sx, sy) = (&f.alpha[line.clone()], &f.slope_x[line.clone()], &f.slope_y[line]);
        let [nx, ny, nz] = &mut lanes.normal;
        for i in 0..w {
            let (x, y) = (sx[i] * f.normal_scale[0], sy[i] * f.normal_scale[1]);
            let length = 1.0 / (x * x + y * y + 1.0).sqrt();
            (nx[i], ny[i], nz[i]) = (x * length, y * length, length);
            height[i] = alpha[i] * f.surface_scale;
        }
        lamp.directions(&user_x, user_y, &height, &mut lanes);
        surface.colors(f.color, &mut lanes);
        let out_row = &mut dst[((f.area.y0 + row) * f.width + f.area.x0) * CHANNELS..][..w * CHANNELS];
        let [r, g, b, a] = &lanes.color;
        for (i, out) in out_row.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
            *out = [r[i], g[i], b[i], a[i]].map(|v| (v * 255.0 + 0.5) as u8);
        }
    }
}

#[inline(always)]
fn shade_with<L: Lamp>(f: &Frame, lamp: &L, reflection: Reflection, pixels: usize, dst: &mut [u8]) {
    match reflection {
        Reflection::Diffuse { constant } => shade(f, lamp, &Diffuse(constant), dst),
        Reflection::Specular { constant, exponent } => {
            let power = Power::new(exponent, pixels);
            shade(f, lamp, &Specular { constant, power }, dst);
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) fn light(
    src: &[u8],
    dst: &mut [u8],
    width: usize,
    area: Area,
    l: &Lighting,
    space: Space,
    scale: [f32; 2],
    origin: [f32; 2],
) {
    let (w, h) = (area.width(), area.height());
    let mut alpha = Vec::with_capacity(w * h);
    for y in area.y0..area.y1 {
        alpha.extend(
            src[area.row(y, width)]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| f32::from(p[ALPHA]) / 255.0),
        );
    }
    let (slope_x, slope_y) = slopes(&alpha, w, h);
    let color = l.color.map(|c| {
        let c = c.clamp(0.0, 1.0);
        if space == Space::Linear { srgb_to_linear(c) } else { c }
    });
    let frame = Frame {
        area,
        width,
        alpha: &alpha,
        slope_x: &slope_x,
        slope_y: &slope_y,
        normal_scale: [-l.surface_scale * scale[0], -l.surface_scale * scale[1]],
        surface_scale: l.surface_scale,
        scale,
        origin: [0, 1].map(|axis| origin[axis] - if scale[axis] < 0.0 { 1.0 } else { 0.0 }),
        color,
    };
    let pixels = w * h;
    match l.light {
        Light::Distant { azimuth, elevation } => {
            let (az, el) = (azimuth.to_radians(), elevation.to_radians());
            let lamp = Distant([az.cos() * el.cos(), az.sin() * el.cos(), el.sin()]);
            shade_with(&frame, &lamp, l.reflection, pixels, dst);
        }
        Light::Point { position } => shade_with(&frame, &Point(position), l.reflection, pixels, dst),
        Light::Spot {
            position,
            points_at,
            exponent,
            cone,
        } => {
            let lamp = spot(position, points_at, Power::new(exponent, pixels), cone, scale);
            shade_with(&frame, &lamp, l.reflection, pixels, dst);
        }
    }
}
