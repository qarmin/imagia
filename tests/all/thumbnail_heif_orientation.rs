//! `thumbnail_image` of a HEIC, AVIF or JPEG XL file whose rotation is stored as `irot` or in EXIF is upright and reports the
//! upright size.
#![cfg(all(
    feature = "heif",
    feature = "avif",
    feature = "jxl",
    feature = "jpeg",
    feature = "metadata"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{ColorType, Encode, Image, Subsampling, edit_exif, thumbnail_image};

#[test]
fn rotated_heic_avif_and_jxl_come_out_upright() {
    if ["heif-enc", "avifenc", "cjxl"]
        .iter()
        .any(|t| crate::external::command(t).arg("--version").output().is_err())
    {
        eprintln!("heif-enc or avifenc not installed, skipped");
        return;
    }
    let data: Vec<u8> = (0..64 * 32 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let jpeg = Image::from_u8(64, 32, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let jpeg = edit_exif(&jpeg, |e| e.set("Orientation", 6_u16)).unwrap().into_owned();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/thumbnail_heif_orientation");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("in.jpg");
    std::fs::write(&source, &jpeg).unwrap();
    let upright = thumbnail_image(&jpeg, 1000, 1000).unwrap();
    assert_eq!((upright.original_width, upright.original_height), (32, 64));
    for (name, tool) in [("a.heic", "heif-enc"), ("a.avif", "avifenc"), ("a.jxl", "cjxl")] {
        let path = dir.join(name);
        let args: Vec<&std::ffi::OsStr> = if tool == "heif-enc" {
            vec!["-o".as_ref(), path.as_os_str(), source.as_os_str()]
        } else {
            vec![source.as_os_str(), path.as_os_str()]
        };
        assert!(
            crate::external::command(tool)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
        let bytes = std::fs::read(&path).unwrap();
        let thumb = thumbnail_image(&bytes, 1000, 1000).unwrap();
        let pair = (thumb.image.width(), thumb.image.height());
        assert_eq!(pair, (32, 64), "{name}: the picture is upright");
        assert_eq!((thumb.original_width, thumb.original_height), (32, 64), "{name}");
    }
}
