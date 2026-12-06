//! Planar YCbCr with chroma subsampling and JPEG-compressed planes (compression 7, one gray JPEG per plane strip), written by hand; not compiled yet.
#![cfg(all(feature = "tiff", feature = "jpeg"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn entry(tag: u16, kind: u16, count: u32, value: u32) -> [u8; 12] {
    let mut e = [0u8; 12];
    e[..2].copy_from_slice(&tag.to_le_bytes());
    e[2..4].copy_from_slice(&kind.to_le_bytes());
    e[4..8].copy_from_slice(&count.to_le_bytes());
    e[8..12].copy_from_slice(&value.to_le_bytes());
    e
}

fn short(tag: u16, value: u16) -> [u8; 12] {
    entry(tag, 3, 1, u32::from(value))
}

fn shorts2(tag: u16, a: u16, b: u16) -> [u8; 12] {
    entry(tag, 3, 2, u32::from(a) | u32::from(b) << 16)
}

fn planar_file(
    width: u32,
    height: u32,
    rows_per_strip: u32,
    sub: (u16, u16),
    compression: u16,
    planes: [&[u8]; 3],
) -> Vec<u8> {
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    let mut starts = Vec::new();
    for p in planes {
        starts.push(out.len() as u32);
        out.extend_from_slice(p);
    }
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let ifd_at = out.len();
    out[4..8].copy_from_slice(&(ifd_at as u32).to_le_bytes());
    let entry_count = 12u32;
    let arrays_at = ifd_at as u32 + 2 + entry_count * 12 + 4;
    let counts: Vec<u32> = planes.iter().map(|p| p.len() as u32).collect();
    let mut entries = vec![
        entry(256, 4, 1, width),
        entry(257, 4, 1, height),
        entry(258, 3, 3, arrays_at),
        short(259, compression),
        short(262, 6),
        entry(273, 4, 3, arrays_at + 6),
        short(277, 3),
        entry(278, 4, 1, rows_per_strip),
        entry(279, 4, 3, arrays_at + 18),
        short(284, 2),
        shorts2(530, sub.0, sub.1),
        short(296, 1),
    ];
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for e in &entries {
        out.extend_from_slice(e);
    }
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    for s in &starts {
        out.extend_from_slice(&s.to_le_bytes());
    }
    for c in &counts {
        out.extend_from_slice(&c.to_le_bytes());
    }
    out
}

fn gray(w: u32, h: u32, seed: u32) -> Vec<u8> {
    (0..w * h)
        .map(|i| ((i * 37 + seed * 11 + (i / w) * 5) % 251) as u8)
        .collect()
}

fn jpeg_of(w: u32, h: u32, pixels: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let image = Image::from_u8(w, h, ColorType::Gray, pixels.to_vec()).unwrap();
    let jpeg = image.encode(Encode::JPEG_DEFAULT).unwrap();
    let decoded = Decode::new(&jpeg).run().unwrap().as_u8().unwrap().to_vec();
    (jpeg, decoded)
}

#[test]
fn planar_jpeg_planes_decode_like_the_same_planes_uncompressed() {
    for (w, h, sub) in [
        (16u32, 16u32, (2u16, 2u16)),
        (16, 8, (2, 1)),
        (8, 8, (1, 1)),
        (18, 10, (2, 2)),
    ] {
        let (cw, ch) = (w.div_ceil(u32::from(sub.0)), h.div_ceil(u32::from(sub.1)));
        let (yj, yd) = jpeg_of(w, h, &gray(w, h, 1));
        let (bj, bd) = jpeg_of(cw, ch, &gray(cw, ch, 2));
        let (rj, rd) = jpeg_of(cw, ch, &gray(cw, ch, 3));
        let compressed = Decode::new(&planar_file(w, h, h, sub, 7, [&yj, &bj, &rj]))
            .run()
            .unwrap();
        let reference = Decode::new(&planar_file(w, h, h, sub, 1, [&yd, &bd, &rd]))
            .run()
            .unwrap();
        assert_eq!(compressed, reference, "{w}x{h} sampling {sub:?}");
    }
}

#[test]
fn planar_jpeg_with_mismatching_plane_size_is_an_error() {
    let (yj, _) = jpeg_of(16, 16, &gray(16, 16, 1));
    let (cj, _) = jpeg_of(16, 16, &gray(16, 16, 2));
    Decode::new(&planar_file(16, 16, 16, (2, 2), 7, [&yj, &cj, &cj]))
        .run()
        .unwrap_err();
}
