//! `Decode::strict` reports damage that the default decode tolerates; every committed file of the checked formats passes it untouched.
#![cfg(all(
    feature = "png",
    feature = "jpeg",
    feature = "gif",
    feature = "webp",
    feature = "bmp",
    feature = "tiff"
))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::Decode;

fn files(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == extension) {
            out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
        }
    }
    assert!(!out.is_empty(), "{dir}");
    out
}

fn strict_ok(bytes: &[u8]) -> bool {
    Decode::new(bytes).strict(true).run().is_ok()
}

fn corpus(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    files(&format!("tests/corpus/{dir}"), extension)
}

#[test]
fn untouched_corpus_files_pass() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        for (name, bytes) in corpus(dir, extension) {
            if Decode::new(&bytes).run().is_ok() {
                assert!(strict_ok(&bytes), "{name}");
            }
        }
    }
}

#[test]
fn trailing_garbage_is_reported() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        let (name, bytes) = corpus(dir, extension).into_iter().find(|(_, b)| strict_ok(b)).unwrap();
        let mut padded = bytes;
        padded.extend_from_slice(b"garbage!!");
        assert!(Decode::new(&padded).run().is_ok() || dir == "webp", "{name}");
        assert!(!strict_ok(&padded), "{name}");
    }
}

#[test]
fn truncated_files_are_reported() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        for (name, bytes) in corpus(dir, extension).into_iter().filter(|(_, b)| strict_ok(b)) {
            for cut in [1, 2, 4] {
                assert!(!strict_ok(&bytes[..bytes.len() - cut]), "{name} cut by {cut}");
            }
        }
    }
}

#[test]
fn png_bad_crc_is_reported() {
    let (name, mut bytes) = corpus("png", "png").into_iter().find(|(_, b)| strict_ok(b)).unwrap();
    let ihdr_crc = 8 + 8 + 13;
    bytes[ihdr_crc] ^= 0xFF;
    assert!(!strict_ok(&bytes), "{name}");
}

#[test]
fn bmp_size_field_is_checked() {
    let mut checked = 0;
    for (name, bytes) in corpus("bmp", "bmp") {
        if Decode::new(&bytes).run().is_err() {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        let mut padded = bytes.clone();
        padded.extend_from_slice(b"garbage!!");
        assert!(!strict_ok(&padded), "{name}");
        assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name}");
        checked += 1;
    }
    assert!(checked > 5);
}

#[test]
fn tiff_ifd_chain_is_checked() {
    let mut checked = 0;
    for (name, bytes) in corpus("tiff", "tif") {
        if Decode::new(&bytes).run().is_err() {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        checked += 1;
    }
    assert!(checked > 5);
    let mut looped = vec![b'I', b'I', 42, 0, 8, 0, 0, 0, 0, 0, 8, 0, 0, 0];
    assert!(!strict_ok(&looped));
    looped.truncate(9);
    assert!(!strict_ok(&looped));
}

fn tiff_with_sub_ifd(tag: u16, offset: u32, sub_ifd: &[u8]) -> Vec<u8> {
    let mut bytes = vec![b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0];
    bytes.extend_from_slice(&tag.to_le_bytes());
    bytes.extend_from_slice(&[4, 0, 1, 0, 0, 0]);
    bytes.extend_from_slice(&offset.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(sub_ifd);
    bytes
}

#[test]
fn tiff_sub_ifds_are_checked() {
    const EXIF_IFD: u16 = 34665;
    const SUB_IFD_AT: u32 = 26;
    let empty_ifd = [0u8; 6];
    let fine = tiff_with_sub_ifd(EXIF_IFD, SUB_IFD_AT, &empty_ifd);
    assert!(Decode::new(&fine).anomalies().unwrap().is_empty());
    let outside = tiff_with_sub_ifd(EXIF_IFD, 4000, &empty_ifd);
    assert!(!Decode::new(&outside).anomalies().unwrap().is_empty());
    let cut_table = tiff_with_sub_ifd(EXIF_IFD, SUB_IFD_AT, &[9, 0]);
    assert!(!Decode::new(&cut_table).anomalies().unwrap().is_empty());
    let looped = tiff_with_sub_ifd(EXIF_IFD, 8, &empty_ifd);
    assert!(!Decode::new(&looped).anomalies().unwrap().is_empty());
}

#[test]
fn tiff_strips_and_tiles_must_lie_inside_the_file() {
    let mut checked = 0;
    for (_, bytes) in corpus("tiff", "tif") {
        if Decode::new(&bytes).run().is_err() || !strict_ok(&bytes) {
            continue;
        }
        checked += usize::from(!strict_ok(&bytes[..bytes.len() - 1]));
    }
    assert!(checked > 3, "{checked}");
}

#[test]
fn bigtiff_with_long8_tables_passes_and_is_checked() {
    let (w, h) = (70u32, 40u32);
    let samples = (0..w * h * 3).map(|i| (i * 31 % 256) as u8).collect();
    let image = imagia::Image::from_u8(w, h, imagia::ColorType::Rgb, samples).unwrap();
    for tile in [None, Some(16)] {
        let how = imagia::Encode::BigTiff {
            compression: imagia::TiffCompression::None,
            tile,
        };
        let bytes = image.encode(how).unwrap();
        assert_eq!(Decode::new(&bytes).strict(true).run().unwrap(), image, "{tile:?}");
        assert!(!strict_ok(&bytes[..bytes.len() - 2]), "{tile:?}");
    }
}

#[test]
fn box_containers_are_checked() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic"), ("jxl", "jxl"), ("jpeg2000", "jp2")] {
        for (name, bytes) in corpus(dir, extension) {
            if Decode::new(&bytes).run().is_err() {
                continue;
            }
            assert!(strict_ok(&bytes), "{name}");
            let mut padded = bytes.clone();
            padded.extend_from_slice(b"garbage!!");
            let is_box_file = !bytes.starts_with(&[0xFF, 0x0A]);
            if is_box_file {
                assert!(!strict_ok(&padded), "{name}");
                assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name}");
                checked += 1;
            }
        }
    }
    assert!(checked > 5, "{checked}");
}

