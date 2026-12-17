//! Raw metadata and orientation from the files in tests/metadata (written by `scripts/make_metadata_fixtures.py`).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imagia::ops::Orientation;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)).unwrap()
}

#[test]
fn every_container_gives_exif_orientation_icc_and_xmp() {
    let (icc, xmp) = (fixture("icc.bin"), fixture("xmp.bin"));
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let meta = imagia::metadata(&fixture(name)).unwrap();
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
    let meta = imagia::metadata(&bytes).unwrap();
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
        let meta = imagia::metadata(&bytes).unwrap();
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
    assert_eq!(imagia::metadata(plain).unwrap(), imagia::Metadata::default());
    imagia::metadata(b"not an image").unwrap_err();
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
            let _ = imagia::metadata(&bytes[..cut]);
        }
        for at in 0..bytes.len().min(400) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            let _ = imagia::metadata(&damaged);
        }
    }
}

#[test]
fn decode_can_apply_the_orientation() {
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let bytes = fixture(name);
        let plain = imagia::Decode::new(&bytes).run().unwrap();
        let upright = imagia::Decode::new(&bytes).orient(true).run().unwrap();
        assert_eq!((plain.width(), plain.height()), (8, 4), "{name}");
        assert_eq!((upright.width(), upright.height()), (4, 8), "{name}");
    }
}

