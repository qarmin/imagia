#![allow(clippy::unwrap_used)]

use std::{
    path::PathBuf,
    process::{Command, Output},
};

fn out_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tmp/test_out/cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_imagia")).args(args).output().unwrap()
}

fn ok(args: &[&str]) -> String {
    let out = run(args);
    assert!(
        out.status.success(),
        "{args:?} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

/// A small PNG of the builtin photo to convert from.
fn small_png(dir: &std::path::Path) -> PathBuf {
    ok(&["export-all", "--size", "48", "--only", "png", "-o", path(dir)]);
    dir.join("builtin.png.png")
}

#[test]
fn convert_by_extension_and_by_encoder() {
    let dir = out_dir("convert");
    let input = small_png(&dir);
    let jpg = dir.join("a.jpg");
    ok(&["convert", path(&input), path(&jpg), "--quality", "70"]);
    assert!(std::fs::read(&jpg).unwrap().starts_with(&[0xFF, 0xD8]));

    let qoi = dir.join("a.bin");
    ok(&[
        "convert",
        path(&input),
        path(&qoi),
        "--encoder",
        "qoi",
        "--fit",
        "16x16",
    ]);
    assert!(std::fs::read(&qoi).unwrap().starts_with(b"qoif"));
    assert!(ok(&["info", path(&qoi)]).contains("12x16"));
}

#[test]
fn parameter_of_another_encoder_is_refused() {
    let dir = out_dir("refuse");
    let input = small_png(&dir);
    let out = run(&["convert", path(&input), path(&dir.join("a.png")), "--quality", "80"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--quality"));
}

#[test]
fn export_all_writes_a_file_per_encoder() {
    let dir = out_dir("export");
    let listing = ok(&["export-all", "--size", "64", "-o", path(&dir)]);
    let files = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(files, listing.lines().count());
    assert!(files > 50, "{files} files");
}

#[test]
fn roundtrip_passes() {
    let text = ok(&["roundtrip", "--size", "64"]);
    assert!(text.contains("# ") && text.contains(" 0 failed"), "{text}");
}

#[test]
fn bench_report_compares_with_itself() {
    let dir = out_dir("bench");
    let report = ok(&[
        "bench",
        "--size",
        "32",
        "--iterations",
        "1",
        "--threads",
        "1,2",
        "--only",
        "png,jpeg,qoi",
    ]);
    assert!(report.starts_with("# imagia-bench v1"), "{report}");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    std::fs::write(&a, &report).unwrap();
    std::fs::write(&b, format!("$ ./imagia bench\n{report}$ exit\n")).unwrap();
    let compared = ok(&["bench-compare", path(&a), path(&b)]);
    for metric in ["enc_t1", "dec_t1", "enc_t2", "dec_t2"] {
        assert!(compared.contains(metric), "{compared}");
    }
    assert!(!compared.contains("output differs"), "{compared}");
}

#[test]
fn info_and_formats_run() {
    let dir = out_dir("info");
    let input = small_png(&dir);
    assert!(ok(&["info", path(&input)]).contains("Png"));
    let formats = ok(&["formats"]);
    assert!(
        formats
            .lines()
            .any(|l| l.starts_with("Jpeg ") && l.contains("jpeg-progressive"))
    );
}

#[test]
fn tile_option_tiles_lossy_jpeg_2000_and_htj2k() {
    let dir = out_dir("j2k_tiles");
    let input = small_png(&dir);
    for (encoder, name, quality) in [
        ("jpeg2000-lossy", "lossy.j2k", true),
        ("htj2k", "ht.j2k", false),
        ("htj2k-lossy", "htlossy.j2k", true),
    ] {
        let output = dir.join(name);
        let mut args = vec![
            "convert",
            path(&input),
            path(&output),
            "--encoder",
            encoder,
            "--tile",
            "13",
        ];
        if quality {
            args.extend(["--quality", "100"]);
        }
        ok(&args);
        assert!(ok(&["info", path(&output)]).contains("36x48"), "{encoder}");
    }
}

#[test]
fn process_applies_operations_in_order() {
    let dir = out_dir("process");
    let input = small_png(&dir);
    let output = dir.join("p.png");
    ok(&[
        "process",
        path(&input),
        path(&output),
        "--crop",
        "8x6+2+1",
        "--rotate",
        "90",
        "--flip",
        "horizontal",
        "--gray",
        "--levels",
        "0.1,0.9,1.2",
        "--blur",
        "0.8",
    ]);
    let info = ok(&["info", path(&output)]);
    assert!(info.contains("6x8"), "{info}");
    let resized = dir.join("r.png");
    ok(&[
        "process",
        path(&output),
        path(&resized),
        "--resize",
        "3x4",
        "--rotate",
        "-90",
    ]);
    assert!(ok(&["info", path(&resized)]).contains("3x4"));
}

#[test]
fn resize_runs_on_several_threads() {
    let dir = out_dir("resize_threads");
    let input = small_png(&dir);
    for (name, args) in [("process", ["--resize", "9x7"]), ("convert", ["--fit", "9x9"])] {
        let output = dir.join(format!("{name}.png"));
        ok(&[name, path(&input), path(&output), args[0], args[1], "--threads", "4"]);
        let info = ok(&["info", path(&output)]);
        assert!(info.contains('9'), "{info}");
    }
}

#[test]
fn neuquant_option_writes_a_palette_png_and_excludes_max_error() {
    let dir = out_dir("neuquant");
    let input = small_png(&dir);
    let out = dir.join("q.png");
    ok(&[
        "convert",
        path(&input),
        path(&out),
        "--encoder",
        "png-quantized",
        "--colors",
        "16",
        "--neuquant",
        "1",
    ]);
    assert!(std::fs::read(&out).unwrap().starts_with(&[0x89, b'P', b'N', b'G']));

    let both = run(&[
        "convert",
        path(&input),
        path(&dir.join("b.png")),
        "--encoder",
        "png-quantized",
        "--neuquant",
        "1",
        "--max-error",
        "8",
    ]);
    assert!(!both.status.success());
    assert!(String::from_utf8_lossy(&both.stderr).contains("--max-error"));
}

#[test]
fn repair_writes_a_cut_png_back_as_a_valid_png() {
    let dir = out_dir("repair");
    let input = small_png(&dir);
    let bytes = std::fs::read(&input).unwrap();
    let cut = dir.join("cut.png");
    std::fs::write(&cut, &bytes[..bytes.len() * 3 / 4]).unwrap();
    let fixed = dir.join("fixed.png");
    let out = run(&["repair", path(&cut), path(&fixed), "--fill", "zeros"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Partial"));
    let info = ok(&["info", path(&fixed)]);
    assert!(info.contains("Png") && info.contains("36x48"), "{info}");
    assert!(
        !run(&["repair", path(&dir.join("missing.png")), path(&fixed)])
            .status
            .success()
    );
}

fn frames(loops: u16) -> Vec<u8> {
    let frames: Vec<_> = (0..3u8)
        .map(|n| imagia::Frame {
            image: imagia::Image::from_u8(24, 16, imagia::ColorType::Rgb, vec![n * 80; 24 * 16 * 3]).unwrap(),
            delay_ms: 50,
        })
        .collect();
    imagia::encode_frames(&frames, imagia::Encode::Png, loops).unwrap()
}

fn turned(file: &[u8]) -> Vec<u8> {
    let mut exif = imagia::meta::Exif::empty();
    exif.set(imagia::meta::Tag::ORIENTATION, 6_u16).unwrap();
    exif.set(imagia::meta::Tag::SOFTWARE, "test").unwrap();
    let metadata = imagia::Metadata {
        exif: Some(exif.into_bytes()),
        ..Default::default()
    };
    imagia::embed_metadata(file, &metadata).unwrap()
}

#[test]
fn animations_keep_their_repeat_count_and_metadata() {
    let dir = out_dir("loops");
    let input = dir.join("in.png");
    std::fs::write(&input, turned(&frames(3))).unwrap();
    for output in ["all.webp", "all.avif"] {
        let all = dir.join(output);
        ok(&["convert", path(&input), path(&all), "--all-frames", "--keep-metadata"]);
        let bytes = std::fs::read(&all).unwrap();
        assert_eq!(imagia::animation_loops(&bytes), Some(3), "{output}");
        let metadata = imagia::metadata(&bytes).unwrap();
        assert_eq!(metadata.orientation, Some(imagia::ops::Orientation::Normal));
        let info = ok(&["info", path(&all)]);
        assert!(
            info.contains("16x24") && info.contains("frames:    3 (150 ms)"),
            "{output}: {info}"
        );
    }

    let one = dir.join("one.png");
    ok(&["convert", path(&input), path(&one), "--frame", "2", "--no-orient"]);
    let image = imagia::decode(&std::fs::read(&one).unwrap()).unwrap();
    assert_eq!((image.width(), image.height()), (24, 16));
    assert!(image.samples_u16().iter().all(|&v| v == 160 || v == 255));
    let missing = run(&["convert", path(&input), path(&one), "--frame", "3"]);
    assert!(String::from_utf8_lossy(&missing.stderr).contains("the file has 3"));
}

#[test]
fn process_turns_a_photo_upright_unless_told_not_to() {
    let dir = out_dir("process_orient");
    let input = dir.join("in.png");
    std::fs::write(&input, turned(&std::fs::read(small_png(&dir)).unwrap())).unwrap();
    let output = dir.join("out.png");
    ok(&["process", path(&input), path(&output)]);
    assert!(ok(&["info", path(&output)]).contains("48x36"));
    ok(&["process", path(&input), path(&output), "--no-orient"]);
    assert!(ok(&["info", path(&output)]).contains("36x48"));
}

/// The header of an ICC profile of a colour space, enough to tell what it describes.
fn profile(space: [u8; 4]) -> Vec<u8> {
    let mut icc = vec![0; 132];
    icc[..4].copy_from_slice(&132_u32.to_be_bytes());
    icc[16..20].copy_from_slice(&space);
    icc[36..40].copy_from_slice(b"acsp");
    icc
}

fn icc_of(file: &std::path::Path) -> Option<Vec<u8>> {
    imagia::metadata(&std::fs::read(file).unwrap()).unwrap().icc
}

#[test]
fn a_kept_profile_describes_the_colours_of_the_output() {
    let dir = out_dir("profiles");
    let with_profile = |name: &str, color: imagia::ColorType, how: imagia::Encode, space: [u8; 4]| {
        let samples = vec![90; 16 * 16 * color.channels()];
        let file = imagia::Image::from_u8(16, 16, color, samples)
            .unwrap()
            .encode(how)
            .unwrap();
        let metadata = imagia::Metadata {
            icc: Some(profile(space)),
            ..Default::default()
        };
        let input = dir.join(name);
        std::fs::write(&input, imagia::embed_metadata(&file, &metadata).unwrap()).unwrap();
        input
    };
    let cmyk = imagia::Encode::Jpeg {
        quality: 90,
        subsampling: imagia::Subsampling::S444,
    };
    let inks = with_profile("inks.jpg", imagia::ColorType::Cmyk, cmyk, *b"CMYK");
    let rgb = with_profile("rgb.png", imagia::ColorType::Rgb, imagia::Encode::Png, *b"RGB ");
    let convert = |input: &std::path::Path, name: &str, more: &[&str]| {
        let output = dir.join(name);
        let args = [&["convert", path(input), path(&output), "--keep-metadata"], more].concat();
        ok(&args);
        output
    };

    assert_eq!(icc_of(&convert(&inks, "a.png", &[])), None);
    let kept = convert(&inks, "b.jpg", &["--keep-cmyk"]);
    assert_eq!(icc_of(&kept), Some(profile(*b"CMYK")));
    let decoded = imagia::Decode::new(&std::fs::read(&kept).unwrap())
        .keep_cmyk(true)
        .run()
        .unwrap();
    assert_eq!(decoded.color(), imagia::ColorType::Cmyk);

    assert_eq!(icc_of(&convert(&rgb, "c.jpg", &[])), Some(profile(*b"RGB ")));
    let bilevel = ["--encoder", "tiff-with", "--compression", "ccitt-g4"];
    assert_eq!(icc_of(&convert(&rgb, "d.tif", &bilevel)), None);
    assert_eq!(icc_of(&convert(&rgb, "e.jpg", &["--encoder", "jpeg-ycck"])), None);
}

#[test]
fn float_files_keep_values_above_one_between_float_formats() {
    let dir = out_dir("float");
    let samples = vec![0.0, 0.25, 7.5, 1.0 / 1024.0, 1.0, 40.0];
    let picture = imagia::FloatImage::new(2, 1, imagia::ColorType::Rgb, samples.clone()).unwrap();
    let input = dir.join("in.tif");
    std::fs::write(&input, picture.encode(imagia::EncodeFloat::Tiff).unwrap()).unwrap();
    for extension in ["exr", "pfm"] {
        let output = dir.join(format!("out.{extension}"));
        ok(&["convert", path(&input), path(&output)]);
        let back = imagia::decode_float(&std::fs::read(&output).unwrap()).unwrap();
        assert_eq!(back.data(), samples, "{extension}");
    }
}
