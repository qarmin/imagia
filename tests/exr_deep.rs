//! A hand-built deep scanline EXR: the samples of a pixel are composited front to back whatever their order in the file.
#![cfg(feature = "exr")]
#![allow(clippy::unwrap_used)]

fn attribute(out: &mut Vec<u8>, name: &str, kind: &str, value: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.extend_from_slice(kind.as_bytes());
    out.push(0);
    out.extend_from_slice(&(value.len() as i32).to_le_bytes());
    out.extend_from_slice(value);
}

fn deep_file(width: usize, lines: &[Vec<Vec<[f32; 5]>>]) -> Vec<u8> {
    let height = lines.len();
    let mut out = vec![0x76, 0x2F, 0x31, 0x01, 2, 8, 0, 0];
    let mut channels = Vec::new();
    for name in ["A", "B", "G", "R", "Z"] {
        channels.extend_from_slice(name.as_bytes());
        channels.push(0);
        channels.extend_from_slice(&2i32.to_le_bytes());
        channels.extend_from_slice(&[0, 0, 0, 0]);
        channels.extend_from_slice(&1i32.to_le_bytes());
        channels.extend_from_slice(&1i32.to_le_bytes());
    }
    channels.push(0);
    attribute(&mut out, "channels", "chlist", &channels);
    attribute(&mut out, "compression", "compression", &[0]);
    let mut window = Vec::new();
    for v in [0, 0, width as i32 - 1, height as i32 - 1] {
        window.extend_from_slice(&v.to_le_bytes());
    }
    attribute(&mut out, "dataWindow", "box2i", &window);
    attribute(&mut out, "type", "string", b"deepscanline");
    out.push(0);

    let mut chunks = Vec::new();
    for (y, line) in lines.iter().enumerate() {
        let mut counts = Vec::new();
        let mut total = 0i32;
        for pixel in line {
            total += pixel.len() as i32;
            counts.extend_from_slice(&total.to_le_bytes());
        }
        let mut samples = Vec::new();
        // a sample is [A, B, G, R, Z]; the file stores one channel after the other
        for channel in 0..5 {
            for pixel in line {
                for s in pixel {
                    samples.extend_from_slice(&s[channel].to_le_bytes());
                }
            }
        }
        let mut chunk = (y as i32).to_le_bytes().to_vec();
        chunk.extend_from_slice(&(counts.len() as i64).to_le_bytes());
        chunk.extend_from_slice(&(samples.len() as i64).to_le_bytes());
        chunk.extend_from_slice(&(samples.len() as i64).to_le_bytes());
        chunk.extend_from_slice(&counts);
        chunk.extend_from_slice(&samples);
        chunks.push(chunk);
    }
    let mut at = (out.len() + 8 * height) as u64;
    for chunk in &chunks {
        out.extend_from_slice(&at.to_le_bytes());
        at += chunk.len() as u64;
    }
    for chunk in &chunks {
        out.extend_from_slice(chunk);
    }
    out
}

#[test]
fn deep_samples_are_composited_front_to_back() {
    let back = [1.0, 0.0, 1.0, 0.0, 2.0];
    let front = [0.5, 0.0, 0.0, 0.5, 1.0];
    let lines = vec![vec![vec![back, front], vec![]], vec![vec![front], vec![back]]];
    let file = deep_file(2, &lines);
    let image = imgalifier::decode_float(&file).unwrap();
    assert_eq!((image.width(), image.height()), (2, 2));
    let data = image.data();
    let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(
        data[0..4].iter().zip([0.5, 0.5, 0.0, 1.0]).all(|(&a, b)| close(a, b)),
        "{:?}",
        &data[0..4]
    );
    assert!(data[4..8].iter().all(|&v| v == 0.0));
    assert!(
        data[8..12].iter().zip([0.5, 0.0, 0.0, 0.5]).all(|(&a, b)| close(a, b)),
        "{:?}",
        &data[8..12]
    );
    assert!(
        data[12..16].iter().zip([0.0, 1.0, 0.0, 1.0]).all(|(&a, b)| close(a, b)),
        "{:?}",
        &data[12..16]
    );
}