#[test]
fn nested_boxes_are_checked() {
    let mut checked = 0;
    for (dir, extension, parent) in [
        ("avif", "avif", b"ipco"),
        ("heif", "heic", b"ipco"),
        ("jpeg2000", "jp2", b"jp2h"),
    ] {
        for (name, bytes) in corpus(dir, extension) {
            if Decode::new(&bytes).run().is_err() {
                continue;
            }
            let Some(at) = bytes.windows(4).position(|w| w == parent) else {
                continue;
            };
            let child = at + 4;
            let mut grown = bytes.clone();
            grown[child..child + 4].copy_from_slice(&0x00FF_FFFFu32.to_be_bytes());
            assert!(!strict_ok(&grown), "{name}");
            let mut tiny = bytes;
            tiny[child..child + 4].copy_from_slice(&4u32.to_be_bytes());
            assert!(!strict_ok(&tiny), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 3, "{checked}");
}

#[test]
fn jpeg_restart_markers_must_count_in_order() {
    let mut checked = 0;
    for (name, bytes) in corpus("jpeg", "jpg") {
        if Decode::new(&bytes).run().is_err() || !strict_ok(&bytes) {
            continue;
        }
        let Some(at) = bytes.windows(2).position(|w| w[0] == 0xFF && w[1] == 0xD0) else {
            continue;
        };
        let mut swapped = bytes;
        swapped[at + 1] = 0xD3;
        assert!(!strict_ok(&swapped), "{name}");
        checked += 1;
    }
    assert!(checked >= 2, "{checked}");
}

#[test]
fn jpeg_restart_count_must_match_the_interval() {
    let mut checked = 0;
    for (name, bytes) in corpus("jpeg", "jpg") {
        if Decode::new(&bytes).run().is_err() || !strict_ok(&bytes) {
            continue;
        }
        let Some(at) = bytes.windows(2).position(|w| w[0] == 0xFF && w[1] == 0xDD) else {
            continue;
        };
        let interval = u16::from_be_bytes([bytes[at + 4], bytes[at + 5]]);
        if interval == 0 {
            continue;
        }
        let mut changed = bytes;
        let other = if interval == 1 { 2u16 } else { 1 };
        changed[at + 4..at + 6].copy_from_slice(&other.to_be_bytes());
        assert!(!strict_ok(&changed), "{name}");
        checked += 1;
    }
    assert!(checked >= 2, "{checked}");
}

#[cfg(feature = "jxl")]
fn split_into_jxlp(bytes: &[u8], indices: [u32; 2]) -> Option<Vec<u8>> {
    let mut at = 12;
    while at < bytes.len() {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if &bytes[at + 4..at + 8] == b"jxlc" {
            let stream = &bytes[at + 8..at + size];
            let halves: [&[u8]; 2] = stream.split_at(stream.len() / 2).into();
            let mut out = bytes[..at].to_vec();
            for (part, index) in halves.into_iter().zip(indices) {
                out.extend(((part.len() + 12) as u32).to_be_bytes());
                out.extend(b"jxlp");
                out.extend(index.to_be_bytes());
                out.extend(part);
            }
            out.extend(&bytes[at + size..]);
            return Some(out);
        }
        at += size;
    }
    None
}

#[cfg(feature = "jxl")]
#[test]
fn jxl_container_boxes_are_checked() {
    let mut checked = 0;
    for (name, bytes) in corpus("jxl", "jxl") {
        if !bytes.starts_with(&[0, 0, 0, 12]) || Decode::new(&bytes).run().is_err() {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        let mut signature = bytes.clone();
        signature[8] = b'K';
        assert!(!strict_ok(&signature), "{name} signature");
        let mut brand = bytes.clone();
        brand[12 + 8] = b'x';
        assert!(!strict_ok(&brand), "{name} brand");
        let Some(split) = split_into_jxlp(&bytes, [0, 0x8000_0001]) else {
            continue;
        };
        assert!(strict_ok(&split), "{name} jxlp");
        assert_eq!(
            Decode::new(&split).run().unwrap().width(),
            Decode::new(&bytes).run().unwrap().width(),
            "{name}"
        );
        for indices in [[0, 1], [1, 0x8000_0000], [0, 0x8000_0002]] {
            let broken = split_into_jxlp(&bytes, indices).unwrap();
            assert!(!strict_ok(&broken), "{name} {indices:?}");
        }
        checked += 1;
    }
    assert!(checked >= 3, "{checked}");
}

/// The file up to the middle of the entropy-coded data of its last scan, closed with an EOI.
fn cut_last_scan(bytes: &[u8]) -> Option<Vec<u8>> {
    let sos = bytes.windows(2).rposition(|w| w == [0xFF, 0xDA])?;
    let start = sos + 2 + usize::from(u16::from_be_bytes([bytes[sos + 2], bytes[sos + 3]]));
    let end = bytes.windows(2).rposition(|w| w == [0xFF, 0xD9])?;
    let mut cut = bytes[..start + (end - start) / 2].to_vec();
    while cut.last() == Some(&0xFF) {
        cut.pop();
    }
    cut.extend_from_slice(&[0xFF, 0xD9]);
    Some(cut)
}

/// Only the own 8-bit Huffman decoder notices a scan running out of data; the other JPEG paths pad it silently.
#[test]
fn jpeg_scan_cut_short_before_eoi_is_reported() {
    let mut missed = Vec::new();
    let mut checked = 0;
    for (name, bytes) in corpus("jpeg", "jpg") {
        let own = imagia::decode_jpeg_without_fallback(&bytes, imagia::Scale::Full).is_ok();
        if !own || !strict_ok(&bytes) {
            continue;
        }
        // A cut inside a restart interval that is not the last one already fails the default decode.
        let Some(cut) = cut_last_scan(&bytes).filter(|cut| Decode::new(cut).run().is_ok()) else {
            continue;
        };
        assert!(Decode::new(&cut).partial(true).run().is_ok(), "{name}");
        for threads in [1, 8] {
            if Decode::new(&cut).strict(true).threads(threads).run().is_ok() {
                missed.push(format!("{name} threads={threads}"));
            }
        }
        checked += 1;
    }
    assert!(missed.is_empty(), "{missed:#?}");
    assert!(checked >= 20, "{checked}");
}

/// Position and size of the offset field of the first extent in the `iloc` box (versions 0 and 1).
fn first_extent_offset(bytes: &[u8]) -> Option<(usize, usize)> {
    let at = bytes.windows(4).position(|w| w == b"iloc")? + 4;
    let version = bytes[at];
    let offset_size = usize::from(bytes[at + 4] >> 4);
    let base_size = usize::from(bytes[at + 5] >> 4);
    let index_size = if version == 0 {
        0
    } else {
        usize::from(bytes[at + 5] & 0xF)
    };
    let item = at + 4 + 2 + 2;
    let extents = item + 2 + if version == 0 { 0 } else { 2 } + 2 + base_size;
    (version < 2 && u16::from_be_bytes([bytes[extents], bytes[extents + 1]]) > 0)
        .then_some((extents + 2 + index_size, offset_size))
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn item_extents_must_lie_inside_the_file() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (name, bytes) in corpus(dir, extension) {
            let Some((at, size)) = first_extent_offset(&bytes) else {
                continue;
            };
            if size == 0 || !strict_ok(&bytes) {
                continue;
            }
            let mut moved = bytes;
            moved[at..at + size].fill(0xFF);
            assert!(!strict_ok(&moved), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 5, "{checked}");
}

#[cfg(feature = "jpeg2000")]
#[test]
fn jp2_header_must_agree_with_the_codestream() {
    let mut checked = 0;
    for (name, bytes) in corpus("jpeg2000", "jp2") {
        let Some(at) = bytes.windows(4).position(|w| w == b"ihdr") else {
            continue;
        };
        if !strict_ok(&bytes) {
            continue;
        }
        let mut wider = bytes.clone();
        wider[at + 4 + 7] ^= 1;
        assert!(!strict_ok(&wider), "{name}");
        let mut more = bytes;
        more[at + 4 + 9] ^= 1;
        assert!(!strict_ok(&more), "{name}");
        checked += 1;
    }
    assert!(checked > 3, "{checked}");
}

/// `file` with its codestream box, the last one, replaced; the box runs to the end of the file.
#[cfg(feature = "jpeg2000")]
fn with_codestream(file: &[u8], codestream: &[u8]) -> Vec<u8> {
    let at = file.windows(4).position(|w| w == b"jp2c").unwrap();
    [&file[..at - 4], &[0; 4], b"jp2c", codestream].concat()
}

#[cfg(feature = "jpeg2000")]
#[test]
fn the_codestream_of_a_jp2_file_has_every_tile_part_and_its_end() {
    const SOT: &[u8] = &[0xFF, 0x90, 0, 10];
    let mut checked = 0;
    let mut several_tiles = 0;
    for (name, file) in corpus("jpeg2000", "jp2") {
        let Some(at) = file.windows(4).position(|w| w == b"jp2c") else {
            continue;
        };
        let stream = &file[at + 4..];
        if !stream.ends_with(&[0xFF, 0xD9]) {
            continue;
        }
        assert!(strict_ok(&with_codestream(&file, stream)), "{name}");
        let without_end = &stream[..stream.len() - 2];
        assert!(!strict_ok(&with_codestream(&file, without_end)), "{name} without EOC");
        let closed = [&stream[..stream.len() * 9 / 10], &[0xFF, 0xD9]].concat();
        assert!(!strict_ok(&with_codestream(&file, &closed)), "{name} cut and closed");
        let longer = [stream, &[1, 2]].concat();
        assert!(!strict_ok(&with_codestream(&file, &longer)), "{name} with more data");
        let sots: Vec<_> = (0..stream.len() - 12)
            .filter(|&i| stream[i..].starts_with(SOT))
            .collect();
        if let [.., last_but_one, last] = sots[..] {
            let missing = [&stream[..last_but_one], &stream[last..]].concat();
            assert!(
                !strict_ok(&with_codestream(&file, &missing)),
                "{name} without a tile-part"
            );
            several_tiles += 1;
        }
        checked += 1;
    }
    assert!(checked > 5 && several_tiles > 0, "{checked} {several_tiles}");
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn primary_item_must_have_a_location() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (name, bytes) in corpus(dir, extension) {
            let Some(at) = bytes.windows(4).position(|w| w == b"pitm") else {
                continue;
            };
            if !strict_ok(&bytes) {
                continue;
            }
            let id = at + 4 + 4;
            let mut moved = bytes;
            moved[id] = 0x7F;
            assert!(!strict_ok(&moved), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 5, "{checked}");
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn located_items_must_be_described() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (name, bytes) in corpus(dir, extension) {
            let Some(at) = bytes.windows(4).position(|w| w == b"infe") else {
                continue;
            };
            if !strict_ok(&bytes) {
                continue;
            }
            let id = at + 4 + 4;
            let mut moved = bytes;
            moved[id] = 0x7F;
            assert!(!strict_ok(&moved), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 5, "{checked}");
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn item_references_must_name_described_items() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (name, bytes) in corpus(dir, extension) {
            let Some(at) = bytes.windows(4).position(|w| w == b"iref") else {
                continue;
            };
            if !strict_ok(&bytes) {
                continue;
            }
            let from = at + 4 + 4 + 8;
            let mut moved = bytes;
            moved[from] = 0x7F;
            assert!(!strict_ok(&moved), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 0, "{checked}");
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn corpus_pictures_have_the_declared_size() {
    let mut checked = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (name, bytes) in corpus(dir, extension) {
            if Decode::new(&bytes).run().is_err() {
                continue;
            }
            assert!(strict_ok(&bytes), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 5, "{checked}");
}

#[cfg(any(feature = "avif", feature = "heif"))]
#[test]
fn declared_size_must_match_the_picture() {
    let mut caught = 0;
    for (dir, extension) in [("avif", "avif"), ("heif", "heic")] {
        for (_, bytes) in corpus(dir, extension) {
            let Some(at) = bytes.windows(4).position(|w| w == b"ispe") else {
                continue;
            };
            let Ok(_) = Decode::new(&bytes).run() else {
                continue;
            };
            let width = at + 4 + 4;
            let mut wider = bytes;
            wider[width + 3] = wider[width + 3].wrapping_add(8);
            if Decode::new(&wider).run().is_ok() && !strict_ok(&wider) {
                caught += 1;
            }
        }
    }
    assert!(caught > 5, "{caught}");
}
