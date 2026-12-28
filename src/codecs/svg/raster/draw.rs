//! Filling and stroking paths onto pixmaps and masks.

use super::{
    budget::{Budget, LimitError},
    dash::{Dash, dash_contours},
    fill::{FillRule, fill_polygons},
    flatten::{Contour, flatten, flatten_for_stroke},
    geom::{IRect, Point, Rect, Transform},
    path::Path,
    pixmap::{Mask, Pixmap},
    shader::{Color, Shader},
    stroke::{LineCap, LineJoin, Style, stroke_contours},
};

/// Distance between the flattened curve and the true one, in device pixels.
const FLATNESS: f32 = 0.1;
/// A square cap reaches out of the geometry by this many half widths.
const CAP_REACH: f32 = 1.5;

#[derive(Clone, Debug)]
pub struct Paint {
    pub shader: Shader,
    pub anti_alias: bool,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            shader: Shader::Solid(Color::BLACK),
            anti_alias: true,
        }
    }
}

impl Paint {
    pub fn set_color(&mut self, color: Color) {
        self.shader = Shader::Solid(color);
    }
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub width: f32,
    /// The width and dashes are in device pixels whatever the transform of the path.
    pub non_scaling: bool,
    pub miter_limit: f32,
    pub line_cap: LineCap,
    pub line_join: LineJoin,
    pub dash: Option<Dash>,
}

fn region_of<'a>(polygons: impl Iterator<Item = &'a [Point]>, within: IRect) -> Option<IRect> {
    let mut bounds: Option<Rect> = None;
    for p in polygons.flatten() {
        let r = Rect::from_ltrb(p.x, p.y, p.x, p.y)?;
        bounds = Some(bounds.map_or(r, |b| b.union(&r)));
    }
    IRect::enclosing(&bounds?)?.intersect(&within)
}

fn device(mut contours: Vec<Contour>, ts: Transform) -> Vec<Contour> {
    for c in &mut contours {
        for p in &mut c.points {
            *p = ts.map(*p);
        }
    }
    contours
}

/// The part of the user space that can reach `within` after `ts`, widened by `pad` user units.
fn visible_user_rect(ts: Transform, within: IRect, pad: f32) -> Option<Rect> {
    let device = Rect::from_xywh(
        within.x as f32,
        within.y as f32,
        within.width as f32,
        within.height as f32,
    )?;
    device.transform(ts.invert()?)?.inflate(pad)
}

fn user_tolerance(ts: Transform) -> f32 {
    let scale = ts.mean_scale();
    if scale > f32::EPSILON {
        FLATNESS / scale
    } else {
        FLATNESS
    }
}

const COLOR_CHUNK: usize = 128;

#[inline(always)]
fn blend_pixel(dst: &mut [u8], s: &[f32; 4], cov: u8, mask: Option<u8>, anti_alias: bool) {
    let mut k = if anti_alias {
        f32::from(cov) / 255.0
    } else if cov >= 128 {
        1.0
    } else {
        return;
    };
    if let Some(m) = mask {
        k *= f32::from(m) / 255.0;
    }
    if k >= 1.0 && s[3] >= 1.0 {
        for c in 0..4 {
            dst[c] = (s[c] * 255.0 + 0.5).min(255.0) as u8;
        }
        return;
    }
    let inverse = 1.0 - s[3] * k;
    for c in 0..4 {
        let v = s[c] * 255.0 * k + f32::from(dst[c]) * inverse;
        dst[c] = (v + 0.5).min(255.0) as u8;
    }
}

#[inline(always)]
fn div255(v: u32) -> u32 {
    let t = v + 128;
    (t + (t >> 8)) >> 8
}

#[inline(always)]
fn blend_bytes(dst: &mut [u8], s: [u8; 4], cov: u8, mask: Option<u8>, anti_alias: bool) {
    let mut k = if anti_alias {
        u32::from(cov)
    } else if cov >= 128 {
        255
    } else {
        return;
    };
    if let Some(m) = mask {
        k = div255(k * u32::from(m));
    }
    if k == 255 && s[3] == 255 {
        dst.copy_from_slice(&s);
        return;
    }
    let inverse = 255 - div255(u32::from(s[3]) * k);
    for c in 0..4 {
        let v = div255(u32::from(s[c]) * k) + div255(u32::from(dst[c]) * inverse);
        dst[c] = v.min(255) as u8;
    }
}

