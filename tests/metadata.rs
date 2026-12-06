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

#[test]
fn comments_of_gif_jpeg_png_and_tga() {
    use imgalifier::{ColorType, Encode, Image};
    let image = Image::from_u8(8, 8, ColorType::Rgb, (0..192u32).map(|i| i as u8).collect()).unwrap();

    let mut gif = image.encode(Encode::Gif).unwrap();
    let at = 13 + (3 << ((gif[10] & 7) + 1));
    gif.splice(
        at..at,
        [0x21, 0xFE, 5, b'h', b'e', b'l', b'l', b'o', 3, b'!', b'!', b'!', 0],
    );
    assert_eq!(imgalifier::metadata(&gif).unwrap().comments, ["hello!!!"]);

    let mut jpeg = image
        .encode(Encode::Jpeg {
            quality: 80,
            subsampling: imgalifier::Subsampling::S444,
        })
        .unwrap();
    jpeg.splice(2..2, [0xFF, 0xFE, 0, 8, b'a', b' ', b'n', b'o', b't', b'e']);
    assert_eq!(imgalifier::metadata(&jpeg).unwrap().comments, ["a note"]);

    let mut png = image.encode(Encode::Png).unwrap();
    let mut chunk = vec![0, 0, 0, 12];
    let body = b"tEXtComment\0hi!!";
    chunk.extend_from_slice(body);
    chunk.extend_from_slice(&[0; 4]);
    png.splice(33..33, chunk);
    assert_eq!(imgalifier::metadata(&png).unwrap().comments, ["hi!!"]);

    let mut tga = image.encode(Encode::Tga).unwrap();
    tga[0] = 4;
    tga.splice(18..18, *b"id01");
    let extension_at = tga.len() - 26;
    let mut extension = vec![0u8; 495];
    extension[0] = 0xEF;
    extension[1] = 0x01;
    extension[43..43 + 6].copy_from_slice(b"line 1");
    extension[43 + 81..43 + 81 + 6].copy_from_slice(b"line 2");
    for (i, v) in [3u16, 14, 2021, 15, 9, 26].iter().enumerate() {
        extension[367 + 2 * i..][..2].copy_from_slice(&v.to_le_bytes());
    }
    extension[426..426 + 6].copy_from_slice(b"Editor");
    extension[467..469].copy_from_slice(&123u16.to_le_bytes());
    extension[469] = b'b';
    let footer: Vec<u8> = tga.drain(extension_at..).collect();
    let offset = tga.len() as u32;
    tga.extend_from_slice(&extension);
    tga.extend_from_slice(&offset.to_le_bytes());
    tga.extend_from_slice(&footer[4..]);
    let meta = imgalifier::metadata(&tga).unwrap();
    assert_eq!(meta.comments, ["id01", "line 1", "line 2"]);
    assert_eq!(meta.created.as_deref(), Some("2021-03-14 15:09:26"));
    assert_eq!(meta.software.as_deref(), Some("Editor 1.23b"));
}

#[test]
fn comments_of_pnm_headers() {
    let ppm = b"P6\n# first\n#second\n2 1\n# before maxval\n255\n\x00\x00\x00\xff\xff\xff";
    assert_eq!(
        imgalifier::metadata(ppm).unwrap().comments,
        ["first", "second", "before maxval"]
    );
    let pbm = b"P1\n# bits\n2 1\n10\n";
    assert_eq!(imgalifier::metadata(pbm).unwrap().comments, ["bits"]);
    let pam = b"P7\n# note\nWIDTH 1\nHEIGHT 1\nDEPTH 1\nMAXVAL 255\nTUPLTYPE GRAYSCALE\nENDHDR\n\x07";
    assert_eq!(imgalifier::metadata(pam).unwrap().comments, ["note"]);
}

#[test]
fn cicp_of_png() {
    let image = imgalifier::Image::from_u8(2, 1, imgalifier::ColorType::Rgb, vec![0; 6]).unwrap();
    let mut png = image.encode(imgalifier::Encode::Png).unwrap();
    assert_eq!(imgalifier::metadata(&png).unwrap().cicp, None);
    let mut chunk = vec![0, 0, 0, 4];
    chunk.extend_from_slice(b"cICP");
    chunk.extend_from_slice(&[9, 16, 0, 1]);
    chunk.extend_from_slice(&[0; 4]);
    png.splice(33..33, chunk);
    let cicp = imgalifier::metadata(&png).unwrap().cicp.unwrap();
    assert_eq!(
        (cicp.primaries, cicp.transfer, cicp.matrix, cicp.full_range),
        (9, 16, 0, true)
    );
}

#[test]
fn cicp_is_written_into_png_and_replaced() {
    let image = imgalifier::Image::from_u8(2, 1, imgalifier::ColorType::Rgb, vec![0; 6]).unwrap();
    let png = image.encode(imgalifier::Encode::Png).unwrap();
    let meta = imgalifier::Metadata {
        cicp: Some(imgalifier::Cicp {
            primaries: 12,
            transfer: 13,
            matrix: 6,
            full_range: false,
        }),
        ..imgalifier::Metadata::default()
    };
    let with = imgalifier::embed_metadata(&png, &meta).unwrap();
    assert_eq!(imgalifier::metadata(&with).unwrap().cicp, meta.cicp);
    let other = imgalifier::Metadata {
        cicp: Some(imgalifier::Cicp {
            primaries: 9,
            transfer: 16,
            matrix: 0,
            full_range: true,
        }),
        ..imgalifier::Metadata::default()
    };
    let again = imgalifier::embed_metadata(&with, &other).unwrap();
    assert_eq!(imgalifier::metadata(&again).unwrap().cicp, other.cicp);
    assert_eq!(again.windows(4).filter(|w| w == b"cICP").count(), 1);
    assert_eq!(imgalifier::decode(&again).unwrap(), image);
}

#[cfg(feature = "jxl")]
#[test]
fn cicp_of_jxl_enum_colour_encoding_is_srgb_or_absent() {
    let image = imgalifier::Image::from_u8(8, 8, imgalifier::ColorType::Rgb, vec![90; 8 * 8 * 3]).unwrap();
    let bytes = image.encode(imgalifier::Encode::Jxl).unwrap();
    let cicp = imgalifier::metadata(&bytes).unwrap().cicp;
    if let Some(cicp) = cicp {
        assert_eq!((cicp.primaries, cicp.transfer), (1, 13));
    }
}
