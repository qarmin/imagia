//! `embed_metadata_files <source> <dir> [container...]`: takes the EXIF, ICC and XMP of `<source>` as `metadata` reads
//! them, encodes its picture to PNG, TIFF, WebP, JPEG XL, JPEG and both HEIF writers, and embeds the metadata into those
//! files and into every further `container` file (AVIF, HEIC, ...); the results go to `<dir>` for exiftool. JPEG XL gets
//! no ICC profile (it belongs to its codestream).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use imgalifier::{Encode, Metadata, Subsampling, decode, embed_metadata, metadata};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, dir, containers @ ..] = args.as_slice() else {
        panic!("usage: embed_metadata_files <source> <dir> [container...]");
    };
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).unwrap();
    let bytes = std::fs::read(source).unwrap();
    let meta = metadata(&bytes).unwrap();
    let image = decode(&bytes).unwrap();
    let jpeg = Encode::Jpeg {
        quality: 90,
        subsampling: Subsampling::S420,
    };
    let heif_jpeg = Encode::HeifJpeg {
        quality: 90,
        subsampling: Subsampling::S420,
    };
    let encoded = [
        ("png", Encode::Png),
        ("tif", Encode::Tiff),
        ("webp", Encode::Webp),
        ("jxl", Encode::Jxl),
        ("jpg", jpeg),
        ("unci.heif", Encode::HeifUncompressed),
        ("jpeg.heif", heif_jpeg),
    ];
    for (name, how) in encoded {
        let file = image.encode(how).unwrap();
        let meta = if name == "jxl" {
            Metadata {
                icc: None,
                ..meta.clone()
            }
        } else {
            meta.clone()
        };
        std::fs::write(dir.join(format!("out.{name}")), embed_metadata(&file, &meta).unwrap()).unwrap();
    }
    for path in containers {
        let path = Path::new(path);
        let file = std::fs::read(path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        std::fs::write(dir.join(format!("out_{name}")), embed_metadata(&file, &meta).unwrap()).unwrap();
    }
}