#[cfg(feature = "psd")]
#[test]
fn psd_image_resources() {
    let image = imagia::Image::from_u8(4, 4, imagia::ColorType::Gray, vec![9; 16]).unwrap();
    let plain = image.encode(imagia::Encode::Psd).unwrap();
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
    let mut iptc = imagia::meta::Iptc::default();
    iptc.set("City", &["Gdynia"]).unwrap();
    resources.extend(resource(0x0404, b"", &iptc.to_bytes()));
    let mut bytes = plain[..30].to_vec();
    bytes.extend_from_slice(&(resources.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&resources);
    bytes.extend_from_slice(&plain[34..]);
    let meta = imagia::metadata(&bytes).unwrap();
    assert_eq!(meta.icc.as_deref(), Some(&b"PROFILE"[..]));
    assert_eq!(meta.exif.as_deref(), Some(&b"II*\0"[..]));
    assert_eq!(meta.xmp.as_deref(), Some(&b"<xmp/>"[..]));
    assert_eq!(meta.iptc.as_deref(), Some(&iptc.to_bytes()[..]));
    assert_eq!(imagia::decode(&bytes).unwrap(), image);

    let report = imagia::meta::inspect(&bytes).unwrap();
    assert_eq!(report.format, imagia::Format::Psd);
    assert_eq!(report.segments.len(), 4);
    assert_eq!(
        imagia::meta::read_iptc(&bytes).unwrap().unwrap().get("City"),
        vec!["Gdynia"]
    );
    let stripped = imagia::meta::strip_metadata(
        &bytes,
        imagia::meta::MetadataKinds::EXIF | imagia::meta::MetadataKinds::XMP,
    )
    .unwrap()
    .into_owned();
    let meta = imagia::metadata(&stripped).unwrap();
    assert!(meta.exif.is_none() && meta.xmp.is_none());
    assert_eq!(meta.icc.as_deref(), Some(&b"PROFILE"[..]));
    assert!(meta.iptc.is_some());
    assert_eq!(imagia::decode(&stripped).unwrap(), image);

    let edited = imagia::meta::edit_iptc(&bytes, |i| i.set("City", &["Sopot"]))
        .unwrap()
        .into_owned();
    let mut expected = imagia::meta::Iptc::default();
    expected.set("City", &["Sopot"]).unwrap();
    let meta = imagia::metadata(&edited).unwrap();
    assert_eq!(meta.iptc.as_deref(), Some(&expected.to_bytes()[..]));
    assert_eq!(meta.icc.as_deref(), Some(&b"PROFILE"[..]));
    assert_eq!(imagia::decode(&edited).unwrap(), image);
    let unchanged = imagia::meta::edit_iptc(&bytes, |_| Ok(())).unwrap();
    assert!(matches!(unchanged, std::borrow::Cow::Borrowed(_)));

    let added = imagia::meta::edit_iptc(&plain, |i| i.set("City", &["Hel"]))
        .unwrap()
        .into_owned();
    assert!(imagia::metadata(&added).unwrap().iptc.is_some());
    assert_eq!(imagia::decode(&added).unwrap(), image);
    let with_exif = imagia::meta::edit_exif(&plain, |e| e.set("Make", "ACME"))
        .unwrap()
        .into_owned();
    let with_both = imagia::meta::edit_xmp(&with_exif, |x| x.set("dc:creator", ["Me"].as_slice()))
        .unwrap()
        .into_owned();
    assert_eq!(imagia::decode(&with_both).unwrap(), image);
    let report = imagia::meta::inspect(&with_both).unwrap();
    assert!(report.segments.iter().any(|s| s.kind == imagia::meta::Kind::Exif));
    assert!(report.segments.iter().any(|s| s.kind == imagia::meta::Kind::Xmp));
    let renamed = imagia::meta::edit_exif(&with_both, |e| e.set("Make", "OTHER"))
        .unwrap()
        .into_owned();
    assert_eq!(imagia::decode(&renamed).unwrap(), image);
    let emptied = imagia::meta::edit_xmp(&renamed, |x| {
        *x = imagia::meta::Xmp::default();
        Ok(())
    })
    .unwrap()
    .into_owned();
    let meta = imagia::metadata(&emptied).unwrap();
    assert!(meta.xmp.is_none() && meta.exif.is_some());
    assert_eq!(imagia::decode(&emptied).unwrap(), image);
    let removed = imagia::meta::edit_iptc(&edited, |i| {
        *i = imagia::meta::Iptc::default();
        Ok(())
    })
    .unwrap()
    .into_owned();
    assert!(imagia::metadata(&removed).unwrap().iptc.is_none());
    assert_eq!(imagia::metadata(&removed).unwrap().xmp.as_deref(), Some(&b"<xmp/>"[..]));
    assert_eq!(imagia::decode(&removed).unwrap(), image);
}

#[test]
fn run_with_metadata_gives_both() {
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let bytes = fixture(name);
        let (image, meta) = imagia::Decode::new(&bytes).run_with_metadata().unwrap();
        assert_eq!(image, imagia::Decode::new(&bytes).run().unwrap(), "{name}");
        assert_eq!(meta, imagia::metadata(&bytes).unwrap(), "{name}");
    }
    imagia::Decode::new(b"nonsense").run_with_metadata().unwrap_err();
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
    assert_eq!(imagia::metadata(&gif).unwrap().xmp.as_deref(), Some(&xmp[..]));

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
    assert_eq!(imagia::metadata(&bmp).unwrap().icc.as_deref(), Some(&profile[..]));
}

