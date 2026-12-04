//! HEIF writer: the picture is a baseline JPEG stored as a `jpeg` item (ISO/IEC 23008-12 allows any registered item
//! type); every HEIF reader that handles JPEG items (libheif, this crate) shows it. There is no HEVC encoder.

use crate::{Image, Result, Subsampling};

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn full_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut versioned = vec![0, 0, 0, 0];
    versioned.extend_from_slice(body);
    boxed(kind, &versioned)
}

fn meta(jpeg_len: u32, width: u32, height: u32, data_offset: u32) -> Vec<u8> {
    const ITEM: u16 = 1;
    let mut meta = full_box(b"pitm", &ITEM.to_be_bytes());

    let mut infe = vec![2, 0, 0, 0];
    infe.extend_from_slice(&ITEM.to_be_bytes());
    infe.extend_from_slice(&[0, 0]);
    infe.extend_from_slice(b"jpeg\0");
    let mut iinf = 1u16.to_be_bytes().to_vec();
    iinf.extend(boxed(b"infe", &infe));
    meta.extend(full_box(b"iinf", &iinf));

    let mut iloc = vec![0x44, 0x00];
    iloc.extend_from_slice(&1u16.to_be_bytes());
    iloc.extend_from_slice(&ITEM.to_be_bytes());
    iloc.extend_from_slice(&[0, 0, 0, 1]);
    iloc.extend_from_slice(&data_offset.to_be_bytes());
    iloc.extend_from_slice(&jpeg_len.to_be_bytes());
    meta.extend(full_box(b"iloc", &iloc));

    let mut ispe = width.to_be_bytes().to_vec();
    ispe.extend_from_slice(&height.to_be_bytes());
    let ipco = boxed(b"ipco", &full_box(b"ispe", &ispe));
    let mut ipma = 1u32.to_be_bytes().to_vec();
    ipma.extend_from_slice(&ITEM.to_be_bytes());
    ipma.extend_from_slice(&[1, 1]);
    meta.extend(boxed(b"iprp", &[ipco, full_box(b"ipma", &ipma)].concat()));
    full_box(b"meta", &meta)
}

pub(crate) fn encode(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    let jpeg = crate::codecs::jpeg::enc::encode(image, quality, subsampling)?;
    let ftyp = boxed(b"ftyp", b"mif1\0\0\0\0mif1");
    let meta_len = meta(0, 0, 0, 0).len();
    let offset = (ftyp.len() + meta_len + 8) as u32;
    let meta = meta(jpeg.len() as u32, image.width(), image.height(), offset);
    Ok([ftyp, meta, boxed(b"mdat", &jpeg)].concat())
}
