//! `Decode::partial` of files damaged in the middle, where the data behind the damage is still there: GIF, BMP with run lengths and QOI.
#![cfg(all(feature = "gif", feature = "bmp", feature = "qoi"))]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use imagia::{ColorType, Decode, Encode, Image};

const SCREEN: (usize, usize) = (64, 48);
const FRAME: (usize, usize, usize, usize) = (5, 7, 41, 30);

/// Smooth, so that the right size of a frame shows, with few enough colours for a palette.
fn picture(w: usize, h: usize) -> Image {
    let pixels = (0..w * h).flat_map(|i| {
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        let wave = (x / 9.0).sin() * 50.0 + (y / 7.0 + x / 15.0).cos() * 60.0;
        let v = (wave / 8.0).round() * 8.0 + 128.0;
        [v as u8, (v / 2.0) as u8 + 40, 255 - v as u8]
    });
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, pixels.collect()).unwrap()
}

fn partial(bytes: &[u8]) -> Image {
    Decode::new(bytes).partial(true).run().unwrap()
}

/// `None` instead of the whole picture, whose debug form is too long to read.
fn difference(damaged: &[u8], whole: &Image) -> Option<String> {
    match Decode::new(damaged).partial(true).run() {
        Ok(image) if image == *whole => None,
        Ok(image) => Some(format!(
            "{}x{} {:?}, {:.2} equal",
            image.width(),
            image.height(),
            image.color(),
            equal_rows(&image, whole)
        )),
        Err(e) => Some(e.to_string()),
    }
}

fn corpus(kind: &str) -> impl Iterator<Item = (PathBuf, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(kind);
    std::fs::read_dir(dir).unwrap().filter_map(|entry| {
        let path = entry.unwrap().path();
        let bytes = path.is_file().then(|| std::fs::read(&path).unwrap())?;
        Some((path, bytes))
    })
}

/// Offset of the image descriptor behind the global table and the extensions.
fn descriptor(gif: &[u8]) -> usize {
    let mut at = 13 + if gif[10] & 0x80 != 0 { 6 << (gif[10] & 7) } else { 0 };
    while gif[at] == 0x21 {
        at += 2;
        while gif[at] != 0 {
            at += 1 + usize::from(gif[at]);
        }
        at += 1;
    }
    assert_eq!(gif[at], 0x2C);
    at
}

fn gif_with_small_frame() -> (Vec<u8>, usize) {
    let (left, top, w, h) = FRAME;
    let mut gif = picture(w, h).encode(Encode::Gif).unwrap();
    let at = descriptor(&gif);
    (gif[6], gif[8]) = (SCREEN.0 as u8, SCREEN.1 as u8);
    (gif[at + 1], gif[at + 3]) = (left as u8, top as u8);
    (gif, at)
}

#[test]
fn intact_files_decode_as_without_partial() {
    for kind in ["gif", "bmp", "qoi"] {
        for (path, bytes) in corpus(kind) {
            assert_eq!(partial(&bytes), Decode::new(&bytes).run().unwrap(), "{path:?}");
            if kind == "gif" {
                let frames = |partial| Decode::new(&bytes).partial(partial).frames().unwrap();
                let (a, b) = (frames(true), frames(false));
                assert_eq!(a.len(), b.len(), "{path:?}");
                assert!(
                    a.iter()
                        .zip(&b)
                        .all(|(a, b)| a.image == b.image && a.delay_ms == b.delay_ms),
                    "{path:?}"
                );
            }
        }
    }
}

