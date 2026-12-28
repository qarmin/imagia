//! Decoding of one modular encoded frame: global section, LF groups, pass groups. `VarDCT` frames are in `vardct/frame.rs`.

use super::{
    bitreader::BitReader,
    frame::{Encoding, FrameHeader, Section, Toc},
    headers::{ImageHeader, ec_type},
    modular::{
        image::{GlobalModular, GroupKind, Piece, pass_shifts},
        ma::MaConfig,
        transform::{Channel, ChannelInfo},
    },
    noise::NoiseParams,
    patches::Patches,
    splines::Splines,
};
use crate::{Error, Result, prelude::*, threading::map_parallel};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// Dequantisation factors of the LF channels (`LfChannelDequantization`), used by XYB encoded modular and `VarDCT` frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LfDequant {
    pub m_x: f32,
    pub m_y: f32,
    pub m_b: f32,
}

impl LfDequant {
    fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self {
                m_x: 1.0 / 32.0,
                m_y: 1.0 / 4.0,
                m_b: 1.0 / 2.0,
            });
        }
        let p = Self {
            m_x: r.read_f16()?,
            m_y: r.read_f16()?,
            m_b: r.read_f16()?,
        };
        if [p.m_x, p.m_y, p.m_b].iter().any(|v| v / 128.0 < 1e-8) {
            return Err(bad("modular dequantisation weight is too small"));
        }
        Ok(p)
    }
}

pub(crate) struct ModularFrame {
    pub header: FrameHeader,
    pub lf_dequant: LfDequant,
    pub patches: Option<Patches>,
    pub splines: Option<Splines>,
    pub noise: Option<NoiseParams>,
    /// Colour channels first, then the extra channels, all at their coded size.
    pub channels: Vec<Channel>,
    /// Bytes of the codestream used by the frame (header, TOC and sections).
    pub size: usize,
}

fn channel_infos(header: &FrameHeader, image: &ImageHeader) -> Result<Vec<ChannelInfo>> {
    if header.do_ycbcr {
        return Err(Error::unsupported(CODEC, "YCbCr modular frames"));
    }
    let (width, height) = (header.coded_width() as usize, header.coded_height() as usize);
    let mut infos = vec![ChannelInfo::new(width, height); header.encoded_color_channels];
    let colour_shift = header.upsampling.trailing_zeros();
    for (up, ec) in header.ec_upsampling.iter().zip(&image.metadata.extra_channels) {
        let shift = up.trailing_zeros() + ec.dim_shift - colour_shift;
        infos.push(ChannelInfo::shifted(width, height, shift));
    }
    Ok(infos)
}

pub(super) fn section_bytes<'a>(data: &'a [u8], start: usize, toc: &Toc, section: Section) -> Result<&'a [u8]> {
    let entry = toc.entry(section);
    let begin = start.checked_add(entry.offset).ok_or_else(|| bad("section offset"))?;
    let end = begin.checked_add(entry.size).ok_or_else(|| bad("section size"))?;
    data.get(begin..end)
        .ok_or_else(|| bad("truncated frame").with_kind(crate::ErrorKind::Truncated))
}

/// Decodes a modular frame starting at byte `at` of `data` (the codestream after the signature and preamble).
pub(crate) fn decode_modular_frame(
    data: &[u8],
    at: usize,
    image: &ImageHeader,
    limits: &crate::Limits,
    threads: usize,
    partial: bool,
) -> Result<ModularFrame> {
    let mut head = BitReader::new(
        data.get(at..)
            .ok_or_else(|| bad("truncated frame").with_kind(crate::ErrorKind::Truncated))?,
    );
    let header = FrameHeader::parse(&mut head, image)?;
    if header.encoding != Encoding::Modular {
        return Err(Error::unsupported(CODEC, "VarDCT frames"));
    }
    limits.check(
        header.width,
        header.height,
        header.encoded_color_channels + image.metadata.extra_channels.len(),
        4,
    )?;
    let toc = Toc::parse(&mut head, &header)?;
    let start = at + head.bit_position() / 8;
    let size = start - at + toc.total_size;
    if start + toc.total_size > data.len() && (!partial || toc.is_single()) {
        return Err(bad("truncated frame").with_kind(crate::ErrorKind::Truncated));
    }

    let num_lf = header.num_lf_groups();
    let num_groups = header.num_groups();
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
    let patches = if header.flags.patches() {
        Some(Patches::parse(
            global_reader,
            image.metadata.extra_channels.len(),
            &alpha_channels,
            header.width,
            header.height,
        )?)
    } else {
        None
    };
    let splines = if header.flags.splines() {
        Some(Splines::parse(global_reader, header.width, header.height)?)
    } else {
        None
    };
    let noise = if header.flags.noise() {
        Some(NoiseParams::read(global_reader)?)
    } else {
        None
    };
    let lf_dequant = LfDequant::parse(global_reader)?;
    let infos = channel_infos(&header, image)?;
    let node_limit =
        (1024 + u64::from(header.width) * u64::from(header.height) * infos.len() as u64 / 16).min(1 << 22) as usize;
    let frame_tree = if global_reader.read_bool()? {
        Some(MaConfig::parse(global_reader, node_limit)?)
    } else {
        None
    };
    let shifts = pass_shifts(
        header.passes.num_passes,
        &header.passes.downsample,
        &header.passes.last_pass,
    );
    let mut global = GlobalModular::read(
        global_reader,
        frame_tree.as_ref(),
        infos,
        header.group_dim() as usize,
        image.metadata.bit_depth.bits_per_sample,
        shifts,
    )?;
    let tree = frame_tree.as_ref();

    let mut jobs: Vec<(GroupKind, u32, &[u8])> = Vec::new();
    let mut pieces: Vec<Vec<Piece>> = Vec::new();
    if single {
        let r = single_reader.as_mut().expect("single entry");
        pieces.push(global.decode_group(r, tree, GroupKind::Lf(0), 1 + num_lf)?);
        let stream = 1 + 3 * num_lf + 17;
        pieces.push(global.decode_group(r, tree, GroupKind::Pass { pass: 0, group: 0 }, stream)?);
    } else {
        for lf in 0..num_lf {
            match section_bytes(data, start, &toc, Section::LfGroup(lf)) {
                Ok(bytes) => jobs.push((GroupKind::Lf(lf), 1 + num_lf + lf, bytes)),
                Err(_) if partial => {}
                Err(e) => return Err(e),
            }
        }
        for pass in 0..header.passes.num_passes {
            for group in 0..num_groups {
                let stream = 1 + 3 * num_lf + 17 + pass * num_groups + group;
                match section_bytes(data, start, &toc, Section::GroupPass { pass, group }) {
                    Ok(bytes) => jobs.push((GroupKind::Pass { pass, group }, stream, bytes)),
                    Err(_) if partial => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    let decoded = map_parallel(&jobs, threads, |&(kind, stream, bytes)| {
        let mut r = BitReader::new(bytes);
        global.decode_group(&mut r, tree, kind, stream)
    });
    for result in decoded {
        match result {
            Ok(piece) => pieces.push(piece),
            Err(_) if partial => {}
            Err(e) => return Err(e),
        }
    }
    for p in pieces {
        global.apply(p);
    }
    let channels = global.finish()?;
    Ok(ModularFrame {
        header,
        lf_dequant,
        patches,
        splines,
        noise,
        channels,
        size,
    })
}
