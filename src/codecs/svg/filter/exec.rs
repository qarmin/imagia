//! Running one primitive on its input planes.

use alloc::sync::Arc;

use super::{
    Area, Primitive, blur,
    color_space::{self, Space},
    convolve, lighting, morphology, noise,
    run::Pool,
    scratch::Scratch,
    simple, to_pixel,
};
use crate::{Result, codecs::svg::raster::Transform};

const FULL: f32 = 255.0;

/// `cell` is the unclipped subregion of the node in pixels, `first_cell` that of its first input.
pub(super) struct Ctx<'a> {
    pub recolor: Option<&'a dyn Fn([f32; 4]) -> [f32; 4]>,
    pub width: usize,
    pub height: usize,
    pub area: Area,
    pub ts: Transform,
    pub space: Space,
    pub cell: [i64; 4],
    pub first_cell: [i64; 4],
}

#[inline(always)]
pub(super) fn primitive(
    node: &super::Node,
    inputs: &[Arc<Vec<u8>>],
    dst: &mut [u8],
    ctx: &Ctx,
    pool: &mut Pool,
) -> Result<()> {
    let Ctx {
        recolor,
        width,
        height,
        area,
        ts,
        space,
        cell,
        first_cell,
    } = *ctx;
    let pixels = |v: f32, scale: f32| to_pixel((v * scale).round());
    let sigma = |std_dev: [f32; 2]| [std_dev[0].max(0.0) * ts.sx.abs(), std_dev[1].max(0.0) * ts.sy.abs()];
    match (&node.primitive, inputs) {
        (Primitive::Flood { color }, _) => {
            let color = &recolor.map_or(*color, |map| map(*color));
            let a = color[3].clamp(0.0, 1.0);
            let px = [color[0] * a, color[1] * a, color[2] * a, a].map(|v| (v.clamp(0.0, 1.0) * FULL + 0.5) as u8);
            simple::flood(dst, width, area, px);
        }
        (Primitive::Offset { dx, dy }, [src]) => {
            simple::offset(src, dst, width, height, area, pixels(*dx, ts.sx), pixels(*dy, ts.sy));
        }
        (Primitive::GaussianBlur { std_dev }, [src]) => {
            blur::gaussian::<{ blur::RGBA }>(src, width, height, area, sigma(*std_dev), dst);
        }
        (Primitive::Merge, srcs) => {
            let srcs: Vec<&[u8]> = srcs.iter().map(|s| s.as_slice()).collect();
            simple::merge(&srcs, dst, width, area);
        }
        (Primitive::Composite(op), [src, back]) => simple::composite(src, back, dst, width, area, *op),
        (Primitive::Blend(mode), [src, back]) => simple::blend(src, back, dst, width, area, *mode),
        (Primitive::ColorMatrix(m), [src]) => simple::color_matrix(src, dst, width, area, m),
        (Primitive::ComponentTransfer(f), [src]) => simple::component_transfer(src, dst, width, area, f),
        (Primitive::Tile, [src]) => simple::tile(src, dst, width, height, area, first_cell),
        (Primitive::Turbulence(t), _) => {
            noise::turbulence(dst, width, area, t, [ts.sx, ts.sy], [ts.tx, ts.ty], Some(cell));
        }
        (Primitive::ConvolveMatrix(c), [src]) => match convolve::Kernel::new(c) {
            Some(kernel) => {
                pool.check(kernel.padded_bytes(area))?;
                convolve::convolve(src, dst, width, area, &kernel);
            }
            None => simple::offset(src, dst, width, height, area, 0, 0),
        },
        (Primitive::DisplacementMap { scale, channels }, [src, map]) => {
            let scale = [scale * ts.sx, scale * ts.sy];
            convolve::displacement(src, map, dst, (width, height), area, scale, *channels);
        }
        (Primitive::Lighting(l), [src]) => {
            let mapped;
            let l = match recolor {
                Some(map) => {
                    let [r, g, b, _] = map([l.color[0], l.color[1], l.color[2], 1.0]);
                    mapped = super::Lighting {
                        reflection: l.reflection,
                        surface_scale: l.surface_scale,
                        color: [r, g, b],
                        light: l.light,
                    };
                    &mapped
                }
                None => l,
            };
            lighting::light(src, dst, width, area, l, space, [ts.sx, ts.sy], [ts.tx, ts.ty]);
        }
        (Primitive::Morphology { dilate, radius }, [src]) => {
            if radius[0] > 0.0 && radius[1] > 0.0 {
                let r = [
                    pixels(radius[0], ts.sx.abs()).max(0) as usize,
                    pixels(radius[1], ts.sy.abs()).max(0) as usize,
                ];
                morphology::morphology(src, dst, width, height, area, *dilate, r);
            } else {
                simple::offset(src, dst, width, height, area, 0, 0);
            }
        }
        (Primitive::DropShadow { dx, dy, std_dev, color }, [src]) => {
            let color = &recolor.map_or(*color, |map| map(*color));
            let (dx, dy) = (pixels(*dx, ts.sx), pixels(*dy, ts.sy));
            let shifted_area = Area {
                x0: (area.x0 as i64 - dx).clamp(0, width as i64) as usize,
                y0: (area.y0 as i64 - dy).clamp(0, height as i64) as usize,
                x1: (area.x1 as i64 - dx).clamp(0, width as i64) as usize,
                y1: (area.y1 as i64 - dy).clamp(0, height as i64) as usize,
            };
            let mut blurred = pool.plane()?;
            if !shifted_area.is_empty() {
                let mut alpha = Scratch::take(width * height);
                for (a, px) in alpha.iter_mut().zip(src.as_chunks::<4>().0) {
                    *a = px[3];
                }
                let mut soft = Scratch::take(width * height);
                blur::gaussian::<1>(&alpha, width, height, shifted_area, sigma(*std_dev), &mut soft);
                for y in shifted_area.y0..shifted_area.y1 {
                    let range = y * width + shifted_area.x0..y * width + shifted_area.x1;
                    for (px, a) in blurred[range.start * 4..range.end * 4]
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(&soft[range])
                    {
                        px[3] = *a;
                    }
                }
                Scratch::give(alpha);
                Scratch::give(soft);
            }
            let rgb = [color[0], color[1], color[2]].map(|c| {
                let c = c.clamp(0.0, 1.0);
                if space == Space::Linear {
                    color_space::srgb_to_linear(c)
                } else {
                    c
                }
            });
            let opacity = color[3].clamp(0.0, 1.0);
            let shadow: Vec<[u8; 4]> = (0..=u8::MAX)
                .map(|alpha| {
                    let a = f32::from(alpha) / FULL * opacity;
                    [rgb[0] * a, rgb[1] * a, rgb[2] * a, a].map(|v| (v * FULL + 0.5) as u8)
                })
                .collect();
            for y in shifted_area.y0..shifted_area.y1 {
                let row = &mut blurred[(y * width + shifted_area.x0) * 4..(y * width + shifted_area.x1) * 4];
                for px in row.as_chunks_mut::<4>().0 {
                    *px = shadow[usize::from(px[3])];
                }
            }
            let mut shifted = pool.plane()?;
            simple::offset(&blurred, &mut shifted, width, height, area, dx, dy);
            simple::merge(&[&shifted, src], dst, width, area);
            pool.give_back(&blurred);
            pool.give_back(&shifted);
        }
        _ => {}
    }
    Ok(())
}
