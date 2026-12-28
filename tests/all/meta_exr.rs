//! EXIF, XMP and single attributes of `OpenEXR` files, checked against the tools of `OpenEXR` and exiftool.
#![cfg(all(feature = "exr", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{path::PathBuf, process::Command};

use imagia::{
    ColorType, Decode, Encode, EncodeFloat, ExrCompression, FloatImage, Image, Kind, Metadata, MetadataKinds, decode,
    edit_exif, edit_xmp, embed_metadata, inspect, meta::Exif, metadata, read_exif, read_iptc, read_xmp, strip_metadata,
};

const ATTRIBUTES_AT: usize = 8;

fn picture() -> Image {
    let data = (0..50 * 40 * 3).map(|i| (i * 7 % 253) as u8).collect();
    Image::from_u8(50, 40, ColorType::Rgb, data).unwrap()
}

fn attribute(name: &str, kind: &str, value: &[u8]) -> Vec<u8> {
    let mut out = [name.as_bytes(), b"\0", kind.as_bytes(), b"\0"].concat();
    out.extend_from_slice(&i32::try_from(value.len()).unwrap().to_le_bytes());
    out.extend_from_slice(value);
    out
}

fn exif() -> Exif {
    let mut exif = Exif::empty();
    exif.set("Make", "ACME").unwrap();
    exif.set("Orientation", 6_u16).unwrap();
    exif
}

fn tagged(file: &[u8]) -> Vec<u8> {
    let file = edit_exif(file, |e| {
        *e = exif();
        Ok(())
    })
    .unwrap();
    edit_xmp(&file, |x| x.set("dc:rights", "(c) me")).unwrap().into_owned()
}

/// Scanline and tiled files, with one and with several rows per chunk.
fn files() -> Vec<Vec<u8>> {
    let float = FloatImage::from_image(&picture());
    vec![
        picture().encode(Encode::Exr).unwrap(),
        float
            .encode(EncodeFloat::ExrWith {
                half: true,
                compression: ExrCompression::Piz,
            })
            .unwrap(),
        float
            .encode(EncodeFloat::ExrTiled {
                half: true,
                compression: ExrCompression::Zips,
                tile: 16,
            })
            .unwrap(),
    ]
}

/// Files with several parts or levels, which the encoder does not write.
fn corpus_files() -> Vec<Vec<u8>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/exr");
    [
        "maketx-mipmapped",
        "oiiotool-multipart",
        "oiio-half-rgb-tiled32",
        "oiio-half-rgb-dwab",
    ]
    .iter()
    .filter_map(|name| std::fs::read(dir.join(format!("src00-61x37-{name}.exr"))).ok())
    .collect()
}

#[test]
fn blocks_are_added_read_and_stripped_and_the_chunk_offsets_follow() {
    for plain in files().into_iter().chain(corpus_files()) {
        let before = Decode::new(&plain).run_float().unwrap();
        let file = tagged(&plain);
        assert_eq!(
            read_exif(&file).unwrap().unwrap().get("Make").unwrap().as_str(),
            Some("ACME")
        );
        assert!(read_xmp(&file).unwrap().is_some());
        assert!(read_iptc(&file).unwrap().is_none());
        let meta = metadata(&file).unwrap();
        assert_eq!(meta.orientation, Some(imagia::ops::Orientation::Rotate90));
        assert!(meta.xmp.is_some());
        assert_eq!(Decode::new(&file).strict(true).run_float().unwrap(), before);

        let kept = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert_eq!(read_exif(&kept).unwrap().unwrap().entries().len(), 1);
        assert_eq!(metadata(&kept).unwrap().orientation, meta.orientation);
        let stripped = strip_metadata(&kept, MetadataKinds::all()).unwrap();
        assert!(inspect(&stripped).unwrap().segments.is_empty());
        assert_eq!(Decode::new(&stripped).strict(true).run_float().unwrap(), before);
        assert_eq!(stripped, strip_metadata(&plain, MetadataKinds::all()).unwrap());
    }
}

/// Adds `by` to the offsets of the three chunks of [`picture`], whose table lies right before the first of them.
fn with_moved_chunks(mut file: Vec<u8>, by: usize) -> Vec<u8> {
    const TABLE: usize = 3 * 8;
    let offset_at = |file: &[u8], at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap());
    let table = (0..file.len() - TABLE)
        .find(|&at| offset_at(&file, at).checked_add(by as u64) == Some((at + TABLE) as u64))
        .unwrap();
    for at in (table..table + TABLE).step_by(8) {
        let moved = offset_at(&file, at) + by as u64;
        file[at..at + 8].copy_from_slice(&moved.to_le_bytes());
    }
    file
}

