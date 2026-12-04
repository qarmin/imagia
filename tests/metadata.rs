//! Raw metadata and orientation from the files in tests/metadata (written by scripts/make_metadata_fixtures.py).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imgalifier::ops::Orientation;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)).unwrap()
}

#[test]
fn every_container_gives_exif_orientation_icc_and_xmp() {
    let (icc, xmp) = (fixture("icc.bin"), fixture("xmp.bin"));
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let meta = imgalifier::metadata(&fixture(name)).unwrap();
        assert_eq!(meta.orientation, Some(Orientation::Rotate90), "{name}");
        assert_eq!(meta.icc.as_deref(), Some(&icc[..]), "{name} icc");
        assert_eq!(meta.xmp.as_deref(), Some(&xmp[..]), "{name} xmp");
        if name != "tagged.tif" {
            assert!(
                meta.exif
                    .as_deref()
                    .is_some_and(|e| e.starts_with(b"II") || e.starts_with(b"MM")),
                "{name} exif"
            );
        }
    }
}

#[test]
fn jxl_container_boxes() {
    let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata/tagged.jxl")) else {
        return;
    };
    let meta = imgalifier::metadata(&bytes).unwrap();
    assert_eq!(meta.orientation, Some(Orientation::Rotate90));
    assert!(meta.xmp.as_deref().is_some_and(|x| x.windows(5).any(|w| w == b"hello")));
}

#[cfg(any(feature = "heif", feature = "avif"))]
#[test]
fn heif_and_avif_items() {
    for name in ["tagged.heic", "tagged.avif"] {
        let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)) else {
            continue;
        };
        let meta = imgalifier::metadata(&bytes).unwrap();
        assert_eq!(meta.orientation, Some(Orientation::Rotate90), "{name}");
        assert!(
            meta.xmp.as_deref().is_some_and(|x| x.windows(5).any(|w| w == b"hello")),
            "{name} xmp"
        );
    }
}

#[test]
fn plain_files_and_garbage() {
    let jpeg = fixture("tagged.jpg");
    let plain = &jpeg[..2];
    assert_eq!(imgalifier::metadata(plain).unwrap(), imgalifier::Metadata::default());
    imgalifier::metadata(b"not an image").unwrap_err();
    for name in [
        "tagged.jpg",
        "tagged.png",
        "tagged.webp",
        "tagged.tif",
        "tagged.jxl",
        "tagged.heic",
        "tagged.avif",
    ] {
        let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)) else {
            continue;
        };
        for cut in 0..bytes.len() {
            let _ = imgalifier::metadata(&bytes[..cut]);
        }
        for at in 0..bytes.len().min(400) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            let _ = imgalifier::metadata(&damaged);
        }
    }
}

#[test]
fn decode_can_apply_the_orientation() {
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let bytes = fixture(name);
        let plain = imgalifier::Decode::new(&bytes).run().unwrap();
        let upright = imgalifier::Decode::new(&bytes).orient(true).run().unwrap();
        assert_eq!((plain.width(), plain.height()), (8, 4), "{name}");
        assert_eq!((upright.width(), upright.height()), (4, 8), "{name}");
    }
}

#[cfg(feature = "psd")]
#[test]
fn psd_image_resources() {
    let image = imgalifier::Image::from_u8(4, 4, imgalifier::ColorType::Gray, vec![9; 16]).unwrap();
    let plain = image.encode(imgalifier::Encode::Psd).unwrap();
    assert_eq!(&plain[26..34], &[0; 8], "no colour mode data and no resources expected");
    let resource = |id: u16, name: &[u8], data: &[u8]| {
        let mut r = b"8BIM".to_vec();
        r.extend_from_slice(&id.to_be_bytes());
        r.push(name.len() as u8);
        r.extend_from_slice(name);
        if (1 + name.len()) % 2 == 1 {
            r.push(0);
        }
        r.extend_from_slice(&(data.len() as u32).to_be_bytes());
        r.extend_from_slice(data);
        if data.len() % 2 == 1 {
            r.push(0);
        }
        r
    };
    let mut resources = resource(0x03ED, b"", &[0; 16]);
    resources.extend(resource(0x040F, b"icc", b"PROFILE"));
    resources.extend(resource(0x0422, b"", b"Exif\0\0II*\0"));
    resources.extend(resource(0x0424, b"", b"<xmp/>"));
    let mut bytes = plain[..30].to_vec();
    bytes.extend_from_slice(&(resources.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&resources);
    bytes.extend_from_slice(&plain[34..]);
    let meta = imgalifier::metadata(&bytes).unwrap();
    assert_eq!(meta.icc.as_deref(), Some(&b"PROFILE"[..]));
    assert_eq!(meta.exif.as_deref(), Some(&b"II*\0"[..]));
    assert_eq!(meta.xmp.as_deref(), Some(&b"<xmp/>"[..]));
    assert_eq!(imgalifier::decode(&bytes).unwrap(), image);
}

#[test]
fn run_with_metadata_gives_both() {
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let bytes = fixture(name);
        let (image, meta) = imgalifier::Decode::new(&bytes).run_with_metadata().unwrap();
        assert_eq!(image, imgalifier::Decode::new(&bytes).run().unwrap(), "{name}");
        assert_eq!(meta, imgalifier::metadata(&bytes).unwrap(), "{name}");
    }
    imgalifier::Decode::new(b"nonsense").run_with_metadata().unwrap_err();
}

#[test]
fn gif_xmp_and_bmp_v5_profile() {
    let xmp = b"<?xpacket begin=\"x\"?><x:xmpmeta>hi</x:xmpmeta><?xpacket end=\"w\"?>";
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&[1, 0, 1, 0, 0x00, 0, 0]);
    gif.extend_from_slice(&[0x21, 0xFF, 11]);
    gif.extend_from_slice(b"XMP DataXMP");
    gif.extend_from_slice(xmp);
    gif.extend_from_slice(&[0x01]);
    gif.extend_from_slice(&[0xFF, 0xFE]);
    gif.extend_from_slice(&[0x00, 0x00, 0x3B]);
    assert_eq!(imgalifier::metadata(&gif).unwrap().xmp.as_deref(), Some(&xmp[..]));

    let profile = b"profile-bytes";
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&[0; 12]);
    let mut dib = vec![0u8; 124];
    dib[..4].copy_from_slice(&124u32.to_le_bytes());
    dib[56..60].copy_from_slice(b"DEBM");
    dib[112..116].copy_from_slice(&124u32.to_le_bytes());
    dib[116..120].copy_from_slice(&(profile.len() as u32).to_le_bytes());
    bmp.extend(dib);
    bmp.extend_from_slice(profile);
    assert_eq!(imgalifier::metadata(&bmp).unwrap().icc.as_deref(), Some(&profile[..]));
}