#[test]
fn comments_of_gif_jpeg_png_and_tga() {
    use imagia::{ColorType, Encode, Image};
    let image = Image::from_u8(8, 8, ColorType::Rgb, (0..192u32).map(|i| i as u8).collect()).unwrap();

    let mut gif = image.encode(Encode::Gif).unwrap();
    let at = 13 + (3 << ((gif[10] & 7) + 1));
    gif.splice(
        at..at,
        [0x21, 0xFE, 5, b'h', b'e', b'l', b'l', b'o', 3, b'!', b'!', b'!', 0],
    );
    assert_eq!(imagia::metadata(&gif).unwrap().comments, ["hello!!!"]);

    let mut jpeg = image
        .encode(Encode::Jpeg {
            quality: 80,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    jpeg.splice(2..2, [0xFF, 0xFE, 0, 8, b'a', b' ', b'n', b'o', b't', b'e']);
    assert_eq!(imagia::metadata(&jpeg).unwrap().comments, ["a note"]);

    let mut png = image.encode(Encode::Png).unwrap();
    let mut chunk = vec![0, 0, 0, 12];
    let body = b"tEXtComment\0hi!!";
    chunk.extend_from_slice(body);
    chunk.extend_from_slice(&[0; 4]);
    png.splice(33..33, chunk);
    assert_eq!(imagia::metadata(&png).unwrap().comments, ["hi!!"]);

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
    let meta = imagia::metadata(&tga).unwrap();
    assert_eq!(meta.comments, ["id01", "line 1", "line 2"]);
    assert_eq!(meta.created.as_deref(), Some("2021-03-14 15:09:26"));
    assert_eq!(meta.software.as_deref(), Some("Editor 1.23b"));
}

#[test]
fn comments_of_pnm_headers() {
    let ppm = b"P6\n# first\n#second\n2 1\n# before maxval\n255\n\x00\x00\x00\xff\xff\xff";
    assert_eq!(
        imagia::metadata(ppm).unwrap().comments,
        ["first", "second", "before maxval"]
    );
    let pbm = b"P1\n# bits\n2 1\n10\n";
    assert_eq!(imagia::metadata(pbm).unwrap().comments, ["bits"]);
    let pam = b"P7\n# note\nWIDTH 1\nHEIGHT 1\nDEPTH 1\nMAXVAL 255\nTUPLTYPE GRAYSCALE\nENDHDR\n\x07";
    assert_eq!(imagia::metadata(pam).unwrap().comments, ["note"]);
}

#[test]
fn cicp_of_png() {
    let image = imagia::Image::from_u8(2, 1, imagia::ColorType::Rgb, vec![0; 6]).unwrap();
    let mut png = image.encode(imagia::Encode::Png).unwrap();
    assert_eq!(imagia::metadata(&png).unwrap().cicp, None);
    let mut chunk = vec![0, 0, 0, 4];
    chunk.extend_from_slice(b"cICP");
    chunk.extend_from_slice(&[9, 16, 0, 1]);
    chunk.extend_from_slice(&[0; 4]);
    png.splice(33..33, chunk);
    let cicp = imagia::metadata(&png).unwrap().cicp.unwrap();
    assert_eq!(
        (cicp.primaries, cicp.transfer, cicp.matrix, cicp.full_range),
        (9, 16, 0, true)
    );
}

#[test]
fn cicp_is_written_into_png_and_replaced() {
    let image = imagia::Image::from_u8(2, 1, imagia::ColorType::Rgb, vec![0; 6]).unwrap();
    let png = image.encode(imagia::Encode::Png).unwrap();
    let meta = imagia::Metadata {
        cicp: Some(imagia::Cicp {
            primaries: 12,
            transfer: 13,
            matrix: 6,
            full_range: false,
        }),
        ..imagia::Metadata::default()
    };
    let with = imagia::embed_metadata(&png, &meta).unwrap();
    assert_eq!(imagia::metadata(&with).unwrap().cicp, meta.cicp);
    let other = imagia::Metadata {
        cicp: Some(imagia::Cicp {
            primaries: 9,
            transfer: 16,
            matrix: 0,
            full_range: true,
        }),
        ..imagia::Metadata::default()
    };
    let again = imagia::embed_metadata(&with, &other).unwrap();
    assert_eq!(imagia::metadata(&again).unwrap().cicp, other.cicp);
    assert_eq!(again.windows(4).filter(|w| w == b"cICP").count(), 1);
    assert_eq!(imagia::decode(&again).unwrap(), image);
}

#[cfg(feature = "jxl")]
#[test]
fn cicp_of_jxl_enum_colour_encoding_is_srgb_or_absent() {
    let image = imagia::Image::from_u8(8, 8, imagia::ColorType::Rgb, vec![90; 8 * 8 * 3]).unwrap();
    let bytes = image.encode(imagia::Encode::Jxl).unwrap();
    let cicp = imagia::metadata(&bytes).unwrap().cicp;
    if let Some(cicp) = cicp {
        assert_eq!((cicp.primaries, cicp.transfer), (1, 13));
    }
}

fn tiff_with_resolution(unit: Option<u16>) -> Vec<u8> {
    let entries: Vec<(u16, u16, u32)> = [(282, 5, 64), (283, 5, 72)]
        .into_iter()
        .chain(unit.map(|u| (296, 3, u32::from(u))))
        .collect();
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
    for (tag, kind, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&1_u32.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.resize(64, 0);
    for (numerator, denominator) in [(600_u32, 2_u32), (150, 1)] {
        out.extend_from_slice(&numerator.to_le_bytes());
        out.extend_from_slice(&denominator.to_le_bytes());
    }
    out
}

#[test]
fn tiff_resolution_keeps_the_rational_and_defaults_to_inches() {
    use imagia::{Resolution, ResolutionUnit};
    let meta = imagia::metadata(&tiff_with_resolution(None)).unwrap();
    let resolution = meta.resolution.unwrap();
    assert_eq!(
        resolution,
        Resolution {
            x: (600, 2),
            y: (150, 1),
            unit: ResolutionUnit::Inch
        }
    );
    assert_eq!(resolution.dpi(), Some((300.0, 150.0)));
    assert_eq!(resolution.size_in_inches(2400, 3180), Some((8.0, 21.2)));
    let cm = imagia::metadata(&tiff_with_resolution(Some(3)))
        .unwrap()
        .resolution
        .unwrap();
    assert_eq!(cm.unit, ResolutionUnit::Centimeter);
    assert_eq!(cm.dpi(), Some((762.0, 381.0)));
    let aspect = imagia::metadata(&tiff_with_resolution(Some(1)))
        .unwrap()
        .resolution
        .unwrap();
    assert_eq!(aspect.dpi(), None);
}

#[test]
fn jfif_png_and_bmp_densities() {
    use imagia::ResolutionUnit;
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
    jpeg.extend_from_slice(b"JFIF\0\x01\x02\x02\x00\x76\x00\x76\x00\x00");
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    let jfif = imagia::metadata(&jpeg).unwrap().resolution.unwrap();
    assert_eq!((jfif.x, jfif.unit), ((118, 1), ResolutionUnit::Centimeter));

    let pixel = |color, value: &[u16]| imagia::Image::filled(1, 1, 8, color, value).unwrap();
    let png = pixel(imagia::ColorType::Gray, &[0])
        .encode(imagia::Encode::Png)
        .unwrap();
    let ihdr_end = 8 + 8 + 13 + 4;
    let mut with_phys = png[..ihdr_end].to_vec();
    with_phys.extend_from_slice(&9_u32.to_be_bytes());
    with_phys.extend_from_slice(b"pHYs");
    with_phys.extend_from_slice(&11811_u32.to_be_bytes());
    with_phys.extend_from_slice(&11811_u32.to_be_bytes());
    with_phys.push(1);
    with_phys.extend_from_slice(&0_u32.to_be_bytes());
    with_phys.extend_from_slice(&png[ihdr_end..]);
    let phys = imagia::metadata(&with_phys).unwrap().resolution.unwrap();
    let (x, _) = phys.dpi().unwrap();
    assert!((x - 300.0).abs() < 0.01, "{x}");

    let mut bmp = pixel(imagia::ColorType::Rgb, &[0, 0, 0])
        .encode(imagia::Encode::Bmp)
        .unwrap();
    bmp[38..42].copy_from_slice(&2835_i32.to_le_bytes());
    bmp[42..46].copy_from_slice(&(-1_i32).to_le_bytes());
    assert_eq!(imagia::metadata(&bmp).unwrap().resolution, None);
    bmp[42..46].copy_from_slice(&2835_i32.to_le_bytes());
    let density = imagia::metadata(&bmp).unwrap().resolution.unwrap();
    assert_eq!((density.y, density.unit), ((2835, 1), ResolutionUnit::Meter));
}

#[test]
fn jfif_aspect_only_density_stays_without_exif_resolution() {
    let meta = imagia::metadata(&fixture("tagged.jpg")).unwrap();
    assert_eq!(meta.resolution.map(|r| r.unit), Some(imagia::ResolutionUnit::Aspect));
    assert_eq!(imagia::metadata(&fixture("tagged.tif")).unwrap().resolution, None);
}
