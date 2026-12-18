//! Lossless modular JPEG XL encoder: `YCoCg` colour transform, the weighted predictor with leaves chosen by channel and recent error, rANS coded groups.

use super::{
    GROUP_PIXELS, LF_GROUP_PIXELS,
    bits::BitSink,
    modular::{self, Channel, Tree},
    sections::{by_error_tree, image_header_with, modular_frame_header},
};
use crate::{Error, Result};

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

pub(crate) fn encode(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    w: usize,
    h: usize,
    bits: u8,
    threads: usize,
) -> Result<Vec<u8>> {
    if !matches!(planes.len(), 1 | 3) || w == 0 || h == 0 || !(1..=16).contains(&bits) || w > 1 << 24 || h > 1 << 24 {
        return Err(Error::unsupported(
            "jxl",
            "lossless modular encoding needs one or three colour channels",
        ));
    }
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
    let tree = channel_tree(data.len());
    let has_alpha = alpha.is_some();
    let mut out = image_header_with(w, h, bits, planes.len() == 1, has_alpha, false).finish();
    let groups = (w.div_ceil(GROUP_PIXELS), h.div_ceil(GROUP_PIXELS));
    let global_head = |sink: &mut BitSink| {
        sink.flag(true);
        sink.flag(false);
    };
    if groups == (1, 1) {
        let mut body = BitSink::new();
        global_head(&mut body);
        let channels: Vec<Channel> = data
            .iter()
            .map(|d| Channel {
                width: w,
                height: h,
                data: d,
            })
            .collect();
        modular::write_adaptive_stream_with(&mut body, &channels, &tree, rct);
        let body = body.finish();
        out.extend(modular_frame_header(&[body.len()], has_alpha).finish());
        out.extend(body);
        return Ok(out);
    }
    let mut global = BitSink::new();
    global_head(&mut global);
    modular::write_empty_stream_with(&mut global, &tree, rct);
    let lf_groups = w.div_ceil(LF_GROUP_PIXELS) * h.div_ceil(LF_GROUP_PIXELS);
    let mut sections: Vec<Vec<u8>> = vec![global.finish()];
    sections.extend((0..=lf_groups).map(|_| Vec::new()));
    let cells: Vec<(usize, usize)> = (0..groups.1)
        .flat_map(|gy| (0..groups.0).map(move |gx| (gx, gy)))
        .collect();
    sections.extend(crate::threading::map_parallel(&cells, threads, |&(gx, gy)| {
        let (x0, y0) = (gx * GROUP_PIXELS, gy * GROUP_PIXELS);
        let (gw, gh) = (GROUP_PIXELS.min(w - x0), GROUP_PIXELS.min(h - y0));
        let rects: Vec<Vec<i32>> = data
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
        modular::write_adaptive_stream_with(&mut sink, &channels, &tree, false);
        sink.finish()
    }));
    out.extend(modular_frame_header(&sections.iter().map(Vec::len).collect::<Vec<_>>(), has_alpha).finish());
    for s in sections {
        out.extend(s);
    }
    Ok(out)
}
