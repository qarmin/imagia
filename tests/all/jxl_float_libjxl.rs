//! JPEG XL float output compared with `djxl` on files made by `cjxl` from PFM images; skipped without the tools.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imagia::decode_float;

fn pfm(w: usize, h: usize, channels: usize) -> Vec<u8> {
    let mut out = format!("{}\n{w} {h}\n-1.0\n", if channels == 3 { "PF" } else { "Pf" }).into_bytes();
    for y in (0..h).rev() {
        for x in 0..w {
            for c in 0..channels {
                let v = (x as f32 / w as f32) * 3.0 * (c + 1) as f32 / channels as f32 + y as f32 * 0.01;
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    out
}

fn read_pfm(bytes: &[u8]) -> (usize, usize, usize, Vec<f32>) {
    let mut fields = bytes.splitn(4, |&b| b == b'\n');
    let channels = if fields.next().unwrap() == b"PF" { 3 } else { 1 };
    let size = String::from_utf8_lossy(fields.next().unwrap()).into_owned();
    let (w, h) = size.split_once(' ').unwrap();
    let (w, h): (usize, usize) = (w.parse().unwrap(), h.parse().unwrap());
    let scale = String::from_utf8_lossy(fields.next().unwrap())
        .trim()
        .parse::<f32>()
        .unwrap();
    let little = scale < 0.0;
    let rows: Vec<f32> = fields
        .next()
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| {
            let b = [b[0], b[1], b[2], b[3]];
            if little {
                f32::from_le_bytes(b)
            } else {
                f32::from_be_bytes(b)
            }
        })
        .collect();
    let mut top_down = Vec::with_capacity(rows.len());
    for y in (0..h).rev() {
        top_down.extend_from_slice(&rows[y * w * channels..(y + 1) * w * channels]);
    }
    (w, h, channels, top_down)
}

#[test]
fn float_jxl_matches_djxl() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_float");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, channels, extra) in [
        ("gray", 1, &["-d", "0"][..]),
        ("rgb", 3, &["-d", "0"][..]),
        ("rgb_lossy", 3, &["-d", "1"][..]),
    ] {
        let (w, h) = (40, 24);
        let source = dir.join(format!("{name}.pfm"));
        let jxl = dir.join(format!("{name}.jxl"));
        let reference = dir.join(format!("{name}_ref.pfm"));
        std::fs::write(&source, pfm(w, h, channels)).unwrap();
        let Ok(run) = crate::external::command("cjxl")
            .arg(&source)
            .arg(&jxl)
            .args(extra)
            .output()
        else {
            eprintln!("cjxl not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let run = crate::external::command("djxl")
            .arg(&jxl)
            .arg(&reference)
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let (rw, rh, rc, expected) = read_pfm(&std::fs::read(&reference).unwrap());
        let ours = decode_float(&std::fs::read(&jxl).unwrap()).unwrap();
        assert_eq!(
            (ours.width() as usize, ours.height() as usize, ours.channels()),
            (rw, rh, rc),
            "{name}"
        );
        let worst = ours
            .data()
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        // About one 8-bit level of the value range 0 to 3.7.
        let limit = if extra[1] == "0" { 1e-5 } else { 0.015 };
        assert!(worst <= limit, "{name}: worst difference {worst}");
    }
}