#[test]
fn single_attributes_are_listed_by_kind_and_unknown_ones_stay() {
    let plain = picture().encode(Encode::Exr).unwrap();
    let extra = [
        attribute("owner", "string", b"me"),
        attribute("capDate", "string", b"2020:01:02 03:04:05"),
        attribute("Software", "string", b"Program 1"),
        attribute("GPS:LatitudeRef", "string", b"N"),
        attribute("IPTC:City", "string", b"Town"),
        attribute("comments", "string", b"a note"),
        attribute("worldToCamera", "m44f", &[1; 64]),
    ]
    .concat();
    let by = extra.len();
    let mut stale = plain.clone();
    stale.splice(ATTRIBUTES_AT..ATTRIBUTES_AT, extra);
    assert!(
        strip_metadata(&stale, MetadataKinds::privacy()).is_err(),
        "offsets into the headers"
    );
    let file = with_moved_chunks(stale, by);
    let report = inspect(&file).unwrap();
    let listed: Vec<_> = report
        .segments
        .iter()
        .map(|s| (s.kind, s.label, &file[s.payload.clone()]))
        .collect();
    assert_eq!(
        listed,
        [
            (Kind::Exif, "owner", &b"me"[..]),
            (Kind::Exif, "capDate", b"2020:01:02 03:04:05"),
            (Kind::Exif, "Software", b"Program 1"),
            (Kind::Exif, "GPS:", b"N"),
            (Kind::Iptc, "IPTC:", b"Town"),
            (Kind::Comment, "comments", b"a note"),
        ]
    );
    assert!(read_exif(&file).unwrap().is_none());
    let meta = metadata(&file).unwrap();
    assert_eq!(meta.comments, ["a note"]);
    assert_eq!(meta.created.as_deref(), Some("2020-01-02 03:04:05"));
    assert_eq!(meta.software.as_deref(), Some("Program 1"));
    let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
    assert!(inspect(&stripped).unwrap().segments.is_empty());
    assert!(stripped.windows(13).any(|w| w == b"worldToCamera"));
    assert_eq!(decode(&stripped).unwrap(), decode(&plain).unwrap());
}

#[test]
fn embed_metadata_writes_exif_and_xmp_and_refuses_a_profile() {
    let plain = picture().encode(Encode::Exr).unwrap();
    let mut xmp = imagia::Xmp::default();
    xmp.set("dc:rights", "(c) me").unwrap();
    let mut meta = Metadata {
        exif: Some(exif().into_bytes()),
        xmp: Some(xmp.into_bytes()),
        ..Metadata::default()
    };
    let file = embed_metadata(&plain, &meta).unwrap();
    assert_eq!(metadata(&file).unwrap().exif, meta.exif);
    assert_eq!(metadata(&file).unwrap().xmp, meta.xmp);
    assert_eq!(decode(&file).unwrap(), decode(&plain).unwrap());
    meta.icc = Some(vec![0; 200]);
    embed_metadata(&plain, &meta).unwrap_err();
}

#[test]
fn damaged_files_give_errors_not_panics() {
    let file = tagged(&files()[2]);
    for len in 0..file.len().min(1500) {
        let _ = strip_metadata(&file[..len], MetadataKinds::all());
        let _ = metadata(&file[..len]);
    }
    for at in 0..file.len().min(1500) {
        for value in [0, 1, 0x7F, 0xFF] {
            let mut damaged = file.clone();
            damaged[at] = value;
            let _ = strip_metadata(&damaged, MetadataKinds::all());
            let _ = edit_xmp(&damaged, |x| x.set("dc:rights", "someone else"));
        }
    }
}

#[test]
fn other_programs_read_the_edited_files() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/meta_exr");
    std::fs::create_dir_all(&dir).unwrap();
    for (i, plain) in files().into_iter().chain(corpus_files()).enumerate() {
        let (a, b) = (dir.join(format!("{i}_plain.exr")), dir.join(format!("{i}_tagged.exr")));
        std::fs::write(&a, &plain).unwrap();
        std::fs::write(&b, tagged(&plain)).unwrap();
        let Ok(diff) = Command::new("oiiotool").arg("--diff").args([&a, &b]).output() else {
            eprintln!("skipped: no oiiotool");
            return;
        };
        assert!(
            diff.status.success(),
            "{}: {}",
            b.display(),
            String::from_utf8_lossy(&diff.stdout)
        );
        let Ok(listing) = Command::new("exiftool")
            .args(["-s3", "-XMP-dc:Rights"])
            .arg(&b)
            .output()
        else {
            eprintln!("skipped: no exiftool");
            return;
        };
        assert_eq!(
            String::from_utf8_lossy(&listing.stdout).trim(),
            "(c) me",
            "{}",
            b.display()
        );
    }
}
