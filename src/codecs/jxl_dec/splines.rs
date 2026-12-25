//! Splines of a frame: parsing of the quantised control points and DCT coefficients, and drawing onto XYB planes. Ported from `jxl-frame` 0.13 `data/spline.rs` and `jxl-render` 0.12.4 `features/spline.rs` (MIT/Apache).

use super::{
    bitreader::{BitReader, unpack_signed},
    entropy::Decoder,
    vardct::hf_dequant::SamplePlane,
};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const MAX_NUM_SPLINES: usize = 1 << 24;
const MAX_NUM_CONTROL_POINTS: usize = 1 << 20;
/// Control points lie closer to the origin than this; beyond it `f32` cannot tell neighbouring samples apart.
const COORDINATE_LIMIT: u64 = 1 << 23;
/// All splines of a frame together may touch `MIN_WORK` samples and this many times the samples of the frame.
const MAX_LAYERS: u64 = 256;
const MIN_WORK: u64 = 1 << 25;
/// Cost of one step along a spline in touched samples, so that parts outside of the frame are limited too.
const STEP_WORK: u64 = 256;
const CHANNEL_WEIGHTS: [f32; 4] = [0.0042, 0.075, 0.07, 0.3333];

#[derive(Clone, Debug, Default)]
pub(crate) struct QuantSpline {
    pub points: Vec<(i64, i64)>,
    pub xyb_dct: [[i32; 32]; 3],
    pub sigma_dct: [i32; 32],
}

#[derive(Debug)]
pub(crate) struct Splines {
    pub splines: Vec<QuantSpline>,
    pub quant_adjust: i32,
}

fn read_signed(decoder: &mut Decoder, r: &mut BitReader, ctx: usize) -> Result<i64> {
    Ok(i64::from(unpack_signed(decoder.read(r, ctx, 0)?)))
}

fn check_position((x, y): (i64, i64)) -> Result<()> {
    if x.unsigned_abs().max(y.unsigned_abs()) >= COORDINATE_LIMIT {
        return Err(Error::corrupt(CODEC, "spline control point out of range"));
    }
    Ok(())
}

fn too_much_work() -> Error {
    Error::corrupt(CODEC, "splines too long or too wide for the frame")
}

impl Splines {
    pub(crate) fn parse(r: &mut BitReader, width: u32, height: u32) -> Result<Self> {
        let mut decoder = Decoder::parse(r, 6)?;
        decoder.begin(r)?;
        let num_pixels = (width as usize).saturating_mul(height as usize);
        let num_splines = decoder.read(r, 2, 0)? as usize;
        if num_splines >= MAX_NUM_SPLINES.min(num_pixels / 4) {
            return Err(Error::unsupported(CODEC, "too many splines"));
        }
        let num_splines = num_splines + 1;
        let mut start_points = Vec::with_capacity(num_splines);
        let mut prev = (i64::from(decoder.read(r, 1, 0)?), i64::from(decoder.read(r, 1, 0)?));
        start_points.push(prev);
        for _ in 1..num_splines {
            prev.0 = prev.0.saturating_add(read_signed(&mut decoder, r, 1)?);
            prev.1 = prev.1.saturating_add(read_signed(&mut decoder, r, 1)?);
            start_points.push(prev);
        }
        let quant_adjust = read_signed(&mut decoder, r, 0)? as i32;
        let mut splines = Vec::with_capacity(num_splines);
        let mut total_points = 0usize;
        for start in start_points {
            check_position(start)?;
            let num_points = decoder.read(r, 3, 0)? as usize;
            total_points = total_points.saturating_add(num_points);
            if total_points > MAX_NUM_CONTROL_POINTS.min(num_pixels / 2) {
                return Err(Error::unsupported(CODEC, "too many spline points"));
            }
            let mut points = Vec::with_capacity(num_points + 1);
            let mut current = start;
            let mut delta = (0i64, 0i64);
            points.push(current);
            for _ in 0..num_points {
                let previous = current;
                delta.0 = delta.0.saturating_add(read_signed(&mut decoder, r, 4)?);
                delta.1 = delta.1.saturating_add(read_signed(&mut decoder, r, 4)?);
                current.0 = current
                    .0
                    .checked_add(delta.0)
                    .ok_or_else(|| Error::corrupt(CODEC, "spline control point overflow"))?;
                current.1 = current
                    .1
                    .checked_add(delta.1)
                    .ok_or_else(|| Error::corrupt(CODEC, "spline control point overflow"))?;
                check_position(current)?;
                if current == previous {
                    return Err(Error::corrupt(CODEC, "repeated spline control point"));
                }
                points.push(current);
            }
            let mut spline = QuantSpline {
                points,
                ..QuantSpline::default()
            };
            for channel in &mut spline.xyb_dct {
                for v in channel.iter_mut() {
                    *v = unpack_signed(decoder.read(r, 5, 0)?);
                }
            }
            for v in &mut spline.sigma_dct {
                *v = unpack_signed(decoder.read(r, 5, 0)?);
            }
            splines.push(spline);
        }
        decoder.finalize(r)?;
        Ok(Self { splines, quant_adjust })
    }

