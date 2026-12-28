//! Applying a filter to a rendered layer: the graph is evaluated on whole-layer planes of premultiplied RGBA8,
//! every primitive computing only its subregion, in the colour space the primitive asks for.

use alloc::sync::Arc;

use super::{
    Area, Filter, Input, Primitive,
    color_space::{self, Space},
    exec,
    scratch::Scratch,
    simple, to_pixel, tree_rect,
};
use crate::{
    Error, Result,
    codecs::svg::{
        raster::{Pixmap, Transform},
        tree::Group,
    },
};

const CHANNELS: usize = 4;

/// Renders a group on a new layer of the given size; the bytes of the layer are taken from the budget.
type RenderImage<'r> = dyn FnMut(&Group, Transform, (u32, u32), &mut u64) -> Result<Pixmap> + 'r;

/// A pixel rectangle `[x0, y0, x1, y1]` that may reach outside the layer.
type Cell = [i64; 4];

struct Value {
    data: Arc<Vec<u8>>,
    space: Space,
    other: Option<Arc<Vec<u8>>>,
    cell: Cell,
}

pub(super) struct Pool<'b> {
    left: &'b mut u64,
    len: usize,
}

impl Pool<'_> {
    /// Refuses `bytes` that the budget does not hold; for buffers that are gone when the primitive is done.
    pub(super) fn check(&self, bytes: u64) -> Result<()> {
        if bytes > *self.left {
            return Err(Error::LimitExceeded {
                what: "svg filter bytes",
                value: bytes,
                limit: *self.left,
            });
        }
        Ok(())
    }

    pub(super) fn plane(&mut self) -> Result<Vec<u8>> {
        let bytes = self.len as u64;
        self.check(bytes)?;
        *self.left -= bytes;
        Ok(Scratch::take(self.len))
    }

    pub(super) fn give_back(&mut self, plane: &[u8]) {
        *self.left += plane.len() as u64;
    }

    fn release(&mut self, value: Value) {
        for rc in core::iter::once(value.data).chain(value.other) {
            if let Ok(plane) = Arc::try_unwrap(rc) {
                self.give_back(&plane);
                Scratch::give(plane);
            }
        }
    }

    fn view(&mut self, value: &mut Value, space: Space) -> Result<Arc<Vec<u8>>> {
        if value.space == space {
            return Ok(Arc::clone(&value.data));
        }
        if let Some(other) = &value.other {
            return Ok(Arc::clone(other));
        }
        let mut converted = self.plane()?;
        converted.copy_from_slice(&value.data);
        color_space::convert(&mut converted, space);
        let converted = Arc::new(converted);
        value.other = Some(Arc::clone(&converted));
        Ok(converted)
    }
}

fn covered(rect: [f32; 4], ts: Transform) -> Cell {
    let [x, y, width, height] = rect;
    if !(width > 0.0 && height > 0.0 && ts.sx.abs() > 0.0 && ts.sy.abs() > 0.0) {
        return [0; 4];
    }
    let [x0, x1] = [x, x + width].map(|v| v * ts.sx + ts.tx);
    let [y0, y1] = [y, y + height].map(|v| v * ts.sy + ts.ty);
    [
        to_pixel(x0.min(x1).floor()),
        to_pixel(y0.min(y1).floor()),
        to_pixel(x0.max(x1).ceil()),
        to_pixel(y0.max(y1).ceil()),
    ]
}

fn clip(cell: Cell, width: usize, height: usize) -> Area {
    let clamp = |v: i64, max: usize| v.clamp(0, max as i64) as usize;
    Area {
        x0: clamp(cell[0], width),
        y0: clamp(cell[1], height),
        x1: clamp(cell[2], width),
        y1: clamp(cell[3], height),
    }
}

/// The user space subregion of every node, with the attributes that are missing filled in (SVG 1.1, 15.7.3).
fn subregions(filter: &Filter) -> Vec<[f32; 4]> {
    let region = tree_rect(filter.region);
    let mut out: Vec<[f32; 4]> = Vec::with_capacity(filter.nodes.len());
    for node in &filter.nodes {
        let uses_region = matches!(node.primitive, Primitive::Tile)
            || node
                .inputs
                .iter()
                .any(|i| matches!(i, Input::SourceGraphic | Input::SourceAlpha));
        let default = node
            .inputs
            .iter()
            .filter_map(|i| match i {
                Input::Result(index) => Some(out[*index]),
                _ => None,
            })
            .reduce(|a, b| {
                let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
                let (x1, y1) = ((a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3]));
                [x0, y0, x1 - x0, y1 - y0]
            })
            .filter(|_| !uses_region)
            .unwrap_or(region);
        let s = node.subregion;
        out.push([
            s.x.unwrap_or(default[0]),
            s.y.unwrap_or(default[1]),
            s.width.unwrap_or(default[2]),
            s.height.unwrap_or(default[3]),
        ]);
    }
    out
}

