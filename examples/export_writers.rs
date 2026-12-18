//! Writes files of the EXR, DDS, PNG and TIFF writers into `<dir>` for `scripts/verify_writers_python.py`: every file `<name>` gets `<name>.ours` (our decode as raw little-endian samples) and a line in `manifest.tsv` (name, sample type, width, height, channels).
//! `export_writers decode <dir>` only decodes the files already in `<dir>` the same way (EXR as float, the rest as bytes), `decode-float <dir>` decodes all of them as float.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::print_stderr
)]

use std::{fmt::Write as _, path::Path};

use imagia::{BlockFormat, ColorType, Decode, Encode, EncodeFloat, ExrCompression, FloatImage, Image, TiffCompression};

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

const MODE_SEED: u32 = 0x1234_5678;

fn next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
    *state >> 16
}

/// 4x4 blocks of two to four flat colours split by random lines, with and without alpha: reaches the partitioned block modes.
fn block_picture(blocks: u32, colours: u32, alpha: bool, noise: u32) -> Image {
    let mut state = MODE_SEED ^ colours ^ noise;
    let size = blocks * 4;
    let mut data = vec![0_u8; (size * size * 4) as usize];
    for by in 0..blocks {
        for bx in 0..blocks {
            let palette: Vec<[u8; 4]> = (0..colours)
                .map(|_| {
                    let a = if alpha { (next(&mut state) % 256) as u8 } else { 255 };
                    [
                        next(&mut state) as u8,
                        next(&mut state) as u8,
                        next(&mut state) as u8,
                        a,
                    ]
                })
                .collect();
            let (nx, ny) = (next(&mut state) % 5, next(&mut state) % 5);
            for y in 0..4 {
                for x in 0..4 {
                    let region = ((x * nx + y * ny) / 4 + (x + y) % 2) % colours;
                    let mut pixel = palette[region as usize];
                    for channel in &mut pixel {
                        let jitter = (next(&mut state) % (noise * 2 + 1)) as i32 - noise as i32;
                        *channel = (i32::from(*channel) + jitter).clamp(0, 255) as u8;
                    }
                    let at = (((by * 4 + y) * size + bx * 4 + x) * 4) as usize;
                    data[at..at + 4].copy_from_slice(&pixel);
                }
            }
        }
    }
    Image::from_u8(size, size, ColorType::Rgba, data).unwrap()
}

fn hdr_blocks(blocks: u32, colours: u32, range: f32) -> FloatImage {
    let mut state = MODE_SEED ^ colours;
    let size = blocks * 4;
    let mut data = vec![0.0_f32; (size * size * 3) as usize];
    for by in 0..blocks {
        for bx in 0..blocks {
            let palette: Vec<[f32; 3]> = (0..colours)
                .map(|_| [0, 1, 2].map(|_| (next(&mut state) % 1000) as f32 / 1000.0 * range))
                .collect();
            let (nx, ny) = (next(&mut state) % 5, next(&mut state) % 5);
            for y in 0..4 {
                for x in 0..4 {
                    let region = ((x * nx + y * ny) / 4 + (x + y) % 2) % colours;
                    let jitter = (next(&mut state) % 100) as f32 / 1000.0 * range / 4.0;
                    let at = (((by * 4 + y) * size + bx * 4 + x) * 3) as usize;
                    for c in 0..3 {
                        data[at + c] = palette[region as usize][c] + jitter;
                    }
                }
            }
        }
    }
    FloatImage::new(size, size, ColorType::Rgb, data).unwrap()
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
        ("dwaa", ExrCompression::Dwaa),
        ("dwab", ExrCompression::Dwab),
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
    for (colours, alpha, noise) in [
        (2, false, 0),
        (3, false, 0),
        (2, true, 0),
        (3, true, 0),
        (4, false, 6),
        (2, false, 20),
        (4, true, 12),
    ] {
        let blocks = block_picture(48, colours, alpha, noise);
        let name = format!("bc7_c{colours}_a{}_n{noise}.dds", u8::from(alpha));
        let format = BlockFormat::Bc7;
        write(
            &name,
            blocks.encode_threaded(Encode::DdsBlock { format }, 4).unwrap(),
            false,
        );
    }
    for (colours, range) in [(1, 1.0), (2, 1.0), (3, 1.0), (2, 50.0), (3, 2000.0), (2, 60000.0)] {
        let blocks = hdr_blocks(48, colours, range);
        write(
            &format!("bc6h_c{colours}_r{range}.dds"),
            blocks.encode_threaded(EncodeFloat::DdsBc6h, 4).unwrap(),
            true,
        );
    }
    for (colours, range) in [(2, 1.0), (3, 50.0)] {
        let blocks = hdr_blocks(48, colours, range);
        let centred: Vec<f32> = blocks.data().iter().map(|v| v - range / 2.0).collect();
        let signed = FloatImage::new(blocks.width(), blocks.height(), ColorType::Rgb, centred).unwrap();
        write(
            &format!("bc6h_signed_c{colours}_r{range}.dds"),
            signed.encode_threaded(EncodeFloat::DdsBc6hSigned, 4).unwrap(),
            true,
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
        subsampling: imagia::Subsampling::S420,
    };
    write("jpeg.heif", picture.encode(heif_jpeg).unwrap(), false);
    std::fs::write(dir.join("manifest.tsv"), manifest).unwrap();
}
