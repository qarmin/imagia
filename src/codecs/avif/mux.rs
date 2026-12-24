//! AVIF container writer: a colour item and an optional alpha item (`auxl`), each one AV1 payload in `mdat`, or each a
//! `grid` of such payloads.

use alloc::borrow::Cow;

use crate::codecs::heif::write::{boxed, full_box, ispe};

/// The colour picture, a grid or one AV1 item, is always the first item and its alpha the second one.
const COLOR_ITEM: u16 = 1;
const ALPHA_ITEM: u16 = 2;
const AV1: [u8; 4] = *b"av01";
const GRID: [u8; 4] = *b"grid";
const ALPHA_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";
const ESSENTIAL: u8 = 0x80;
const PRIMARIES_BT709: u16 = 1;
const TRANSFER_SRGB: u16 = 13;
const MATRIX_BT601: u16 = 6;
const FULL_RANGE: u8 = 0x80;
const BOX_HEADER: usize = 8;
const GRID_32_BIT_SIZE: u8 = 1;

pub(super) struct Av1Stream {
    pub payload: Vec<u8>,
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

fn colr() -> Vec<u8> {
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

fn meta(items: &[Item], references: &[u8], properties: &[u8], data_start: u32) -> Vec<u8> {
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
    let mut offset = data_start;
    for (id, item) in (COLOR_ITEM..).zip(items) {
        iinf.extend(infe(id, item.kind, item.hidden));
        iloc.extend_from_slice(&id.to_be_bytes());
        iloc.extend_from_slice(&[0, 0, 0, 1]);
        iloc.extend_from_slice(&offset.to_be_bytes());
        iloc.extend_from_slice(&(item.data.len() as u32).to_be_bytes());
        offset = offset.wrapping_add(item.data.len() as u32);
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

/// `None` when the file would not fit the 32-bit offsets and 16-bit item numbers.
pub(super) fn write(picture: &Picture) -> Option<Vec<u8>> {
    let (color, alpha) = (picture.color.first()?, picture.alpha.first());
    let rows = (picture.color.len() as u32).div_ceil(picture.columns);
    let is_grid = picture.color.len() > 1;
    let whole = (picture.cell.0 * picture.columns, picture.cell.1 * rows);

    const COLOR_AV1C: u8 = 3 | ESSENTIAL;
    const ALPHA_AV1C: u8 = 6 | ESSENTIAL;
    const AUXC: u8 = 7 | ESSENTIAL;
    let mut properties = vec![
        ispe(picture.cell.0, picture.cell.1),
        pixi(picture.color_channels, picture.bits),
        boxed(*b"av1C", &color.config),
        colr(),
    ];
    if let Some(alpha) = alpha {
        properties.push(pixi(1, picture.bits));
        properties.push(boxed(*b"av1C", &alpha.config));
        properties.push(full_box(*b"auxC", ALPHA_URN));
    }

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
            grid(true, vec![whole_size, 5, AUXC]);
        }
    }
    let color_properties = vec![1, 2, COLOR_AV1C, 4];
    let alpha_properties = vec![1, 5, ALPHA_AV1C, AUXC];
    for (owner, streams, properties) in [
        (COLOR_ITEM, picture.color, color_properties),
        (ALPHA_ITEM, picture.alpha, alpha_properties),
    ] {
        let first = u16::try_from(items.len() + 1).ok()?;
        items.extend(streams.iter().map(|stream| Item {
            kind: AV1,
            hidden: is_grid || owner == ALPHA_ITEM,
            data: stream.payload.as_slice().into(),
            properties: properties.clone(),
        }));
        let last = u16::try_from(items.len()).ok()?;
        if is_grid && !streams.is_empty() {
            references.extend(reference(*b"dimg", owner, &(first..=last).collect::<Vec<_>>()));
        }
    }
    if alpha.is_some() {
        references.extend(reference(*b"auxl", ALPHA_ITEM, &[COLOR_ITEM]));
        if picture.premultiplied {
            references.extend(reference(*b"prem", COLOR_ITEM, &[ALPHA_ITEM]));
        }
    }

    let ftyp = ftyp();
    let properties = properties.concat();
    let data_start = ftyp.len() + meta(&items, &references, &properties, 0).len() + BOX_HEADER;
    let data_len: usize = items.iter().map(|item| item.data.len()).sum();
    u32::try_from(data_start as u64 + data_len as u64).ok()?;
    let meta = meta(&items, &references, &properties, data_start as u32);
    let mut mdat = Vec::with_capacity(data_len);
    for item in &items {
        mdat.extend_from_slice(&item.data);
    }
    Some([ftyp, meta, boxed(*b"mdat", &mdat)].concat())
}
