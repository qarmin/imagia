//! Drawing a group with filters: the layer is the filter region at device scale (rotation and skew are applied
//! when the filtered layer is composited, as resvg does), the filters run on it before clip and mask.

use super::{
    filter,
    raster::{Budget, FillRule, IRect, Mask, PathBuilder, Pixmap, Rect, Transform, fill_mask},
    render::{Renderer, effect_box, limit_error},
    tree::Group,
};
use crate::{Error, Result};

/// The layer of a filtered group is at most this many canvases wide and high, centred on the canvas.
const MAX_CANVASES: i32 = 5;
const CANVASES_BEFORE: i32 = 2;
const IDENTITY_EPSILON: f32 = 1.0e-6;

fn is_identity(ts: Transform) -> bool {
    [ts.sx - 1.0, ts.sy - 1.0, ts.kx, ts.ky]
        .iter()
        .all(|v| v.abs() < IDENTITY_EPSILON)
}

impl Renderer {
    pub(super) fn filtered_group(&mut self, group: &Group, ts: Transform, target: &mut Pixmap) -> Result<()> {
        let local = ts.pre_concat(group.transform);
        let (sx, sy) = (local.sx.hypot(local.ky), local.kx.hypot(local.sy));
        if !(sx > 0.0 && sy > 0.0) {
            return Ok(());
        }
        let rest = Transform::from_row(local.sx / sx, local.ky / sx, local.kx / sy, local.sy / sy, 0.0, 0.0);
        let Some(inverse) = rest.invert() else { return Ok(()) };
        let scaled = inverse.pre_concat(local);
        let Some(region) = group.filters.iter().fold(None, |acc, f| {
            let r = f.region;
            let rect = Rect::from_xywh(r.x, r.y, r.width, r.height);
            super::render::union(acc, rect)
        }) else {
            return Ok(());
        };
        let Some(device) = region.transform(scaled) else {
            return Ok(());
        };
        let wanted = IRect {
            x: device.x().floor() as i32,
            y: device.y().floor() as i32,
            width: device.width().ceil().max(1.0) as u32,
            height: device.height().ceil().max(1.0) as u32,
        };
        let canvas = target.bounds();
        let limit = Rect::from_xywh(
            (CANVASES_BEFORE * -(canvas.width as i32)) as f32,
            (CANVASES_BEFORE * -(canvas.height as i32)) as f32,
            (MAX_CANVASES * canvas.width as i32) as f32,
            (MAX_CANVASES * canvas.height as i32) as f32,
        )
        .and_then(|r| r.transform(inverse))
        .and_then(|r| IRect::enclosing(&r));
        let Some(area) = limit.and_then(|l| wanted.intersect(&l)) else {
            return Ok(());
        };
        let pixels = u64::from(area.width) * u64::from(area.height);
        let kernels = group.filters.iter().map(|f| f.convolution_values()).sum::<u64>();
        self.work
            .spend_convolution(pixels.saturating_mul(kernels))
            .map_err(limit_error)?;
        let mut layer = self.layer(area.width, area.height)?;
        let layer_ts = scaled.post_translate(-area.x as f32, -area.y as f32);
        let adjust = local
            .invert()
            .map_or_else(Transform::identity, |l| layer_ts.pre_concat(l));
        let saved = self.enter_context(group, adjust, ts, layer_ts);
        let drawn = group
            .children
            .iter()
            .try_for_each(|c| self.node(c, layer_ts, &mut layer));
        self.frames = saved;
        let drawn = drawn.and_then(|()| {
            let mut budget = core::mem::take(&mut self.layer_budget);
            let recolor = self.recolor.clone();
            let recoloured = recolor.is_some();
            let map = |c: [f32; 4]| {
                recolor
                    .as_ref()
                    .map_or(c, |r| r(super::raster::Color::from_rgba(c)).rgba())
            };
            let result = group.filters.iter().try_for_each(|f| {
                filter::apply(
                    f,
                    &mut layer,
                    layer_ts,
                    &mut budget,
                    &mut |root, ts, (w, h), left| {
                        core::mem::swap(&mut self.layer_budget, left);
                        let outer = core::mem::take(&mut self.frames);
                        let image = self
                            .layer(w, h)
                            .and_then(|mut p| self.group(root, ts, &mut p).map(|()| p));
                        self.frames = outer;
                        core::mem::swap(&mut self.layer_budget, left);
                        image
                    },
                    recoloured.then_some(&map as &dyn Fn([f32; 4]) -> [f32; 4]),
                )
            });
            self.layer_budget = budget;
            result
        });
        let bbox = effect_box(&group.children);
        let mask = match drawn {
            Ok(()) => self.effect_mask(group, layer_ts, bbox, area.width, area.height),
            Err(e) => Err(e),
        };
        self.release(&layer);
        let Some(mask) = mask? else { return Ok(()) };
        if is_identity(rest) {
            target.draw_pixmap(area.x, area.y, &layer, group.opacity, mask.as_ref(), group.blend);
        } else {
            draw_rotated(
                target,
                &layer,
                (area.x, area.y),
                rest,
                group,
                mask.as_ref(),
                &mut self.work,
            )?;
        }
        Ok(())
    }
}

