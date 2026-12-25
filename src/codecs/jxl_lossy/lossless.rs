//! Lossless modular JPEG XL encoder: `YCoCg` colour transform or a palette, one learned context tree for the whole picture, rANS coded groups.

use super::{
    GROUP_PIXELS, LF_GROUP_PIXELS,
    bits::BitSink,
    learn::{Learned, learn},
    modular::{self, Channel, SharedTree, Transform},
    sections::{ImageHead, image_header, modular_frame_header},
};
use crate::{
    Error, Result,
    codecs::jxl_sequence::FramePlace,
    collections::{HashMap, HashSet},
    prelude::*,
};

const MAX_PALETTE: usize = 256;
const MIN_PALETTE_PIXELS: usize = 64;
/// Parts of the picture the tree is learned from: the first rows of that many groups, or all of them in smaller pictures.
const LEARNED_GROUPS: usize = 32;
const LEARNED_ROWS: usize = 64;
/// Tokens are kept between counting and writing up to this many (4 bytes each), else made again.
const MAX_KEPT_TOKENS: usize = 1 << 26;
/// Below this part of the other estimate the smaller plan is taken without writing both.
const CLEAR_PART: (u64, u64) = (7, 8);
const LUMA_WEIGHTS: [i64; 3] = [299, 587, 114];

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
        meta: None,
        data,
        transform: if rct { Transform::Rct } else { Transform::None },
    }
}

/// A palette over all channels (alpha included) when the picture has at most [`MAX_PALETTE`] distinct colours; not for one channel that uses most of its values.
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
    if let ([only], Some(&[last])) = (&components[..], colours.last().map(Vec::as_slice)) {
        debug_assert!(only.iter().all(|&v| v <= last));
        if colours.len() * 4 > (usize::from(last) + 1) * 3 {
            return None;
        }
    }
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
    })
}

impl Plan {
    /// The samples of all channels in the rectangle.
    fn cut(&self, width: usize, (x0, y0): (usize, usize), (w, h): (usize, usize)) -> Vec<Vec<i32>> {
        let rows = y0..y0 + h;
        let row = |d: &[i32], y: usize| d[y * width + x0..][..w].to_vec();
        self.data
            .iter()
            .map(|d| rows.clone().flat_map(|y| row(d, y)).collect())
            .collect()
    }

    fn meta_channel(&self) -> Option<Channel<'_>> {
        self.meta.as_ref().map(|(data, colours)| Channel {
            meta: true,
            ..Channel::new(*colours, data.len() / colours, data)
        })
    }

    /// All channels of a picture that is one group.
    fn channels(&self, width: usize) -> Vec<Channel<'_>> {
        self.meta_channel()
            .into_iter()
            .chain(channels_of(&self.data, width))
            .collect()
    }
}

fn channels_of(data: &[Vec<i32>], width: usize) -> Vec<Channel<'_>> {
    data.iter().map(|d| Channel::new(width, d.len() / width, d)).collect()
}

/// A plan with the tree its samples are coded with.
struct Learnt<'a> {
    plan: &'a Plan,
    width: usize,
    /// Position and size of the groups.
    cells: Vec<((usize, usize), (usize, usize))>,
    learned: Learned,
}

