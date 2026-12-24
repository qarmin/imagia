//! AVIF container writer: a colour item and an optional alpha item (`auxl`), each one AV1 payload in `mdat`, or each a
//! `grid` of such payloads.

use alloc::borrow::Cow;

use crate::codecs::heif::write::{boxed, full_box, ispe};

/// The colour picture, a grid or one AV1 item, is always the first item and its alpha the second one.
const COLOR_ITEM: u16 = 1;
const ALPHA_ITEM: u16 = 2;
pub(super) const AV1: [u8; 4] = *b"av01";
const GRID: [u8; 4] = *b"grid";
pub(super) const ALPHA_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";
const ESSENTIAL: u8 = 0x80;
const COLOR_PROPERTIES: &[u8] = &[1, 2, 3 | ESSENTIAL, 4];
const ALPHA_PROPERTIES: &[u8] = &[1, 5, 6 | ESSENTIAL, 7 | ESSENTIAL];
const PRIMARIES_BT709: u16 = 1;
const TRANSFER_SRGB: u16 = 13;
const MATRIX_BT601: u16 = 6;
const FULL_RANGE: u8 = 0x80;
pub(super) const BOX_HEADER: usize = 8;
const GRID_32_BIT_SIZE: u8 = 1;

pub(super) struct Av1Stream {
    pub payload: Vec<u8>,
    /// Body of the `av1C` box.
    pub config: Vec<u8>,
}

pub(super) struct Av1Sample {
    pub payload: Vec<u8>,
    pub key: bool,
}

/// The coded frames of an animation, one sample each.
pub(super) struct Av1Track {
    pub samples: Vec<Av1Sample>,
    /// Body of the `av1C` box.
    pub config: Vec<u8>,
}

pub(super) struct Picture<'a> {
    /// Size of one stream.
    pub cell: (u32, u32),
    /// Cells of the grid row by row, or the single picture.
    pub color: &'a [Av1Stream],
    /// As many streams as `color`, or none.
    pub alpha: &'a [Av1Stream],
    pub columns: u32,
    pub bits: u8,
    pub color_channels: u8,
    pub premultiplied: bool,
}

pub(super) struct Animation<'a> {
    pub size: (u32, u32),
    pub color: &'a Av1Track,
    /// As many samples as `color`.
    pub alpha: Option<&'a Av1Track>,
    /// One per sample.
    pub durations_ms: &'a [u32],
    /// How often the animation is shown, 0 for ever.
    pub plays: u16,
    pub bits: u8,
    pub color_channels: u8,
    pub premultiplied: bool,
}

struct Item<'a> {
    kind: [u8; 4],
    hidden: bool,
    data: Cow<'a, [u8]>,
    /// One-based indices into `ipco`.
    properties: Vec<u8>,
}

fn pixi(channels: u8, bits: u8) -> Vec<u8> {
    let mut body = vec![channels];
    body.extend(core::iter::repeat_n(bits, usize::from(channels)));
    full_box(*b"pixi", &body)
}

pub(super) fn colr() -> Vec<u8> {
    let mut body = b"nclx".to_vec();
    for value in [PRIMARIES_BT709, TRANSFER_SRGB, MATRIX_BT601] {
        body.extend_from_slice(&value.to_be_bytes());
    }
    body.push(FULL_RANGE);
    boxed(*b"colr", &body)
}

fn infe(id: u16, kind: [u8; 4], hidden: bool) -> Vec<u8> {
    let mut body = vec![2, 0, 0, u8::from(hidden)];
    body.extend_from_slice(&id.to_be_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&kind);
    body.push(0);
    boxed(*b"infe", &body)
}

fn reference(kind: [u8; 4], from: u16, to: &[u16]) -> Vec<u8> {
    let mut body = [from, to.len() as u16].map(u16::to_be_bytes).concat();
    body.extend(to.iter().flat_map(|id| id.to_be_bytes()));
    boxed(kind, &body)
}

/// `ImageGrid` of ISO/IEC 23008-12, 6.6.2.3.
fn grid_payload(rows: u32, columns: u32, (width, height): (u32, u32)) -> Vec<u8> {
    let mut out = vec![0, 0, (rows - 1) as u8, (columns - 1) as u8];
    if let (Ok(width), Ok(height)) = (u16::try_from(width), u16::try_from(height)) {
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
    } else {
        out[1] = GRID_32_BIT_SIZE;
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
    }
    out
}

fn ftyp() -> Vec<u8> {
    boxed(*b"ftyp", b"avif\0\0\0\0avifmif1miaf")
}

