//! Lossless modular JPEG XL encoder: `YCoCg` colour transform, the weighted predictor with leaves chosen by channel and recent error, rANS coded groups.

use super::{
    GROUP_PIXELS, LF_GROUP_PIXELS,
    bits::BitSink,
    modular::{self, Channel, Transform, Tree},
    sections::{ImageHead, by_error_tree, image_header, modular_frame_header},
};
use crate::{
    Error, Result,
    codecs::jxl_sequence::FramePlace,
    collections::{HashMap, HashSet},
    prelude::*,
};

const MAX_PALETTE: usize = 256;
const MIN_PALETTE_PIXELS: usize = 64;
const LUMA_WEIGHTS: [i64; 3] = [299, 587, 114];

fn channel_tree(channels: usize) -> Tree {
    use modular::PROPERTY_CHANNEL;
    let mut tree = by_error_tree();
    for c in 0..channels.saturating_sub(1) {
        tree = Tree::Split {
            property: PROPERTY_CHANNEL,
            value: c as i32,
            above: Box::new(by_error_tree()),
            below: Box::new(tree),
        };
    }
    tree
}

/// Forward YCoCg-R: the inverse of RCT type 6 of the specification.
fn ycocg(red: &[i32], green: &[i32], blue: &[i32]) -> [Vec<i32>; 3] {
    let n = red.len();
    let (mut y, mut co, mut cg) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let d = red[i] - blue[i];
        let t = blue[i] + (d >> 1);
        let g = green[i] - t;
        y.push(t + (g >> 1));
        co.push(d);
        cg.push(g);
    }
    [y, co, cg]
}

/// The samples as the modular channels the stream carries, and what the header declares about them.
struct Plan {
    /// Meta channel of a palette (`nb_colours` wide, one row per component), coded in the global stream.
    meta: Option<(Vec<i32>, usize)>,
    data: Vec<Vec<i32>>,
    transform: Transform,
    tree: Tree,
}

fn plan_plain(planes: &[Vec<u16>], alpha: Option<&[u16]>) -> Plan {
    let widen = |p: &[u16]| p.iter().map(|&v| i32::from(v)).collect::<Vec<i32>>();
    let rct = planes.len() == 3;
    let mut data: Vec<Vec<i32>> = if rct {
        ycocg(&widen(&planes[0]), &widen(&planes[1]), &widen(&planes[2])).into()
    } else {
        vec![widen(&planes[0])]
    };
    if let Some(alpha) = alpha {
        data.push(widen(alpha));
    }
    Plan {
        tree: channel_tree(data.len()),
        meta: None,
        data,
        transform: if rct { Transform::Rct } else { Transform::None },
    }
}

/// A palette over all channels (alpha included) when the picture has at most [`MAX_PALETTE`] distinct colours.
fn plan_palette(planes: &[Vec<u16>], alpha: Option<&[u16]>) -> Option<Plan> {
    let components: Vec<&[u16]> = planes.iter().map(Vec::as_slice).chain(alpha).collect();
    let pixels = components[0].len();
    if pixels < MIN_PALETTE_PIXELS {
        return None;
    }
    let colour_of = |i: usize| -> Vec<u16> { components.iter().map(|c| c[i]).collect() };
    let mut seen: HashSet<Vec<u16>> = HashSet::new();
    for i in 0..pixels {
        seen.insert(colour_of(i));
        if seen.len() > MAX_PALETTE {
            return None;
        }
    }
    let mut colours: Vec<Vec<u16>> = seen.into_iter().collect();
    let luma = |c: &Vec<u16>| -> i64 { c.iter().zip(LUMA_WEIGHTS).map(|(v, w)| i64::from(*v) * w).sum() };
    colours.sort_by(|a, b| luma(a).cmp(&luma(b)).then_with(|| a.cmp(b)));
    let index_of: HashMap<&Vec<u16>, i32> = colours.iter().enumerate().map(|(i, c)| (c, i as i32)).collect();
    let index: Vec<i32> = (0..pixels).map(|i| index_of[&colour_of(i)]).collect();
    let nb_colours = colours.len();
    let num_c = components.len();
    let meta: Vec<i32> = (0..num_c)
        .flat_map(|c| colours.iter().map(move |colour| i32::from(colour[c])))
        .collect();
    Some(Plan {
        meta: Some((meta, nb_colours)),
        data: vec![index],
        transform: Transform::Palette { num_c, nb_colours },
        tree: by_error_tree(),
    })
}

