//! IPTC datasets in JPEG files, checked against exiftool.
#![cfg(all(feature = "jpeg", feature = "png", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::{Path, PathBuf};

use imagia::{
    ColorType, Encode, Image, Kind, MetadataKinds, Subsampling, decode, edit_exif, edit_iptc, edit_iptc_file, edit_xmp,
    inspect, meta::Iptc, read_iptc, strip_metadata,
};

fn jpeg() -> Vec<u8> {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(40, 24, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap()
}

#[test]
fn datasets_are_set_read_and_removed() {
    let mut iptc = Iptc::default();
    iptc.set("Keywords", &["red", "zielony"]).unwrap();
    iptc.set("By-line", &["Ann"]).unwrap();
    iptc.set("City", &["Łódź"]).unwrap();
    iptc.set("ObjectName", &["x"]).unwrap();
    iptc.set("City", &["Gdynia"]).unwrap();
    iptc.set("Keywords", &["a", "b"]).unwrap();
    iptc.set("City", &["a", "b"]).unwrap_err();
    iptc.set("Nonsense", &["a"]).unwrap_err();
    let back = Iptc::parse(&iptc.to_bytes()).unwrap();
    assert_eq!(back.get("Keywords"), ["a", "b"]);
    assert_eq!(back.get("City"), ["Gdynia"]);
    assert_eq!(back.get("2:80"), ["Ann"]);
    assert_eq!(back.datasets()[0].record, 1, "character set first");
    assert!(
        back.datasets()
            .windows(2)
            .all(|w| (w[0].record, w[0].number) <= (w[1].record, w[1].number))
    );
    let mut back = back;
    assert!(back.remove("By-line").unwrap());
    assert!(!back.remove("By-line").unwrap());
    assert!(back.get("By-line").is_empty());
    Iptc::parse(&[0x1C, 2, 5, 0, 9, b'x']).unwrap_err();
    Iptc::parse(b"junk").unwrap_err();
}

#[test]
fn jpeg_gets_iptc_next_to_exif_and_xmp() {
    let file = jpeg();
    let pixels = decode(&file).unwrap();
    let with_exif = edit_exif(&file, |e| e.set("Make", "ACME")).unwrap();
    let with_xmp = edit_xmp(&with_exif, |x| x.set("dc:creator", ["Me"].as_slice())).unwrap();
    let edited = edit_iptc(&with_xmp, |i| i.set("Keywords", &["one", "two"])).unwrap();
    let report = inspect(&edited).unwrap();
    let kinds: Vec<_> = report.segments.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [Kind::Exif, Kind::Xmp, Kind::Iptc]);
    assert_eq!(read_iptc(&edited).unwrap().unwrap().get("Keywords"), ["one", "two"]);
    assert_eq!(decode(&edited).unwrap(), pixels);
    let again = edit_iptc(&edited, |i| i.set("Keywords", &["one", "two"])).unwrap();
    assert!(matches!(again, std::borrow::Cow::Borrowed(_)));
    let cleared = edit_iptc(&edited, |i| {
        i.clear();
        Ok(())
    })
    .unwrap();
    assert!(read_iptc(&cleared).unwrap().is_none());
    let stripped = strip_metadata(&edited, MetadataKinds::IPTC).unwrap();
    assert!(read_iptc(&stripped).unwrap().is_none());
    assert_eq!(decode(&stripped).unwrap(), pixels);
    edit_iptc(&[], |_| Ok(())).unwrap_err();
}