/// Source-over of premultiplied `src` pixels at full coverage, without branches so that it vectorises.
fn over_opaque_coverage(dst: &mut [u8], src: &[[u8; 4]]) {
    crate::avx2::with_avx2(
        #[inline(always)]
        || {
            for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                let inverse = 255 - u32::from(s[3]);
                for c in 0..4 {
                    d[c] = (u32::from(s[c]) + div255(u32::from(d[c]) * inverse)).min(255) as u8;
                }
            }
        },
    );
}

/// Pixels tested together for full or no coverage.
const RUN: usize = 8;

fn blend_row(pm: &mut Pixmap, y: i32, x: i32, coverage: &[u8], paint: &Paint, mask: Option<&Mask>) {
    if y < 0 || y >= pm.height() as i32 {
        return;
    }
    let width = pm.width() as usize;
    let mask_row = mask.map(|m| &m.data()[y as usize * width..][..width]);
    let row = &mut pm.data_mut()[y as usize * width * 4..][..width * 4];
    let first = (-x).max(0) as usize;
    let end = coverage.len().min((width as i32 - x).max(0) as usize);
    if let Shader::Solid(color) = &paint.shader {
        let s = color.premultiplied().map(|v| (v * 255.0 + 0.5).min(255.0) as u8);
        let opaque_run = mask_row.is_none() && s[3] == u8::MAX;
        let mut i = first;
        while i < end {
            if i + RUN <= end {
                let word = u64::from_ne_bytes(coverage[i..i + RUN].try_into().unwrap_or_default());
                if opaque_run && word == u64::MAX {
                    let px = (x + i as i32) as usize;
                    for dst in row[px * 4..][..RUN * 4].as_chunks_mut::<4>().0 {
                        *dst = s;
                    }
                    i += RUN;
                    continue;
                }
                if word == 0 {
                    i += RUN;
                    continue;
                }
            }
            if coverage[i] != 0 {
                let px = (x + i as i32) as usize;
                blend_bytes(
                    &mut row[px * 4..][..4],
                    s,
                    coverage[i],
                    mask_row.map(|m| m[px]),
                    paint.anti_alias,
                );
            }
            i += 1;
        }
        return;
    }
    let mut colors = [[0.0f32; 4]; COLOR_CHUNK];
    let mut bytes = [[0u8; 4]; COLOR_CHUNK];
    let mut start = first;
    while start < end {
        let stop = end.min(start + COLOR_CHUNK);
        if paint.shader.bytes_at(x + start as i32, y, &mut bytes[..stop - start]) {
            if mask_row.is_none() && coverage[start..stop].iter().all(|&c| c == u8::MAX) {
                let px = (x + start as i32) as usize;
                over_opaque_coverage(&mut row[px * 4..][..(stop - start) * 4], &bytes[..stop - start]);
                start = stop;
                continue;
            }
            for (i, s) in (start..stop).zip(bytes.iter()) {
                if coverage[i] != 0 {
                    let px = (x + i as i32) as usize;
                    blend_bytes(
                        &mut row[px * 4..][..4],
                        *s,
                        coverage[i],
                        mask_row.map(|m| m[px]),
                        paint.anti_alias,
                    );
                }
            }
            start = stop;
            continue;
        }
        let colors = &mut colors[..stop - start];
        paint.shader.colors_at(x + start as i32, y, colors);
        for (i, s) in (start..stop).zip(colors.iter()) {
            if coverage[i] != 0 {
                let px = (x + i as i32) as usize;
                blend_pixel(
                    &mut row[px * 4..][..4],
                    s,
                    coverage[i],
                    mask_row.map(|m| m[px]),
                    paint.anti_alias,
                );
            }
        }
        start = stop;
    }
}

fn paint_polygons(pm: &mut Pixmap, polygons: &[&[Point]], rule: FillRule, paint: &Paint, mask: Option<&Mask>) {
    let Some(region) = region_of(polygons.iter().copied(), pm.bounds()) else {
        return;
    };
    fill_polygons(polygons.iter().copied(), rule, region, |y, x, cov| {
        blend_row(pm, y, x, cov, paint, mask);
    });
}