    /// Adds every spline to the XYB planes of a frame of `width` x `height` samples (planes may be wider than the frame).
    pub(crate) fn render(
        &self,
        planes: &mut [SamplePlane; 3],
        width: usize,
        height: usize,
        base_correlation: (f32, f32),
    ) -> Result<()> {
        let mut work = (width as u64 * height as u64)
            .saturating_mul(MAX_LAYERS)
            .saturating_add(MIN_WORK);
        for quant in &self.splines {
            let spline = Spline::dequant(quant, self.quant_adjust, base_correlation);
            spline.draw(planes, width, height, &mut work)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Point {
    x: f32,
    y: f32,
}

impl Point {
    fn add(self, o: Self) -> Self {
        Self {
            x: self.x + o.x,
            y: self.y + o.y,
        }
    }

    fn sub(self, o: Self) -> Self {
        Self {
            x: self.x - o.x,
            y: self.y - o.y,
        }
    }

    fn scale(self, f: f32) -> Self {
        Self {
            x: self.x * f,
            y: self.y * f,
        }
    }

    fn mirror(self, center: Self) -> Self {
        Self {
            x: 2.0 * center.x - self.x,
            y: 2.0 * center.y - self.y,
        }
    }

    fn norm_squared(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    fn norm(self) -> f32 {
        self.norm_squared().sqrt()
    }
}

struct SplineArc {
    point: Point,
    length: f32,
}

struct Spline {
    points: Vec<Point>,
    xyb_dct: [[f32; 32]; 3],
    sigma_dct: [f32; 32],
}

impl Spline {
    fn dequant(quant: &QuantSpline, quant_adjust: i32, base_correlation: (f32, f32)) -> Self {
        let points = quant
            .points
            .iter()
            .map(|&(x, y)| Point {
                x: x as f32,
                y: y as f32,
            })
            .collect();
        let qa = quant_adjust as f32;
        let inverted_qa = if qa >= 0.0 {
            1.0 / (1.0 + qa / 8.0)
        } else {
            1.0 - qa / 8.0
        };
        let mut xyb_dct = [[0f32; 32]; 3];
        for (c, channel) in xyb_dct.iter_mut().enumerate() {
            for (i, v) in channel.iter_mut().enumerate() {
                *v = quant.xyb_dct[c][i] as f32 * CHANNEL_WEIGHTS[c] * inverted_qa;
            }
        }
        for i in 0..32 {
            xyb_dct[0][i] += base_correlation.0 * xyb_dct[1][i];
            xyb_dct[2][i] += base_correlation.1 * xyb_dct[1][i];
        }
        let mut sigma_dct = [0f32; 32];
        for (v, &q) in sigma_dct.iter_mut().zip(&quant.sigma_dct) {
            *v = q as f32 * CHANNEL_WEIGHTS[3] * inverted_qa;
        }
        Self {
            points,
            xyb_dct,
            sigma_dct,
        }
    }

    /// Centripetal Catmull-Rom segments sampled 16 times each.
    fn upsampled_points(&self) -> Vec<Point> {
        let s = &self.points;
        if s.len() == 1 {
            return vec![s[0]];
        }
        let mut extended = Vec::with_capacity(s.len() + 2);
        extended.push(s[1].mirror(s[0]));
        extended.extend_from_slice(s);
        extended.push(s[s.len() - 2].mirror(s[s.len() - 1]));
        let mut out = Vec::with_capacity(16 * (extended.len() - 3) + 1);
        for i in 0..extended.len() - 3 {
            let p = [extended[i], extended[i + 1], extended[i + 2], extended[i + 3]];
            let mut t = [0f32; 4];
            out.push(p[1]);
            for k in 1..4 {
                t[k] = t[k - 1] + p[k].sub(p[k - 1]).norm_squared().powf(0.25);
            }
            for step in 1..16 {
                let knot = t[1] + (step as f32 / 16.0) * (t[2] - t[1]);
                let mut a = [Point::default(); 3];
                for k in 0..3 {
                    a[k] = p[k].add(p[k + 1].sub(p[k]).scale((knot - t[k]) / (t[k + 1] - t[k])));
                }
                let mut b = [Point::default(); 2];
                for k in 0..2 {
                    b[k] = a[k].add(a[k + 1].sub(a[k]).scale((knot - t[k]) / (t[k + 2] - t[k])));
                }
                out.push(b[0].add(b[1].sub(b[0]).scale((knot - t[1]) / (t[2] - t[1]))));
            }
        }
        out.push(s[s.len() - 1]);
        out
    }

    /// Points spaced one unit of arc length apart, `None` when there are more than `most`.
    fn samples(&self, most: u64) -> Option<Vec<SplineArc>> {
        let points = self.upsampled_points();
        let mut current = points[0];
        let mut next_idx = 0;
        let mut all = vec![SplineArc {
            point: current,
            length: 1.0,
        }];
        while next_idx < points.len() {
            if all.len() as u64 >= most {
                return None;
            }
            let mut prev = current;
            let mut arclength = 0f32;
            loop {
                if next_idx >= points.len() {
                    all.push(SplineArc {
                        point: prev,
                        length: arclength,
                    });
                    break;
                }
                let next = points[next_idx];
                let to_next = next.sub(prev).norm();
                if arclength + to_next >= 1.0 {
                    current = prev.add(next.sub(prev).scale((1.0 - arclength) / to_next));
                    all.push(SplineArc {
                        point: current,
                        length: 1.0,
                    });
                    break;
                }
                arclength += to_next;
                prev = next;
                next_idx += 1;
            }
        }
        Some(all)
    }

    /// Takes the samples it touches from `work`, an error when they are more.
    fn draw(&self, planes: &mut [SamplePlane; 3], width: usize, height: usize, work: &mut u64) -> Result<()> {
        let arcs = self.samples(*work / STEP_WORK).ok_or_else(too_much_work)?;
        let arclength = arcs.len() as f32 - 2.0 + arcs[arcs.len() - 1].length;
        for (i, arc) in arcs.iter().enumerate() {
            let t = 31.0 * (i as f32 / arclength).min(1.0);
            let sigma = continuous_idct(&self.sigma_dct, t);
            let inv_sigma = 1.0 / sigma;
            let values = [
                continuous_idct(&self.xyb_dct[0], t) * arc.length,
                continuous_idct(&self.xyb_dct[1], t) * arc.length,
                continuous_idct(&self.xyb_dct[2], t) * arc.length,
            ];
            let max_color = values.into_iter().fold(f32::NEG_INFINITY, f32::max).max(0.01);
            let max_distance = (2.0 * (core::f32::consts::LN_10 * 3.0 + max_color)).sqrt() * sigma.abs();
            let xbegin = ((arc.point.x - max_distance + 0.5).floor() as i32).max(0);
            let xend = ((arc.point.x + max_distance + 1.5).floor() as i32).min(width as i32);
            let ybegin = ((arc.point.y - max_distance + 0.5).floor() as i32).max(0);
            let yend = ((arc.point.y + max_distance + 1.5).floor() as i32).min(height as i32);
            let area = (i64::from(xend) - i64::from(xbegin)).max(0) * (i64::from(yend) - i64::from(ybegin)).max(0);
            *work = work
                .checked_sub(STEP_WORK + area.unsigned_abs())
                .ok_or_else(too_much_work)?;
            for (channel, plane) in planes.iter_mut().enumerate() {
                for y in ybegin..yend {
                    for x in xbegin..xend {
                        let index = y as usize * plane.width + x as usize;
                        let Some(sample) = plane.data.get_mut(index) else { break };
                        let dx = x as f32 - arc.point.x;
                        let dy = y as f32 - arc.point.y;
                        let distance = dx.hypot(dy);
                        const SQRT_0125: f32 = 0.353_553_38;
                        let factor = erf((0.5 * distance + SQRT_0125) * inv_sigma)
                            - erf((0.5 * distance - SQRT_0125) * inv_sigma);
                        *sample += 0.25 * values[channel] * sigma * factor * factor;
                    }
                }
            }
        }
        Ok(())
    }
}

fn continuous_idct(dct: &[f32; 32], t: f32) -> f32 {
    let mut res = dct[0];
    for (i, &c) in dct.iter().enumerate().skip(1) {
        let theta = i as f32 * (core::f32::consts::PI / 32.0) * (t + 0.5);
        res += core::f32::consts::SQRT_2 * c * theta.cos();
    }
    res
}

#[allow(clippy::excessive_precision)]
fn erf(x: f32) -> f32 {
    let ax = x.abs();
    let d1 = ax * 7.77394369e-02 + 2.05260015e-04;
    let d2 = d1 * ax + 2.32120216e-01;
    let d3 = d2 * ax + 2.77820801e-01;
    let d4 = d3 * ax + 1.0;
    let d5 = d4 * d4;
    let inv = 1.0 / d5;
    let result = 1.0 - inv * inv;
    if x < 0.0 { -result } else { result }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(w: usize, h: usize) -> SamplePlane {
        SamplePlane {
            width: w,
            height: h,
            data: vec![0.0; w * h],
        }
    }

    #[test]
    fn erf_is_odd_and_saturates() {
        assert!((erf(0.0)).abs() < 1e-3);
        assert!((erf(5.0) - 1.0).abs() < 1e-3);
        assert_eq!(erf(-1.0), -erf(1.0));
        assert!((erf(1.0) - 0.8427).abs() < 2e-3);
    }

    #[test]
    fn constant_idct_returns_dc() {
        let mut dct = [0f32; 32];
        dct[0] = 2.5;
        assert_eq!(continuous_idct(&dct, 7.3), 2.5);
    }

    #[test]
    fn single_point_spline_draws_a_blob_around_its_point() {
        let mut quant = QuantSpline {
            points: vec![(8, 8)],
            ..QuantSpline::default()
        };
        quant.xyb_dct[1][0] = 100;
        quant.sigma_dct[0] = 12;
        let splines = Splines {
            splines: vec![quant],
            quant_adjust: 0,
        };
        let mut planes = [plane(16, 16), plane(16, 16), plane(16, 16)];
        splines.render(&mut planes, 16, 16, (0.0, 1.0)).unwrap();
        let centre = planes[1].data[8 * 16 + 8];
        assert!(centre > 0.0);
        assert!(centre > planes[1].data[8 * 16 + 14]);
        assert!(planes[1].data[0] < centre * 0.1);
        assert!(planes[2].data[8 * 16 + 8] > 0.0);
    }

    #[test]
    fn samples_are_unit_spaced_on_a_straight_line() {
        let spline = Spline {
            points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 10.0, y: 0.0 }],
            xyb_dct: [[0.0; 32]; 3],
            sigma_dct: [0.0; 32],
        };
        let arcs = spline.samples(100).unwrap();
        assert!(arcs.len() >= 11);
        assert!((arcs[1].point.x - 1.0).abs() < 1e-3);
        assert!(arcs.iter().all(|a| a.point.y.abs() < 1e-3));
    }

    fn line_to(x: i64, sigma: i32) -> Splines {
        let mut quant = QuantSpline {
            points: vec![(0, 0), (x, 0)],
            ..QuantSpline::default()
        };
        quant.sigma_dct[0] = sigma;
        Splines {
            splines: vec![quant],
            quant_adjust: 0,
        }
    }

    #[test]
    fn a_small_frame_does_not_pay_for_endless_or_huge_splines() {
        let mut planes = [plane(64, 64), plane(64, 64), plane(64, 64)];
        let mut render = |splines: Splines| splines.render(&mut planes, 64, 64, (0.0, 1.0));
        assert!(render(line_to(5000, 3)).is_ok());
        assert!(render(line_to(COORDINATE_LIMIT as i64 - 1, 3)).is_err());
        assert!(render(line_to(50_000, i32::MAX)).is_err());
    }

    #[test]
    fn control_points_far_away_are_refused() {
        let limit = COORDINATE_LIMIT as i64;
        assert!(check_position((limit - 1, 1 - limit)).is_ok());
        for far in [(limit, 0), (0, -limit), (i64::MIN, 0)] {
            assert!(check_position(far).is_err());
        }
    }

    #[test]
    fn dequant_applies_base_correlation_to_x_and_b() {
        let mut quant = QuantSpline {
            points: vec![(0, 0)],
            ..QuantSpline::default()
        };
        quant.xyb_dct[1][0] = 10;
        let spline = Spline::dequant(&quant, 0, (0.5, 1.0));
        let y = 10.0 * CHANNEL_WEIGHTS[1];
        assert!((spline.xyb_dct[0][0] - 0.5 * y).abs() < 1e-6);
        assert!((spline.xyb_dct[2][0] - y).abs() < 1e-6);
    }
}
