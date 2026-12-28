//! Modular streams: header, tree, channel decoding, and the split of a frame's modular image into the global stream and group streams.

use alloc::collections::BTreeMap;

use super::{
    ma::MaConfig,
    predictor::{WpHeader, decode_channel},
    transform::{Channel, ChannelInfo, ModularChannels, Transform},
};
use crate::{
    Error, Result,
    codecs::jxl_dec::bitreader::{BitReader, U32Dist},
    collections::HashMap,
    prelude::*,
};

const CODEC: &str = "jxl";
const MAX_TRANSFORMS: u32 = 512;
const MAX_CHANNELS: usize = 1 << 16;
const MAX_SAMPLES: u64 = 1 << 32;

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Debug)]
pub(crate) struct ModularHeader {
    use_global_tree: bool,
    wp: WpHeader,
    transforms: Vec<Transform>,
}

impl ModularHeader {
    fn parse(r: &mut BitReader) -> Result<Self> {
        let use_global_tree = r.read_bool()?;
        let wp = WpHeader::parse(r)?;
        let count = r.read_u32([
            U32Dist::Val(0),
            U32Dist::Val(1),
            U32Dist::BitsOffset(4, 2),
            U32Dist::BitsOffset(8, 18),
        ])?;
        if count > MAX_TRANSFORMS {
            return Err(bad("too many modular transforms"));
        }
        let mut transforms = Vec::new();
        for _ in 0..count {
            transforms.push(Transform::parse(r)?);
        }
        Ok(Self {
            use_global_tree,
            wp,
            transforms,
        })
    }
}

/// Header, the tree to use and the channel list after the header's transforms.
struct Prepared {
    header: ModularHeader,
    ma: MaConfig,
    channels: Vec<Channel>,
    nb_meta: usize,
}

fn prepare(r: &mut BitReader, frame_tree: Option<&MaConfig>, infos: Vec<ChannelInfo>) -> Result<Prepared> {
    let mut header = ModularHeader::parse(r)?;
    let mut list = ModularChannels {
        info: infos,
        nb_meta: 0,
    };
    for t in &mut header.transforms {
        t.apply_to_info(&mut list)?;
    }
    if list.info.len() > MAX_CHANNELS {
        return Err(bad("too many modular channels"));
    }
    let samples: u64 = list.info.iter().map(|c| c.width as u64 * c.height as u64).sum();
    if samples > MAX_SAMPLES {
        return Err(bad("modular image is too large"));
    }
    let ma = if header.use_global_tree {
        frame_tree
            .ok_or_else(|| bad("global MA tree is not available"))?
            .clone()
    } else {
        MaConfig::parse(r, (1024 + samples).min(1 << 20) as usize)?
    };
    let channels = list.info.iter().map(|&i| Channel::zeroed(i)).collect();
    Ok(Prepared {
        header,
        ma,
        channels,
        nb_meta: list.nb_meta,
    })
}

/// Decodes `channels` (all of them, in order) from one entropy coded stream with the given stream index.
fn decode_channels(
    r: &mut BitReader,
    ma: &MaConfig,
    wp: &WpHeader,
    channels: &mut [Channel],
    stream_index: u32,
) -> Result<()> {
    let dist_multiplier = channels.iter().map(|c| c.info.width).max().unwrap_or(0) as u32;
    let mut decoder = ma.decoder().clone();
    decoder.begin(r)?;
    let mut by_shape: HashMap<(usize, usize, i32, i32), Vec<usize>> = HashMap::new();
    for i in 0..channels.len() {
        let info = channels[i].info;
        if info.width == 0 || info.height == 0 {
            continue;
        }
        let same = by_shape
            .entry((info.width, info.height, info.hshift, info.vshift))
            .or_default();
        let tree = ma.specialize(i as u32, stream_index, same.len() as u32);
        let used = tree.prev_channels_used();
        let (done, rest) = channels.split_at_mut(i);
        let prev: Vec<&[i32]> = same.iter().rev().take(used).map(|&j| &done[j].data[..]).collect();
        decode_channel(
            r,
            &mut decoder,
            &tree,
            wp,
            info.width,
            info.height,
            &mut rest[0].data,
            &prev,
            stream_index,
            i as u32,
            dist_multiplier,
        )?;
        same.push(i);
    }
    decoder.finalize(r)
}

fn inverse_transforms(header: &ModularHeader, channels: &mut Vec<Channel>, bit_depth: u32) -> Result<()> {
    for t in header.transforms.iter().rev() {
        t.inverse(channels, bit_depth, &header.wp)?;
    }
    Ok(())
}