/// Replaces the content of `layer` by `filter` applied to it. `ts` maps user space to layer pixels (scale and
/// translation only); `budget` is what the planes may still take and is restored on return.
pub(in crate::codecs::svg) fn apply(
    filter: &Filter,
    layer: &mut Pixmap,
    ts: Transform,
    budget: &mut u64,
    render_image: &mut RenderImage,
    recolor: Option<&dyn Fn([f32; 4]) -> [f32; 4]>,
) -> Result<()> {
    let (width, height) = (layer.width() as usize, layer.height() as usize);
    let region = clip(covered(tree_rect(filter.region), ts), width, height);
    let Some(last) = filter.nodes.len().checked_sub(1).filter(|_| !region.is_empty()) else {
        layer.data_mut().fill(0);
        return Ok(());
    };
    let mut needed = vec![false; filter.nodes.len()];
    needed[last] = true;
    let mut last_use = vec![0usize; filter.nodes.len()];
    for index in (0..filter.nodes.len()).rev() {
        if !needed[index] {
            continue;
        }
        for input in &filter.nodes[index].inputs {
            if let Input::Result(source) = *input {
                needed[source] = true;
                last_use[source] = last_use[source].max(index);
            }
        }
    }
    let subs = subregions(filter);
    let mut pool = Pool {
        left: budget,
        len: width * height * CHANNELS,
    };
    let source_cell: Cell = [region.x0 as i64, region.y0 as i64, region.x1 as i64, region.y1 as i64];
    let mut graphic = {
        let mut plane = pool.plane()?;
        for y in region.y0..region.y1 {
            plane[region.row(y, width)].copy_from_slice(&layer.data()[region.row(y, width)]);
        }
        Value {
            data: Arc::new(plane),
            space: Space::Srgb,
            other: None,
            cell: source_cell,
        }
    };
    let mut alpha_only: Option<Value> = None;
    let mut results: Vec<Option<Value>> = (0..filter.nodes.len()).map(|_| None).collect();
    let mut run = |results: &mut Vec<Option<Value>>,
                   graphic: &mut Value,
                   alpha_only: &mut Option<Value>,
                   pool: &mut Pool|
     -> Result<()> {
        for (index, node) in filter.nodes.iter().enumerate().filter(|(i, _)| needed[*i]) {
            let cell = covered(subs[index], ts);
            let area = clip(cell, width, height).clip_to(region);
            let interpolation = if node.linear_rgb { Space::Linear } else { Space::Srgb };
            let first_space = node.inputs.first().map(|input| match input {
                Input::Result(i) => results[*i].as_ref().map_or(Space::Srgb, |v| v.space),
                _ => Space::Srgb,
            });
            let space = match (&node.primitive, first_space) {
                (Primitive::Flood { .. } | Primitive::Image(_), _) => Space::Srgb,
                (Primitive::Offset { .. } | Primitive::Tile | Primitive::DisplacementMap { .. }, Some(s)) => s,
                _ => interpolation,
            };
            let mut inputs = Vec::with_capacity(node.inputs.len());
            let mut first_cell = source_cell;
            for (n, input) in node.inputs.iter().enumerate() {
                let value = match *input {
                    Input::SourceGraphic => &mut *graphic,
                    Input::SourceAlpha => {
                        if alpha_only.is_none() {
                            let mut plane = pool.plane()?;
                            simple::alpha(&graphic.data, &mut plane);
                            *alpha_only = Some(Value {
                                data: Arc::new(plane),
                                space: Space::Srgb,
                                other: None,
                                cell: source_cell,
                            });
                        }
                        alpha_only
                            .as_mut()
                            .ok_or_else(|| Error::InvalidArgument("svg filter".into()))?
                    }
                    Input::Result(i) => results[i]
                        .as_mut()
                        .ok_or_else(|| Error::InvalidArgument("svg filter".into()))?,
                };
                if n == 0 {
                    first_cell = value.cell;
                }
                let wanted = match (&node.primitive, n) {
                    (Primitive::Lighting(_), _) => value.space,
                    (Primitive::DisplacementMap { .. }, 1) => interpolation,
                    _ => space,
                };
                inputs.push(pool.view(value, wanted)?);
            }
            let mut dst = pool.plane()?;
            if let (Primitive::Image(root), false) = (&node.primitive, area.is_empty()) {
                let origin = ts.pre_concat(Transform::from_translate(subs[index][0], subs[index][1]));
                let image = render_image(root, origin, (width as u32, height as u32), pool.left)?;
                for y in area.y0..area.y1 {
                    dst[area.row(y, width)].copy_from_slice(&image.data()[area.row(y, width)]);
                }
                pool.give_back(image.data());
            } else if !area.is_empty() {
                let ctx = exec::Ctx {
                    recolor,
                    width,
                    height,
                    area,
                    ts,
                    space,
                    cell,
                    first_cell,
                };
                crate::avx2::with_avx2(
                    #[inline(always)]
                    || exec::primitive(node, &inputs, &mut dst, &ctx, pool),
                )?;
            }
            drop(inputs);
            for input in &node.inputs {
                if let Input::Result(i) = *input
                    && last_use[i] == index
                    && let Some(value) = results[i].take()
                {
                    pool.release(value);
                }
            }
            results[index] = Some(Value {
                data: Arc::new(dst),
                space,
                other: None,
                cell,
            });
        }
        Ok(())
    };
    let outcome = run(&mut results, &mut graphic, &mut alpha_only, &mut pool);
    let output = results[last].take();
    pool.release(graphic);
    if let Some(value) = alpha_only {
        pool.release(value);
    }
    for value in results.into_iter().flatten() {
        pool.release(value);
    }
    outcome?;
    let Some(mut output) = output else { return Ok(()) };
    let result = pool.view(&mut output, Space::Srgb)?;
    layer.data_mut().fill(0);
    for y in region.y0..region.y1 {
        layer.data_mut()[region.row(y, width)].copy_from_slice(&result[region.row(y, width)]);
    }
    drop(result);
    pool.release(output);
    Ok(())
}
