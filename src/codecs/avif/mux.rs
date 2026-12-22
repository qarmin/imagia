//! AVIF container writer: a colour item and an optional alpha item (`auxl`), each one AV1 payload in `mdat`.

use crate::codecs::heif::write::{boxed, full_box, ispe};

const COLOR_ITEM: u16 = 1;
const ALPHA_ITEM: u16 = 2;
const ALPHA_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";
const ESSENTIAL: u8 = 0x80;
const PRIMARIES_BT709: u16 = 1;
const TRANSFER_SRGB: u16 = 13;
const MATRIX_BT601: u16 = 6;
const FULL_RANGE: u8 = 0x80;

pub(super) struct Av1Item<'a> {
    pub av1c: &'a [u8],
    pub payload: &'a [u8],
    pub bits: u8,
    pub channels: u8,
}

fn pixi(item: &Av1Item) -> Vec<u8> {
    let mut body = vec![item.channels];
    body.extend(core::iter::repeat_n(item.bits, usize::from(item.channels)));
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

fn infe(id: u16, hidden: bool) -> Vec<u8> {
    let mut body = vec![2, 0, 0, u8::from(hidden)];
    body.extend_from_slice(&id.to_be_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(b"av01\0");
    boxed(*b"infe", &body)
}

fn ftyp() -> Vec<u8> {
    boxed(*b"ftyp", b"avif\0\0\0\0avifmif1miaf")
}

fn meta(width: u32, height: u32, color: &Av1Item, alpha: Option<&Av1Item>, offsets: [u32; 2]) -> Vec<u8> {
    let mut meta = full_box(
        *b"hdlr",
        &[
            0, 0, 0, 0, b'p', b'i', b'c', b't', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
    );
    meta.extend(full_box(*b"pitm", &COLOR_ITEM.to_be_bytes()));

    let item_count: u16 = if alpha.is_some() { 2 } else { 1 };
    let mut iinf = item_count.to_be_bytes().to_vec();
    iinf.extend(infe(COLOR_ITEM, false));
    if alpha.is_some() {
        iinf.extend(infe(ALPHA_ITEM, true));
    }
    meta.extend(full_box(*b"iinf", &iinf));

    let mut iloc = vec![0x44, 0x00];
    iloc.extend_from_slice(&item_count.to_be_bytes());
    let mut extents = vec![(COLOR_ITEM, offsets[0], color.payload.len())];
    if let Some(alpha) = alpha {
        extents.push((ALPHA_ITEM, offsets[1], alpha.payload.len()));
    }
    for (id, offset, len) in extents {
        iloc.extend_from_slice(&id.to_be_bytes());
        iloc.extend_from_slice(&[0, 0, 0, 1]);
        iloc.extend_from_slice(&offset.to_be_bytes());
        iloc.extend_from_slice(&(len as u32).to_be_bytes());
    }
    meta.extend(full_box(*b"iloc", &iloc));

    if alpha.is_some() {
        let mut auxl = ALPHA_ITEM.to_be_bytes().to_vec();
        auxl.extend_from_slice(&1u16.to_be_bytes());
        auxl.extend_from_slice(&COLOR_ITEM.to_be_bytes());
        meta.extend(full_box(*b"iref", &boxed(*b"auxl", &auxl)));
    }

    // properties: 1 ispe, 2 pixi, 3 av1C, 4 colr; alpha: 5 pixi, 6 av1C, 7 auxC
    let mut properties = vec![ispe(width, height), pixi(color), boxed(*b"av1C", color.av1c), colr()];
    let mut ipma_items = vec![(COLOR_ITEM, vec![1, 2, 3 | ESSENTIAL, 4])];
    if let Some(alpha) = alpha {
        properties.push(pixi(alpha));
        properties.push(boxed(*b"av1C", alpha.av1c));
        properties.push(full_box(*b"auxC", ALPHA_URN));
        ipma_items.push((ALPHA_ITEM, vec![1, 5, 6 | ESSENTIAL, 7 | ESSENTIAL]));
    }
    let mut ipma = (ipma_items.len() as u32).to_be_bytes().to_vec();
    for (id, associations) in ipma_items {
        ipma.extend_from_slice(&id.to_be_bytes());
        ipma.push(associations.len() as u8);
        ipma.extend(associations);
    }
    let ipco = boxed(*b"ipco", &properties.concat());
    meta.extend(boxed(*b"iprp", &[ipco, full_box(*b"ipma", &ipma)].concat()));
    full_box(*b"meta", &meta)
}

pub(super) fn write(width: u32, height: u32, color: &Av1Item, alpha: Option<&Av1Item>) -> Vec<u8> {
    let ftyp = ftyp();
    let data_start = (ftyp.len() + meta(width, height, color, alpha, [0, 0]).len() + 8) as u32;
    let alpha_start = data_start + color.payload.len() as u32;
    let meta = meta(width, height, color, alpha, [data_start, alpha_start]);
    let mut mdat = color.payload.to_vec();
    if let Some(alpha) = alpha {
        mdat.extend_from_slice(alpha.payload);
    }
    [ftyp, meta, boxed(*b"mdat", &mdat)].concat()
}