/// A complete modular stream (header, optional local tree, all channels, inverse transforms); the result has the channel list of `infos`.
pub(crate) fn decode_stream(
    r: &mut BitReader,
    frame_tree: Option<&MaConfig>,
    infos: Vec<ChannelInfo>,
    stream_index: u32,
    bit_depth: u32,
) -> Result<Vec<Channel>> {
    if infos.is_empty() {
        return Ok(Vec::new());
    }
    let mut p = prepare(r, frame_tree, infos)?;
    decode_channels(r, &p.ma, &p.header.wp, &mut p.channels, stream_index)?;
    inverse_transforms(&p.header, &mut p.channels, bit_depth)?;
    Ok(p.channels)
}

/// Shift ranges per pass: pass index to (min shift, max shift) of the channels it carries.
pub(crate) fn pass_shifts(num_passes: u32, downsample: &[u32], last_pass: &[u32]) -> BTreeMap<u32, (i32, i32)> {
    let mut map = BTreeMap::new();
    let mut max_shift = 3i32;
    for (&ds, &last) in downsample.iter().zip(last_pass) {
        let min_shift = ds.trailing_zeros() as i32;
        map.insert(last, (min_shift, max_shift));
        max_shift = min_shift;
    }
    map.insert(num_passes.saturating_sub(1), (0, max_shift));
    map
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupKind {
    Lf(u32),
    Pass { pass: u32, group: u32 },
}

/// A decoded rectangle of one channel.
pub(crate) struct Piece {
    channel: usize,
    x0: usize,
    y0: usize,
    width: usize,
    data: Vec<i32>,
}

/// The modular image of a frame while its streams are being decoded: the global stream first, then LF and pass groups.
pub(crate) struct GlobalModular {
    header: Option<ModularHeader>,
    channels: Vec<Channel>,
    n_global: usize,
    group_dim: usize,
    bit_depth: u32,
    shifts: BTreeMap<u32, (i32, i32)>,
}

impl GlobalModular {
    /// Reads the global stream of a frame; `infos` are the frame's modular channels (colour for modular frames, then extra channels).
    pub(crate) fn read(
        r: &mut BitReader,
        frame_tree: Option<&MaConfig>,
        infos: Vec<ChannelInfo>,
        group_dim: usize,
        bit_depth: u32,
        shifts: BTreeMap<u32, (i32, i32)>,
    ) -> Result<Self> {
        if infos.is_empty() {
            return Ok(Self {
                header: None,
                channels: Vec::new(),
                n_global: 0,
                group_dim,
                bit_depth,
                shifts,
            });
        }
        let mut p = prepare(r, frame_tree, infos)?;
        let n_global = p
            .channels
            .iter()
            .enumerate()
            .take_while(|&(i, c)| i < p.nb_meta || (c.info.width <= group_dim && c.info.height <= group_dim))
            .count();
        decode_channels(r, &p.ma, &p.header.wp, &mut p.channels[..n_global], 0)?;
        Ok(Self {
            header: Some(p.header),
            channels: p.channels,
            n_global,
            group_dim,
            bit_depth,
            shifts,
        })
    }

    /// Channels (and rectangles of them) that the stream of `kind` carries.
    fn group_layout(&self, kind: GroupKind) -> Result<Vec<(usize, ChannelInfo, usize, usize)>> {
        let dim = self.group_dim;
        let mut layout = Vec::new();
        for (i, channel) in self.channels.iter().enumerate().skip(self.n_global) {
            let info = channel.info;
            if info.hshift < 0 || info.vshift < 0 {
                return Err(bad("unshiftable channel in a group"));
            }
            let (hs, vs) = (info.hshift as u32, info.vshift as u32);
            let (cell_w, cell_h, cols, rows, index) = if hs < 3 || vs < 3 {
                let GroupKind::Pass { pass, group } = kind else {
                    continue;
                };
                let shift = hs.min(vs) as i32;
                let owner = self
                    .shifts
                    .iter()
                    .find(|&(_, &(lo, hi))| (lo..hi).contains(&shift))
                    .map(|(&p, _)| p)
                    .ok_or_else(|| bad("channel shift outside of every pass"))?;
                if owner != pass {
                    continue;
                }
                (
                    dim >> hs,
                    dim >> vs,
                    info.orig_width.div_ceil(dim),
                    info.orig_height.div_ceil(dim),
                    group,
                )
            } else {
                let GroupKind::Lf(lf) = kind else { continue };
                let lf_dim = dim << 3;
                (
                    dim >> (hs - 3),
                    dim >> (vs - 3),
                    info.orig_width.div_ceil(lf_dim),
                    info.orig_height.div_ceil(lf_dim),
                    lf,
                )
            };
            if cell_w == 0 || cell_h == 0 {
                return Err(bad("channel shift too large"));
            }
            let index = index as usize;
            if cols == 0 || index >= cols * rows {
                continue;
            }
            let (gx, gy) = (index % cols, index / cols);
            let (x0, y0) = (gx * cell_w, gy * cell_h);
            let width = info.width.saturating_sub(x0).min(cell_w);
            let height = info.height.saturating_sub(y0).min(cell_h);
            if width == 0 || height == 0 {
                continue;
            }
            let sub = ChannelInfo {
                width,
                height,
                hshift: info.hshift,
                vshift: info.vshift,
                orig_width: width << hs,
                orig_height: height << vs,
            };
            layout.push((i, sub, x0, y0));
        }
        Ok(layout)
    }

    /// Decodes one group stream; `stream_index` is the property value of the stream (see the frame layout).
    pub(crate) fn decode_group(
        &self,
        r: &mut BitReader,
        frame_tree: Option<&MaConfig>,
        kind: GroupKind,
        stream_index: u32,
    ) -> Result<Vec<Piece>> {
        let layout = self.group_layout(kind)?;
        if layout.is_empty() {
            return Ok(Vec::new());
        }
        let infos = layout.iter().map(|&(_, info, _, _)| info).collect();
        let decoded = decode_stream(r, frame_tree, infos, stream_index, self.bit_depth)?;
        let mut pieces = Vec::with_capacity(decoded.len());
        for ((channel, info, x0, y0), got) in layout.into_iter().zip(decoded) {
            if got.info.width != info.width || got.info.height != info.height {
                return Err(bad("group channel shape changed"));
            }
            pieces.push(Piece {
                channel,
                x0,
                y0,
                width: info.width,
                data: got.data,
            });
        }
        Ok(pieces)
    }

    pub(crate) fn apply(&mut self, pieces: Vec<Piece>) {
        for piece in pieces {
            let target = &mut self.channels[piece.channel];
            let stride = target.info.width;
            for (row, src) in piece.data.chunks_exact(piece.width).enumerate() {
                let at = (piece.y0 + row) * stride + piece.x0;
                target.data[at..at + piece.width].copy_from_slice(src);
            }
        }
    }

    /// Applies the inverse transforms and returns the channels of the original list.
    pub(crate) fn finish(mut self) -> Result<Vec<Channel>> {
        if let Some(header) = &self.header {
            inverse_transforms(header, &mut self.channels, self.bit_depth)?;
        }
        Ok(self.channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_shift_ranges_cover_every_shift_once() {
        let single = pass_shifts(1, &[], &[]);
        assert_eq!(single.get(&0), Some(&(0, 3)));
        let two = pass_shifts(3, &[8], &[1]);
        assert_eq!(two.get(&1), Some(&(3, 3)));
        assert_eq!(two.get(&2), Some(&(0, 3)));
    }

    fn global(infos: Vec<ChannelInfo>, n_global: usize, shifts: BTreeMap<u32, (i32, i32)>) -> GlobalModular {
        let channels = infos.into_iter().map(Channel::zeroed).collect();
        GlobalModular {
            header: None,
            channels,
            n_global,
            group_dim: 128,
            bit_depth: 8,
            shifts,
        }
    }

    #[test]
    fn large_channels_split_into_group_rectangles() {
        let g = global(vec![ChannelInfo::new(300, 130)], 0, pass_shifts(1, &[], &[]));
        let first = g.group_layout(GroupKind::Pass { pass: 0, group: 0 }).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(
            (first[0].1.width, first[0].1.height, first[0].2, first[0].3),
            (128, 128, 0, 0)
        );
        let last = g.group_layout(GroupKind::Pass { pass: 0, group: 5 }).unwrap();
        assert_eq!(
            (last[0].1.width, last[0].1.height, last[0].2, last[0].3),
            (44, 2, 256, 128)
        );
        assert!(g.group_layout(GroupKind::Lf(0)).unwrap().is_empty());
    }

    #[test]
    fn heavily_shifted_channels_belong_to_lf_groups() {
        let mut info = ChannelInfo::shifted(2048, 1024, 3);
        info.orig_width = 2048;
        let g = global(vec![info], 0, pass_shifts(1, &[], &[]));
        let layout = g.group_layout(GroupKind::Lf(0)).unwrap();
        assert_eq!(layout.len(), 1);
        assert_eq!((layout[0].1.width, layout[0].1.height), (128, 128));
        assert!(
            g.group_layout(GroupKind::Pass { pass: 0, group: 0 })
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn pieces_are_copied_to_their_rectangle() {
        let mut g = global(vec![ChannelInfo::new(4, 3)], 0, pass_shifts(1, &[], &[]));
        g.apply(vec![Piece {
            channel: 0,
            x0: 2,
            y0: 1,
            width: 2,
            data: vec![1, 2, 3, 4],
        }]);
        assert_eq!(g.channels[0].data, vec![0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 3, 4]);
    }
}