/// `offsets` are the places of the items in the file.
fn meta(items: &[Item], offsets: &[u32], references: &[u8], properties: &[u8]) -> Vec<u8> {
    let mut meta = full_box(
        *b"hdlr",
        &[
            0, 0, 0, 0, b'p', b'i', b'c', b't', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
    );
    meta.extend(full_box(*b"pitm", &COLOR_ITEM.to_be_bytes()));

    let mut iinf = (items.len() as u16).to_be_bytes().to_vec();
    let mut iloc = vec![0x44, 0x00];
    iloc.extend_from_slice(&(items.len() as u16).to_be_bytes());
    let mut ipma = (items.len() as u32).to_be_bytes().to_vec();
    for ((id, item), offset) in (COLOR_ITEM..).zip(items).zip(offsets) {
        iinf.extend(infe(id, item.kind, item.hidden));
        iloc.extend_from_slice(&id.to_be_bytes());
        iloc.extend_from_slice(&[0, 0, 0, 1]);
        iloc.extend_from_slice(&offset.to_be_bytes());
        iloc.extend_from_slice(&(item.data.len() as u32).to_be_bytes());
        ipma.extend_from_slice(&id.to_be_bytes());
        ipma.push(item.properties.len() as u8);
        ipma.extend_from_slice(&item.properties);
    }
    meta.extend(full_box(*b"iinf", &iinf));
    meta.extend(full_box(*b"iloc", &iloc));
    if !references.is_empty() {
        meta.extend(full_box(*b"iref", references));
    }
    let ipco = boxed(*b"ipco", properties);
    meta.extend(boxed(*b"iprp", &[ipco, full_box(*b"ipma", &ipma)].concat()));
    full_box(*b"meta", &meta)
}

/// The `ipco` boxes of coded pictures; `COLOR_PROPERTIES` and `ALPHA_PROPERTIES` index them.
fn item_properties(size: (u32, u32), channels: u8, bits: u8, color: &[u8], alpha: Option<&[u8]>) -> Vec<Vec<u8>> {
    let mut properties = vec![
        ispe(size.0, size.1),
        pixi(channels, bits),
        boxed(*b"av1C", color),
        colr(),
    ];
    if let Some(alpha) = alpha {
        properties.push(pixi(1, bits));
        properties.push(boxed(*b"av1C", alpha));
        properties.push(full_box(*b"auxC", ALPHA_URN));
    }
    properties
}

fn alpha_references(premultiplied: bool) -> Vec<u8> {
    let mut references = reference(*b"auxl", ALPHA_ITEM, &[COLOR_ITEM]);
    if premultiplied {
        references.extend(reference(*b"prem", COLOR_ITEM, &[ALPHA_ITEM]));
    }
    references
}

/// The `meta` box of an animation: its first frame as a still picture, for readers that show no animation. The offsets are those of the first colour and the first alpha sample.
pub(super) fn first_frame_meta(animation: &Animation, offsets: [u32; 2]) -> Vec<u8> {
    let first = |track: &Av1Track| {
        track
            .samples
            .first()
            .map_or(Vec::new(), |sample| sample.payload.clone())
    };
    let mut items = vec![Item {
        kind: AV1,
        hidden: false,
        data: first(animation.color).into(),
        properties: COLOR_PROPERTIES.to_vec(),
    }];
    let references = if let Some(alpha) = animation.alpha {
        items.push(Item {
            kind: AV1,
            hidden: true,
            data: first(alpha).into(),
            properties: ALPHA_PROPERTIES.to_vec(),
        });
        alpha_references(animation.premultiplied)
    } else {
        Vec::new()
    };
    let properties = item_properties(
        animation.size,
        animation.color_channels,
        animation.bits,
        &animation.color.config,
        animation.alpha.map(|alpha| alpha.config.as_slice()),
    );
    meta(&items, &offsets, &references, &properties.concat())
}

/// `None` when the file would not fit the 32-bit offsets and 16-bit item numbers.
pub(super) fn write(picture: &Picture) -> Option<Vec<u8>> {
    let (color, alpha) = (picture.color.first()?, picture.alpha.first());
    let rows = (picture.color.len() as u32).div_ceil(picture.columns);
    let is_grid = picture.color.len() > 1;
    let whole = (picture.cell.0 * picture.columns, picture.cell.1 * rows);

    let mut properties = item_properties(
        picture.cell,
        picture.color_channels,
        picture.bits,
        &color.config,
        alpha.map(|alpha| alpha.config.as_slice()),
    );

    let mut items = Vec::new();
    let mut references = Vec::new();
    if is_grid {
        properties.push(ispe(whole.0, whole.1));
        let whole_size = properties.len() as u8;
        let mut grid = |hidden, properties| {
            items.push(Item {
                kind: GRID,
                hidden,
                data: grid_payload(rows, picture.columns, whole).into(),
                properties,
            });
        };
        grid(false, vec![whole_size, 2, 4]);
        if alpha.is_some() {
            grid(true, vec![whole_size, 5, 7 | ESSENTIAL]);
        }
    }
    for (owner, streams, properties) in [
        (COLOR_ITEM, picture.color, COLOR_PROPERTIES),
        (ALPHA_ITEM, picture.alpha, ALPHA_PROPERTIES),
    ] {
        let first = u16::try_from(items.len() + 1).ok()?;
        items.extend(streams.iter().map(|stream| Item {
            kind: AV1,
            hidden: is_grid || owner == ALPHA_ITEM,
            data: stream.payload.as_slice().into(),
            properties: properties.to_vec(),
        }));
        let last = u16::try_from(items.len()).ok()?;
        if is_grid && !streams.is_empty() {
            references.extend(reference(*b"dimg", owner, &(first..=last).collect::<Vec<_>>()));
        }
    }
    if alpha.is_some() {
        references.extend(alpha_references(picture.premultiplied));
    }

    let ftyp = ftyp();
    let properties = properties.concat();
    let mut offsets = vec![0; items.len()];
    let data_start = ftyp.len() + meta(&items, &offsets, &references, &properties).len() + BOX_HEADER;
    let data_len: usize = items.iter().map(|item| item.data.len()).sum();
    u32::try_from(data_start as u64 + data_len as u64).ok()?;
    let mut mdat = Vec::with_capacity(data_len);
    for (item, offset) in items.iter().zip(&mut offsets) {
        *offset = (data_start + mdat.len()) as u32;
        mdat.extend_from_slice(&item.data);
    }
    let meta = meta(&items, &offsets, &references, &properties);
    Some([ftyp, meta, boxed(*b"mdat", &mdat)].concat())
}
