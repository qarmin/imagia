//! `embed_metadata` for JPEG XL: a bare codestream is wrapped into a container, boxes are replaced, pixels stay.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Image, Metadata, decode, embed_metadata, metadata};

#[test]
fn exif_and_xmp_are_written_into_jpeg_xl() {
    let data: Vec<u8> = (0..24 * 16 * 3).map(|i| (i * 13 % 251) as u8).collect();
    let image = Image::from_u8(24, 16, ColorType::Rgb, data).unwrap();
    let file = image.encode(Encode::Jxl).unwrap();
    let mut exif = b"II*\0\x08\0\0\0".to_vec();
    exif.extend_from_slice(&[1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    let meta = Metadata {
        exif: Some(exif),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let with = embed_metadata(&file, &meta).unwrap();
    let back = metadata(&with).unwrap();
    assert_eq!(back.exif, meta.exif);
    assert_eq!(back.xmp, meta.xmp);
    assert_eq!(decode(&with).unwrap(), decode(&file).unwrap());

    let replaced = Metadata {
        xmp: Some(b"<other/>".to_vec()),
        ..Metadata::default()
    };
    let again = embed_metadata(&with, &replaced).unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!(back.exif, meta.exif);
    assert_eq!(back.xmp, replaced.xmp);
    assert_eq!(again.windows(4).filter(|w| w == b"xml ").count(), 1);
    assert_eq!(decode(&again).unwrap(), decode(&file).unwrap());
}

fn icc_fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/jxl_meta/{name}.jxl", env!("CARGO_MANIFEST_DIR"));
    metadata(&std::fs::read(path).unwrap()).unwrap().icc.unwrap()
}

fn djxl_reads(name: &str, file: &[u8]) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_icc_embed");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, output) = (dir.join(format!("{name}.jxl")), dir.join(format!("{name}.png")));
    std::fs::write(&input, file).unwrap();
    let Ok(run) = crate::external::command("djxl").arg(&input).arg(&output).output() else {
        return;
    };
    assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
}

#[test]
fn icc_profiles_are_written_into_the_codestream_header() {
    for (name, color, profile) in [
        ("rgb", ColorType::Rgb, icc_fixture("cjxl_icc_rgb")),
        ("rgba", ColorType::Rgba, icc_fixture("cjxl_icc_rgb")),
        ("gray", ColorType::Gray, icc_fixture("cjxl_icc_gray")),
    ] {
        let data: Vec<u8> = (0..24 * 16 * color.channels()).map(|i| (i * 13 % 251) as u8).collect();
        let image = Image::from_u8(24, 16, color, data).unwrap();
        let file = image.encode(Encode::Jxl).unwrap();
        let meta = Metadata {
            icc: Some(profile.clone()),
            ..Metadata::default()
        };
        let with = embed_metadata(&file, &meta).unwrap();
        assert_eq!(metadata(&with).unwrap().icc, Some(profile.clone()), "{name}");
        assert_eq!(decode(&with).unwrap(), decode(&file).unwrap(), "{name}");
        djxl_reads(name, &with);

        let other = Metadata {
            icc: Some(profile.iter().map(|b| b.wrapping_add(1)).collect()),
            xmp: Some(b"<x/>".to_vec()),
            ..Metadata::default()
        };
        let replaced = embed_metadata(&with, &other).unwrap();
        let back = metadata(&replaced).unwrap();
        assert_eq!((back.icc, back.xmp), (other.icc, other.xmp), "{name}");
        assert_eq!(decode(&replaced).unwrap(), decode(&file).unwrap(), "{name}");
    }
}

#[test]
fn short_icc_profiles_are_refused() {
    let image = Image::from_u8(8, 8, ColorType::Gray, vec![7; 64]).unwrap();
    let file = image.encode(Encode::Jxl).unwrap();
    let meta = Metadata {
        icc: Some(vec![0; 100]),
        ..Metadata::default()
    };
    embed_metadata(&file, &meta).unwrap_err();
}
