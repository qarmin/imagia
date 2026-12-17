//! EXIF, XMP, IPTC and ICC of JPEG 2000 (JP2) files: `uuid` boxes and the `colr` box, checked against exiftool.
#![cfg(all(feature = "jpeg2000", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::{Path, PathBuf};

use imagia::{
    ColorType, Encode, Image, Kind, Metadata, MetadataKinds, decode, edit_exif, edit_iptc, edit_xmp, embed_metadata,
    inspect,
    meta::{Exif, Xmp},
    metadata, read_exif, read_iptc, read_xmp, strip_metadata,
};

const BARE_CODESTREAM: [u8; 2] = [0xFF, 0x4F];

fn push_box(out: &mut Vec<u8>, tag: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&u32::try_from(body.len() + 8).unwrap().to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(body);
}

fn jp2() -> Vec<u8> {
    let (w, h) = (40u32, 24u32);
    let data: Vec<u8> = (0..w * h * 3).map(|i| (i * 11 % 251) as u8).collect();
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    let codestream = image.encode(Encode::JPEG2000_DEFAULT).unwrap();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&[0, 3, 7, 7, 0, 0]);
    let mut header = Vec::new();
    push_box(&mut header, *b"ihdr", &ihdr);
    push_box(&mut header, *b"colr", &[1, 0, 0, 0, 0, 0, 16]);
    let mut out = b"\0\0\0\x0cjP  \r\n\x87\n".to_vec();
    push_box(&mut out, *b"ftyp", b"jp2 \0\0\0\0jp2 ");
    push_box(&mut out, *b"jp2h", &header);
    push_box(&mut out, *b"jp2c", &codestream);
    out
}

fn exif() -> Exif {
    let mut exif = Exif::empty();
    exif.set("Make", "ACME").unwrap();
    exif.set("Orientation", 6_u16).unwrap();
    exif
}

fn tagged() -> Vec<u8> {
    let bytes = jp2();
    let bytes = edit_exif(&bytes, |e| {
        *e = exif();
        Ok(())
    })
    .unwrap()
    .into_owned();
    let bytes = edit_xmp(&bytes, |x| x.set("dc:rights", "(c) me")).unwrap().into_owned();
    edit_iptc(&bytes, |i| i.set("Keywords", &["one", "two"]))
        .unwrap()
        .into_owned()
}

#[test]
fn blocks_are_added_read_stripped_and_the_picture_stays() {
    let plain = jp2();
    assert!(inspect(&plain).unwrap().segments.is_empty());
    let file = tagged();
    let report = inspect(&file).unwrap();
    let kinds: Vec<_> = report.segments.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [Kind::Exif, Kind::Xmp, Kind::Iptc]);
    assert_eq!(
        read_exif(&file).unwrap().unwrap().get("Make").unwrap().as_str(),
        Some("ACME")
    );
    assert!(read_xmp(&file).unwrap().is_some());
    assert_eq!(read_iptc(&file).unwrap().unwrap().get("Keywords"), ["one", "two"]);
    let meta = metadata(&file).unwrap();
    assert_eq!(meta.orientation, Some(imagia::ops::Orientation::Rotate90));
    assert!(meta.xmp.is_some() && meta.iptc.is_some());
    assert_eq!(decode(&file).unwrap(), decode(&plain).unwrap());

    let stripped = strip_metadata(&file, MetadataKinds::privacy() | MetadataKinds::ORIENTATION).unwrap();
    assert!(inspect(&stripped).unwrap().segments.is_empty());
    assert_eq!(decode(&stripped).unwrap(), decode(&plain).unwrap());
    let kept = strip_metadata(&file, MetadataKinds::XMP).unwrap();
    assert_eq!(
        inspect(&kept).unwrap().kinds(),
        MetadataKinds::EXIF | MetadataKinds::IPTC
    );
}

#[test]
fn an_unchanged_block_leaves_the_file_alone_and_a_bare_codestream_is_refused() {
    let file = tagged();
    let again = edit_xmp(&file, |x| x.set("dc:rights", "(c) me")).unwrap();
    assert!(matches!(again, std::borrow::Cow::Borrowed(_)));
    let wrapped = jp2();
    let start = wrapped.windows(2).position(|w| w == BARE_CODESTREAM).unwrap();
    edit_xmp(&wrapped[start..], |x| x.set("dc:rights", "x")).unwrap_err();
}

#[test]
fn embed_metadata_writes_every_kind() {
    let exif = exif();
    let meta = Metadata {
        exif: Some(exif.as_bytes().to_vec()),
        xmp: Some(Xmp::default().as_bytes().to_vec()),
        icc: Some(vec![0xAA; 300]),
        ..Metadata::default()
    };
    let file = embed_metadata(&jp2(), &meta).unwrap();
    let back = metadata(&file).unwrap();
    assert_eq!(back.icc, meta.icc);
    assert_eq!(back.orientation, Some(imagia::ops::Orientation::Rotate90));
    assert_eq!(decode(&file).unwrap().width(), 40);
}

fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_jp2")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn exiftool_reads_what_we_wrote_and_we_read_what_exiftool_wrote() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let d = dir("exiftool");
    let ours = d.join("ours.jp2");
    std::fs::write(&ours, tagged()).unwrap();
    let out = crate::external::command("exiftool")
        .args([
            "-a",
            "-G1",
            "-s",
            "-validate",
            "-warning",
            "-Make",
            "-Rights",
            "-Keywords",
        ])
        .arg(&ours)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("ACME") && text.contains("(c) me") && text.contains("one"),
        "{text}"
    );
    assert!(!text.contains("Error") && !text.contains("Warning"), "{text}");

    let theirs = d.join("theirs.jp2");
    let status = crate::external::command("exiftool")
        .args(["-Make=Other", "-XMP-dc:Title=T", "-IPTC:Keywords=k", "-o"])
        .arg(&theirs)
        .arg(ours.with_file_name("ours.jp2"))
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let file = std::fs::read(&theirs).unwrap();
    assert_eq!(
        read_exif(&file).unwrap().unwrap().get("Make").unwrap().as_str(),
        Some("Other")
    );
    assert!(read_xmp(&file).unwrap().is_some());
    assert_eq!(read_iptc(&file).unwrap().unwrap().get("Keywords"), ["k"]);
}