/// Not compiled yet: the same pixels as `deep_file`, stored as tiles of `tw` x `th` (level 0 only); the sample count
/// table is cumulative over the whole tile, or restarts every row with `row_reset`.
fn deep_tiled_file(width: usize, lines: &[Vec<Vec<[f32; 5]>>], tw: usize, th: usize, row_reset: bool) -> Vec<u8> {
    let height = lines.len();
    let mut out = vec![0x76, 0x2F, 0x31, 0x01, 2, 0x0A, 0, 0];
    let mut channels = Vec::new();
    for name in ["A", "B", "G", "R", "Z"] {
        channels.extend_from_slice(name.as_bytes());
        channels.push(0);
        channels.extend_from_slice(&2i32.to_le_bytes());
        channels.extend_from_slice(&[0, 0, 0, 0]);
        channels.extend_from_slice(&1i32.to_le_bytes());
        channels.extend_from_slice(&1i32.to_le_bytes());
    }
    channels.push(0);
    attribute(&mut out, "channels", "chlist", &channels);
    attribute(&mut out, "compression", "compression", &[0]);
    let mut window = Vec::new();
    for v in [0, 0, width as i32 - 1, height as i32 - 1] {
        window.extend_from_slice(&v.to_le_bytes());
    }
    attribute(&mut out, "dataWindow", "box2i", &window);
    let mut desc = (tw as u32).to_le_bytes().to_vec();
    desc.extend_from_slice(&(th as u32).to_le_bytes());
    desc.push(0);
    attribute(&mut out, "tiles", "tiledesc", &desc);
    attribute(&mut out, "type", "string", b"deeptile");
    out.push(0);

    let (tiles_x, tiles_y) = (width.div_ceil(tw), height.div_ceil(th));
    let mut chunks = Vec::new();
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let (x0, y0) = (tx * tw, ty * th);
            let (w, h) = (tw.min(width - x0), th.min(height - y0));
            let mut counts = Vec::new();
            let mut total = 0i32;
            for y in 0..h {
                if row_reset {
                    total = 0;
                }
                for x in 0..w {
                    total += lines[y0 + y][x0 + x].len() as i32;
                    counts.extend_from_slice(&total.to_le_bytes());
                }
            }
            let mut samples = Vec::new();
            for channel in 0..5 {
                for y in 0..h {
                    for x in 0..w {
                        for s in &lines[y0 + y][x0 + x] {
                            samples.extend_from_slice(&s[channel].to_le_bytes());
                        }
                    }
                }
            }
            let mut chunk = Vec::new();
            for v in [tx as i32, ty as i32, 0, 0] {
                chunk.extend_from_slice(&v.to_le_bytes());
            }
            chunk.extend_from_slice(&(counts.len() as i64).to_le_bytes());
            chunk.extend_from_slice(&(samples.len() as i64).to_le_bytes());
            chunk.extend_from_slice(&(samples.len() as i64).to_le_bytes());
            chunk.extend_from_slice(&counts);
            chunk.extend_from_slice(&samples);
            chunks.push(chunk);
        }
    }
    let mut at = (out.len() + 8 * chunks.len()) as u64;
    for chunk in &chunks {
        out.extend_from_slice(&at.to_le_bytes());
        at += chunk.len() as u64;
    }
    for chunk in &chunks {
        out.extend_from_slice(chunk);
    }
    out
}

#[test]
fn deep_tiles_decode_like_deep_scanlines() {
    let back = [1.0, 0.0, 1.0, 0.0, 2.0];
    let front = [0.5, 0.0, 0.0, 0.5, 1.0];
    let other = [0.25, 0.5, 0.5, 0.0, 3.0];
    let lines = vec![
        vec![vec![back, front], vec![], vec![other]],
        vec![vec![front], vec![back], vec![front, other, back]],
        vec![vec![], vec![other], vec![back]],
    ];
    let expected = imgalifier::decode_float(&deep_file(3, &lines)).unwrap();
    for (tw, th) in [(2, 2), (1, 1), (3, 1), (1, 3), (8, 8)] {
        for row_reset in [false, true] {
            let tiled = imgalifier::decode_float(&deep_tiled_file(3, &lines, tw, th, row_reset)).unwrap();
            assert_eq!(tiled, expected, "tile {tw}x{th} row reset {row_reset}");
        }
    }
}
