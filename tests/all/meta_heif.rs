//! EXIF and XMP items of HEIF and AVIF files: listing and stripping with the offsets of the other items recomputed.
#![cfg(all(feature = "heif", feature = "avif", feature = "metadata"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::{Path, PathBuf};

use imagia::{
    ColorType, Encode, Image, Kind, Metadata, MetadataKinds, Subsampling, decode, embed_metadata, inspect, metadata,
    strip_metadata, strip_metadata_file,
};

fn image() -> Image {
    let data: Vec<u8> = (0..32 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(32, 24, ColorType::Rgb, data).unwrap()
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let image = image();
    let meta = Metadata {
        exif: Some(b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec()),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let heif = image
        .encode(Encode::HeifJpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let unci = image.encode(Encode::HeifUncompressed).unwrap();
    let avif =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/avif/src00-61x37-avifenc-420-q60.avif"))
            .unwrap();
    vec![
        ("heic", embed_metadata(&heif, &meta).unwrap()),
        ("unci.heic", embed_metadata(&unci, &meta).unwrap()),
        ("avif", embed_metadata(&avif, &meta).unwrap()),
    ]
}

#[test]
fn items_are_removed_and_the_rest_still_decodes() {
    for (name, file) in files() {
        let report = inspect(&file).unwrap();
        assert!(
            report.kinds().contains(MetadataKinds::EXIF | MetadataKinds::XMP),
            "{name}"
        );
        assert!(report.segments_of(Kind::Exif).all(|s| !s.payload.is_empty()), "{name}");
        let stripped = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert!(stripped.len() < file.len(), "{name}");
        assert!(inspect(&stripped).unwrap().segments.is_empty(), "{name}");
        let back = metadata(&stripped).unwrap();
        assert!(back.exif.is_none() && back.xmp.is_none(), "{name}");
        assert_eq!(decode(&stripped).unwrap(), decode(&file).unwrap(), "{name}");

        let one = strip_metadata(&file, MetadataKinds::XMP).unwrap();
        let kinds = inspect(&one).unwrap().kinds();
        assert!(
            kinds.contains(MetadataKinds::EXIF) && !kinds.contains(MetadataKinds::XMP),
            "{name}"
        );
        assert_eq!(decode(&one).unwrap(), decode(&file).unwrap(), "{name}");
        assert!(matches!(
            strip_metadata(&stripped, MetadataKinds::privacy()).unwrap(),
            std::borrow::Cow::Borrowed(_)
        ));
    }
}

#[test]
fn damaged_files_give_errors_not_panics() {
    for (_, file) in files() {
        for cut in (0..file.len()).step_by(11) {
            let _ = strip_metadata(&file[..cut], MetadataKinds::all());
        }
        let mut broken = file;
        for i in (0..broken.len().min(600)).step_by(2) {
            broken[i] ^= 0x7F;
            let _ = strip_metadata(&broken, MetadataKinds::all());
            broken[i] ^= 0x7F;
        }
    }
}

fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_heif")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn exiftool_sees_the_same_after_stripping() {
    if crate::external::command("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let d = dir("exiftool");
    for (name, file) in files() {
        let path = d.join(format!("a.{name}"));
        std::fs::write(&path, &file).unwrap();
        let out = crate::external::command("exiftool")
            .args(["-a", "-G1", "-s"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("Orientation"), "{name}");
        assert!(strip_metadata_file(&path, MetadataKinds::privacy()).unwrap(), "{name}");
        let out = crate::external::command("exiftool")
            .args(["-a", "-G1", "-s", "-validate", "-warning"])
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            !text.contains("Orientation") && !text.contains("XMPToolkit"),
            "{name}\n{text}"
        );
        assert!(!text.contains("Error"), "{name}\n{text}");
        decode(&std::fs::read(&path).unwrap()).unwrap();
    }
}

#[test]
fn files_of_real_encoders_are_stripped() {
    let tools = ["heif-enc", "avifenc", "exiftool"];
    if tools
        .iter()
        .any(|t| crate::external::command(t).arg("--version").output().is_err())
    {
        eprintln!("heif-enc, avifenc or exiftool not installed, skipped");
        return;
    }
    let d = dir("encoders");
    let jpeg = image()
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let jpeg = imagia::edit_exif(&jpeg, |e| {
        e.set("Make", "Maker")?;
        e.set("Orientation", 1_u16)?;
        e.set("GPS:GPSLatitudeRef", "N")
    })
    .unwrap();
    let jpeg = imagia::edit_xmp(&jpeg, |x| x.set("dc:creator", ["Alice"].as_slice())).unwrap();
    let source = d.join("in.jpg");
    std::fs::write(&source, &jpeg).unwrap();
    let heic = d.join("a.heic");
    let avif = d.join("a.avif");
    crate::external::run_ok(crate::external::command("heif-enc").arg("-o").arg(&heic).arg(&source));
    crate::external::run_ok(crate::external::command("avifenc").arg(&source).arg(&avif));
    for path in [heic, avif] {
        let before = crate::external::command("exiftool")
            .args(["-a", "-G1", "-s"])
            .arg(&path)
            .output()
            .unwrap();
        let before = String::from_utf8_lossy(&before.stdout).into_owned();
        assert!(
            before.contains("Maker"),
            "{}: the encoder kept the EXIF\n{before}",
            path.display()
        );
        let original = std::fs::read(&path).unwrap();
        let size_of = |path: &Path| {
            let out = crate::external::command("exiftool")
                .args(["-ImageSize", "-s3"])
                .arg(path)
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        };
        let size_before = size_of(&path);
        let pixels = decode(&original);
        assert!(
            strip_metadata_file(&path, MetadataKinds::privacy()).unwrap(),
            "{}",
            path.display()
        );
        let after = crate::external::command("exiftool")
            .args(["-a", "-G1", "-s", "-validate", "-warning"])
            .arg(&path)
            .output()
            .unwrap();
        let after = String::from_utf8_lossy(&after.stdout);
        assert!(
            !after.contains("Maker") && !after.contains("Alice") && !after.contains("Error"),
            "{}\n{after}",
            path.display()
        );
        let stripped = std::fs::read(&path).unwrap();
        assert!(stripped.len() < original.len());
        if let Ok(pixels) = pixels {
            assert_eq!(decode(&stripped).unwrap(), pixels, "{}", path.display());
        }
        assert_eq!(size_of(&path), size_before);
    }
}

#[test]
fn exif_and_xmp_of_heif_and_avif_are_edited() {
    for (name, file) in files() {
        let pixels = decode(&file).unwrap();
        let edited = imagia::edit_exif(&file, |e| {
            e.set("Artist", "Somebody")?;
            e.set("Make", "A maker with a longer name")
        })
        .unwrap();
        let exif = imagia::read_exif(&edited).unwrap().unwrap();
        assert_eq!(exif.get("Artist").unwrap().as_str(), Some("Somebody"), "{name}");
        assert_eq!(exif.orientation(), Some(6), "{name}: the other tags stay");
        assert_eq!(inspect(&edited).unwrap().segments_of(Kind::Exif).count(), 1, "{name}");
        assert_eq!(decode(&edited).unwrap(), pixels, "{name}");

        let emptied = imagia::edit_exif(&edited, |e| {
            for entry in e.entries() {
                if entry.removable() {
                    e.remove(entry.tag)?;
                }
            }
            Ok(())
        })
        .unwrap();
        assert!(imagia::read_exif(&emptied).unwrap().is_none(), "{name}");
        assert_eq!(decode(&emptied).unwrap(), pixels, "{name}");

        let xmp = imagia::edit_xmp(&file, |x| x.set("dc:creator", ["Me"].as_slice())).unwrap();
        let read = imagia::read_xmp(&xmp).unwrap().unwrap();
        assert_eq!(read.get("dc:creator").unwrap().as_text(), Some("Me"), "{name}");
        assert_eq!(decode(&xmp).unwrap(), pixels, "{name}");
        assert!(matches!(
            imagia::edit_exif(&file, |_| Ok(())).unwrap(),
            std::borrow::Cow::Borrowed(_)
        ));
    }
}

fn icc_files() -> Vec<(&'static str, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/avif");
    let mut profile: Vec<u8> = (0..128).map(|i| (i * 7 % 251 + 1) as u8).collect();
    profile[36..40].copy_from_slice(b"acsp");
    let meta = Metadata {
        icc: Some(profile),
        ..Metadata::default()
    };
    let heif = image()
        .encode(Encode::HeifJpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    vec![
        (
            "avifenc",
            std::fs::read(root.join("src00-61x37-avifenc-icc-profile.avif")).unwrap(),
        ),
        ("embedded", embed_metadata(&heif, &meta).unwrap()),
    ]
}

#[test]
fn icc_profiles_are_removed_and_the_rest_still_decodes() {
    for (name, file) in icc_files() {
        let report = inspect(&file).unwrap();
        let profile = report
            .segments_of(Kind::Icc)
            .next()
            .unwrap_or_else(|| panic!("{name}: no ICC segment"));
        let original = file[profile.payload.clone()].to_vec();
        assert!(metadata(&file).unwrap().icc.is_some(), "{name}");

        let stripped = strip_metadata(&file, MetadataKinds::ICC).unwrap();
        assert!(
            stripped.len() + original.len() <= file.len(),
            "{name}: the file shrinks by the profile"
        );
        assert!(
            inspect(&stripped).unwrap().segments_of(Kind::Icc).next().is_none(),
            "{name}"
        );
        assert!(metadata(&stripped).unwrap().icc.is_none(), "{name}");
        assert!(
            !original.is_empty()
                && !stripped
                    .windows(original.len().min(32))
                    .any(|w| w == &original[..original.len().min(32)]),
            "{name}: the profile bytes are gone"
        );
        assert_eq!(
            decode(&stripped).unwrap().to_le_bytes(),
            decode(&file).unwrap().to_le_bytes(),
            "{name}"
        );
        assert!(matches!(
            strip_metadata(&stripped, MetadataKinds::ICC).unwrap(),
            std::borrow::Cow::Borrowed(_)
        ));
        let kept = strip_metadata(&file, MetadataKinds::privacy()).unwrap();
        assert!(
            matches!(kept, std::borrow::Cow::Borrowed(_)),
            "{name}: privacy keeps the profile"
        );
    }
}

#[test]
fn files_without_their_icc_profile_are_read_by_libheif_and_libavif() {
    let dir = dir("icc_strip");
    for (name, file) in icc_files() {
        let stripped = strip_metadata(&file, MetadataKinds::ICC).unwrap();
        let (ext, tool) = if name == "avifenc" {
            ("avif", "avifdec")
        } else {
            ("heic", "heif-dec")
        };
        let run_tool = |label: &str, bytes: &[u8]| {
            let (input, output) = (
                dir.join(format!("{name}_{label}.{ext}")),
                dir.join(format!("{name}_{label}.png")),
            );
            std::fs::write(&input, bytes).unwrap();
            crate::external::command(tool).arg(&input).arg(&output).output().ok()
        };
        let Some(original) = run_tool("original", &file) else {
            eprintln!("{tool} not installed, skipped");
            continue;
        };
        if !original.status.success() {
            eprintln!("{tool} cannot read the original {name} file here, skipped");
            continue;
        }
        let run = run_tool("stripped", &stripped).unwrap();
        assert!(
            run.status.success(),
            "{name}: {tool}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
