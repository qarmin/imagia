//! Old-style JPEG in TIFF (compression 6), with an interchange stream or with tables and strips in separate tags.
#![cfg(all(feature = "tiff", feature = "jpeg"))]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Image, Subsampling};

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

fn tiff_with(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    let ifd_at = 8usize;
    let entries = 9u16;
    let after_ifd = ifd_at + 2 + 12 * usize::from(entries) + 4;
    let bits_at = after_ifd;
    let jpeg_at = bits_at + 6;
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&(ifd_at as u32).to_le_bytes());
    out.extend_from_slice(&entries.to_le_bytes());
    entry(&mut out, 256, 4, 1, width);
    entry(&mut out, 257, 4, 1, height);
    entry(&mut out, 258, 3, 3, bits_at as u32);
    entry(&mut out, 259, 3, 1, 6);
    entry(&mut out, 262, 3, 1, 6);
    entry(&mut out, 277, 3, 1, 3);
    entry(&mut out, 278, 4, 1, height);
    entry(&mut out, 513, 4, 1, jpeg_at as u32);
    entry(&mut out, 514, 4, 1, jpeg.len() as u32);
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    out.extend_from_slice(jpeg);
    out
}

/// `info`, which reads no more than the header of the JPEG stream, against the decoded picture.
fn assert_info_matches(tiff: &[u8]) {
    let (info, image) = (imagia::info(tiff).unwrap(), imagia::decode(tiff).unwrap());
    assert_eq!(
        (info.width, info.height, info.bits, info.channels),
        (image.width(), image.height(), image.bits(), image.channels())
    );
}

#[test]
fn interchange_stream_is_decoded_like_the_jpeg() {
    let data: Vec<u8> = (0..16 * 16 * 3).map(|i| ((i * 7) ^ (i / 5)) as u8).collect();
    let image = Image::from_u8(16, 16, ColorType::Rgb, data).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let tiff = tiff_with(&jpeg, 16, 16);
    assert_eq!(imagia::decode(&tiff).unwrap(), imagia::decode(&jpeg).unwrap());
    let gray_jpeg = Encode::Jpeg {
        quality: 90,
        subsampling: Subsampling::S444,
    };
    let gray = tiff_with(&image.to_gray8().encode(gray_jpeg).unwrap(), 16, 16);
    for file in [&tiff, &gray] {
        assert_info_matches(file);
    }
    let wrong_size = tiff_with(&jpeg, 20, 16);
    imagia::decode(&wrong_size).unwrap_err();
    let mut without = tiff;
    without[8 + 2 + 12 * 7..][..2].copy_from_slice(&999u16.to_le_bytes());
    imagia::decode(&without).unwrap_err();
}

/// Quantization tables, DC and AC Huffman tables (each without its id byte) and the entropy-coded scan of a baseline
/// JPEG with one segment per table.
fn jpeg_parts(jpeg: &[u8]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>, Vec<Vec<u8>>, Vec<u8>) {
    let (mut q, mut dc, mut ac) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = 2;
    loop {
        let marker = jpeg[at + 1];
        let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let body = &jpeg[at + 4..at + 2 + len];
        match marker {
            0xDB => {
                for table in body.as_chunks::<65>().0 {
                    q.push(table[1..].to_vec());
                }
            }
            0xC4 => {
                let mut rest = body;
                while !rest.is_empty() {
                    let count: usize = rest[1..17].iter().map(|&c| usize::from(c)).sum();
                    let table = rest[1..17 + count].to_vec();
                    if rest[0] >> 4 == 0 {
                        dc.push(table);
                    } else {
                        ac.push(table);
                    }
                    rest = &rest[17 + count..];
                }
            }
            0xDA => {
                let scan = &jpeg[at + 2 + len..jpeg.len() - 2];
                return (q, dc, ac, scan.to_vec());
            }
            _ => {}
        }
        at += 2 + len;
    }
}

/// Old-style JPEG TIFF without an interchange stream: one strip holding the scan, tables behind their own tags.
fn tiff_with_tables(jpeg: &[u8], width: u32, height: u32, reference: Option<[u32; 6]>) -> Vec<u8> {
    let (q, dc, ac, scan) = jpeg_parts(jpeg);
    let pick = |tables: &Vec<Vec<u8>>| [0, 1, 1].map(|i| tables[i.min(tables.len() - 1)].clone());
    let entries = 15 + u16::from(reference.is_some());
    let mut data = Vec::new();
    let data_at = 8 + 2 + 12 * u32::from(entries) + 4;
    let mut put = |bytes: &[u8]| {
        let at = data_at + data.len() as u32;
        data.extend_from_slice(bytes);
        at
    };
    let bits = put(&[8, 0, 8, 0, 8, 0]);
    let mut offsets_of = |tables: [Vec<u8>; 3]| {
        let offsets: Vec<u32> = tables.iter().map(|t| put(t)).collect();
        put(&offsets.iter().flat_map(|o| o.to_le_bytes()).collect::<Vec<u8>>())
    };
    let (q_at, dc_at, ac_at) = (offsets_of(pick(&q)), offsets_of(pick(&dc)), offsets_of(pick(&ac)));
    let reference_at = reference.map(|r| {
        put(&r
            .iter()
            .flat_map(|v| [v.to_le_bytes(), 1u32.to_le_bytes()].concat())
            .collect::<Vec<u8>>())
    });
    let scan_at = put(&scan);
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&entries.to_le_bytes());
    entry(&mut out, 256, 4, 1, width);
    entry(&mut out, 257, 4, 1, height);
    entry(&mut out, 258, 3, 3, bits);
    entry(&mut out, 259, 3, 1, 6);
    entry(&mut out, 262, 3, 1, 6);
    entry(&mut out, 273, 4, 1, scan_at);
    entry(&mut out, 277, 3, 1, 3);
    entry(&mut out, 278, 4, 1, height);
    entry(&mut out, 279, 4, 1, scan.len() as u32);
    entry(&mut out, 512, 3, 1, 1);
    entry(&mut out, 519, 4, 3, q_at);
    entry(&mut out, 520, 4, 3, dc_at);
    entry(&mut out, 521, 4, 3, ac_at);
    entry(&mut out, 530, 3, 2, 2 | 2 << 16);
    entry(&mut out, 531, 3, 1, 1);
    if let Some(at) = reference_at {
        entry(&mut out, 532, 5, 6, at);
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&data);
    out
}

#[test]
fn tables_and_strip_without_interchange_stream_decode_like_the_jpeg() {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| ((i * 7) ^ (i / 5)) as u8).collect();
    let image = Image::from_u8(40, 24, ColorType::Rgb, data).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S420,
        })
        .unwrap();
    let expected = imagia::decode(&jpeg).unwrap();
    assert_eq!(
        imagia::decode(&tiff_with_tables(&jpeg, 40, 24, None)).unwrap(),
        expected
    );
    assert_info_matches(&tiff_with_tables(&jpeg, 40, 24, None));
    let full_range = tiff_with_tables(&jpeg, 40, 24, Some([0, 255, 128, 255, 128, 255]));
    assert_eq!(imagia::decode(&full_range).unwrap(), expected);
    let studio = imagia::decode(&tiff_with_tables(&jpeg, 40, 24, Some([16, 235, 128, 240, 128, 240]))).unwrap();
    let (a, b) = (studio.as_u8().unwrap(), expected.as_u8().unwrap());
    let stretched = a.iter().zip(b).filter(|&(&s, &e)| e < 16 && s == 0).count();
    assert!(stretched > 0 && a != b, "studio range must expand the decoded values");
}
