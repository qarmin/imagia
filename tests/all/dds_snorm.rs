//! Signed BC4 and BC5 (FourCC `BC4S`/`BC5S`, DX10 formats 81 and 84) map -1..1 to the 8-bit range with -127 as 0.
#![cfg(feature = "dds")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode};

const SNORM_BLOCK: [u8; 8] = [0x81, 0x7F, 0x88, 0x0F, 0, 0, 0, 0];

fn dds(four_cc: [u8; 4], blocks: &[u8]) -> Vec<u8> {
    let mut out = b"DDS ".to_vec();
    let mut header = [0u8; 124];
    let put = |header: &mut [u8; 124], at: usize, v: u32| header[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut header, 0, 124);
    put(&mut header, 8, 4);
    put(&mut header, 12, 4);
    put(&mut header, 72, 32);
    put(&mut header, 76, 4);
    header[80..84].copy_from_slice(&four_cc);
    out.extend_from_slice(&header);
    out.extend_from_slice(blocks);
    out
}

#[test]
fn bc4_signed_maps_snorm_to_full_range() {
    let image = Decode::new(&dds(*b"BC4S", &SNORM_BLOCK)).run().unwrap();
    assert_eq!(image.color(), ColorType::Gray);
    let samples = image.as_u8().unwrap();
    assert_eq!(samples[..4], [0, 255, 0, 255]);
    assert!(samples[4..].iter().all(|&v| v == 0));
}

#[test]
fn bc5_signed_decodes_both_channels() {
    let mut blocks = SNORM_BLOCK.to_vec();
    blocks.extend_from_slice(&[0x7F, 0x81, 0, 0, 0, 0, 0, 0]);
    let image = Decode::new(&dds(*b"BC5S", &blocks)).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgb);
    let samples = image.as_u8().unwrap();
    assert_eq!(samples[..6], [0, 255, 0, 255, 255, 0]);
}

fn header_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
fn frames_hold_every_face_and_mip_level_of_corpus_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/dds");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("src00-64x48-") || !(name.contains("mipmaps") || name.contains("cubemap")) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let levels = if header_u32(&bytes, 8) & 0x2_0000 != 0 {
            header_u32(&bytes, 28) as usize
        } else {
            1
        };
        let caps2 = header_u32(&bytes, 112);
        let faces = if caps2 & 0x200 != 0 {
            (caps2 & 0xFC00).count_ones() as usize
        } else {
            1
        };
        let frames = Decode::new(&bytes).frames().unwrap();
        assert_eq!(frames.len(), levels * faces, "{name}");
        assert_eq!(frames[0].image, Decode::new(&bytes).run().unwrap(), "{name}");
        for (i, frame) in frames.iter().enumerate() {
            let level = i % levels;
            assert_eq!(frame.image.width() as usize, (64 >> level).max(1), "{name} frame {i}");
            assert_eq!(frame.image.height() as usize, (48 >> level).max(1), "{name} frame {i}");
        }
        checked += 1;
    }
    assert!(checked >= 3, "only {checked} files checked");
}

#[test]
fn frames_hold_every_depth_slice_of_volume_mips() {
    let mut out = b"DDS ".to_vec();
    let mut header = [0u8; 124];
    let put = |header: &mut [u8; 124], at: usize, v: u32| header[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut header, 0, 124);
    put(&mut header, 4, 0x2_0000 | 0x80_0000);
    put(&mut header, 8, 4);
    put(&mut header, 12, 4);
    put(&mut header, 20, 2);
    put(&mut header, 24, 2);
    put(&mut header, 72, 32);
    put(&mut header, 76, 0x2_0000);
    put(&mut header, 84, 8);
    put(&mut header, 88, 0xFF);
    put(&mut header, 108, 0x20_0000);
    out.extend_from_slice(&header);
    out.extend(std::iter::repeat_n(10u8, 16));
    out.extend(std::iter::repeat_n(20u8, 16));
    out.extend(std::iter::repeat_n(30u8, 4));
    let frames = Decode::new(&out).frames().unwrap();
    let got: Vec<_> = frames
        .iter()
        .map(|f| (f.image.width(), f.image.as_u8().unwrap()[0]))
        .collect();
    assert_eq!(got, [(4, 10), (4, 20), (2, 30)]);
}