fn draw_rotated(
    target: &mut Pixmap,
    layer: &Pixmap,
    origin: (i32, i32),
    rest: Transform,
    group: &Group,
    mask: Option<&Mask>,
    work: &mut Budget,
) -> Result<()> {
    let Some(inverse) = rest.invert() else { return Ok(()) };
    let (w, h) = (layer.width() as f32, layer.height() as f32);
    let corner = |x: f32, y: f32| rest.map(super::raster::Point::new(origin.0 as f32 + x, origin.1 as f32 + y));
    let corners = [corner(0.0, 0.0), corner(w, 0.0), corner(0.0, h), corner(w, h)];
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for c in corners {
        lo = (lo.0.min(c.x), lo.1.min(c.y));
        hi = (hi.0.max(c.x), hi.1.max(c.y));
    }
    let Some(span) = Rect::from_ltrb(lo.0, lo.1, hi.0, hi.1)
        .and_then(|r| IRect::enclosing(&r))
        .and_then(|r| r.intersect(&target.bounds()))
    else {
        return Ok(());
    };
    let Some(mut warped) = Pixmap::new(span.width, span.height) else {
        return Ok(());
    };
    let Some(mut coverage) = Mask::new(span.width, span.height) else {
        return Ok(());
    };
    if let Some(outline) = Rect::from_xywh(origin.0 as f32, origin.1 as f32, w, h).map(PathBuilder::from_rect) {
        let into_span = rest.post_translate(-span.x as f32, -span.y as f32);
        fill_mask(&mut coverage, &outline, FillRule::Winding, into_span, work).map_err(|e| Error::LimitExceeded {
            what: e.what,
            value: e.limit,
            limit: e.limit,
        })?;
    }
    let source = Source { layer, mask };
    let span_width = span.width as usize;
    let step = (fixed(inverse.sx), fixed(inverse.ky));
    for (row, line) in warped.data_mut().chunks_exact_mut(span_width * 4).enumerate() {
        let start = inverse.map(super::raster::Point::new(
            span.x as f32 + 0.5,
            (span.y + row as i32) as f32 + 0.5,
        ));
        let (mut sx, mut sy) = (
            fixed(start.x - origin.0 as f32 - 0.5),
            fixed(start.y - origin.1 as f32 - 0.5),
        );
        let covered = &coverage.data()[row * span_width..(row + 1) * span_width];
        for (out, &cover) in line.as_chunks_mut::<4>().0.iter_mut().zip(covered) {
            let (fx, fy) = (sx, sy);
            sx += step.0;
            sy += step.1;
            if cover == 0 {
                continue;
            }
            let (x0, y0) = ((fx >> FRACTION_BITS) as i32, (fy >> FRACTION_BITS) as i32);
            let (wx, wy) = (weight(fx), weight(fy));
            if mask.is_none() && source.inside(x0, y0) {
                *out = source.bilinear(x0 as usize, y0 as usize, (wx, wy), cover);
                continue;
            }
            let (tx, ty) = (wx as f32 / WEIGHT_ONE as f32, wy as f32 / WEIGHT_ONE as f32);
            let k = f32::from(cover) / 255.0;
            let (a, b, below_left, d) = (
                source.texel(x0, y0),
                source.texel(x0 + 1, y0),
                source.texel(x0, y0 + 1),
                source.texel(x0 + 1, y0 + 1),
            );
            for c in 0..4 {
                let top = a[c] + (b[c] - a[c]) * tx;
                let bottom = below_left[c] + (d[c] - below_left[c]) * tx;
                out[c] = ((top + (bottom - top) * ty) * k + 0.5) as u8;
            }
        }
    }
    target.draw_pixmap(span.x, span.y, &warped, group.opacity, None, group.blend);
    Ok(())
}