fn write_plan(plan: &Plan, w: usize, h: usize, has_alpha: bool, place: FramePlace, threads: usize) -> Vec<u8> {
    let groups = (w.div_ceil(GROUP_PIXELS), h.div_ceil(GROUP_PIXELS));
    let global_head = |sink: &mut BitSink| {
        sink.flag(true);
        sink.flag(false);
    };
    let meta_channel = plan.meta.as_ref().map(|(data, nb)| Channel {
        width: *nb,
        height: data.len() / nb,
        data,
    });
    let tree = &plan.tree;
    if groups == (1, 1) {
        let mut body = BitSink::new();
        global_head(&mut body);
        let channels: Vec<Channel> = meta_channel
            .into_iter()
            .chain(plan.data.iter().map(|d| Channel {
                width: w,
                height: h,
                data: d,
            }))
            .collect();
        modular::write_adaptive_stream_with(&mut body, &channels, tree, plan.transform);
        let body = body.finish();
        let mut out = modular_frame_header(&[body.len()], has_alpha, place).finish();
        out.extend(body);
        return out;
    }
    let mut global = BitSink::new();
    global_head(&mut global);
    match &meta_channel {
        Some(meta) => {
            modular::write_adaptive_stream_with(&mut global, core::slice::from_ref(meta), tree, plan.transform);
        }
        None => modular::write_empty_stream_with(&mut global, tree, plan.transform),
    }
    let lf_groups = w.div_ceil(LF_GROUP_PIXELS) * h.div_ceil(LF_GROUP_PIXELS);
    let mut sections: Vec<Vec<u8>> = vec![global.finish()];
    sections.extend((0..=lf_groups).map(|_| Vec::new()));
    let cells: Vec<(usize, usize)> = (0..groups.1)
        .flat_map(|gy| (0..groups.0).map(move |gx| (gx, gy)))
        .collect();
    sections.extend(crate::threading::map_parallel(&cells, threads, |&(gx, gy)| {
        let (x0, y0) = (gx * GROUP_PIXELS, gy * GROUP_PIXELS);
        let (gw, gh) = (GROUP_PIXELS.min(w - x0), GROUP_PIXELS.min(h - y0));
        let rects: Vec<Vec<i32>> = plan
            .data
            .iter()
            .map(|d| {
                (0..gh)
                    .flat_map(|y| d[(y0 + y) * w + x0..(y0 + y) * w + x0 + gw].iter().copied())
                    .collect()
            })
            .collect();
        let channels: Vec<Channel> = rects
            .iter()
            .map(|d| Channel {
                width: gw,
                height: gh,
                data: d,
            })
            .collect();
        let mut sink = BitSink::new();
        modular::write_adaptive_stream_with(&mut sink, &channels, tree, Transform::None);
        sink.finish()
    }));
    let mut out = modular_frame_header(&sections.iter().map(Vec::len).collect::<Vec<_>>(), has_alpha, place).finish();
    for s in sections {
        out.extend(s);
    }
    out
}

pub(crate) fn encode(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    w: usize,
    h: usize,
    bits: u8,
    threads: usize,
) -> Result<Vec<u8>> {
    let frame = encode_frame(planes, alpha, (w, h), bits, FramePlace::STILL, threads)?;
    let mut out = image_header(&ImageHead {
        width: w,
        height: h,
        bits,
        gray: planes.len() == 1,
        alpha: alpha.is_some(),
        xyb: false,
        loops: None,
    });
    out.extend(frame);
    Ok(out)
}

/// One frame with its header, without the header of the image.
pub(crate) fn encode_frame(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    (w, h): (usize, usize),
    bits: u8,
    place: FramePlace,
    threads: usize,
) -> Result<Vec<u8>> {
    if !matches!(planes.len(), 1 | 3) || w == 0 || h == 0 || !(1..=16).contains(&bits) || w > 1 << 24 || h > 1 << 24 {
        return Err(Error::unsupported(
            "jxl",
            "lossless modular encoding needs one or three colour channels",
        ));
    }
    let has_alpha = alpha.is_some();
    let plain = write_plan(&plan_plain(planes, alpha), w, h, has_alpha, place, threads);
    let palette = plan_palette(planes, alpha).map(|plan| write_plan(&plan, w, h, has_alpha, place, threads));
    Ok(match palette {
        Some(palette) if palette.len() < plain.len() => palette,
        _ => plain,
    })
}