impl<'a> Learnt<'a> {
    fn new(plan: &'a Plan, w: usize, h: usize, threads: usize) -> Self {
        let cells: Vec<((usize, usize), (usize, usize))> = (0..h)
            .step_by(GROUP_PIXELS)
            .flat_map(|y| (0..w).step_by(GROUP_PIXELS).map(move |x| (x, y)))
            .map(|(x, y)| ((x, y), (GROUP_PIXELS.min(w - x), GROUP_PIXELS.min(h - y))))
            .collect();
        let learned = if cells.len() == 1 {
            learn(&[plan.channels(w)], 0, 1)
        } else {
            let rows = if cells.len() * GROUP_PIXELS <= LEARNED_GROUPS * LEARNED_ROWS {
                GROUP_PIXELS
            } else {
                LEARNED_ROWS
            };
            let parts: Vec<(Vec<Vec<i32>>, usize)> = cells
                .iter()
                .step_by(cells.len().div_ceil(LEARNED_GROUPS))
                .map(|&(at, (gw, gh))| (plan.cut(w, at, (gw, gh.min(rows))), gw))
                .collect();
            let streams: Vec<Vec<Channel>> = parts.iter().map(|(data, gw)| channels_of(data, *gw)).collect();
            learn(&streams, w as u64 * h as u64 * plan.data.len() as u64, threads)
        };
        Self {
            plan,
            width: w,
            cells,
            learned,
        }
    }

    fn write(&self, has_alpha: bool, place: FramePlace, threads: usize) -> Vec<u8> {
        let Self { plan, width: w, .. } = *self;
        let mut global = BitSink::new();
        global.flag(true);
        if self.cells.len() == 1 {
            global.flag(false);
            modular::write_adaptive_stream_with(&mut global, &plan.channels(w), &self.learned.tree, plan.transform);
            return assemble(&[global.finish()], has_alpha, place);
        }
        let shared = SharedTree::new(&self.learned.tree);
        let samples: usize = plan.data.iter().map(Vec::len).sum();
        let tokens = crate::threading::map_parallel(&self.cells, threads, |&(at, size)| {
            shared.tokens(&channels_of(&plan.cut(w, at, size), size.0), samples <= MAX_KEPT_TOKENS)
        });
        let mut code = shared.finish(&tokens);
        global.flag(true);
        code.write(&mut global);
        match plan.meta_channel() {
            Some(meta) => {
                let streams = [vec![meta]];
                let tree = learn(&streams, 0, 1).tree;
                modular::write_adaptive_stream_with(&mut global, &streams[0], &tree, plan.transform);
            }
            None => code.write_stream(&mut global, &[], plan.transform),
        }
        let h = plan.data[0].len() / w;
        let lf_groups = w.div_ceil(LF_GROUP_PIXELS) * h.div_ceil(LF_GROUP_PIXELS);
        let mut sections: Vec<Vec<u8>> = vec![global.finish()];
        sections.extend((0..=lf_groups).map(|_| Vec::new()));
        let work: Vec<_> = self.cells.iter().zip(&tokens).collect();
        sections.extend(crate::threading::map_parallel(
            &work,
            threads,
            |&(&(at, size), tokens)| {
                let mut sink = BitSink::new();
                if !code.write_kept(&mut sink, tokens) {
                    code.write_stream(&mut sink, &channels_of(&plan.cut(w, at, size), size.0), Transform::None);
                }
                sink.finish()
            },
        ));
        assemble(&sections, has_alpha, place)
    }
}

fn assemble(sections: &[Vec<u8>], has_alpha: bool, place: FramePlace) -> Vec<u8> {
    let sizes: Vec<usize> = sections.iter().map(Vec::len).collect();
    let mut out = modular_frame_header(&sizes, has_alpha, place).finish();
    for section in sections {
        out.extend(section);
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
    let plain = plan_plain(planes, alpha);
    let plain = Learnt::new(&plain, w, h, threads);
    let Some(palette) = plan_palette(planes, alpha) else {
        return Ok(plain.write(has_alpha, place, threads));
    };
    let palette = Learnt::new(&palette, w, h, threads);
    let (few, many) = if palette.learned.bits < plain.learned.bits {
        (palette, plain)
    } else {
        (plain, palette)
    };
    let written = few.write(has_alpha, place, threads);
    if few.learned.bits < many.learned.bits / CLEAR_PART.1 * CLEAR_PART.0 {
        return Ok(written);
    }
    let other = many.write(has_alpha, place, threads);
    Ok(if other.len() < written.len() { other } else { written })
}