#[test]
fn gif_frame_takes_the_size_of_its_data() {
    let (gif, at) = gif_with_small_frame();
    let whole = Decode::new(&gif).run().unwrap();
    let (_, _, w, h) = FRAME;
    let mut problems = Vec::new();
    for (field, real, limit) in [(5, w, SCREEN.0), (7, h, SCREEN.1)] {
        for value in (0..=limit).filter(|&v| v != real) {
            let mut damaged = gif.clone();
            damaged[at + field] = value as u8;
            problems.extend(
                difference(&damaged, &whole).map(|d| format!("field {field} is {value} instead of {real}: {d}")),
            );
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn gif_blocks_with_a_damaged_length_or_type_are_found_again() {
    let mut problems = Vec::new();
    for (path, gif) in corpus("gif") {
        let whole = Decode::new(&gif).run().unwrap();
        let at = descriptor(&gif);
        let flags = gif[at + 9];
        let table = if flags & 0x80 != 0 { 6 << (flags & 7) } else { 0 };
        let data = at + 11 + table;
        let mut offsets = vec![at, at + 10 + table];
        if gif[data] == 255 {
            offsets.push(data);
        }
        for offset in offsets {
            for value in [0x01, 0x07, 0x55, 0x90, 0xFE] {
                let mut damaged = gif.clone();
                damaged[offset] = value;
                if damaged != gif {
                    problems.extend(
                        difference(&damaged, &whole)
                            .map(|d| format!("{path:?}: byte {offset} (descriptor {at}) is {value}: {d}")),
                    );
                }
            }
        }
        for size in 0..8 {
            let mut damaged = gif.clone();
            damaged[at + 9] = flags & 0x40 | 0x80 | size;
            problems.extend(
                difference(&damaged, &whole).map(|d| format!("{path:?}: local table of size code {size}: {d}")),
            );
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The share of rows equal to those of the whole picture.
fn equal_rows(a: &Image, b: &Image) -> f64 {
    if (a.width(), a.height(), a.color()) != (b.width(), b.height(), b.color()) {
        return 0.0;
    }
    let row = a.width() as usize * a.channels();
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    let equal = a
        .chunks_exact(row)
        .zip(b.chunks_exact(row))
        .filter(|(a, b)| a == b)
        .count();
    equal as f64 / (a.len() / row) as f64
}

#[derive(Debug, Clone, Copy)]
enum Damage {
    Changed,
    Overwritten,
    Lost,
}

/// Mean share of rows kept with damage at about 200 places of `range`, one at a time.
fn kept(file: &[u8], range: core::ops::Range<usize>, damage: Damage) -> f64 {
    const LEN: usize = 9;
    let whole = Decode::new(file).run().unwrap();
    let step = (range.len() / 200).max(1);
    let shares: Vec<f64> = (range.start..range.end - LEN)
        .step_by(step)
        .map(|at| {
            let mut damaged = file.to_vec();
            match damage {
                Damage::Changed => damaged[at] ^= 0x5A,
                Damage::Overwritten => (at..at + LEN).for_each(|i| damaged[i] = (i * 37 % 251) as u8),
                Damage::Lost => drop(damaged.drain(at..at + LEN)),
            }
            equal_rows(&partial(&damaged), &whole)
        })
        .collect();
    shares.iter().sum::<f64>() / shares.len() as f64
}

/// The least mean shares expected, for each [`Damage`].
type Shares = [f64; 3];

fn check_kept(name: &str, file: &[u8], range: core::ops::Range<usize>, least: Shares) {
    for (damage, least) in [Damage::Changed, Damage::Overwritten, Damage::Lost]
        .into_iter()
        .zip(least)
    {
        let share = kept(file, range.clone(), damage);
        assert!(
            share >= least,
            "{name} {damage:?}: {share:.3} of the rows, at least {least} expected"
        );
    }
}

#[test]
fn rows_behind_a_damaged_stretch_keep_their_place() {
    let image = picture(300, 200);
    let gif = image.encode(Encode::Gif).unwrap();
    let start = descriptor(&gif) + 11;
    check_kept("gif", &gif, start..gif.len() - 2, [0.7, 0.65, 0.45]);
    let qoi = image.encode(Encode::Qoi).unwrap();
    check_kept("qoi", &qoi, 14..qoi.len() - 8, [0.9, 0.85, 0.9]);
    for (path, bmp) in corpus("bmp").filter(|(path, _)| path.to_string_lossy().contains("rle")) {
        let start = u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize;
        let name = path.file_name().unwrap().to_string_lossy();
        check_kept(&name, &bmp, start..bmp.len() - 4, [0.95; 3]);
    }
}
