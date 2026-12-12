//! Reading and changing EXIF tags: by name and by tag, in blocks and in files, checked against exiftool.
#![cfg(all(
    feature = "jpeg",
    feature = "png",
    feature = "webp",
    feature = "jxl",
    feature = "metadata"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use imagia::meta::{Exif, Ifd, Tag, Value};
use imagia::{
    ColorType, Encode, Image, Kind, Metadata, MetadataKinds, Subsampling, decode, edit_exif, edit_exif_file,
    embed_metadata, inspect, read_exif, strip_metadata,
};

fn image() -> Image {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(40, 24, ColorType::Rgb, data).unwrap()
}

fn rationals(v: &[u32]) -> Value {
    Value::Rational(v.iter().map(|&n| (n, 1)).collect())
}

fn sample() -> Exif {
    let mut exif = Exif::empty();
    exif.set("Make", "ACME").unwrap();
    exif.set("Model", "Camera 9000").unwrap();
    exif.set("Orientation", 6_u16).unwrap();
    exif.set("ISOSpeedRatings", 400_u32).unwrap();
    exif.set("ExifIFD:DateTimeOriginal", "2024:05:06 07:08:09").unwrap();
    exif.set("GPS:GPSLatitudeRef", "N").unwrap();
    exif.set("GPS:GPSLatitude", rationals(&[52, 13, 30])).unwrap();
    exif.set("GPS:GPSLongitudeRef", "W").unwrap();
    exif.set("GPS:GPSLongitude", rationals(&[21, 0, 45])).unwrap();
    exif
}

#[test]
fn tags_are_set_and_read_back() {
    let exif = Exif::parse(sample().as_bytes()).unwrap();
    assert_eq!(exif.get("Make").unwrap().as_str(), Some("ACME"));
    assert_eq!(exif.get(Tag::MODEL).unwrap().as_str(), Some("Camera 9000"));
    assert_eq!(exif.orientation(), Some(6));
    assert_eq!(exif.get("ISOSpeedRatings"), Some(Value::Short(vec![400])));
    assert_eq!(
        exif.get("DateTimeOriginal").unwrap().as_str(),
        Some("2024:05:06 07:08:09")
    );
    let (lat, lon) = exif.gps_position().unwrap();
    assert!(
        (lat - 52.225).abs() < 1e-9 && (lon + 21.0125).abs() < 1e-9,
        "{lat} {lon}"
    );
    assert_eq!(exif.entries().len(), 9 + 2, "tags plus the Exif and GPS pointers");
    assert!(
        exif.entries()
            .iter()
            .any(|e| e.name() == Some("GPSLatitude") && e.tag.ifd == Ifd::Gps)
    );
    assert_eq!(exif.get("NoSuchTag"), None);
}

#[test]
fn invalid_edits_are_refused() {
    let mut exif = sample();
    exif.set("NoSuchTag", "x").unwrap_err();
    exif.set("Orientation", "up").unwrap_err();
    exif.set("Orientation", 70_000_u32).unwrap_err();
    exif.set("StripOffsets", 1_u32).unwrap_err();
    exif.set("ImageWidth", 1_u32).unwrap_err();
    exif.remove("ImageWidth").unwrap_err();
    exif.set("IFD1:Compression", 6_u16).unwrap_err();
    assert!(!exif.remove("Artist").unwrap());
    assert_eq!(exif, sample(), "failed edits change nothing");
}