#[test]
fn png_unchanged_iptc_edit_borrows() {
    let data: Vec<u8> = vec![5; 8 * 8];
    let png = Image::from_u8(8, 8, ColorType::Gray, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    assert!(matches!(
        edit_iptc(&png, |_| Ok(())).unwrap(),
        std::borrow::Cow::Borrowed(_)
    ));
}

fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_iptc")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn exiftool_reads_and_writes_the_same_datasets() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let dir = test_dir("exiftool");
    let path = dir.join("a.jpg");
    std::fs::write(&path, jpeg()).unwrap();
    let status = crate::external::command("exiftool")
        .args([
            "-q",
            "-overwrite_original",
            "-IPTC:Keywords=red",
            "-IPTC:Keywords=green",
            "-IPTC:By-line=Alice",
            "-IPTC:City=Warsaw",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let original = std::fs::read(&path).unwrap();
    let iptc = read_iptc(&original).unwrap().unwrap();
    assert_eq!(iptc.get("Keywords"), ["red", "green"]);
    assert_eq!(iptc.get("By-line"), ["Alice"]);

    edit_iptc_file(&path, |i| {
        i.set("Keywords", &["blue"])?;
        i.set("City", &["Łódź"])?;
        i.remove("By-line").map(drop)
    })
    .unwrap();
    let out = crate::external::command("exiftool")
        .args(["-a", "-G1", "-s", "-IPTC:all", "-charset", "iptc=UTF8"])
        .arg(&path)
        .output()
        .unwrap();
    let listing = String::from_utf8_lossy(&out.stdout);
    assert!(listing.contains("blue") && listing.contains("Łódź"), "{listing}");
    assert!(!listing.contains("green") && !listing.contains("Alice"), "{listing}");
    assert_eq!(
        decode(&std::fs::read(&path).unwrap()).unwrap(),
        decode(&original).unwrap()
    );
}

#[test]
fn png_carries_iptc_as_a_raw_profile_text_chunk() {
    let data: Vec<u8> = (0..16 * 8 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let png = Image::from_u8(16, 8, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let mut iptc = Iptc::default();
    iptc.set("Keywords", &["one", "two"]).unwrap();
    iptc.set("By-line", &["Ann"]).unwrap();
    let meta = imagia::Metadata {
        iptc: Some(iptc.to_bytes()),
        ..Default::default()
    };
    let tagged = imagia::embed_metadata(&png, &meta).unwrap();
    let back = imagia::metadata(&tagged).unwrap().iptc.unwrap();
    let back = Iptc::parse(&back).unwrap();
    assert_eq!(back.get("Keywords"), ["one", "two"]);
    assert_eq!(back.get("By-line"), ["Ann"]);
    assert_eq!(decode(&tagged).unwrap(), decode(&png).unwrap());

    let mut other = Iptc::default();
    other.set("City", &["Gdynia"]).unwrap();
    let meta = imagia::Metadata {
        iptc: Some(other.to_bytes()),
        ..Default::default()
    };
    let replaced = imagia::embed_metadata(&tagged, &meta).unwrap();
    let back = Iptc::parse(&imagia::metadata(&replaced).unwrap().iptc.unwrap()).unwrap();
    assert_eq!(back.get("City"), ["Gdynia"]);
    assert!(back.get("Keywords").is_empty());
    assert_eq!(
        replaced.windows(21).filter(|w| *w == b"Raw profile type iptc").count(),
        1
    );
}

#[test]
fn webp_carries_iptc_in_an_iptc_chunk_and_edit_iptc_changes_it() {
    let data: Vec<u8> = (0..16 * 8 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let webp = Image::from_u8(16, 8, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Webp)
        .unwrap();
    let mut iptc = Iptc::default();
    iptc.set("Keywords", &["one", "two"]).unwrap();
    let meta = imagia::Metadata {
        iptc: Some(iptc.to_bytes()),
        ..Default::default()
    };
    let tagged = imagia::embed_metadata(&webp, &meta).unwrap();
    let back = Iptc::parse(&imagia::metadata(&tagged).unwrap().iptc.unwrap()).unwrap();
    assert_eq!(back.get("Keywords"), ["one", "two"]);
    assert_eq!(decode(&tagged).unwrap(), decode(&webp).unwrap());

    let edited = imagia::edit_iptc(&tagged, |i| i.set("City", &["Gdynia"])).unwrap();
    let back = Iptc::parse(&imagia::metadata(&edited).unwrap().iptc.unwrap()).unwrap();
    assert_eq!(back.get("City"), ["Gdynia"]);
    assert_eq!(back.get("Keywords"), ["one", "two"]);
    assert_eq!(edited.windows(4).filter(|w| *w == b"IPTC").count(), 1);
}

#[test]
fn edit_iptc_changes_and_adds_the_png_text_chunk() {
    let data: Vec<u8> = (0..16 * 8 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let png = Image::from_u8(16, 8, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let added = imagia::edit_iptc(&png, |i| i.set("Keywords", &["one", "two"])).unwrap();
    let back = Iptc::parse(&imagia::metadata(&added).unwrap().iptc.unwrap()).unwrap();
    assert_eq!(back.get("Keywords"), ["one", "two"]);
    assert_eq!(decode(&added).unwrap(), decode(&png).unwrap());

    let edited = imagia::edit_iptc(&added, |i| i.set("City", &["Gdynia"])).unwrap();
    let back = Iptc::parse(&imagia::metadata(&edited).unwrap().iptc.unwrap()).unwrap();
    assert_eq!(back.get("City"), ["Gdynia"]);
    assert_eq!(back.get("Keywords"), ["one", "two"]);
    assert_eq!(edited.windows(21).filter(|w| *w == b"Raw profile type iptc").count(), 1);
    assert_eq!(imagia::read_iptc(&edited).unwrap().unwrap().get("City"), ["Gdynia"]);
}

#[test]
fn latin_1_texts_become_utf_8_together_with_the_character_set() {
    let mut block = b"\x1C\x02\x5A\x00\x04K\xF6ln".to_vec();
    block.extend_from_slice(b"\x1C\x02\xCA\x00\x02\xFF\xD8");
    let mut iptc = Iptc::parse(&block).unwrap();
    assert_eq!(iptc.get("City"), ["Köln"]);
    iptc.set("Headline", &["zażółć"]).unwrap();
    let back = Iptc::parse(&iptc.to_bytes()).unwrap();
    let data = |record, number| {
        let found = back
            .datasets()
            .iter()
            .find(|d| (d.record, d.number) == (record, number));
        found.unwrap().data.clone()
    };
    assert_eq!(data(1, 90), b"\x1B%G");
    assert_eq!(data(2, 90), "Köln".as_bytes());
    assert_eq!(data(2, 105), "zażółć".as_bytes());
    assert_eq!(data(2, 202), [0xFF, 0xD8], "the preview is not a text");
}

#[test]
fn zeros_that_pad_the_block_to_32_bit_words_are_ignored() {
    let block = b"\x1C\x02\x5A\x00\x04City\0\0\0";
    let iptc = Iptc::parse(block).unwrap();
    assert_eq!(iptc.get("City"), ["City"]);
    assert_eq!(iptc.to_bytes(), &block[..9]);
    Iptc::parse(b"\x1C\x02\x5A\x00\x04City\0x").unwrap_err();
}

#[test]
fn photoshop_resources_of_other_programs_are_kept() {
    let iptc = b"\x1C\x02\x5A\x00\x03Old";
    let resources = [
        &b"Photoshop 3.0\0MeSa\x1B\x58\0\0\0\0\0\x02ab"[..],
        b"8BIM\x04\x04\0\0\0\0\0\x08",
        iptc,
        b"8BIM\x04\x0B\0\0\0\0\0\x03url",
    ]
    .concat();
    let mut segment = vec![0xFF, 0xED];
    segment.extend_from_slice(&((resources.len() + 2) as u16).to_be_bytes());
    segment.extend_from_slice(&resources);
    let plain = jpeg();
    let file = [&plain[..2], &segment, &plain[2..]].concat();
    assert_eq!(read_iptc(&file).unwrap().unwrap().get("City"), ["Old"]);
    let edited = edit_iptc(&file, |i| i.set("City", &["New"])).unwrap();
    assert_eq!(read_iptc(&edited).unwrap().unwrap().get("City"), ["New"]);
    assert!(edited.windows(14).any(|w| w == b"MeSa\x1B\x58\0\0\0\0\0\x02ab"));
    assert!(edited.windows(3).any(|w| w == b"url"));
}