/// Largest magnitude sampled (in texels or texels per pixel); beyond it the position is clamped (the texel lookup clamps anyway).
const SAMPLE_LIMIT: f32 = 1.0e6;
const FRACTION_BITS: u32 = 16;

#[inline(always)]
fn fixed(v: f32) -> i64 {
    (v.clamp(-SAMPLE_LIMIT, SAMPLE_LIMIT) * (1u32 << FRACTION_BITS) as f32) as i64
}

/// The fraction of a fixed point coordinate as a weight in `0..WEIGHT_ONE`.
#[inline(always)]
fn weight(v: i64) -> u32 {
    ((v >> (FRACTION_BITS - WEIGHT_BITS)) as u32) & (WEIGHT_ONE - 1)
}

struct Source<'a> {
    layer: &'a Pixmap,
    mask: Option<&'a Mask>,
}

const WEIGHT_BITS: u32 = 8;
const WEIGHT_ONE: u32 = 1 << WEIGHT_BITS;
const LANE_MASK: u32 = 0x00ff_00ff;

/// `a * (1 - w) + b * w` per byte for `w` in `0..=WEIGHT_ONE`; the two lanes of 16 bits keep the products apart.
#[inline(always)]
fn lerp_packed(a: u32, b: u32, w: u32) -> u32 {
    let mix = |a: u32, b: u32| a * (WEIGHT_ONE - w) + b * w;
    let even = (mix(a & LANE_MASK, b & LANE_MASK) >> 8) & LANE_MASK;
    let odd = mix((a >> 8) & LANE_MASK, (b >> 8) & LANE_MASK) & !LANE_MASK;
    even | odd
}

/// Every byte times `k / WEIGHT_ONE` for `k` in `0..=WEIGHT_ONE`.
#[inline(always)]
fn scale_packed(a: u32, k: u32) -> u32 {
    let even = (((a & LANE_MASK) * k) >> 8) & LANE_MASK;
    let odd = (((a >> 8) & LANE_MASK) * k) & !LANE_MASK;
    even | odd
}

impl Source<'_> {
    #[inline(always)]
    fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x + 1 < self.layer.width() as i32 && y + 1 < self.layer.height() as i32
    }

    /// Bilinear sample at the texel `(x, y)` plus the weights, scaled by `cover`; two channels per `u32` lane.
    #[inline(always)]
    fn bilinear(&self, x: usize, y: usize, (wx, wy): (u32, u32), cover: u8) -> [u8; 4] {
        let stride = self.layer.width() as usize * 4;
        let data = self.layer.data();
        let i = y * stride + x * 4;
        let load = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap_or_default());
        let top = lerp_packed(load(i), load(i + 4), wx);
        let bottom = lerp_packed(load(i + stride), load(i + stride + 4), wx);
        let mut value = lerp_packed(top, bottom, wy);
        if cover != u8::MAX {
            value = scale_packed(value, u32::from(cover) + 1);
        }
        value.to_le_bytes()
    }

    #[inline(always)]
    fn texel(&self, x: i32, y: i32) -> [f32; 4] {
        let (width, height) = (self.layer.width() as usize, self.layer.height() as usize);
        let (x, y) = (
            x.clamp(0, width as i32 - 1) as usize,
            y.clamp(0, height as i32 - 1) as usize,
        );
        let i = (y * width + x) * 4;
        let mut px: [f32; 4] = core::array::from_fn(|c| f32::from(self.layer.data()[i + c]));
        if let Some(m) = self.mask {
            let k = f32::from(m.data()[y * width + x]) / 255.0;
            px = px.map(|v| v * k);
        }
        px
    }
}
