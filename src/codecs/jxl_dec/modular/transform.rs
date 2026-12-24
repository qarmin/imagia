//! Modular transforms: reversible colour transform (RCT), palette and squeeze, as channel list changes and inverses on decoded channels.

use core::num::Wrapping;

use super::predictor::{Predictor, Weighted, WpHeader, predict_pixel};
use crate::{
    Error, Result,
    codecs::jxl_dec::bitreader::{BitReader, U32Dist},
    prelude::*,
};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChannelInfo {
    pub width: usize,
    pub height: usize,
    pub hshift: i32,
    pub vshift: i32,
    /// Size before squeezing; decides how many groups the channel is split into.
    pub orig_width: usize,
    pub orig_height: usize,
}

impl ChannelInfo {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            hshift: 0,
            vshift: 0,
            orig_width: width,
            orig_height: height,
        }
    }

    /// A channel that is `shift` times subsampled in both directions relative to a `width` by `height` frame.
    pub(crate) fn shifted(width: usize, height: usize, shift: u32) -> Self {
        let add = (1usize << shift) - 1;
        Self {
            width: (width + add) >> shift,
            height: (height + add) >> shift,
            hshift: shift as i32,
            vshift: shift as i32,
            orig_width: width,
            orig_height: height,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Channel {
    pub info: ChannelInfo,
    pub data: Vec<i32>,
}

impl Channel {
    pub(crate) fn zeroed(info: ChannelInfo) -> Self {
        Self {
            info,
            data: vec![0; info.width * info.height],
        }
    }
}

/// The channel list of a modular image; the first `nb_meta` channels are meta channels (palettes, not image data).
#[derive(Clone, Debug)]
pub(crate) struct ModularChannels {
    pub info: Vec<ChannelInfo>,
    pub nb_meta: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SqueezeParams {
    horizontal: bool,
    in_place: bool,
    begin_c: usize,
    num_c: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Transform {
    Rct {
        begin_c: usize,
        rct_type: u32,
    },
    Palette {
        begin_c: usize,
        num_c: usize,
        nb_colours: usize,
        nb_deltas: usize,
        d_pred: Predictor,
    },
    Squeeze {
        params: Vec<SqueezeParams>,
    },
}

const BEGIN_DIST: [U32Dist; 4] = [
    U32Dist::Bits(3),
    U32Dist::BitsOffset(6, 8),
    U32Dist::BitsOffset(10, 72),
    U32Dist::BitsOffset(13, 1096),
];

impl Transform {
    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        match r.read(2)? {
            0 => {
                let begin_c = r.read_u32(BEGIN_DIST)? as usize;
                let rct_type = r.read_u32([
                    U32Dist::Val(6),
                    U32Dist::Bits(2),
                    U32Dist::BitsOffset(4, 2),
                    U32Dist::BitsOffset(6, 10),
                ])?;
                if rct_type >= 42 {
                    return Err(bad("RCT type"));
                }
                Ok(Self::Rct { begin_c, rct_type })
            }
            1 => {
                let begin_c = r.read_u32(BEGIN_DIST)? as usize;
                let num_c = r.read_u32([
                    U32Dist::Val(1),
                    U32Dist::Val(3),
                    U32Dist::Val(4),
                    U32Dist::BitsOffset(13, 1),
                ])? as usize;
                let nb_colours = r.read_u32([
                    U32Dist::Bits(8),
                    U32Dist::BitsOffset(10, 256),
                    U32Dist::BitsOffset(12, 1280),
                    U32Dist::BitsOffset(16, 5376),
                ])? as usize;
                let nb_deltas = r.read_u32([
                    U32Dist::Val(0),
                    U32Dist::BitsOffset(8, 1),
                    U32Dist::BitsOffset(10, 257),
                    U32Dist::BitsOffset(16, 1281),
                ])? as usize;
                let d_pred = Predictor::from_u32(r.read(4)?)?;
                Ok(Self::Palette {
                    begin_c,
                    num_c,
                    nb_colours,
                    nb_deltas,
                    d_pred,
                })
            }
            2 => {
                let count = r.read_u32([
                    U32Dist::Val(0),
                    U32Dist::BitsOffset(4, 1),
                    U32Dist::BitsOffset(6, 9),
                    U32Dist::BitsOffset(8, 41),
                ])?;
                let mut params = Vec::new();
                for _ in 0..count {
                    let horizontal = r.read_bool()?;
                    let in_place = r.read_bool()?;
                    let begin_c = r.read_u32(BEGIN_DIST)? as usize;
                    let num_c = r.read_u32([
                        U32Dist::Val(1),
                        U32Dist::Val(2),
                        U32Dist::Val(3),
                        U32Dist::BitsOffset(4, 4),
                    ])? as usize;
                    params.push(SqueezeParams {
                        horizontal,
                        in_place,
                        begin_c,
                        num_c,
                    });
                }
                Ok(Self::Squeeze { params })
            }
            _ => Err(bad("transform id")),
        }
    }

    /// Applies the effect of the transform on the channel list (what the encoder produced); fills in default squeeze steps.
    pub(crate) fn apply_to_info(&mut self, channels: &mut ModularChannels) -> Result<()> {
        match self {
            Self::Rct { begin_c, .. } => {
                let end = *begin_c + 3;
                if end > channels.info.len() {
                    return Err(bad("RCT channels"));
                }
                let first = channels.info[*begin_c];
                if channels.info[*begin_c + 1..end]
                    .iter()
                    .any(|c| c.width != first.width || c.height != first.height)
                {
                    return Err(bad("RCT channel sizes"));
                }
            }
            Self::Palette {
                begin_c,
                num_c,
                nb_colours,
                nb_deltas,
                ..
            } => {
                let end = *begin_c + *num_c;
                if end > channels.info.len() || *num_c == 0 {
                    return Err(bad("palette channels"));
                }
                if *begin_c < channels.nb_meta {
                    if end > channels.nb_meta {
                        return Err(bad("palette channels"));
                    }
                    channels.nb_meta = channels.nb_meta + 2 - *num_c;
                } else {
                    channels.nb_meta += 1;
                }
                let first = channels.info[*begin_c];
                if channels.info[*begin_c + 1..end]
                    .iter()
                    .any(|c| c.width != first.width || c.height != first.height)
                {
                    return Err(bad("palette channel sizes"));
                }
                channels.info.drain(*begin_c + 1..end);
                channels.info.insert(
                    0,
                    ChannelInfo {
                        width: *nb_colours + *nb_deltas,
                        height: *num_c,
                        hshift: -1,
                        vshift: -1,
                        orig_width: *nb_colours + *nb_deltas,
                        orig_height: *num_c,
                    },
                );
            }
            Self::Squeeze { params } => {
                if params.is_empty() {
                    *params = default_squeeze(channels)?;
                }
                for sp in params.iter() {
                    squeeze_info(sp, channels)?;
                }
            }
        }
        Ok(())
    }

    /// Undoes the transform on decoded channels; `wp` is the weighted predictor header of the modular stream (palette deltas).
    pub(crate) fn inverse(&self, channels: &mut Vec<Channel>, bit_depth: u32, wp: &WpHeader) -> Result<()> {
        match self {
            Self::Rct { begin_c, rct_type } => inverse_rct(channels, *begin_c, *rct_type),
            Self::Palette {
                begin_c,
                num_c,
                nb_colours,
                nb_deltas,
                d_pred,
            } => inverse_palette(
                channels,
                *begin_c,
                *num_c,
                *nb_colours,
                *nb_deltas,
                *d_pred,
                bit_depth,
                wp,
            ),
            Self::Squeeze { params } => {
                for sp in params.iter().rev() {
                    inverse_squeeze_step(channels, sp)?;
                }
                Ok(())
            }
        }
    }
}

fn default_squeeze(channels: &ModularChannels) -> Result<Vec<SqueezeParams>> {
    let first = channels.nb_meta;
    if first >= channels.info.len() {
        return Err(bad("squeeze without channels"));
    }
    let (mut w, mut h) = (channels.info[first].width, channels.info[first].height);
    let mut params = Vec::new();
    if channels.info.len() - first >= 3 {
        let next = channels.info[first + 1];
        if next.width == w && next.height == h {
            let base = SqueezeParams {
                begin_c: first + 1,
                num_c: 2,
                in_place: false,
                horizontal: false,
            };
            params.push(SqueezeParams {
                horizontal: true,
                ..base
            });
            params.push(base);
        }
    }
    let base = SqueezeParams {
        begin_c: first,
        num_c: channels.info.len() - first,
        in_place: true,
        horizontal: false,
    };
    if h >= w && h > 8 {
        params.push(SqueezeParams {
            horizontal: false,
            ..base
        });
        h = h.div_ceil(2);
    }
    while w > 8 || h > 8 {
        if w > 8 {
            params.push(SqueezeParams {
                horizontal: true,
                ..base
            });
            w = w.div_ceil(2);
        }
        if h > 8 {
            params.push(SqueezeParams {
                horizontal: false,
                ..base
            });
            h = h.div_ceil(2);
        }
    }
    Ok(params)
}

fn squeeze_info(sp: &SqueezeParams, channels: &mut ModularChannels) -> Result<()> {
    let SqueezeParams {
        horizontal,
        in_place,
        begin_c,
        num_c,
    } = *sp;
    let end = begin_c + num_c;
    if end > channels.info.len() {
        return Err(bad("squeeze channels"));
    }
    if begin_c < channels.nb_meta {
        if !in_place || end > channels.nb_meta {
            return Err(bad("squeeze of meta channels"));
        }
        channels.nb_meta += num_c;
    }
    let mut residuals = Vec::with_capacity(num_c);
    for ch in &mut channels.info[begin_c..end] {
        if ch.width == 0 || ch.height == 0 || ch.hshift > 30 || ch.vshift > 30 {
            return Err(bad("squeeze of an empty or over-squeezed channel"));
        }
        let mut residual = *ch;
        if horizontal {
            let len = ch.width;
            ch.width = len.div_ceil(2);
            residual.width = len / 2;
            if ch.hshift >= 0 {
                ch.hshift += 1;
                residual.hshift += 1;
            }
        } else {
            let len = ch.height;
            ch.height = len.div_ceil(2);
            residual.height = len / 2;
            if ch.vshift >= 0 {
                ch.vshift += 1;
                residual.vshift += 1;
            }
        }
        residuals.push(residual);
    }
    if in_place {
        let tail: Vec<ChannelInfo> = channels.info.drain(end..).collect();
        channels.info.extend(residuals);
        channels.info.extend(tail);
    } else {
        channels.info.extend(residuals);
    }
    Ok(())
}

fn inverse_rct(channels: &mut [Channel], begin_c: usize, rct_type: u32) -> Result<()> {
    if begin_c + 3 > channels.len() {
        return Err(bad("RCT channels"));
    }
    let permutation = rct_type / 7;
    let kind = rct_type % 7;
    let len = channels[begin_c].data.len();
    if channels[begin_c + 1].data.len() != len || channels[begin_c + 2].data.len() != len {
        return Err(bad("RCT channel sizes"));
    }
    let (head, rest) = channels[begin_c..].split_at_mut(1);
    let (mid, tail) = rest.split_at_mut(1);
    let (ca, cb, cc) = (&mut head[0].data, &mut mid[0].data, &mut tail[0].data);
    for i in 0..len {
        let a = Wrapping(ca[i]);
        let b = Wrapping(cb[i]);
        let c = Wrapping(cc[i]);
        let (d, e, f);
        if kind == 6 {
            let tmp = a - (c >> 1);
            e = c + tmp;
            f = tmp - (b >> 1);
            d = f + b;
        } else {
            d = a;
            f = if kind & 1 != 0 { c + a } else { c };
            e = match kind >> 1 {
                1 => b + a,
                2 => b + ((a + f) >> 1),
                _ => b,
            };
        }
        ca[i] = d.0;
        cb[i] = e.0;
        cc[i] = f.0;
    }
    match permutation {
        1 => {
            core::mem::swap(ca, cb);
            core::mem::swap(ca, cc);
        }
        2 => {
            core::mem::swap(ca, cb);
            core::mem::swap(cb, cc);
        }
        3 => core::mem::swap(cb, cc),
        4 => core::mem::swap(ca, cb),
        5 => core::mem::swap(ca, cc),
        _ => {}
    }
    Ok(())
}

#[rustfmt::skip]
const DELTA_PALETTE: [[i16; 3]; 72] = [
    [0, 0, 0], [4, 4, 4], [11, 0, 0], [0, 0, -13], [0, -12, 0], [-10, -10, -10],
    [-18, -18, -18], [-27, -27, -27], [-18, -18, 0], [0, 0, -32], [-32, 0, 0], [-37, -37, -37],
    [0, -32, -32], [24, 24, 45], [50, 50, 50], [-45, -24, -24], [-24, -45, -45], [0, -24, -24],
    [-34, -34, 0], [-24, 0, -24], [-45, -45, -24], [64, 64, 64], [-32, 0, -32], [0, -32, 0],
    [-32, 0, 32], [-24, -45, -24], [45, 24, 45], [24, -24, -45], [-45, -24, 24], [80, 80, 80],
    [64, 0, 0], [0, 0, -64], [0, -64, -64], [-24, -24, 45], [96, 96, 96], [64, 64, 0],
    [45, -24, -24], [34, -34, 0], [112, 112, 112], [24, -45, -45], [45, 45, -24], [0, -32, 32],
    [24, -24, 45], [0, 96, 96], [45, -24, 24], [24, -45, -24], [-24, -45, 24], [0, -64, 0],
    [96, 0, 0], [128, 128, 128], [64, 0, 64], [144, 144, 144], [96, 96, 0], [-36, -36, 36],
    [45, -24, -45], [45, -45, -24], [0, 0, -96], [0, 128, 128], [0, 96, 0], [45, 24, -45],
    [-128, 0, 0], [24, -45, 24], [-45, 24, -45], [64, 0, -64], [64, -64, -64], [96, 0, 96],
    [45, -45, 24], [24, 45, -45], [64, 64, -64], [128, 128, 0], [0, 0, -128], [-24, 45, -45],
];

/// Implicit palette colours and deltas have three channels, further ones are zero.
const IMPLICIT_CHANNELS: usize = 3;

#[allow(clippy::too_many_arguments)]
fn inverse_palette(
    channels: &mut Vec<Channel>,
    begin_c: usize,
    num_c: usize,
    nb_colours: usize,
    nb_deltas: usize,
    d_pred: Predictor,
    bit_depth: u32,
    wp: &WpHeader,
) -> Result<()> {
    if channels.is_empty() {
        return Err(bad("palette channels"));
    }
    let palette = channels.remove(0);
    let entries = nb_colours + nb_deltas;
    if palette.info.width != entries || palette.info.height != num_c || begin_c >= channels.len() {
        return Err(bad("palette channel"));
    }
    if num_c == 1 && nb_deltas == 0 && d_pred == Predictor::Zero && entries > 0 {
        // libjxl clamps the index of a single channel, and its lossy encoder writes indices past the end.
        for value in &mut channels[begin_c].data {
            *value = palette.data[(*value).clamp(0, entries as i32 - 1) as usize];
        }
        return Ok(());
    }
    let index = channels[begin_c].clone();
    let (width, height) = (index.info.width, index.info.height);
    let pixels = width * height;
    let mut outputs: Vec<Vec<i32>> = vec![vec![0; pixels]; num_c];
    let entries_i = entries as i32;
    let nb_deltas_i = nb_deltas as i32;
    let bits = bit_depth.min(30);
    let mut need_delta: Vec<usize> = Vec::new();
    for (at, &value) in index.data.iter().enumerate() {
        if value < nb_deltas_i {
            need_delta.push(at);
        }
        if (0..entries_i).contains(&value) {
            for (c, out) in outputs.iter_mut().enumerate() {
                out[at] = palette.data[c * entries + value as usize];
            }
        } else if value >= entries_i {
            let v = value - entries_i;
            if v < 64 {
                for (c, out) in outputs.iter_mut().take(IMPLICIT_CHANNELS).enumerate() {
                    let digit = (v >> (2 * c)) % 4;
                    out[at] = (i64::from(digit) * ((1i64 << bits) - 1) / 4 + (1i64 << bits.saturating_sub(3))) as i32;
                }
            } else {
                let mut v = v - 64;
                for out in outputs.iter_mut().take(IMPLICIT_CHANNELS) {
                    out[at] = (i64::from(v % 5) * ((1i64 << bits) - 1) / 4) as i32;
                    v /= 5;
                }
            }
        } else {
            for (c, out) in outputs.iter_mut().take(IMPLICIT_CHANNELS).enumerate() {
                let k = ((-(i64::from(value) + 1)) % 143) as usize;
                let mut sample = i32::from(DELTA_PALETTE[(k + 1) >> 1][c]);
                if k & 1 == 0 {
                    sample = -sample;
                }
                if bit_depth > 8 {
                    sample <<= bit_depth.min(24) - 8;
                }
                out[at] = sample;
            }
        }
    }
    if !need_delta.is_empty() {
        let use_wp = d_pred == Predictor::SelfCorrecting;
        for out in &mut outputs {
            let mut weighted = use_wp.then(|| Weighted::new(width, *wp));
            let mut cursor = 0usize;
            'pixels: for y in 0..height {
                for x in 0..width {
                    let at = y * width + x;
                    let (prediction, wp_result) = predict_pixel(d_pred, weighted.as_ref(), out, width, x, y);
                    if need_delta[cursor] == at {
                        out[at] = out[at].wrapping_add(prediction);
                        cursor += 1;
                        if cursor >= need_delta.len() {
                            break 'pixels;
                        }
                    }
                    if let (Some(state), Some(p)) = (weighted.as_mut(), wp_result.as_ref()) {
                        state.record(p, out[at]);
                    }
                }
            }
        }
    }
    let mut outputs = outputs.into_iter();
    channels[begin_c].data = outputs.next().expect("num_c is at least 1");
    for (i, data) in outputs.enumerate() {
        channels.insert(begin_c + 1 + i, Channel { info: index.info, data });
    }
    Ok(())
}

fn tendency(a: i32, b: i32, c: i32) -> i32 {
    let (a, b, c) = (Wrapping(a), Wrapping(b), Wrapping(c));
    let (n1, n2, n3, n4, n6, n12) = (
        Wrapping(1),
        Wrapping(2),
        Wrapping(3),
        Wrapping(4),
        Wrapping(6),
        Wrapping(12),
    );
    if a >= b && b >= c {
        let mut x = (n4 * a - n3 * c - b + n6) / n12;
        if x - (x & n1) > n2 * (a - b) {
            x = n2 * (a - b) + n1;
        }
        if x + (x & n1) > n2 * (b - c) {
            x = n2 * (b - c);
        }
        x.0
    } else if a <= b && b <= c {
        let mut x = (n4 * a - n3 * c - b - n6) / n12;
        if x + (x & n1) < n2 * (a - b) {
            x = n2 * (a - b) - n1;
        }
        if x - (x & n1) < n2 * (b - c) {
            x = n2 * (b - c);
        }
        x.0
    } else {
        0
    }
}

/// Merges one line of averages and residuals into `out`.
fn unsqueeze_line(avg: &[i32], residual: &[i32], out: &mut [i32]) {
    let total = out.len();
    let mut current = avg[0];
    let mut left = current;
    for (i, &res) in residual.iter().enumerate() {
        let next = avg.get(i + 1).copied().unwrap_or(current);
        let diff = res.wrapping_add(tendency(left, current, next));
        let first = current.wrapping_add(diff / 2);
        let second = first.wrapping_sub(diff);
        out[2 * i] = first;
        out[2 * i + 1] = second;
        current = next;
        left = second;
    }
    if total % 2 == 1 {
        out[total - 1] = avg[avg.len() - 1];
    }
}

fn unsqueeze(avg: &Channel, residual: &Channel, horizontal: bool) -> Result<Channel> {
    let (a, r) = (&avg.info, &residual.info);
    let mut info = *a;
    if horizontal {
        if a.height != r.height || a.width < r.width || a.width > r.width + 1 {
            return Err(bad("squeeze channel sizes"));
        }
        info.width = a.width + r.width;
        if a.hshift > 0 {
            info.hshift -= 1;
        }
    } else {
        if a.width != r.width || a.height < r.height || a.height > r.height + 1 {
            return Err(bad("squeeze channel sizes"));
        }
        info.height = a.height + r.height;
        if a.vshift > 0 {
            info.vshift -= 1;
        }
    }
    let mut out = Channel::zeroed(info);
    if info.width == 0 || info.height == 0 {
        return Ok(out);
    }
    if horizontal {
        let w = info.width;
        for y in 0..info.height {
            let avg_row = &avg.data[y * a.width..(y + 1) * a.width];
            let res_row = &residual.data[y * r.width..(y + 1) * r.width];
            unsqueeze_line(avg_row, res_row, &mut out.data[y * w..(y + 1) * w]);
        }
    } else {
        let (h, w) = (info.height, info.width);
        for i in 0..r.height {
            for x in 0..w {
                let current = avg.data[i * w + x];
                let next = if i + 1 < a.height {
                    avg.data[(i + 1) * w + x]
                } else {
                    current
                };
                let left = if i == 0 { current } else { out.data[(2 * i - 1) * w + x] };
                let diff = residual.data[i * w + x].wrapping_add(tendency(left, current, next));
                let first = current.wrapping_add(diff / 2);
                out.data[2 * i * w + x] = first;
                out.data[(2 * i + 1) * w + x] = first.wrapping_sub(diff);
            }
        }
        if h % 2 == 1 {
            out.data[(h - 1) * w..].copy_from_slice(&avg.data[(a.height - 1) * w..a.height * w]);
        }
    }
    Ok(out)
}

fn inverse_squeeze_step(channels: &mut Vec<Channel>, sp: &SqueezeParams) -> Result<()> {
    let end = sp.begin_c + sp.num_c;
    let residuals: Vec<Channel> = if sp.in_place {
        if end + sp.num_c > channels.len() {
            return Err(bad("squeeze residual channels"));
        }
        channels.drain(end..end + sp.num_c).collect()
    } else {
        if sp.num_c > channels.len() || end > channels.len() - sp.num_c {
            return Err(bad("squeeze residual channels"));
        }
        let at = channels.len() - sp.num_c;
        channels.drain(at..).collect()
    };
    if end > channels.len() {
        return Err(bad("squeeze channels"));
    }
    for (i, residual) in residuals.iter().enumerate() {
        let merged = unsqueeze(&channels[sp.begin_c + i], residual, sp.horizontal)?;
        channels[sp.begin_c + i] = merged;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(width: usize, height: usize, data: Vec<i32>) -> Channel {
        Channel {
            info: ChannelInfo::new(width, height),
            data,
        }
    }

    #[test]
    fn rct_type_zero_with_permutation_swaps_channels() {
        // type 0 leaves the values, permutation 3 swaps the last two
        let mut ch = vec![
            channel(2, 1, vec![1, 2]),
            channel(2, 1, vec![3, 4]),
            channel(2, 1, vec![5, 6]),
        ];
        inverse_rct(&mut ch, 0, 3 * 7).unwrap();
        assert_eq!(ch[0].data, vec![1, 2]);
        assert_eq!(ch[1].data, vec![5, 6]);
        assert_eq!(ch[2].data, vec![3, 4]);
    }

    #[test]
    fn rct_ycgco_inverts_the_forward_transform() {
        // forward YCgCo: co = r - b; t = b + (co >> 1); cg = g - t; y = t + (cg >> 1)
        let (r, g, b) = (200i32, 100, 30);
        let co = r - b;
        let t = b + (co >> 1);
        let cg = g - t;
        let y = t + (cg >> 1);
        let mut ch = vec![channel(1, 1, vec![y]), channel(1, 1, vec![co]), channel(1, 1, vec![cg])];
        inverse_rct(&mut ch, 0, 6).unwrap();
        assert_eq!((ch[0].data[0], ch[1].data[0], ch[2].data[0]), (r, g, b));
    }

    #[test]
    fn rct_subtract_green_type_one() {
        // type 1: c = c + a
        let mut ch = vec![channel(1, 1, vec![10]), channel(1, 1, vec![3]), channel(1, 1, vec![4])];
        inverse_rct(&mut ch, 0, 1).unwrap();
        assert_eq!((ch[0].data[0], ch[1].data[0], ch[2].data[0]), (10, 3, 14));
    }

    fn palette_of_two(num_c: usize, indices: Vec<i32>) -> Vec<Channel> {
        let palette = (0..2 * num_c as i32).map(|v| 10 + v).collect();
        let mut channels = vec![channel(2, num_c, palette), channel(indices.len(), 1, indices)];
        inverse_palette(
            &mut channels,
            0,
            num_c,
            2,
            0,
            Predictor::Zero,
            8,
            &WpHeader::default_params(),
        )
        .unwrap();
        channels
    }

    #[test]
    fn the_index_of_a_single_channel_palette_is_clamped() {
        assert_eq!(palette_of_two(1, vec![-3, 0, 1, 2, 90])[0].data, [10, 10, 11, 11, 11]);
    }

    #[test]
    fn implicit_palette_colours_have_no_fourth_channel() {
        // Index 2 + 21 is digit 1 of the 4x4x4 cube in every channel, 2 + 64 + 31 digit 1 of the 5x5x5 cube.
        let channels = palette_of_two(4, vec![1, 23, 97]);
        let rows: Vec<&[i32]> = channels.iter().map(|c| &c.data[..]).collect();
        assert_eq!(rows, [[11, 95, 63], [13, 95, 63], [15, 95, 63], [17, 0, 0]]);
    }

    #[test]
    fn squeeze_info_halves_and_appends_residuals() {
        let mut channels = ModularChannels {
            info: vec![ChannelInfo::new(5, 3)],
            nb_meta: 0,
        };
        let sp = SqueezeParams {
            horizontal: true,
            in_place: true,
            begin_c: 0,
            num_c: 1,
        };
        squeeze_info(&sp, &mut channels).unwrap();
        assert_eq!(channels.info.len(), 2);
        assert_eq!((channels.info[0].width, channels.info[0].hshift), (3, 1));
        assert_eq!((channels.info[1].width, channels.info[1].hshift), (2, 1));
    }

    #[test]
    fn default_squeeze_stops_at_eight_samples() {
        let channels = ModularChannels {
            info: vec![ChannelInfo::new(32, 16)],
            nb_meta: 0,
        };
        let steps = default_squeeze(&channels).unwrap();
        // 32x16 -> 16x8 -> 8x8 needs h>=w false so: horizontal, vertical, horizontal
        assert_eq!(steps.iter().filter(|s| s.horizontal).count(), 2);
        assert_eq!(steps.iter().filter(|s| !s.horizontal).count(), 1);
    }

    #[test]
    fn unsqueeze_of_constant_residual_free_signal_repeats_values() {
        // averages 10, 10, 10 with zero residuals and flat tendency reproduce a flat line
        let avg = channel(3, 1, vec![10, 10, 10]);
        let res = channel(2, 1, vec![0, 0]);
        let merged = unsqueeze(&avg, &res, true).unwrap();
        assert_eq!(merged.info.width, 5);
        assert_eq!(merged.data, vec![10; 5]);
    }

    #[test]
    fn squeeze_round_trip_for_a_vertical_pair() {
        // two rows (a=8, b=2): avg = (a + b + (a > b)) / 2 = 5, diff = 6, tendency of a flat neighbourhood is 0
        let avg = channel(1, 1, vec![5]);
        let res = channel(1, 1, vec![6]);
        let merged = unsqueeze(&avg, &res, false).unwrap();
        assert_eq!(merged.data, vec![8, 2]);
    }
}