pub fn fill_path(
    pm: &mut Pixmap,
    path: &Path,
    paint: &Paint,
    rule: FillRule,
    ts: Transform,
    mask: Option<&Mask>,
    budget: &mut Budget,
) -> Result<(), LimitError> {
    budget.begin_operation();
    let cull = visible_user_rect(ts, pm.bounds(), 1.0);
    let contours = device(flatten(path, user_tolerance(ts), cull.as_ref(), budget)?, ts);
    let polygons: Vec<&[Point]> = contours.iter().map(|c| c.points.as_slice()).collect();
    let paint = Paint {
        shader: paint.shader.under(ts),
        anti_alias: paint.anti_alias,
    };
    paint_polygons(pm, &polygons, rule, &paint, mask);
    Ok(())
}

fn outline(
    path: &Path,
    stroke: &Stroke,
    ts: Transform,
    within: IRect,
    budget: &mut Budget,
) -> Result<Vec<Vec<Point>>, LimitError> {
    let tolerance = user_tolerance(ts);
    let reach = stroke.width / 2.0 * stroke.miter_limit.max(CAP_REACH) + tolerance;
    let cull = if stroke.dash.is_some() {
        None
    } else {
        visible_user_rect(ts, within, reach)
    };
    let mut contours = flatten_for_stroke(path, tolerance, stroke.width / 2.0, cull.as_ref(), budget)?;
    if let Some(dash) = &stroke.dash
        && let Some(dashed) = dash_contours(&contours, dash, budget)?
    {
        contours = dashed;
    }
    let style = Style {
        half_width: stroke.width / 2.0,
        cap: stroke.line_cap,
        join: stroke.line_join,
        miter_limit: stroke.miter_limit.max(1.0),
        tolerance,
    };
    let mut polygons = stroke_contours(&contours, &style, budget)?;
    for p in polygons.iter_mut().flatten() {
        *p = ts.map(*p);
    }
    Ok(polygons)
}

pub fn stroke_path(
    pm: &mut Pixmap,
    path: &Path,
    paint: &Paint,
    stroke: &Stroke,
    ts: Transform,
    mask: Option<&Mask>,
    budget: &mut Budget,
) -> Result<(), LimitError> {
    budget.begin_operation();
    if !(stroke.width.is_finite() && stroke.width > 0.0) {
        return Ok(());
    }
    let polygons = if stroke.non_scaling {
        let Some(device) = path.clone().transform(ts) else {
            return Ok(());
        };
        outline(&device, stroke, Transform::identity(), pm.bounds(), budget)?
    } else {
        outline(path, stroke, ts, pm.bounds(), budget)?
    };
    let refs: Vec<&[Point]> = polygons.iter().map(Vec::as_slice).collect();
    let paint = Paint {
        shader: paint.shader.under(ts),
        anti_alias: paint.anti_alias,
    };
    paint_polygons(pm, &refs, FillRule::Winding, &paint, mask);
    Ok(())
}

/// Sets the mask to the coverage of the path where that is larger than what the mask holds.
pub fn fill_mask(
    mask: &mut Mask,
    path: &Path,
    rule: FillRule,
    ts: Transform,
    budget: &mut Budget,
) -> Result<(), LimitError> {
    budget.begin_operation();
    let within = IRect {
        x: 0,
        y: 0,
        width: mask.width(),
        height: mask.height(),
    };
    let cull = visible_user_rect(ts, within, 1.0);
    let contours = device(flatten(path, user_tolerance(ts), cull.as_ref(), budget)?, ts);
    let polygons: Vec<&[Point]> = contours.iter().map(|c| c.points.as_slice()).collect();
    let Some(region) = region_of(polygons.iter().copied(), within) else {
        return Ok(());
    };
    let width = mask.width() as usize;
    fill_polygons(polygons.iter().copied(), rule, region, |y, x, cov| {
        for (i, &c) in cov.iter().enumerate() {
            let px = x + i as i32;
            if px >= 0 && (px as usize) < width {
                let cell = &mut mask.data_mut()[y as usize * width + px as usize];
                *cell = (*cell).max(c);
            }
        }
    });
    Ok(())
}
