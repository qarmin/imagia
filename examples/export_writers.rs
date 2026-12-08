//! Writes files of the EXR, DDS, PNG and TIFF writers into `<dir>` for `scripts/verify_writers_python.py`: every file `<name>` gets `<name>.ours` (our decode as raw little-endian samples) and a line in `manifest.tsv` (name, sample type, width, height, channels).
//! `export_writers decode <dir>` only decodes the files already in `<dir>` the same way (EXR as float, the rest as bytes), `decode-float <dir>` decodes all of them as float.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::print_stderr
)]

use std::fmt::Write as _;
use std::path::Path;

use imgalifier::{
    BlockFormat, ColorType, Decode, Encode, EncodeFloat, ExrCompression, FloatImage, Image, TiffCompression,
};

fn float_picture(w: u32, h: u32, channels: u32) -> FloatImage {
    let mut data = Vec::with_capacity((w * h * channels) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..channels {
                let smooth = (x as f32 / w as f32) * 3.0 + (y as f32 / h as f32) * (c as f32 + 0.5);
                let noise = ((x * 7919 + y * 104_729 + c * 31) % 97) as f32 / 400.0;
                data.push(if c == 3 {
                    (x + y) as f32 / (w + h) as f32
                } else {
                    smooth + noise
                });
            }
        }
    }
    let color = if channels == 4 { ColorType::Rgba } else { ColorType::Rgb };
    FloatImage::new(w, h, color, data).unwrap()
}

fn u8_picture(w: u32, h: u32) -> Image {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let n = (x * 7919 + y * 104_729) % 61;
            data.extend_from_slice(&[
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                (n * 4) as u8,
                ((x + y) % 256) as u8,
            ]);
        }
    }
    Image::from_u8(w, h, ColorType::Rgba, data).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (decode_only, all_float, dir) = match args.as_slice() {
        [mode, dir] if mode == "decode" => (true, false, Path::new(dir)),
        [mode, dir] if mode == "decode-float" => (true, true, Path::new(dir)),
        [dir] => (false, false, Path::new(dir)),
        _ => panic!("usage: export_writers [decode | decode-float] <dir>"),
    };
    std::fs::create_dir_all(dir).unwrap();
    let mut manifest = String::new();
    let mut write = |name: &str, bytes: Vec<u8>, float: bool| {
        std::fs::write(dir.join(name), &bytes).unwrap();
        let decode = Decode::new(&bytes);
        let (raw, w, h, c, kind) = if float {
            let image = match decode.run_float() {
                Ok(image) => image,
                Err(error) => return eprintln!("{name}: {error}"),
            };
            let raw: Vec<u8> = image.data().iter().flat_map(|v| v.to_le_bytes()).collect();
            (raw, image.width(), image.height(), image.channels(), "f32")
        } else {
            let image = match decode.run() {
                Ok(image) => image,
                Err(error) => return eprintln!("{name}: {error}"),
            };
            let c = image.color().channels();
            match image.as_u16() {
                Some(samples) => {
                    let raw = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
                    (raw, image.width(), image.height(), c, "u16")
                }
                None => (image.as_u8().unwrap().to_vec(), image.width(), image.height(), c, "u8"),
            }
        };
        std::fs::write(dir.join(format!("{name}.ours")), raw).unwrap();
        writeln!(manifest, "{name}\t{kind}\t{w}\t{h}\t{c}").unwrap();
    };
    if decode_only {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.ends_with(".ours") && name != "manifest.tsv")
            .collect();
        names.sort();
        for name in names {
            let bytes = std::fs::read(dir.join(&name)).unwrap();
            let float = all_float || name.ends_with(".exr");
            write(&name, bytes, float);
        }
        std::fs::write(dir.join("manifest.tsv"), manifest).unwrap();
        return;
    }

    let compressions = [
        ("none", ExrCompression::None),
        ("rle", ExrCompression::Rle),
        ("zips", ExrCompression::Zips),
        ("zip", ExrCompression::Zip),
        ("piz", ExrCompression::Piz),
        ("b44", ExrCompression::B44),
        ("b44a", ExrCompression::B44A),
        ("pxr24", ExrCompression::Pxr24),
    ];
    for channels in [3, 4] {
        let image = float_picture(203, 141, channels);
        for (label, compression) in compressions {
            for half in [true, false] {
                let depth = if half { "half" } else { "float" };
                let how = EncodeFloat::ExrWith { half, compression };
                write(
                    &format!("scan_{channels}_{depth}_{label}.exr"),
                    image.encode_threaded(how, 4).unwrap(),
                    true,
                );
                for tile in [32, 64] {
                    let how = EncodeFloat::ExrTiled {
                        half,
                        compression,
                        tile,
                    };
                    write(
                        &format!("tile{tile}_{channels}_{depth}_{label}.exr"),
                        image.encode_threaded(how, 4).unwrap(),
                        true,
                    );
                }
            }
        }
    }
    let hdr = float_picture(203, 141, 3);
    write("bc6h.dds", hdr.encode_threaded(EncodeFloat::DdsBc6h, 4).unwrap(), true);

    let picture = u8_picture(203, 141);
    for (label, format) in [
        ("bc1", BlockFormat::Bc1),
        ("bc2", BlockFormat::Bc2),
        ("bc3", BlockFormat::Bc3),
        ("bc4", BlockFormat::Bc4),
        ("bc5", BlockFormat::Bc5),
        ("bc7", BlockFormat::Bc7),
    ] {
        write(
            &format!("{label}.dds"),
            picture.encode_threaded(Encode::DdsBlock { format }, 4).unwrap(),
            false,
        );
    }
    let big = u8_picture(1900, 1300);
    write("threads4.png", big.encode_threaded(Encode::Png, 4).unwrap(), false);
    let deflate = Encode::TiffWith {
        compression: TiffCompression::Deflate,
    };
    write("threads4.tif", big.encode_threaded(deflate, 4).unwrap(), false);
    write("unci8.heif", picture.encode(Encode::HeifUncompressed).unwrap(), false);
    let wide: Vec<u16> = picture
        .as_u8()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, &v)| u16::from(v) << 8 | (i % 256) as u16)
        .collect();
    let wide = Image::from_u16(203, 141, 16, ColorType::Rgba, wide).unwrap();
    write("unci16.heif", wide.encode(Encode::HeifUncompressed).unwrap(), false);
    let heif_jpeg = Encode::HeifJpeg {
        quality: 90,
        subsampling: imgalifier::Subsampling::S420,
    };
    write("jpeg.heif", picture.encode(heif_jpeg).unwrap(), false);
    std::fs::write(dir.join("manifest.tsv"), manifest).unwrap();
}
