//! `inspect` and `strip_metadata`: the right blocks go, the rest of the file (pixels included) stays.
#![cfg(all(
    feature = "jpeg",
    feature = "png",
    feature = "webp",
    feature = "gif",
    feature = "jxl"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

use imagia::{
    ColorType, Encode, Format, Image, Kind, Metadata, MetadataKinds, Subsampling, decode, embed_metadata, inspect,
    strip_metadata, strip_metadata_file, strip_metadata_in_place,
};

fn exif_with_orientation(value: u16) -> Vec<u8> {
    let mut v = b"II*\0\x08\0\0\0".to_vec();
    v.extend_from_slice(&[1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    v.extend_from_slice(&value.to_le_bytes());
    v.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    v
}

fn image() -> Image {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(40, 24, ColorType::Rgb, data).unwrap()
}

fn with_metadata(file: &[u8]) -> Vec<u8> {
    let meta = Metadata {
        exif: Some(exif_with_orientation(6)),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        icc: None,
        ..Metadata::default()
    };
    embed_metadata(file, &meta).unwrap()
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let image = image();
    let jpeg = Encode::Jpeg {
        quality: 90,
        subsampling: Subsampling::S444,
    };
    vec![
        ("jpeg", with_metadata(&image.encode(jpeg).unwrap())),
        ("png", with_metadata(&image.encode(Encode::Png).unwrap())),
        ("webp", with_metadata(&image.encode(Encode::Webp).unwrap())),
        (
            "webp-lossy",
            with_metadata(&image.encode(Encode::WebpLossy { quality: 80 }).unwrap()),
        ),
        ("jxl", with_metadata(&image.encode(Encode::Jxl).unwrap())),
    ]
}

#[test]
fn exif_and_xmp_are_removed_and_orientation_is_kept() {
    for (name, file) in files() {
        let report = inspect(&file).unwrap();
        assert!(
            report.kinds().contains(MetadataKinds::EXIF | MetadataKinds::XMP),
            "{name}"
        );
        let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert!(matches!(stripped, Cow::Owned(_)), "{name}");
        let after = inspect(&stripped).unwrap();
        assert!(!after.kinds().contains(MetadataKinds::XMP), "{name}");
        let exif: Vec<_> = after.segments_of(Kind::Exif).collect();
        assert_eq!(exif.len(), 1, "{name}: a minimal EXIF block with the orientation stays");
        assert!(exif[0].range.len() < 60, "{name}");
        assert_eq!(
            imagia::metadata(&stripped).unwrap().orientation,
            imagia::metadata(&file).unwrap().orientation,
            "{name}"
        );
        assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap(), "{name}");

        let again = strip_metadata(&stripped, MetadataKinds::privacy()).unwrap();
        assert!(
            matches!(again, Cow::Borrowed(_)),
            "{name}: stripping twice changes nothing"
        );

        let everything = strip_metadata(&file, MetadataKinds::all()).unwrap();
        assert!(inspect(&everything).unwrap().segments.is_empty(), "{name}");
        assert_eq!(decode(&everything).unwrap(), decode(&file).unwrap(), "{name}");
    }
}

#[test]
fn files_without_metadata_are_borrowed() {
    let plain = image().encode(Encode::Png).unwrap();
    assert!(matches!(
        strip_metadata(&plain, MetadataKinds::all()).unwrap(),
        Cow::Borrowed(_)
    ));
    let mut copy = plain.clone();
    assert!(!strip_metadata_in_place(&mut copy, MetadataKinds::all()).unwrap());
    assert_eq!(copy, plain);
    let bmp = image().encode(Encode::Bmp).unwrap();
    assert!(matches!(
        strip_metadata(&bmp, MetadataKinds::all()).unwrap(),
        Cow::Borrowed(_)
    ));
}

#[test]
fn only_the_asked_kinds_are_removed() {
    let (_, file) = files().remove(0);
    let stripped = strip_metadata(&file, MetadataKinds::XMP).unwrap();
    let kinds = inspect(&stripped).unwrap().kinds();
    assert!(kinds.contains(MetadataKinds::EXIF));
    assert!(!kinds.contains(MetadataKinds::XMP));
}

#[test]
fn in_place_and_file_variants_match() {
    let (_, file) = files().remove(1);
    let expected = strip_metadata(&file, MetadataKinds::all()).unwrap().into_owned();
    let mut copy = file.clone();
    assert!(strip_metadata_in_place(&mut copy, MetadataKinds::all()).unwrap());
    assert_eq!(copy, expected);

    let dir = test_dir("file_variant");
    let path = dir.join("a.png");
    std::fs::write(&path, &file).unwrap();
    assert!(strip_metadata_file(&path, MetadataKinds::all()).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert!(!strip_metadata_file(&path, MetadataKinds::all()).unwrap());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file is left");
}

#[test]
fn gif_comments_are_removed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/gif");
    let file = std::fs::read(dir.join("src00-61x37-comment-extension.gif")).unwrap();
    let report = inspect(&file).unwrap();
    assert!(report.segments_of(Kind::Comment).count() > 0);
    let stripped = strip_metadata(&file, MetadataKinds::COMMENTS).unwrap();
    assert_eq!(inspect(&stripped).unwrap().segments_of(Kind::Comment).count(), 0);
    assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap());
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn corpus_files_keep_their_pixels() {
    let mut paths = Vec::new();
    collect(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus"), &mut paths);
    let mut checked = 0;
    for path in paths {
        let Ok(file) = std::fs::read(&path) else { continue };
        let Some(format) = Format::detect(&file) else { continue };
        if !matches!(
            format,
            Format::Jpeg | Format::Png | Format::Webp | Format::Gif | Format::Jxl
        ) {
            continue;
        }
        let Ok(before) = decode(&file) else { continue };
        let stripped =
            strip_metadata(&file, MetadataKinds::all()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(inspect(&stripped).unwrap().segments.is_empty(), "{}", path.display());
        assert_eq!(decode(&stripped).unwrap(), before, "{}", path.display());
        checked += 1;
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn damaged_files_give_errors_not_panics() {
    for (_, file) in files() {
        for cut in (0..file.len()).step_by(7) {
            let _ = strip_metadata(&file[..cut], MetadataKinds::all());
            let _ = inspect(&file[..cut]);
        }
        let mut broken = file;
        for i in (20..broken.len().min(400)).step_by(3) {
            broken[i] ^= 0x5A;
            let _ = strip_metadata(&broken, MetadataKinds::all());
            broken[i] ^= 0x5A;
        }
    }
}

fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_strip")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn exiftool(path: &Path) -> Option<String> {
    let out = crate::external::command("exiftool")
        .args(["-a", "-G1", "-s"])
        .arg(path)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn exiftool_agrees_about_what_is_left() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let dir = test_dir("exiftool");
    let image = image();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let sources = [
        ("a.jpg", jpeg),
        ("a.png", image.encode(Encode::Png).unwrap()),
        ("a.webp", image.encode(Encode::Webp).unwrap()),
        ("a.jxl", image.encode(Encode::Jxl).unwrap()),
    ];
    for (name, bytes) in sources {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        let status = crate::external::command("exiftool")
            .args([
                "-q",
                "-m",
                "-overwrite_original",
                "-Artist=Somebody",
                "-Comment=hello",
                "-XMP-dc:Creator=Somebody",
                "-Orientation#=6",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
        let original = std::fs::read(&path).unwrap();
        let listing = exiftool(&path).unwrap();
        assert!(
            listing.contains("Somebody"),
            "{name}: exiftool wrote the tags\n{listing}"
        );

        assert!(strip_metadata_file(&path, MetadataKinds::privacy()).unwrap(), "{name}");
        let listing = exiftool(&path).unwrap();
        assert!(!listing.contains("Somebody"), "{name}\n{listing}");
        assert!(!listing.contains("hello"), "{name}\n{listing}");
        assert!(
            listing.contains("Orientation") && listing.contains("Rotate 90 CW"),
            "{name}\n{listing}"
        );
        let stripped = std::fs::read(&path).unwrap();
        assert_eq!(decode(&stripped).unwrap(), decode(&original).unwrap(), "{name}");
    }
}

fn png_with_text_chunk(png: &[u8], keyword: &[u8], compress: bool, tiff: &[u8]) -> Vec<u8> {
    let mut text = format!("\nexif\n{:8}\n", tiff.len() + 6).into_bytes();
    let hex = exif_hex(tiff);
    for line in hex.as_bytes().chunks(72) {
        text.extend_from_slice(line);
        text.push(b'\n');
    }
    let mut body = keyword.to_vec();
    body.push(0);
    if compress {
        body.push(0);
        body.extend(miniz_oxide::deflate::compress_to_vec_zlib(&text, 6));
    } else {
        body.extend(text);
    }
    let mut out = png[..33].to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(if compress { b"zTXt" } else { b"tEXt" });
    out.extend(&body);
    out.extend([0; 4]);
    out.extend(&png[33..]);
    out
}

fn png_with_itxt_chunk(png: &[u8], compress: bool, tiff: &[u8]) -> Vec<u8> {
    let mut text = format!("\nexif\n{:8}\n", tiff.len() + 6).into_bytes();
    let hex = exif_hex(tiff);
    text.extend_from_slice(hex.as_bytes());
    text.push(b'\n');
    let mut body = b"Raw profile type exif\0".to_vec();
    body.extend([u8::from(compress), 0, b'e', b'n', 0, b'x', 0]);
    if compress {
        body.extend(miniz_oxide::deflate::compress_to_vec_zlib(&text, 6));
    } else {
        body.extend(text);
    }
    let mut out = png[..33].to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(b"iTXt");
    out.extend(&body);
    out.extend([0; 4]);
    out.extend(&png[33..]);
    out
}

#[test]
fn imagemagick_raw_profile_itxt_chunks_keep_the_orientation() {
    let plain = image().encode(Encode::Png).unwrap();
    let tiff = exif_with_orientation(6);
    let expected = imagia::metadata(&with_metadata(&plain)).unwrap().orientation;
    assert!(expected.is_some());
    for compress in [false, true] {
        let file = png_with_itxt_chunk(&plain, compress, &tiff);
        assert_eq!(imagia::metadata(&file).unwrap().orientation, expected);
        let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert!(stripped.len() < file.len());
        assert_eq!(imagia::metadata(&stripped).unwrap().orientation, expected);
        assert_eq!(decode(&stripped).unwrap(), decode(&plain).unwrap());
    }
}

#[test]
fn imagemagick_raw_profile_text_chunks_keep_the_orientation() {
    let plain = image().encode(Encode::Png).unwrap();
    let tiff = exif_with_orientation(6);
    let expected = imagia::metadata(&with_metadata(&plain)).unwrap().orientation;
    assert!(expected.is_some());
    for (keyword, compress) in [
        (&b"Raw profile type exif"[..], false),
        (b"Raw profile type exif", true),
        (b"Raw profile type APP1", true),
    ] {
        let file = png_with_text_chunk(&plain, keyword, compress, &tiff);
        assert_eq!(imagia::metadata(&file).unwrap().orientation, expected);
        let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert!(stripped.len() < file.len());
        assert_eq!(imagia::metadata(&stripped).unwrap().orientation, expected);
        assert_eq!(decode(&stripped).unwrap(), decode(&plain).unwrap());
    }
}

/// A Brotli stream of one uncompressed meta-block.
fn brotli_stored(data: &[u8]) -> Vec<u8> {
    let head = ((data.len() as u32 - 1) << 4) | (1 << 20);
    let mut out = head.to_le_bytes()[..3].to_vec();
    out.extend(data);
    out.push(0x03);
    out
}

#[test]
fn brotli_compressed_jxl_exif_keeps_the_orientation() {
    let plain = image().encode(Encode::Jxl).unwrap();
    let container = if plain.starts_with(&[0xFF, 0x0A]) {
        let mut c = vec![0, 0, 0, 12, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A];
        c.extend([
            0, 0, 0, 20, b'f', b't', b'y', b'p', b'j', b'x', b'l', b' ', 0, 0, 0, 0, b'j', b'x', b'l', b' ',
        ]);
        c.extend(((plain.len() + 8) as u32).to_be_bytes());
        c.extend(b"jxlc");
        c.extend(&plain);
        c
    } else {
        plain.clone()
    };
    let mut exif = vec![0; 4];
    exif.extend(exif_with_orientation(6));
    let mut body = b"Exif".to_vec();
    body.extend(brotli_stored(&exif));
    let mut file = container;
    file.extend(((body.len() + 8) as u32).to_be_bytes());
    file.extend(b"brob");
    file.extend(&body);
    let expected = imagia::metadata(&with_metadata(&plain)).unwrap().orientation;
    assert!(expected.is_some());
    let meta = imagia::metadata(&file).unwrap();
    assert_eq!(meta.orientation, expected);
    assert!(meta.exif.is_some());
    let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
    assert!(stripped.len() < file.len());
    assert_eq!(imagia::metadata(&stripped).unwrap().orientation, expected);
    assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap());
}

#[test]
fn cjxl_written_brotli_exif_box_is_read_and_kept() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/jxl_meta/cjxl_brob_exif.jxl");
    let file = std::fs::read(path).unwrap();
    let meta = imagia::metadata(&file).unwrap();
    assert_eq!(meta.orientation.map(|o| o as u8), Some(6));
    let exif = meta.exif.unwrap();
    assert!(exif.windows(9).any(|w| w == b"TestMaker"));
    let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
    assert_eq!(imagia::metadata(&stripped).unwrap().orientation, meta.orientation);
    assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap());
}

#[test]
fn stripping_icc_from_jxl_rewrites_the_header_and_keeps_the_pixels() {
    for name in ["cjxl_icc_rgb", "cjxl_icc_gray", "cjxl_icc_rgb_container"] {
        let path = format!("{}/tests/data/jxl_meta/{name}.jxl", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read(path).unwrap();
        let icc = imagia::metadata(&file).unwrap().icc.unwrap();
        assert!(icc.len() > 500, "{name}");
        let stripped = strip_metadata(&file, MetadataKinds::ICC).unwrap();
        assert!(stripped.len() < file.len() - 100, "{name}: {} bytes", stripped.len());
        assert_eq!(imagia::metadata(&stripped).unwrap().icc, None, "{name}");
        assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap(), "{name}");
        assert!(
            matches!(strip_metadata(&stripped, MetadataKinds::ICC).unwrap(), Cow::Borrowed(_)),
            "{name}"
        );
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_icc_strip");
        std::fs::create_dir_all(&dir).unwrap();
        let (input, output) = (dir.join(format!("{name}.jxl")), dir.join(format!("{name}.png")));
        std::fs::write(&input, &*stripped).unwrap();
        let Ok(run) = crate::external::command("djxl").arg(&input).arg(&output).output() else {
            continue;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
    }
}

fn exif_hex<'a>(tiff: impl IntoIterator<Item = &'a u8>) -> String {
    use std::fmt::Write;
    b"Exif\0\0".iter().chain(tiff).fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}
