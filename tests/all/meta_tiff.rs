//! Metadata of TIFF and `BigTIFF` files: listing, stripping and editing without touching the image data.
#![cfg(all(feature = "tiff", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::{Path, PathBuf};

use imagia::{
    ColorType, Encode, Image, Kind, MetadataKinds, decode, edit_exif, edit_iptc, edit_xmp, inspect,
    meta::{Ifd, Iptc, Tag},
    read_exif, read_iptc, read_xmp, strip_metadata, strip_metadata_file,
};

fn have(tool: &str, arg: &str) -> bool {
    crate::external::command(tool).arg(arg).output().is_ok()
}

fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_tiff")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tiff() -> Vec<u8> {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(40, 24, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Tiff)
        .unwrap()
}

fn exiftool(path: &Path, args: &[&str]) -> String {
    let out = crate::external::command("exiftool")
        .args(args)
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn tag(path: &Path, args: &[&str]) {
    let mut all = vec!["-q", "-m", "-overwrite_original"];
    all.extend_from_slice(args);
    assert!(
        crate::external::command("exiftool")
            .args(all)
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

const TAGS: &[&str] = &[
    "-Artist=Somebody",
    "-ImageDescription=secret words",
    "-Copyright=Me",
    "-Make=Maker",
    "-Model=Model",
    "-Software=Soft",
    "-DateTimeOriginal=2020:01:02 03:04:05",
    "-ISO=200",
    "-GPSLatitude=10.5",
    "-GPSLatitudeRef=N",
    "-XMP-dc:Creator=Alice",
    "-IPTC:Keywords=hidden",
    "-Orientation#=6",
];

fn listing(path: &Path) -> String {
    exiftool(path, &["-a", "-G1", "-s", "-charset", "iptc=UTF8"])
}

fn check_stripped(path: &Path, original: &[u8]) {
    let listing = listing(path);
    for gone in [
        "Somebody",
        "secret words",
        "Maker",
        "Soft",
        "2020:01:02",
        "hidden",
        "Alice",
        "GPSLatitude",
        "ISO",
    ] {
        assert!(!listing.contains(gone), "{gone} survived\n{listing}");
    }
    assert!(listing.contains("Rotate 90 CW"), "orientation is kept\n{listing}");
    let stripped = std::fs::read(path).unwrap();
    assert!(stripped.len() <= original.len());
    assert_eq!(decode(&stripped).unwrap(), decode(original).unwrap());
}

#[test]
fn classic_tiff_is_stripped_in_place() {
    if !have("exiftool", "-ver") {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let d = dir("classic");
    let path = d.join("a.tif");
    std::fs::write(&path, tiff()).unwrap();
    tag(&path, TAGS);
    let original = std::fs::read(&path).unwrap();
    let report = inspect(&original).unwrap();
    for kind in [Kind::Exif, Kind::Comment, Kind::Xmp, Kind::Iptc] {
        assert!(report.segments_of(kind).count() > 0, "{kind:?}");
    }
    assert!(strip_metadata_file(&path, MetadataKinds::privacy()).unwrap());
    check_stripped(&path, &original);
    assert!(!strip_metadata_file(&path, MetadataKinds::privacy()).unwrap());
    let kept = strip_metadata(&original, MetadataKinds::XMP).unwrap();
    assert!(read_xmp(&kept).unwrap().is_none());
    assert_eq!(
        read_exif(&kept).unwrap().unwrap().get("Artist").unwrap().as_str(),
        Some("Somebody")
    );
    let all = strip_metadata(&original, MetadataKinds::all()).unwrap();
    assert!(read_exif(&all).unwrap().unwrap().orientation().is_none());
}

#[test]
fn big_tiff_and_multi_page_files_are_stripped() {
    if !have("exiftool", "-ver") || !have("magick", "-version") {
        eprintln!("exiftool or ImageMagick not installed, skipped");
        return;
    }
    let d = dir("big");
    let source = d.join("a.tif");
    std::fs::write(&source, tiff()).unwrap();
    tag(&source, TAGS);
    let big = d.join("big.tif");
    let multi = d.join("multi.tif");
    assert!(
        crate::external::command("magick")
            .arg(&source)
            .arg(format!("tiff64:{}", big.display()))
            .status()
            .unwrap()
            .success()
    );
    assert!(
        crate::external::command("magick")
            .arg(&source)
            .arg(&source)
            .arg(&multi)
            .status()
            .unwrap()
            .success()
    );
    for (name, path) in [("bigtiff", &big), ("multi", &multi)] {
        let original = std::fs::read(path).unwrap();
        let before = listing(path);
        assert!(
            before.contains("secret words") && before.contains("hidden") && before.contains("Alice"),
            "{name}: ImageMagick kept the tags\n{before}"
        );
        assert!(
            inspect(&original).unwrap().kinds().contains(MetadataKinds::XMP),
            "{name}"
        );
        assert!(strip_metadata_file(path, MetadataKinds::privacy()).unwrap(), "{name}");
        let after = listing(path);
        assert!(
            !after.contains("secret words") && !after.contains("hidden") && !after.contains("Alice"),
            "{name}\n{after}"
        );
        assert!(after.contains("Rotate 90 CW"), "{name}");
        let stripped = std::fs::read(path).unwrap();
        if let (Ok(a), Ok(b)) = (decode(&stripped), decode(&original)) {
            assert_eq!(a, b, "{name}");
        }
    }
    let pages = crate::external::command("magick")
        .arg("identify")
        .arg(&multi)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&pages.stdout).lines().count(),
        2,
        "both pages survive"
    );
}

#[test]
fn tags_of_a_tiff_are_edited() {
    let file = tiff();
    let pixels = decode(&file).unwrap();
    let edited = edit_exif(&file, |e| {
        e.set("Artist", "Somebody")?;
        e.set("GPS:GPSLatitudeRef", "N")?;
        e.set("ImageWidth", 1_u32).unwrap_err();
        e.remove("ImageWidth").unwrap_err();
        Ok(())
    })
    .unwrap();
    let exif = read_exif(&edited).unwrap().unwrap();
    assert_eq!(exif.get("Artist").unwrap().as_str(), Some("Somebody"));
    assert_eq!(exif.get("ImageWidth").unwrap().as_u32(), Some(40));
    assert_eq!(decode(&edited).unwrap(), pixels);

    let with_xmp = edit_xmp(&edited, |x| x.set("dc:creator", ["Me"].as_slice())).unwrap();
    assert_eq!(
        read_xmp(&with_xmp)
            .unwrap()
            .unwrap()
            .get("dc:creator")
            .unwrap()
            .as_text(),
        Some("Me")
    );
    let with_iptc = edit_iptc(&with_xmp, |i| i.set("Keywords", &["k1", "k2"])).unwrap();
    assert_eq!(read_iptc(&with_iptc).unwrap().unwrap().get("Keywords"), ["k1", "k2"]);
    assert_eq!(decode(&with_iptc).unwrap(), pixels);
    let without = edit_iptc(&with_iptc, |i| {
        i.clear();
        Ok(())
    })
    .unwrap();
    assert!(read_iptc(&without).unwrap().is_none());
    assert_eq!(
        read_xmp(&without)
            .unwrap()
            .unwrap()
            .get("dc:creator")
            .unwrap()
            .as_text(),
        Some("Me")
    );
    let _ = Iptc::default();

    if have("exiftool", "-ver") {
        let d = dir("edit");
        let path = d.join("a.tif");
        std::fs::write(&path, &with_iptc).unwrap();
        let text = listing(&path);
        assert!(
            text.contains("Somebody") && text.contains("k1") && text.contains("Me"),
            "{text}"
        );
    }
}

#[test]
fn damaged_tiffs_give_errors_not_panics() {
    let d = dir("damaged");
    let path = d.join("a.tif");
    std::fs::write(&path, tiff()).unwrap();
    if have("exiftool", "-ver") {
        tag(&path, TAGS);
    }
    let file = std::fs::read(&path).unwrap();
    for cut in (0..file.len()).step_by(5) {
        let _ = strip_metadata(&file[..cut], MetadataKinds::all());
        let _ = edit_exif(&file[..cut], |e| e.set("Artist", "x"));
    }
    let mut broken = file;
    for i in 0..broken.len().min(400) {
        broken[i] ^= 0xA5;
        let _ = strip_metadata(&broken, MetadataKinds::all());
        let _ = edit_exif(&broken, |e| e.set("Artist", "x"));
        broken[i] ^= 0xA5;
    }
}

#[test]
fn metadata_struct_carries_iptc_of_tiff() {
    let with_iptc = edit_iptc(&tiff(), |i| i.set("Keywords", &["k1", "k2"]))
        .unwrap()
        .into_owned();
    let meta = imagia::metadata(&with_iptc).unwrap();
    let iptc = meta.iptc.clone().expect("iptc read from the TIFF");
    assert_eq!(Iptc::parse(&iptc).unwrap().get("Keywords"), ["k1", "k2"]);

    let embedded = imagia::embed_metadata(&tiff(), &meta).unwrap();
    assert_eq!(read_iptc(&embedded).unwrap().unwrap().get("Keywords"), ["k1", "k2"]);
    assert_eq!(decode(&embedded).unwrap(), decode(&tiff()).unwrap());
}

#[test]
fn icc_and_xmp_are_embedded_in_big_tiff_files() {
    let image = Image::from_u8(
        40,
        24,
        ColorType::Rgb,
        (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect(),
    )
    .unwrap();
    let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator><rdf:Seq><rdf:li>Bob</rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF></x:xmpmeta>"#.to_vec();
    let xmp2 = String::from_utf8(xmp.clone())
        .unwrap()
        .replace("Bob", "Carol")
        .into_bytes();
    let icc: Vec<u8> = (0..300).map(|i| (i * 7 % 256) as u8).collect();
    {
        let compression = imagia::TiffCompression::None;
        let plain = image
            .encode(Encode::BigTiff {
                compression,
                tile: None,
            })
            .unwrap();
        let meta = imagia::Metadata {
            icc: Some(icc.clone()),
            xmp: Some(xmp.clone()),
            ..Default::default()
        };
        let tagged = imagia::embed_metadata(&plain, &meta).unwrap();
        assert_eq!(&tagged[2..4], &43u16.to_le_bytes());
        let back = imagia::metadata(&tagged).unwrap();
        assert_eq!(back.icc.as_deref(), Some(icc.as_slice()));
        assert_eq!(back.xmp.as_deref(), Some(xmp.as_slice()));
        assert_eq!(decode(&tagged).unwrap(), decode(&plain).unwrap());
        let replaced = imagia::embed_metadata(
            &tagged,
            &imagia::Metadata {
                xmp: Some(xmp2.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        let back = imagia::metadata(&replaced).unwrap();
        assert_eq!(back.icc.as_deref(), Some(icc.as_slice()));
        assert_eq!(back.xmp.as_deref(), Some(xmp2.as_slice()));
        let with_iptc = edit_iptc(&replaced, |i| i.set("Keywords", &["k1", "k2"]))
            .unwrap()
            .into_owned();
        assert_eq!(read_iptc(&with_iptc).unwrap().unwrap().get("Keywords"), ["k1", "k2"]);
        let cleared = edit_iptc(&with_iptc, |i| {
            *i = Iptc::default();
            Ok(())
        })
        .unwrap()
        .into_owned();
        assert!(read_iptc(&cleared).unwrap().is_none());
        let no_xmp = edit_xmp(&cleared, |x| {
            *x = imagia::meta::Xmp::default();
            Ok(())
        })
        .unwrap()
        .into_owned();
        assert!(imagia::metadata(&no_xmp).unwrap().xmp.is_none());
        assert_eq!(imagia::metadata(&no_xmp).unwrap().icc.as_deref(), Some(icc.as_slice()));
        assert_eq!(decode(&no_xmp).unwrap(), decode(&plain).unwrap());
        if have("exiftool", "-ver") {
            let d = dir("big_embed");
            let path = d.join("tagged.tif");
            std::fs::write(&path, &tagged).unwrap();
            let listing = exiftool(&path, &["-a", "-G1", "-s"]);
            assert!(listing.contains("Bob"), "{listing}");
            assert!(listing.contains("ICC") || listing.contains("Profile"), "{listing}");
        }
        imagia::embed_metadata(
            &plain,
            &imagia::Metadata {
                exif: Some(vec![0; 8]),
                ..Default::default()
            },
        )
        .unwrap_err();
    }
}

#[test]
fn exif_tags_are_edited_in_big_tiff_files() {
    let image = Image::from_u8(
        40,
        24,
        ColorType::Rgb,
        (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect(),
    )
    .unwrap();
    let plain = image
        .encode(Encode::BigTiff {
            compression: imagia::TiffCompression::None,
            tile: None,
        })
        .unwrap();
    assert!(
        read_exif(&plain)
            .unwrap()
            .unwrap()
            .entries()
            .iter()
            .all(|e| !e.removable() || e.tag.ifd != Ifd::Exif)
    );
    let edited = edit_exif(&plain, |e| {
        e.set(Tag::MAKE, "Imagia Cameras")?;
        e.set(Tag::ORIENTATION, 6_u16)?;
        e.set(Tag::DATE_TIME_ORIGINAL, "2024:05:06 07:08:09")?;
        e.set(Tag::GPS_LATITUDE, vec![(52, 1), (13, 1), (0, 1)])
    })
    .unwrap()
    .into_owned();
    assert_eq!(decode(&edited).unwrap(), decode(&plain).unwrap());
    let exif = read_exif(&edited).unwrap().unwrap();
    assert_eq!(exif.make().as_deref(), Some("Imagia Cameras"));
    assert_eq!(exif.date_time_original().as_deref(), Some("2024:05:06 07:08:09"));
    assert_eq!(exif.get(Tag::ORIENTATION).and_then(|v| v.as_u32()), Some(6));
    assert!(exif.get(Tag::GPS_LATITUDE).is_some());
    assert_eq!(
        imagia::metadata(&edited).unwrap().orientation,
        Some(imagia::ops::Orientation::from_exif(6).unwrap())
    );
    let unchanged = edit_exif(&edited, |e| e.set(Tag::MAKE, "Imagia Cameras")).unwrap();
    assert!(matches!(unchanged, std::borrow::Cow::Borrowed(_)));
    let removed = edit_exif(&edited, |e| {
        e.remove(Tag::MAKE)?;
        e.remove(Tag::DATE_TIME_ORIGINAL).map(drop)
    })
    .unwrap()
    .into_owned();
    let exif = read_exif(&removed).unwrap().unwrap();
    assert!(exif.make().is_none() && exif.date_time_original().is_none());
    assert!(exif.get(Tag::GPS_LATITUDE).is_some());

    let embedded = imagia::embed_metadata(
        &plain,
        &imagia::Metadata {
            exif: Some(read_exif(&edited).unwrap().unwrap().into_bytes()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        read_exif(&embedded).unwrap().unwrap().make().as_deref(),
        Some("Imagia Cameras")
    );
    if have("exiftool", "-ver") {
        let d = dir("big_exif");
        let path = d.join("exif.tif");
        std::fs::write(&path, &edited).unwrap();
        let listing = exiftool(&path, &["-a", "-G1", "-s"]);
        for expected in ["Imagia Cameras", "2024:05:06 07:08:09"] {
            assert!(listing.contains(expected), "{expected} in {listing}");
        }
        // ExifTool 13.50 names tag 2 of a BigTIFF GPS directory InteropVersion (docs/EXTERNAL_DEPS.md)
        let latitude = listing.contains("GPSLatitude")
            || listing.contains("[GPSInfo]       InteropVersion                  : 52 13 0");
        assert!(latitude, "GPS latitude in {listing}");
    }
}
