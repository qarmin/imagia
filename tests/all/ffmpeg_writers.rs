//! Files written by ffmpeg (an independent writer of most formats) are detected by content as the format their
//! extension maps to and decode to what ffmpeg itself reads from them.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Format, Image};

const WIDTH: u32 = 24;
const HEIGHT: u32 = 16;
const EXACT: Option<f64> = Some(0.0);
/// Lossy decoders round differently.
const LOSSY: Option<f64> = Some(3.0);
/// Not RGB (lossless JPEG is written as YCbCr), not 8 bit (float formats) or ffmpeg converts with swscale, which differs from libwebp (our WebP output equals `dwebp`).
const NOT_COMPARED: Option<f64> = None;

struct Case {
    extension: &'static str,
    format: Format,
    /// Largest mean absolute difference per sample against ffmpeg's own decoding, `None` to compare sizes only.
    tolerance: Option<f64>,
    /// ffmpeg output arguments, empty for the default encoder of the extension.
    args: &'static [&'static str],
}

const fn case(extension: &'static str, format: Format, tolerance: Option<f64>, args: &'static [&'static str]) -> Case {
    Case {
        extension,
        format,
        tolerance,
        args,
    }
}

const CASES: &[Case] = &[
    case("png", Format::Png, EXACT, &[]),
    case("jpg", Format::Jpeg, LOSSY, &[]),
    case(
        "ljpg",
        Format::JpegLossless,
        NOT_COMPARED,
        &["-c:v", "ljpeg", "-pix_fmt", "yuvj444p", "-f", "image2"],
    ),
    case("bmp", Format::Bmp, EXACT, &[]),
    case("tga", Format::Tga, EXACT, &[]),
    case("tif", Format::Tiff, EXACT, &[]),
    case("webp", Format::Webp, NOT_COMPARED, &[]),
    case("gif", Format::Gif, EXACT, &[]),
    case("ppm", Format::Pnm, EXACT, &[]),
    case("pgm", Format::Pnm, EXACT, &[]),
    case("pam", Format::Pnm, EXACT, &[]),
    case("dpx", Format::Dpx, EXACT, &[]),
    case("qoi", Format::Qoi, EXACT, &[]),
    case("j2k", Format::Jpeg2000, LOSSY, &[]),
    case("jp2", Format::Jpeg2000, LOSSY, &[]),
    case("ico", Format::Ico, EXACT, &[]),
    case("avif", Format::Avif, LOSSY, &[]),
    case("jls", Format::JpegLs, EXACT, &[]),
    case("jxl", Format::Jxl, LOSSY, &["-c:v", "libjxl"]),
    case("exr", Format::Exr, NOT_COMPARED, &[]),
    case("hdr", Format::Hdr, NOT_COMPARED, &[]),
    case("pfm", Format::Pnm, NOT_COMPARED, &[]),
];

fn ffmpeg(args: &[&str]) -> Vec<u8> {
    let output = crate::external::command("ffmpeg")
        .args(["-loglevel", "error", "-y"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffmpeg {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn rgb8(image: &Image) -> Vec<u8> {
    let samples = image.as_u8().unwrap();
    match image.color() {
        ColorType::Rgb => samples.to_vec(),
        ColorType::Rgba => samples.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        ColorType::Gray => samples.iter().flat_map(|&g| [g, g, g]).collect(),
        ColorType::GrayAlpha => samples.chunks(2).flat_map(|p| [p[0], p[0], p[0]]).collect(),
        ColorType::Cmyk => unreachable!(),
    }
}

fn ffmpeg_rgb(path: &Path) -> Vec<u8> {
    ffmpeg(&[
        "-i",
        path.to_str().unwrap(),
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ])
}

#[test]
#[allow(clippy::print_stderr)]
fn ffmpeg_files_are_detected_and_read_like_ffmpeg_does() {
    if crate::external::command("ffmpeg").arg("-version").output().is_err() {
        eprintln!("ffmpeg not installed, skipped");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/ffmpeg_writers");
    std::fs::create_dir_all(&dir).unwrap();
    let source = format!("testsrc=size={WIDTH}x{HEIGHT}");
    let mut problems = Vec::new();
    for case in CASES.iter().filter(|c| c.format.is_enabled()) {
        let path = dir.join(format!("a.{}", case.extension));
        let _ = std::fs::remove_file(&path);
        let mut args = vec!["-f", "lavfi", "-i", &source, "-frames:v", "1", "-update", "1"];
        args.extend_from_slice(case.args);
        args.push(path.to_str().unwrap());
        ffmpeg(&args);
        let bytes = std::fs::read(&path).unwrap();
        let detected = Format::detect(&bytes);
        if detected != Some(case.format) {
            problems.push(format!("{}: detected as {detected:?}", case.extension));
            continue;
        }
        let image = match Decode::new(&bytes).run() {
            Ok(image) => image,
            Err(e) => {
                problems.push(format!("{}: {e}", case.extension));
                continue;
            }
        };
        let expected = ffmpeg_rgb(&path);
        if (image.width(), image.height()) != (WIDTH, HEIGHT) {
            problems.push(format!("{}: {}x{}", case.extension, image.width(), image.height()));
            continue;
        }
        let Some(allowed) = case.tolerance else {
            continue;
        };
        if image.bits() != 8 {
            problems.push(format!("{}: {} bits", case.extension, image.bits()));
            continue;
        }
        let got = rgb8(&image);
        let total: u64 = got.iter().zip(&expected).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
        let mean = total as f64 / expected.len() as f64;
        if got.len() != expected.len() || mean > allowed {
            problems.push(format!(
                "{}: mean difference {mean:.2} (allowed {allowed})",
                case.extension
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