#[test]
fn values_grow_shrink_and_disappear() {
    let mut exif = sample();
    exif.set("Make", "A much longer name of the maker").unwrap();
    exif.set("Make", "S").unwrap();
    exif.set("Model", "Camera 9000 mark two").unwrap();
    exif.set("Software", "imagia").unwrap();
    exif.set("Artist", "Somebody").unwrap();
    exif.set(Tag::USER_COMMENT, Value::user_comment("zażółć")).unwrap();
    let back = Exif::parse(exif.as_bytes()).unwrap();
    assert_eq!(back.get("Make").unwrap().as_str(), Some("S"));
    assert_eq!(back.get("Model").unwrap().as_str(), Some("Camera 9000 mark two"));
    assert_eq!(back.get("Artist").unwrap().as_str(), Some("Somebody"));
    assert_eq!(
        back.get("UserComment").unwrap().as_user_comment().as_deref(),
        Some("zażółć")
    );
    assert!(exif.remove("Artist").unwrap());
    assert!(exif.remove("Software").unwrap());
    assert!(exif.get("Artist").is_none());
    assert!(!contains(exif.as_bytes(), b"Somebody"), "removed values are zeroed");
    assert!(
        !contains(exif.as_bytes(), b"A much longer"),
        "replaced values are zeroed"
    );
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn maker_note_stays_where_it_is() {
    let note: Vec<u8> = (0..200_u32).map(|i| (i * 7 + 1) as u8).collect();
    let mut exif = sample();
    exif.set(Tag::MAKER_NOTE, Value::Undefined(note.clone())).unwrap();
    let position = |e: &Exif| {
        e.as_bytes()
            .windows(note.len())
            .position(|w| w == note.as_slice())
            .unwrap()
    };
    let before = position(&exif);
    exif.set("Artist", "Somebody").unwrap();
    exif.set("Make", "Another maker with a long name").unwrap();
    exif.remove("Orientation").unwrap();
    exif.remove("GPS:GPSLatitude").unwrap();
    exif.set("ExifIFD:ExposureTime", (1, 250)).unwrap();
    assert_eq!(position(&exif), before);
    assert_eq!(exif.maker_note().unwrap(), note);
    exif.compact().unwrap();
    assert!(exif.maker_note().is_none());
    assert_eq!(exif.get("Artist").unwrap().as_str(), Some("Somebody"));
    assert_eq!(exif.get("ExposureTime"), Some(Value::Rational(vec![(1, 250)])));
    assert_eq!(exif.gps_position(), None);
}

#[test]
fn whole_directories_are_removed() {
    let mut exif = sample();
    assert!(exif.remove_ifd(Ifd::Gps).unwrap());
    assert!(!exif.remove_ifd(Ifd::Gps).unwrap());
    assert!(exif.get("GPSLatitude").is_none());
    assert!(exif.entries().iter().all(|e| e.tag.ifd != Ifd::Gps));
    assert!(exif.remove_ifd(Ifd::Exif).unwrap());
    assert!(exif.get("DateTimeOriginal").is_none());
    assert_eq!(exif.get("Make").unwrap().as_str(), Some("ACME"));
    assert!(exif.remove_ifd(Ifd::Primary).unwrap());
    assert!(exif.entries().is_empty());
}

fn with_metadata(file: &[u8]) -> Vec<u8> {
    let meta = Metadata {
        exif: Some(sample().into_bytes()),
        ..Metadata::default()
    };
    embed_metadata(file, &meta).unwrap()
}

fn formats() -> Vec<(&'static str, Vec<u8>)> {
    let image = image();
    let jpeg = Encode::Jpeg {
        quality: 90,
        subsampling: Subsampling::S444,
    };
    vec![
        ("jpg", image.encode(jpeg).unwrap()),
        ("png", image.encode(Encode::Png).unwrap()),
        ("webp", with_metadata(&image.encode(Encode::Webp).unwrap())),
        ("jxl", with_metadata(&image.encode(Encode::Jxl).unwrap())),
    ]
    .into_iter()
    .chain(heif_files(&with_metadata(&image.encode(jpeg).unwrap())))
    .collect()
}

/// HEIC and AVIF files made by libheif and libavif from a JPEG with EXIF (their EXIF items are not ours).
fn heif_files(jpeg: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let dir = test_dir("heif_tools");
    let source = dir.join("in.jpg");
    std::fs::write(&source, jpeg).unwrap();
    let mut files = Vec::new();
    for (name, tool) in [("heic", "heif-enc"), ("avif", "avifenc")] {
        let path = dir.join(format!("made.{name}"));
        let args: Vec<&std::ffi::OsStr> = if tool == "heif-enc" {
            vec!["-o".as_ref(), path.as_os_str(), source.as_os_str()]
        } else {
            vec![source.as_os_str(), path.as_os_str()]
        };
        match crate::external::command(tool).args(args).output() {
            Ok(run) if run.status.success() => files.push((name, std::fs::read(&path).unwrap())),
            _ => eprintln!("{tool} not usable, {name} skipped"),
        }
    }
    files
}

#[test]
fn files_are_edited_without_touching_pixels() {
    for (name, file) in formats() {
        let pixels = decode(&file).unwrap();
        let had_exif = read_exif(&file).unwrap().is_some();
        let edited = edit_exif(&file, |exif| {
            exif.set("Artist", "Somebody")?;
            exif.set("GPS:GPSLatitudeRef", "S")
        })
        .unwrap();
        assert!(matches!(edited, Cow::Owned(_)), "{name}");
        let exif = read_exif(&edited).unwrap().unwrap();
        assert_eq!(exif.get("Artist").unwrap().as_str(), Some("Somebody"), "{name}");
        assert_eq!(exif.get("GPSLatitudeRef").unwrap().as_str(), Some("S"), "{name}");
        assert_eq!(had_exif, exif.get("Make").is_some(), "{name}: the other tags survive");
        assert_eq!(inspect(&edited).unwrap().segments_of(Kind::Exif).count(), 1, "{name}");
        assert_eq!(decode(&edited).unwrap(), pixels, "{name}");

        let same = edit_exif(&edited, |_| Ok(())).unwrap();
        assert!(matches!(same, Cow::Borrowed(_)), "{name}");
        let removed = edit_exif(&edited, |exif| exif.remove("Artist").map(drop)).unwrap();
        assert!(read_exif(&removed).unwrap().unwrap().get("Artist").is_none(), "{name}");
    }
}

#[test]
fn thumbnail_can_be_dropped_alone() {
    let mut exif = Exif::empty();
    exif.set("Make", "ACME").unwrap();
    let jpeg = image()
        .encode(Encode::Jpeg {
            quality: 50,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let block = exif_with_thumbnail(&exif, &jpeg);
    let parsed = Exif::parse(&block).unwrap();
    assert_eq!(parsed.thumbnail(), Some(jpeg.as_slice()));
    let mut cut = parsed;
    assert!(cut.remove_thumbnail());
    assert!(cut.thumbnail().is_none());
    assert!(!contains(cut.as_bytes(), &jpeg[..64]));
    assert_eq!(cut.get("Make").unwrap().as_str(), Some("ACME"));

    let file = embed_metadata(
        &image().encode(Encode::Png).unwrap(),
        &Metadata {
            exif: Some(block),
            ..Metadata::default()
        },
    )
    .unwrap();
    let stripped = strip_metadata(&file, MetadataKinds::THUMBNAIL).unwrap();
    assert!(read_exif(&stripped).unwrap().unwrap().thumbnail().is_none());
    assert_eq!(
        read_exif(&stripped).unwrap().unwrap().get("Make").unwrap().as_str(),
        Some("ACME")
    );
}

/// IFD0 of `exif` followed by an IFD1 whose only data is the JPEG thumbnail.
fn exif_with_thumbnail(exif: &Exif, thumbnail: &[u8]) -> Vec<u8> {
    let mut block = exif.as_bytes().to_vec();
    let ifd0 = u32::from_le_bytes(block[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(block[ifd0..ifd0 + 2].try_into().unwrap()) as usize;
    let ifd1 = block.len() as u32;
    let link = ifd0 + 2 + 12 * count;
    block[link..link + 4].copy_from_slice(&ifd1.to_le_bytes());
    let data = ifd1 + 2 + 24 + 4;
    block.extend_from_slice(&2_u16.to_le_bytes());
    for (tag, value) in [(0x0201_u16, data), (0x0202, thumbnail.len() as u32)] {
        block.extend_from_slice(&tag.to_le_bytes());
        block.extend_from_slice(&4_u16.to_le_bytes());
        block.extend_from_slice(&1_u32.to_le_bytes());
        block.extend_from_slice(&value.to_le_bytes());
    }
    block.extend_from_slice(&[0; 4]);
    block.extend_from_slice(thumbnail);
    block
}

fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_exif")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn exiftool(path: &Path) -> String {
    let out = crate::external::command("exiftool")
        .args(["-a", "-G1", "-s", "-u", "-struct"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn tag_lines(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter(|l| {
            ["[IFD0]", "[ExifIFD]", "[GPS]", "[IFD1]", "[InteropIFD]"]
                .iter()
                .any(|g| l.starts_with(g))
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn exiftool_reads_what_was_written_and_nothing_else_changes() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let dir = test_dir("exiftool");
    for (name, file) in formats() {
        let path = dir.join(format!("a.{name}"));
        std::fs::write(&path, &file).unwrap();
        let before = tag_lines(&exiftool(&path));
        edit_exif_file(&path, |exif| {
            exif.set("Artist", "Somebody Else")?;
            exif.set("Model", "Camera 9000 mark two with a long name")?;
            exif.set("GPS:GPSAltitude", (123, 10))?;
            exif.remove("ISOSpeedRatings").map(drop)
        })
        .unwrap();
        let after = tag_lines(&exiftool(&path));
        let find = |lines: &[String], key: &str| lines.iter().find(|l| l.contains(key)).cloned().unwrap_or_default();
        assert!(find(&after, "Artist").contains("Somebody Else"), "{name}: {after:?}");
        assert!(find(&after, "Model").contains("mark two"), "{name}");
        assert!(
            find(&after, "GPSAltitude").contains("12.3"),
            "{name}: {}",
            find(&after, "GPSAltitude")
        );
        assert!(!after.iter().any(|l| l.contains("ISO")), "{name}");
        let untouched = |l: &&String| !["Artist", "Model", "GPSAltitude", "ISO"].iter().any(|k| l.contains(k));
        let mut a: Vec<_> = before.iter().filter(untouched).collect();
        let mut b: Vec<_> = after.iter().filter(untouched).collect();
        a.sort();
        b.sort();
        if name != "png" {
            assert_eq!(a, b, "{name}");
        }
        let status = crate::external::command("exiftool")
            .arg("-validate")
            .arg("-warning")
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&status.stdout);
        assert!(!text.contains("Error"), "{name}: {text}");
    }
}

#[test]
fn files_written_by_exiftool_are_edited_in_place() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let dir = test_dir("by_exiftool");
    let path = dir.join("a.jpg");
    let jpeg = image()
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    std::fs::write(&path, jpeg).unwrap();
    let status = crate::external::command("exiftool")
        .args([
            "-q",
            "-overwrite_original",
            "-Make=Maker",
            "-Model=Model name that is long",
            "-Copyright=Me 2024",
            "-DateTimeOriginal=2020:01:02 03:04:05",
            "-ExposureTime=1/125",
            "-FNumber=2.8",
            "-ISO=200",
            "-GPSLatitude=10.5",
            "-GPSLatitudeRef=N",
            "-GPSLongitude=20.25",
            "-GPSLongitudeRef=E",
            "-Orientation#=3",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let before = tag_lines(&exiftool(&path));
    let original = std::fs::read(&path).unwrap();
    let exif = read_exif(&original).unwrap().unwrap();
    assert_eq!(exif.orientation(), Some(3));
    let (lat, lon) = exif.gps_position().unwrap();
    assert!((lat - 10.5).abs() < 1e-6 && (lon - 20.25).abs() < 1e-6);
    assert_eq!(exif.get("FNumber").unwrap().as_f64(), Some(2.8));

    edit_exif_file(&path, |exif| {
        exif.remove_ifd(Ifd::Gps)?;
        exif.set("Copyright", "Someone else, longer than before")?;
        exif.remove("Make").map(drop)
    })
    .unwrap();
    let after = tag_lines(&exiftool(&path));
    assert!(
        !after.iter().any(|l| l.contains("GPS") || l.contains("[IFD0] Make ")),
        "{after:?}"
    );
    assert!(after.iter().any(|l| l.contains("Someone else, longer")));
    let kept = |lines: &[String]| {
        let mut v: Vec<String> = lines
            .iter()
            .filter(|l| !["GPS", "Make ", "Copyright"].iter().any(|k| l.contains(k)))
            .cloned()
            .collect();
        v.sort();
        v
    };
    assert_eq!(kept(&before), kept(&after));
    assert_eq!(
        decode(&std::fs::read(&path).unwrap()).unwrap(),
        decode(&original).unwrap()
    );
}

#[test]
fn damaged_blocks_give_errors_not_panics() {
    let base = {
        let mut exif = sample();
        exif.set(Tag::MAKER_NOTE, Value::Undefined(vec![7; 64])).unwrap();
        exif.into_bytes()
    };
    let touch = |block: &[u8]| {
        let Ok(mut exif) = Exif::parse(block) else { return };
        let _ = exif.entries();
        let _ = exif.thumbnail();
        let _ = exif.gps_position();
        let _ = exif.set("Artist", "x");
        let _ = exif.set("GPS:GPSAltitude", (1, 2));
        let _ = exif.remove("Make");
        let _ = exif.remove_ifd(Ifd::Gps);
        let _ = exif.remove_ifd(Ifd::Primary);
        let _ = exif.remove_thumbnail();
        let _ = exif.compact();
    };
    for cut in 0..base.len() {
        touch(&base[..cut]);
    }
    for i in 0..base.len() {
        for flip in [0xFF, 0x80, 0x01] {
            let mut broken = base.clone();
            broken[i] ^= flip;
            touch(&broken);
        }
    }
}

#[test]
fn removable_matches_what_remove_accepts() {
    let mut exif = sample();
    exif.set("Software", "x").unwrap();
    for entry in exif.entries() {
        let mut copy = exif.clone();
        assert_eq!(entry.removable(), copy.remove(entry.tag).is_ok(), "{:?}", entry.tag);
    }
    assert!(!Tag::by_name("ImageWidth").unwrap().is_editable());
}

#[test]
fn metadata_after_a_transform_describes_the_new_pixels() {
    let mut exif = sample();
    exif.set("Software", "x").unwrap();
    let jpeg = image()
        .encode(Encode::Jpeg {
            quality: 50,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let block = exif_with_thumbnail(&exif, &jpeg);
    let mut xmp = imagia::meta::Xmp::new();
    xmp.set("tiff:Orientation", "6").unwrap();
    let meta = Metadata {
        exif: Some(block),
        xmp: Some(xmp.into_bytes()),
        orientation: Some(imagia::ops::Orientation::Rotate90),
        ..Metadata::default()
    };
    let after = meta.after_transform();
    let exif = Exif::parse(after.exif.as_deref().unwrap()).unwrap();
    assert_eq!(exif.orientation(), Some(1));
    assert!(exif.thumbnail().is_none());
    assert_eq!(exif.get("Make").unwrap().as_str(), Some("ACME"));
    let xmp = imagia::meta::Xmp::parse(after.xmp.as_deref().unwrap()).unwrap();
    assert_eq!(xmp.get("tiff:Orientation").unwrap().as_text(), Some("1"));
    assert_eq!(after.orientation, Some(imagia::ops::Orientation::Normal));
}
