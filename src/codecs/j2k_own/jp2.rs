//! JP2 file format boxes (T.800 annex I) that change the channels: palette (`pclr`, `cmap`) and channel definitions (`cdef`).

use super::codestream::corrupt;
use crate::{Result, prelude::*};

#[derive(Clone, Debug)]
pub(super) struct Palette {
    pub entries: usize,
    /// (bit depth, signed) per column.
    pub columns: Vec<(u32, bool)>,
    /// `entries` rows of one value per column.
    pub values: Vec<i32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ComponentMap {
    pub component: usize,
    pub palette_column: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ChannelDefinition {
    pub channel: usize,
    pub kind: u16,
    pub association: u16,
}

#[derive(Default, Debug)]
pub(super) struct Jp2 {
    pub palette: Option<Palette>,
    pub map: Vec<ComponentMap>,
    pub definitions: Vec<ChannelDefinition>,
    /// `EnumCS` of the first colour specification box with method 1 (12 is CMYK).
    pub enumerated_colourspace: Option<u32>,
    /// Colour space signature (`RGB `, `GRAY`, `CMYK`, ...) of the ICC profile of the first colour specification box
    /// with method 2 or 3; `Some([0; 4])` when the profile is too short to have one.
    pub icc_colour_space: Option<[u8; 4]>,
}

/// Offset of the data colour space signature in an ICC profile header.
const ICC_COLOUR_SPACE: usize = 16;

fn boxes(data: &[u8]) -> Result<Vec<([u8; 4], &[u8])>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 8 <= data.len() {
        let mut length = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let kind = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        let mut header = 8;
        if length == 1 {
            let large = data
                .get(pos + 8..pos + 16)
                .ok_or_else(|| corrupt("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
            length = u64::from_be_bytes(
                large
                    .try_into()
                    .map_err(|_| corrupt("box header").with_kind(crate::ErrorKind::BadHeader))?,
            ) as usize;
            header = 16;
        } else if length == 0 {
            length = data.len() - pos;
        }
        if length < header {
            return Err(corrupt("invalid box length"));
        }
        let end = pos.saturating_add(length).min(data.len());
        out.push((kind, &data[pos + header..end]));
        pos = end;
    }
    Ok(out)
}

fn be(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |v, &b| v << 8 | u32::from(b))
}

fn parse_palette(body: &[u8]) -> Result<Palette> {
    let entries = usize::from(u16::from_be_bytes([
        *body
            .first()
            .ok_or_else(|| corrupt("short pclr").with_kind(crate::ErrorKind::Truncated))?,
        *body
            .get(1)
            .ok_or_else(|| corrupt("short pclr").with_kind(crate::ErrorKind::Truncated))?,
    ]));
    let count = usize::from(
        *body
            .get(2)
            .ok_or_else(|| corrupt("short pclr").with_kind(crate::ErrorKind::Truncated))?,
    );
    let depths = body
        .get(3..3 + count)
        .ok_or_else(|| corrupt("short pclr").with_kind(crate::ErrorKind::Truncated))?;
    let columns: Vec<(u32, bool)> = depths
        .iter()
        .map(|&b| (u32::from(b & 0x7F) + 1, b & 0x80 != 0))
        .collect();
    if entries == 0 || entries > 1024 || count == 0 || columns.iter().any(|c| c.0 > 16) {
        return Err(corrupt("bad pclr"));
    }
    let mut at = 3 + count;
    let mut values = Vec::with_capacity(entries * count);
    for _ in 0..entries {
        for &(depth, signed) in &columns {
            let size = depth.div_ceil(8) as usize;
            let raw = be(body
                .get(at..at + size)
                .ok_or_else(|| corrupt("short pclr").with_kind(crate::ErrorKind::Truncated))?)
                as i32;
            at += size;
            values.push(if signed && raw >> (depth - 1) & 1 == 1 {
                raw - (1 << depth)
            } else {
                raw
            });
        }
    }
    Ok(Palette {
        entries,
        columns,
        values,
    })
}

fn parse_map(body: &[u8]) -> Result<Vec<ComponentMap>> {
    let (entries, rest) = body.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(corrupt("bad cmap"));
    }
    entries
        .iter()
        .map(|c| {
            let (component, kind, column) = (usize::from(u16::from_be_bytes([c[0], c[1]])), c[2], usize::from(c[3]));
            match kind {
                0 => Ok(ComponentMap {
                    component,
                    palette_column: None,
                }),
                1 => Ok(ComponentMap {
                    component,
                    palette_column: Some(column),
                }),
                _ => Err(corrupt("bad cmap mapping type")),
            }
        })
        .collect()
}

fn parse_definitions(body: &[u8]) -> Result<Vec<ChannelDefinition>> {
    let count = usize::from(u16::from_be_bytes([
        *body
            .first()
            .ok_or_else(|| corrupt("short cdef").with_kind(crate::ErrorKind::Truncated))?,
        *body
            .get(1)
            .ok_or_else(|| corrupt("short cdef").with_kind(crate::ErrorKind::Truncated))?,
    ]));
    let rest = body
        .get(2..2 + count * 6)
        .ok_or_else(|| corrupt("short cdef").with_kind(crate::ErrorKind::Truncated))?;
    Ok(rest
        .as_chunks::<6>()
        .0
        .iter()
        .map(|c| ChannelDefinition {
            channel: usize::from(u16::from_be_bytes([c[0], c[1]])),
            kind: u16::from_be_bytes([c[2], c[3]]),
            association: u16::from_be_bytes([c[4], c[5]]),
        })
        .collect())
}

impl Jp2 {
    fn apply_box(&mut self, kind: [u8; 4], data: &[u8], in_header: bool) -> Result<()> {
        match &kind {
            b"pclr" if in_header || self.palette.is_none() => self.palette = Some(parse_palette(data)?),
            b"cmap" if in_header || self.map.is_empty() => self.map = parse_map(data)?,
            b"cdef" if in_header || self.definitions.is_empty() => self.definitions = parse_definitions(data)?,
            b"colr" if self.enumerated_colourspace.is_none() && data.len() >= 7 && data[0] == 1 => {
                self.enumerated_colourspace = Some(be(&data[3..7]));
            }
            b"colr" if self.icc_colour_space.is_none() && matches!(data.first(), Some(2 | 3)) => {
                let signature = data.get(3 + ICC_COLOUR_SPACE..3 + ICC_COLOUR_SPACE + 4);
                self.icc_colour_space = Some(signature.map_or([0; 4], |s| [s[0], s[1], s[2], s[3]]));
            }
            _ => {}
        }
        Ok(())
    }
}

/// The palette, component mapping and channel definition boxes of the JP2 header of `bytes` (nothing for a bare codestream).
pub(super) fn parse(bytes: &[u8]) -> Result<Jp2> {
    let mut jp2 = Jp2::default();
    if bytes.starts_with(&[0xFF, 0x4F]) {
        return Ok(jp2);
    }
    for (kind, body) in boxes(bytes)? {
        match &kind {
            b"jp2h" => {
                for (inner, data) in boxes(body)? {
                    jp2.apply_box(inner, data, true)?;
                }
            }
            // OpenJPEG accepts these boxes outside of the header box with a warning.
            b"pclr" | b"cmap" | b"cdef" => jp2.apply_box(kind, body, false)?,
            _ => {}
        }
    }
    if jp2.palette.is_some() == jp2.map.is_empty() {
        jp2.palette = None;
        jp2.map.clear();
    }
    Ok(jp2)
}

/// The channel order after the channel definitions, as `OpenJPEG` applies them: a colour channel associated with colour `k` moves to position `k - 1`.
/// `order` lists which decoded channel sits at each position.
pub(super) fn reorder_channels(definitions: &[ChannelDefinition], order: &mut [usize]) {
    let mut defs = definitions.to_vec();
    for i in 0..defs.len() {
        let (cn, association) = (defs[i].channel, defs[i].association);
        if cn >= order.len() || association == 0 || association == 65535 {
            continue;
        }
        let acn = usize::from(association) - 1;
        if acn >= order.len() || cn == acn {
            continue;
        }
        order.swap(cn, acn);
        for later in &mut defs[i + 1..] {
            if later.channel == cn {
                later.channel = acn;
            } else if later.channel == acn {
                later.channel = cn;
            }
        }
    }
}
