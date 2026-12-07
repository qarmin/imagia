//! Dumps what the own raw decoder reads from a file in the format of `scripts/libraw_dump.c`, for
//! `scripts/verify_raw_libraw.py`: `raw_inspect <file> <mosaic.pgm> [developed.ppm [linear|srgb [own|rawler]]]`.
//! Output goes only to the paths given (below `tmp/` when run by the script).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write as _;
use std::io::Write as _;

use imgalifier::raw::{self, Tone};
use imgalifier::{Decode, Format, RawBackend};

fn write_pgm(path: &str, width: u32, height: u32, samples: &[u16]) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P5\n{width} {height}\n65535\n")?;
    for s in samples {
        out.write_all(&s.to_be_bytes())?;
    }
    out.flush()
}

fn write_ppm(path: &str, image: &imgalifier::Image) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P6\n{} {}\n65535\n", image.width(), image.height())?;
    for s in image.samples_u16() {
        out.write_all(&s.to_be_bytes())?;
    }
    out.flush()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() >= 3,
        "usage: raw_inspect file mosaic.pgm [developed.ppm [linear|srgb [own|rawler]]]"
    );
    let bytes = std::fs::read(&args[1]).expect("read file");
    let mut report = String::new();
    match raw::decode_mosaic(&bytes) {
        Ok(m) => {
            let _ = writeln!(report, "make={}\nmodel={}", m.make, m.model);
            let _ = writeln!(report, "raw_width={}\nraw_height={}", m.width, m.height);
            let [top, left, bottom, right] = m.active_area;
            let _ = writeln!(report, "active_area={top} {left} {bottom} {right}");
            let [x, y, w, h] = m.crop;
            let _ = writeln!(report, "crop={x} {y} {w} {h}\nplanes={}\nbits={}", m.planes, m.bits);
            if let Some(cfa) = &m.cfa {
                let _ = writeln!(report, "cfa={}x{} {:?}", cfa.rows, cfa.cols, cfa.pattern);
                let grid: Vec<String> = (0..36).map(|i| cfa.colour_at(i % 6, i / 6).to_string()).collect();
                let _ = writeln!(report, "cfa6={} ", grid.join(" "));
            }
            let _ = writeln!(
                report,
                "black={:?}\nblack_repeat={:?}\nwhite={:?}",
                m.black, m.black_repeat, m.white
            );
            let _ = writeln!(
                report,
                "as_shot_neutral={:?}\norientation={}",
                m.as_shot_neutral, m.orientation
            );
            if let Some(matrix) = &m.preview_matrix {
                let _ = writeln!(report, "preview_matrix={matrix:?}");
            }
            for c in &m.calibrations {
                let _ = writeln!(report, "color_matrix[{}]={:?}", c.illuminant, c.color_matrix);
            }
            write_pgm(&args[2], m.width * m.planes as u32, m.height, &m.samples).expect("write mosaic");
            let _ = writeln!(report, "mosaic=samples");
            if let Some(path) = args.get(3) {
                let tone = if args.get(4).map(String::as_str) == Some("srgb") {
                    Tone::Srgb
                } else {
                    Tone::Linear
                };
                match args.get(5).map(String::as_str) {
                    Some("rawler") => {
                        let image = Decode::new(&bytes)
                            .format(Format::Raw)
                            .raw_backend(RawBackend::Rawler)
                            .run()
                            .expect("rawler decode");
                        write_ppm(path, &image).expect("write ppm");
                    }
                    _ => match m.develop(tone) {
                        Ok(image) => {
                            write_ppm(path, &image).expect("write ppm");
                            let _ = writeln!(report, "developed={}x{}", image.width(), image.height());
                        }
                        Err(e) => {
                            let _ = writeln!(report, "error=develop {e}");
                        }
                    },
                }
            }
        }
        Err(e) => {
            let _ = writeln!(report, "error=decode {e}");
        }
    }
    std::io::stdout().write_all(report.as_bytes()).unwrap();
}
