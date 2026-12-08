//! HEIF writers without an HEVC encoder: the picture is either a baseline JPEG stored as a `jpeg` item or the raw
//! samples as an uncompressed `unci` item (ISO/IEC 23001-17, lossless). Readers that know those item types (libheif,
//! this crate) show them.

use crate::{ColorType, Image, Result, Subsampling};

fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

fn full_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut versioned = vec![0, 0, 0, 0];
    versioned.extend_from_slice(body);
    boxed(kind, &versioned)
}

/// `ftyp`, `meta` and `mdat` of a file with one primary item whose payload and properties are given.
fn container(item_type: [u8; 4], brands: &[u8], payload: &[u8], properties: &[Vec<u8>]) -> Vec<u8> {
    const ITEM: u16 = 1;
    let meta = |data_offset: u32| {
        let mut meta = full_box(
            *b"hdlr",
            &[
                0, 0, 0, 0, b'p', b'i', b'c', b't', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        );
        meta.extend(full_box(*b"pitm", &ITEM.to_be_bytes()));

        let mut infe = vec![2, 0, 0, 0];
        infe.extend_from_slice(&ITEM.to_be_bytes());
        infe.extend_from_slice(&[0, 0]);
        infe.extend_from_slice(&item_type);
        infe.push(0);
        let mut iinf = 1u16.to_be_bytes().to_vec();
        iinf.extend(boxed(*b"infe", &infe));
        meta.extend(full_box(*b"iinf", &iinf));

        let mut iloc = vec![0x44, 0x00];
        iloc.extend_from_slice(&1u16.to_be_bytes());
        iloc.extend_from_slice(&ITEM.to_be_bytes());
        iloc.extend_from_slice(&[0, 0, 0, 1]);
        iloc.extend_from_slice(&data_offset.to_be_bytes());
        iloc.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        meta.extend(full_box(*b"iloc", &iloc));

        let ipco = boxed(*b"ipco", &properties.concat());
        let mut ipma = 1u32.to_be_bytes().to_vec();
        ipma.extend_from_slice(&ITEM.to_be_bytes());
        ipma.push(properties.len() as u8);
        ipma.extend(1..=properties.len() as u8);
        meta.extend(boxed(*b"iprp", &[ipco, full_box(*b"ipma", &ipma)].concat()));
        full_box(*b"meta", &meta)
    };
    let mut ftyp_body = brands.to_vec();
    ftyp_body.splice(4..4, [0, 0, 0, 0]);
    let ftyp = boxed(*b"ftyp", &ftyp_body);
    let offset = (ftyp.len() + meta(0).len() + 8) as u32;
    [ftyp, meta(offset), boxed(*b"mdat", payload)].concat()
}

fn ispe(width: u32, height: u32) -> Vec<u8> {
    let mut body = width.to_be_bytes().to_vec();
    body.extend_from_slice(&height.to_be_bytes());
    full_box(*b"ispe", &body)
}

pub(crate) fn encode(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    let jpeg = crate::codecs::jpeg::enc::encode(image, quality, subsampling)?;
    Ok(container(
        *b"jpeg",
        b"mif1mif1",
        &jpeg,
        &[ispe(image.width(), image.height())],
    ))
}

const MONO: u16 = 0;
const RED: u16 = 4;
const GREEN: u16 = 5;
const BLUE: u16 = 6;
const ALPHA: u16 = 7;

/// Lossless: gray, gray-alpha, RGB and RGBA at 8 bits (samples of 1-8 bits are scaled up) or 16 bits (9-16 bits).
pub(crate) fn encode_uncompressed(image: &Image) -> Vec<u8> {
    let types: &[u16] = match image.color() {
        ColorType::Gray => &[MONO],
        ColorType::GrayAlpha => &[MONO, ALPHA],
        ColorType::Rgb => &[RED, GREEN, BLUE],
        ColorType::Rgba => &[RED, GREEN, BLUE, ALPHA],
    };
    let depth: u8 = if image.bits() <= 8 { 8 } else { 16 };
    let target = (1u32 << depth) - 1;
    let max = u32::from(image.max_value()).max(1);
    let mut payload = Vec::with_capacity(image.samples_u16().len() * usize::from(depth / 8));
    for v in image.samples_u16() {
        let scaled = (u32::from(v) * target + max / 2) / max;
        if depth == 8 {
            payload.push(scaled as u8);
        } else {
            payload.extend_from_slice(&(scaled as u16).to_be_bytes());
        }
    }

    let mut cmpd = (types.len() as u32).to_be_bytes().to_vec();
    for t in types {
        cmpd.extend_from_slice(&t.to_be_bytes());
    }
    let mut unc_c = vec![0, 0, 0, 0];
    unc_c.extend_from_slice(&0u32.to_be_bytes());
    unc_c.extend_from_slice(&(types.len() as u32).to_be_bytes());
    for index in 0..types.len() as u16 {
        unc_c.extend_from_slice(&index.to_be_bytes());
        unc_c.extend_from_slice(&[depth - 1, 0, 0]);
    }
    unc_c.extend_from_slice(&[0, 1, 0, 0]);
    unc_c.extend_from_slice(&[0; 12]);
    unc_c.extend_from_slice(&[0; 8]);
    let properties = [
        ispe(image.width(), image.height()),
        boxed(*b"cmpd", &cmpd),
        boxed(*b"uncC", &unc_c),
    ];
    container(*b"unci", b"mif1mif1unif", &payload, &properties)
}
