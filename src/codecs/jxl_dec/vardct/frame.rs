//! Decoding of a whole `VarDCT` frame into XYB planes: sections, LF groups, HF global, pass groups.

use super::{
    global::{HfGlobal, VarDctLfGlobal},
    groups::{LfGroupData, VarDctContext},
    hf_dequant::SamplePlane,
};
use crate::{
    Error, Result,
    codecs::jxl_dec::{
        bitreader::BitReader,
        frame::{Encoding, FrameHeader, Section, Toc},
        frame_decode::section_bytes,
        headers::{ImageHeader, ec_type},
        modular::{
            image::{GlobalModular, GroupKind, Piece, pass_shifts},
            ma::MaConfig,
            transform::{Channel, ChannelInfo},
        },
    },
    prelude::*,
    threading::map_parallel,
};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

pub(crate) struct VarDctFrame {
    pub header: FrameHeader,
    /// XYB samples padded to whole 8x8 blocks, channel order X, Y, B (chroma planes are subsampled for YCbCr style JPEG upsampling).
    pub planes: [SamplePlane; 3],
    /// EPF sigma per 8x8 block, rows of `epf_stride`.
    pub epf_sigma: Vec<f32>,
    pub epf_stride: usize,
    pub extra_channels: Vec<Channel>,
    pub lf_global: VarDctLfGlobal,
    /// Bytes of the codestream used by the frame.
    pub size: usize,
}

fn extra_channel_infos(header: &FrameHeader, image: &ImageHeader) -> Vec<ChannelInfo> {
    let (width, height) = (header.coded_width() as usize, header.coded_height() as usize);
    let colour_shift = header.upsampling.trailing_zeros();
    header
        .ec_upsampling
        .iter()
        .zip(&image.metadata.extra_channels)
        .map(|(up, ec)| ChannelInfo::shifted(width, height, up.trailing_zeros() + ec.dim_shift - colour_shift))
        .collect()
}

