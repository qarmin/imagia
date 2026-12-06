//! Planar YCbCr with chroma subsampling (PlanarConfiguration 2, uncompressed), written by hand.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode};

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

fn planar_file(width: u32, height: u32, rows_per_strip: u32, sub: (u16, u16), planes: [&[u8]; 3]) -> Vec<u8> {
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
        short(259, 1),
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

#[test]
fn neutral_chroma_gives_gray() {
    let luma = [10, 20, 30, 40, 50, 60, 70, 80];
    let img = Decode::new(&planar_file(4, 2, 2, (2, 2), [&luma, &[128, 128], &[128, 128]]))
        .run()
        .unwrap();
    assert_eq!(img.color(), ColorType::Rgb);
    let expected: Vec<u8> = luma.iter().flat_map(|&y| [y, y, y]).collect();
    assert_eq!(img.as_u8().unwrap(), &expected[..]);
}

#[test]
fn chroma_is_shared_by_each_block() {
    let luma = [100; 8];
    let img = Decode::new(&planar_file(4, 2, 2, (2, 2), [&luma, &[128, 128], &[255, 128]]))
        .run()
        .unwrap();
    let px = img.as_u8().unwrap();
    for y in 0..2 {
        for x in 0..4 {
            let at = (y * 4 + x) * 3;
            if x < 2 {
                assert!(px[at] > 100, "red of a block with Cr 255 at {x},{y}");
            } else {
                assert_eq!(&px[at..at + 3], &[100, 100, 100]);
            }
        }
    }
    assert_eq!(&px[..3], &px[3..6]);
    assert_eq!(&px[..3], &px[12..15]);
}

#[test]
fn horizontal_only_subsampling_is_expanded() {
    let luma = [10, 20, 30, 40];
    let img = Decode::new(&planar_file(4, 1, 1, (2, 1), [&luma, &[128, 128], &[128, 128]]))
        .run()
        .unwrap();
    assert_eq!(
        img.as_u8().unwrap(),
        &[10, 10, 10, 20, 20, 20, 30, 30, 30, 40, 40, 40][..]
    );
}

fn multi_strip_file(width: u32, height: u32, rows_per_strip: u32, sub: (u16, u16), strips: [&[&[u8]]; 3]) -> Vec<u8> {
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    let mut starts = Vec::new();
    let mut counts = Vec::new();
    for plane in strips {
        for s in plane {
            starts.push(out.len() as u32);
            counts.push(s.len() as u32);
            out.extend_from_slice(s);
        }
    }
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let n = starts.len() as u32;
    let ifd_at = out.len();
    out[4..8].copy_from_slice(&(ifd_at as u32).to_le_bytes());
    let entry_count = 12u32;
    let arrays_at = ifd_at as u32 + 2 + entry_count * 12 + 4;
    let mut entries = vec![
        entry(256, 4, 1, width),
        entry(257, 4, 1, height),
        entry(258, 3, 3, arrays_at),
        short(259, 1),
        short(262, 6),
        entry(273, 4, n, arrays_at + 6),
        short(277, 3),
        entry(278, 4, 1, rows_per_strip),
        entry(279, 4, n, arrays_at + 6 + 4 * n),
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
    for s in starts.iter().chain(&counts) {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[test]
fn several_strips_per_plane_are_placed_by_row() {
    let luma: [&[u8]; 2] = [
        &[10, 20, 30, 40, 50, 60, 70, 80],
        &[90, 100, 110, 120, 130, 140, 150, 160],
    ];
    let neutral: [&[u8]; 2] = [&[128, 128], &[128, 128]];
    let file = multi_strip_file(4, 4, 2, (2, 2), [&luma, &neutral, &neutral]);
    let img = Decode::new(&file).run().unwrap();
    let expected: Vec<u8> = luma.iter().flat_map(|s| s.iter()).flat_map(|&y| [y, y, y]).collect();
    assert_eq!(img.as_u8().unwrap(), &expected[..]);
}

#[test]
fn chroma_strips_follow_their_own_rows() {
    let luma: [&[u8]; 2] = [&[100; 8], &[100; 8]];
    let cb: [&[u8]; 2] = [&[128, 128], &[128, 128]];
    let cr: [&[u8]; 2] = [&[128, 128], &[255, 128]];
    let file = multi_strip_file(4, 4, 2, (2, 2), [&luma, &cb, &cr]);
    let img = Decode::new(&file).run().unwrap();
    let px = img.as_u8().unwrap();
    for y in 0..4 {
        for x in 0..4 {
            let at = (y * 4 + x) * 3;
            if y >= 2 && x < 2 {
                assert!(px[at] > 100, "red of a block with Cr 255 at {x},{y}");
            } else {
                assert_eq!(&px[at..at + 3], &[100, 100, 100], "neutral block at {x},{y}");
            }
        }
    }
}

#[test]
fn damaged_planar_files_never_panic() {
    let luma: [&[u8]; 2] = [
        &[10, 20, 30, 40, 50, 60, 70, 80],
        &[90, 100, 110, 120, 130, 140, 150, 160],
    ];
    let neutral: [&[u8]; 2] = [&[128, 128], &[128, 128]];
    let files = [
        multi_strip_file(4, 4, 2, (2, 2), [&luma, &neutral, &neutral]),
        planar_file(4, 2, 2, (2, 2), [luma[0], neutral[0], neutral[0]]),
    ];
    for file in &files {
        for len in 0..file.len() {
            let _ = Decode::new(&file[..len]).limits(imgalifier::Limits::default()).run();
        }
        for at in 0..file.len() {
            for value in [0u8, 0xFF] {
                let mut damaged = file.clone();
                damaged[at] = value;
                let _ = Decode::new(&damaged).limits(imgalifier::Limits::default()).run();
            }
        }
    }
}
