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
    assert!(files > 100, "{files} files");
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
fn float_hdr_converts_to_float_ktx2() {
    let dir = out_dir("float_ktx2");
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/corpus/hdr/src00-64x48-rgb-float.hdr");
    let output = dir.join("out.ktx2");
    let result = run(&["convert", path(&input), path(&output)]);
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("float -> ktx2"));
    let bytes = std::fs::read(&output).unwrap();
    assert_eq!(&bytes[..12], b"\xABKTX 20\xBB\r\n\x1A\n");
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 106);

    let back = dir.join("back.pfm");
    let result = run(&["convert", path(&output), path(&back)]);
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("float -> pfm"));
    assert!(std::fs::read(&back).unwrap().starts_with(b"PF"));
}

#[test]
fn mips_option_writes_a_ktx2_mip_chain() {
    let dir = out_dir("ktx2_mips");
    let input = small_png(&dir);
    let output = dir.join("mips.ktx2");
    let result = run(&["convert", path(&input), path(&output), "--mips", "true"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let bytes = std::fs::read(&output).unwrap();
    let levels = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
    assert!(levels > 1, "{levels}");

    let float_input = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/corpus/hdr/src00-64x48-rgb-float.hdr");
    let float_output = dir.join("float_mips.ktx2");
    let result = run(&["convert", path(&float_input), path(&float_output), "--mips", "true"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let bytes = std::fs::read(&float_output).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 7);

    let result = run(&["convert", path(&input), path(&dir.join("x.png")), "--mips", "true"]);
    assert!(!result.status.success());

    let block_output = dir.join("block_mips.ktx2");
    let result = run(&[
        "convert",
        path(&input),
        path(&block_output),
        "--encoder",
        "ktx2-block",
        "--mips",
        "true",
    ]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let bytes = std::fs::read(&block_output).unwrap();
    assert!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()) > 1);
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