/// Decodes the `VarDCT` frame at byte `at` of `data` (after the signature and preamble).
pub(crate) fn decode_vardct_frame(
    data: &[u8],
    at: usize,
    image: &ImageHeader,
    limits: &crate::Limits,
    threads: usize,
    lf_frame: Option<&[SamplePlane; 3]>,
    partial: bool,
) -> Result<VarDctFrame> {
    let mut head = BitReader::new(
        data.get(at..)
            .ok_or_else(|| bad("truncated frame").with_kind(crate::ErrorKind::Truncated))?,
    );
    let header = FrameHeader::parse(&mut head, image)?;
    if header.encoding != Encoding::VarDct {
        return Err(Error::unsupported(CODEC, "modular frame in the VarDCT decoder"));
    }
    limits.check(header.width, header.height, 3 + image.metadata.extra_channels.len(), 4)?;
    let toc = Toc::parse(&mut head, &header)?;
    let start = at + head.bit_position() / 8;
    let size = start - at + toc.total_size;
    if start + toc.total_size > data.len() && (!partial || toc.is_single()) {
        return Err(bad("truncated frame").with_kind(crate::ErrorKind::Truncated));
    }

    let num_lf = header.num_lf_groups();
    let num_groups = header.num_groups();
    let num_passes = header.passes.num_passes;
    let single = toc.is_single();
    let mut single_reader = single.then(|| BitReader::new(&data[start..start + toc.total_size]));
    let mut global_reader;
    let global_reader: &mut BitReader = if let Some(r) = single_reader.as_mut() {
        r
    } else {
        global_reader = BitReader::new(section_bytes(data, start, &toc, Section::LfGlobal)?);
        &mut global_reader
    };

    let alpha_channels: Vec<u32> = image
        .metadata
        .extra_channels
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == ec_type::ALPHA)
        .map(|(i, _)| i as u32)
        .collect();
    let lf_global = VarDctLfGlobal::parse(
        global_reader,
        header.flags.patches(),
        header.flags.splines(),
        header.flags.noise(),
        image.metadata.extra_channels.len(),
        &alpha_channels,
        (header.width, header.height),
    )?;
    let infos = extra_channel_infos(&header, image);
    let node_limit = (1024 + u64::from(header.width) * u64::from(header.height) * (infos.len() as u64 + 3) / 16)
        .min(1 << 22) as usize;
    let frame_tree = if global_reader.read_bool()? {
        Some(MaConfig::parse(global_reader, node_limit)?)
    } else {
        None
    };
    let shifts = pass_shifts(num_passes, &header.passes.downsample, &header.passes.last_pass);
    let mut global = GlobalModular::read(
        global_reader,
        frame_tree.as_ref(),
        infos,
        header.group_dim() as usize,
        image.metadata.bit_depth.bits_per_sample,
        shifts,
    )?;
    let tree = frame_tree.as_ref();
    let pass_stream = |pass: u32, group: u32| 1 + 3 * num_lf + 17 + pass * num_groups + group;

    // The HF global section needs the context map of the LF global section, so the context is built in two steps.
    let hf_global;
    let mut pieces: Vec<Vec<Piece>> = Vec::new();
    let lf_groups: Vec<LfGroupData>;
    let hf_ctx_lf = VarDctContext {
        header: &header,
        image,
        lf_global: &lf_global,
        hf_global: None,
        tree,
    };
    if single {
        let r = single_reader.as_mut().expect("single entry");
        let mut lf_pieces = Vec::new();
        let lf = hf_ctx_lf.read_lf_group_with(r, 0, |r| {
            lf_pieces = global.decode_group(r, tree, GroupKind::Lf(0), 1 + num_lf)?;
            Ok(())
        })?;
        pieces.push(lf_pieces);
        lf_groups = vec![lf];
        hf_global = HfGlobal::parse(
            r,
            &lf_global.hf_block_ctx,
            tree,
            num_lf,
            num_groups,
            num_passes,
            image.metadata.bit_depth.bits_per_sample,
        )?;
    } else {
        let jobs: Vec<u32> = (0..num_lf).collect();
        let results = map_parallel(&jobs, threads, |&lf| -> Result<(LfGroupData, Vec<Piece>)> {
            let mut r = BitReader::new(section_bytes(data, start, &toc, Section::LfGroup(lf))?);
            let mut lf_pieces = Vec::new();
            let group = hf_ctx_lf.read_lf_group_with(&mut r, lf, |r| {
                lf_pieces = global.decode_group(r, tree, GroupKind::Lf(lf), 1 + num_lf + lf)?;
                Ok(())
            })?;
            Ok((group, lf_pieces))
        });
        let mut groups = Vec::with_capacity(results.len());
        for result in results {
            let (group, lf_pieces) = result?;
            groups.push(group);
            pieces.push(lf_pieces);
        }
        lf_groups = groups;
        let mut r = BitReader::new(section_bytes(data, start, &toc, Section::HfGlobal)?);
        hf_global = HfGlobal::parse(
            &mut r,
            &lf_global.hf_block_ctx,
            tree,
            num_lf,
            num_groups,
            num_passes,
            image.metadata.bit_depth.bits_per_sample,
        )?;
    }

    let ctx = VarDctContext {
        header: &header,
        image,
        lf_global: &lf_global,
        hf_global: Some(&hf_global),
        tree,
    };
    let lf_image = ctx.assemble_lf_image(&lf_groups, lf_frame)?;
    let (epf_sigma, epf_stride) = ctx.assemble_epf_sigma(&lf_groups);
    let mut planes = VarDctContext::frame_planes(&lf_image);

    let group_ids: Vec<u32> = (0..num_groups).collect();
    let decode_group = |group: u32, readers: &mut [&mut BitReader]| -> Result<([SamplePlane; 3], Vec<Vec<Piece>>)> {
        let lf = lf_groups
            .iter()
            .find(|g| g.index == header.lf_group_of(group))
            .ok_or_else(|| bad("missing LF group"))?;
        let samples = ctx.decode_pass_group(lf, &lf_image, group, readers)?;
        let mut group_pieces = Vec::new();
        for (pass, r) in readers.iter_mut().enumerate() {
            group_pieces.push(global.decode_group(
                r,
                tree,
                GroupKind::Pass {
                    pass: pass as u32,
                    group,
                },
                pass_stream(pass as u32, group),
            )?);
        }
        Ok((samples, group_pieces))
    };
    if single {
        let r = single_reader.as_mut().expect("single entry");
        let (samples, group_pieces) = decode_group(0, &mut [r])?;
        ctx.place_group(&mut planes, 0, &samples, lf_image.shifts);
        pieces.extend(group_pieces);
    } else {
        let results = map_parallel(
            &group_ids,
            threads,
            |&group| -> Result<([SamplePlane; 3], Vec<Vec<Piece>>)> {
                let mut owned = Vec::with_capacity(num_passes as usize);
                for pass in 0..num_passes {
                    match section_bytes(data, start, &toc, Section::GroupPass { pass, group }) {
                        Ok(bytes) => owned.push(BitReader::new(bytes)),
                        Err(_) if partial => break,
                        Err(e) => return Err(e),
                    }
                }
                let mut readers: Vec<&mut BitReader> = owned.iter_mut().collect();
                decode_group(group, &mut readers)
            },
        );
        for (group, result) in results.into_iter().enumerate() {
            let (samples, group_pieces) = match result {
                Ok(decoded) => decoded,
                Err(_) if partial => continue,
                Err(e) => return Err(e),
            };
            ctx.place_group(&mut planes, group as u32, &samples, lf_image.shifts);
            pieces.extend(group_pieces);
        }
    }
    for p in pieces {
        global.apply(p);
    }
    let extra_channels = global.finish()?;
    Ok(VarDctFrame {
        header,
        planes,
        epf_sigma,
        epf_stride,
        extra_channels,
        lf_global,
        size,
    })
}
