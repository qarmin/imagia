//! Metadata of DNG files (TIFF files): listing, editing, stripping and embedding leave the raw data decodable.
#![cfg(all(feature = "raw", feature = "tiff", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{
    ColorType, Encode, Image, Metadata, MetadataKinds, decode, edit_exif, edit_xmp, embed_metadata, inspect, metadata,
    read_exif, read_xmp, strip_metadata,
};

fn dng() -> Vec<u8> {
    let data: Vec<u8> = (0..32 * 24 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(32, 24, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Dng)
        .unwrap()
}

#[test]
fn xmp_and_exif_are_edited_and_the_raw_data_still_decodes() {
    let plain = dng();
    let pixels = decode(&plain).unwrap();
    let with_xmp = edit_xmp(&plain, |x| x.set("dc:rights", "(c) me")).unwrap().into_owned();
    assert!(read_xmp(&with_xmp).unwrap().is_some());
    assert!(metadata(&with_xmp).unwrap().xmp.is_some());
    let edited = edit_exif(&with_xmp, |e| e.set("Artist", "Somebody"))
        .unwrap()
        .into_owned();
    assert_eq!(
        read_exif(&edited).unwrap().unwrap().get("Artist").unwrap().as_str(),
        Some("Somebody")
    );
    assert_eq!(decode(&edited).unwrap(), pixels);
    let report = inspect(&edited).unwrap();
    assert!(report.kinds().contains(MetadataKinds::XMP | MetadataKinds::EXIF));
}

#[test]
fn stripping_and_embedding_keep_the_dng_readable() {
    let plain = dng();
    let pixels = decode(&plain).unwrap();
    let meta = Metadata {
        xmp: Some(imagia::meta::Xmp::default().as_bytes().to_vec()),
        ..Metadata::default()
    };
    let tagged = embed_metadata(&plain, &meta).unwrap();
    assert_eq!(decode(&tagged).unwrap(), pixels);
    let stripped = strip_metadata(&tagged, MetadataKinds::privacy()).unwrap();
    assert!(!inspect(&stripped).unwrap().kinds().contains(MetadataKinds::XMP));
    assert_eq!(decode(&stripped).unwrap(), pixels);
}

#[test]
fn exiftool_reads_the_edited_dng_without_warnings() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let edited = edit_xmp(&dng(), |x| x.set("dc:rights", "(c) me")).unwrap().into_owned();
    let edited = edit_exif(&edited, |e| e.set("Artist", "Somebody"))
        .unwrap()
        .into_owned();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/meta_dng");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("edited.dng");
    std::fs::write(&path, edited).unwrap();
    let out = crate::external::command("exiftool")
        .args(["-a", "-s", "-validate", "-warning", "-Artist", "-Rights"])
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Somebody") && text.contains("(c) me"), "{text}");
    assert!(!text.contains("Error") && !text.contains("Warning"), "{text}");
}
