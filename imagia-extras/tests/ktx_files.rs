//! KTX 1.1 (both byte orders) and KTX 2.0 (stored, Zstandard, zlib) files with random `BCn`, ETC2 and EAC blocks decode
//! to the samples of texture2ddecoder (`.t2d`, RGBA, transparent punch-through pixels black); 16-bit EAC is compared
//! in its top 8 bits, signed EAC through texture2ddecoder's `(v + 1023) >> 3`. Uncompressed files with bottom-up
//! rows and half floats are checked against the samples they were written from (`tmp/scratch/python/ktx/testdata.py`).
#![cfg(feature = "ktx")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::legacy::{Decode, decode_float, frames_float};
use imagia::ColorType;

fn read(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/corpus/ktx/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn check(name: &str, color: ColorType, compared: usize) {
    let image = Decode::new(&read(name)).run().unwrap();
    assert_eq!(image.color(), color, "{name}");
    let reference = read(&format!("{name}.t2d"));
    let signed = name.contains("signed");
    let ours: Vec<u8> = match image.as_u8() {
        Some(samples) => samples.to_vec(),
        None => image
            .as_u16()
            .expect("8 or 16-bit")
            .iter()
            .map(|&v| {
                if signed {
                    (((u32::from(v) * 2046 + 32767) / 65535) >> 3) as u8
                } else {
                    (v >> 8) as u8
                }
            })
            .collect(),
    };
    let channels = image.channels();
    assert_eq!(ours.len() / channels, reference.len() / 4, "{name}");
    for (i, (o, r)) in ours.chunks(channels).zip(reference.chunks(4)).enumerate() {
        assert_eq!(o[..compared], r[..compared], "{name} pixel {i}");
    }
}

#[test]
fn ktx1_blocks_in_both_byte_orders() {
    check("bc1_be.ktx", ColorType::Rgb, 3);
    check("bc4_le.ktx", ColorType::Gray, 1);
    check("bc5_be.ktx", ColorType::Rgb, 2);
    check("bc7_le.ktx", ColorType::Rgba, 4);
    check("etc2_rgba8_le.ktx", ColorType::Rgba, 4);
}

#[test]
fn ktx2_blocks_stored_and_supercompressed() {
    check("bc1a_zstd.ktx2", ColorType::Rgba, 3);
    check("bc3_zlib.ktx2", ColorType::Rgba, 4);
    check("etc2_stored.ktx2", ColorType::Rgb, 3);
    check("etc2a1_zstd.ktx2", ColorType::Rgba, 4);
    check("r11_zlib.ktx2", ColorType::Gray, 1);
    check("rg11_signed_zstd.ktx2", ColorType::Rgb, 2);
}

#[test]
fn bottom_up_rows_are_flipped() {
    check("bgra8_up.ktx2", ColorType::Rgba, 4);
    let image = Decode::new(&read("rgb16_be_up.ktx")).run().unwrap();
    let expected: Vec<u16> = read("rgb16_be_up.ktx.u16")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    assert_eq!(image.as_u16().unwrap(), expected);
}

#[test]
fn half_floats_keep_their_range() {
    let bytes = read("rgba16f_zstd.ktx2");
    let float = decode_float(&bytes).unwrap();
    let expected: Vec<f32> = read("rgba16f_zstd.ktx2.f32")
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| f32::from_le_bytes(c))
        .collect();
    assert_eq!(float.data(), expected);
    let image = Decode::new(&bytes).run().unwrap();
    let clamped: Vec<u16> = expected
        .iter()
        .map(|&v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    assert_eq!(image.as_u16().unwrap(), clamped);
}

#[test]
fn ktx2_writer_round_trips_stored_zlib_and_zstd() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        let n = 7 * 5 * color.channels();
        let narrow = Image::from_u8(7, 5, color, (0..n).map(|i| (i * 13) as u8).collect()).unwrap();
        let wide = Image::from_u16(7, 5, 16, color, (0..n).map(|i| (i * 1999) as u16).collect()).unwrap();
        for image in [narrow, wide] {
            for how in [Encode::Ktx2, Encode::Ktx2Zlib, Encode::Ktx2Zstd] {
                let bytes = image.xencode(how).unwrap();
                assert_eq!(imagia_extras::Format::detect(&bytes), Some(imagia_extras::Format::Ktx));
                assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{how:?} {color:?}");
            }
        }
    }
    let ga = Image::from_u8(2, 1, ColorType::GrayAlpha, vec![10, 200, 30, 40]).unwrap();
    let back = Decode::new(&ga.xencode(Encode::Ktx2).unwrap()).run().unwrap();
    assert_eq!(back.color(), ColorType::Rgba);
    assert_eq!(back.as_u8().unwrap(), [10, 10, 10, 200, 30, 30, 30, 40]);
}

#[test]
fn ktx2_writer_file_for_external_readers() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let rgb: Vec<u8> = (0..16 * 9 * 3).map(|i| (i * 7 % 256) as u8).collect();
    let image = Image::from_u8(16, 9, ColorType::Rgb, rgb).unwrap();
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/stored.ktx2"), image.xencode(Encode::Ktx2).unwrap()).unwrap();
    std::fs::write(format!("{dir}/zlib.ktx2"), image.xencode(Encode::Ktx2Zlib).unwrap()).unwrap();
}

#[test]
fn ktx2_float_writer_round_trips_half_and_float() {
    use imagia::FloatImage;

    use crate::common::legacy::{EncodeFloat, XEncodeFloat};
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        let n = 6 * 5 * color.channels();
        let exact: Vec<f32> = (0..n).map(|i| (i as f32 - 40.0) * 0.25).collect();
        let fine: Vec<f32> = (0..n).map(|i| i as f32 * 0.123_457 - 3.0).collect();
        for (half, data) in [(true, &exact), (false, &fine)] {
            let image = FloatImage::new(6, 5, color, data.clone()).unwrap();
            for zlib in [false, true] {
                let bytes = image.xencode(EncodeFloat::Ktx2 { half, zlib }).unwrap();
                let back = decode_float(&bytes).unwrap();
                assert_eq!(back, image, "{color:?} half={half} zlib={zlib}");
            }
            let bytes = image.xencode(EncodeFloat::Ktx2Zstd { half }).unwrap();
            assert_eq!(decode_float(&bytes).unwrap(), image, "{color:?} half={half} zstd");
        }
    }
    let big = FloatImage::new(2, 1, ColorType::Gray, vec![1.0e6, -1.0e-9]).unwrap();
    let back = decode_float(
        &big.xencode(EncodeFloat::Ktx2 {
            half: true,
            zlib: false,
        })
        .unwrap(),
    )
    .unwrap();
    assert_eq!(back.data(), [f32::INFINITY, -0.0]);
    let ga = FloatImage::new(1, 1, ColorType::GrayAlpha, vec![0.0, 1.0]).unwrap();
    let bytes = ga
        .xencode(EncodeFloat::Ktx2 {
            half: false,
            zlib: false,
        })
        .unwrap();
    let back = decode_float(&bytes).unwrap();
    assert_eq!(back.color(), ColorType::Rgba);
    assert_eq!(back.data(), [0.0, 0.0, 0.0, 1.0]);
}

fn level_table(bytes: &[u8]) -> Vec<(usize, usize, usize)> {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let quad = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize;
    (0..word(12 + 4 * 7).max(1))
        .map(|i| (quad(80 + 24 * i), quad(88 + 24 * i), quad(96 + 24 * i)))
        .collect()
}

#[test]
fn ktx2_mip_chain_is_box_filtered_and_laid_out_smallest_first() {
    use imagia::{FloatImage, Image};

    use crate::common::legacy::{Encode, EncodeFloat, XEncode, XEncodeFloat};
    let data: Vec<u8> = (0..15).map(|i| (i * 17) as u8).collect();
    let image = Image::from_u8(5, 3, ColorType::Gray, data.clone()).unwrap();
    for zlib in [false, true] {
        let bytes = image.xencode(Encode::Ktx2Mips { zlib }).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "zlib={zlib}");
        let levels = level_table(&bytes);
        assert_eq!(levels.iter().map(|l| l.2).collect::<Vec<_>>(), [15, 2, 1]);
        assert!(levels[0].0 > levels[1].0 && levels[1].0 > levels[2].0, "{levels:?}");
        let level = |i: usize| {
            let (at, len, full) = levels[i];
            let raw = &bytes[at..at + len];
            if zlib {
                miniz_oxide::inflate::decompress_to_vec_zlib(raw).unwrap()
            } else {
                assert_eq!(at % 4, 0);
                assert_eq!(len, full);
                raw.to_vec()
            }
        };
        let mean = |taps: &[usize]| (taps.iter().map(|&i| u32::from(data[i])).sum::<u32>() + 2) / 4;
        assert_eq!(level(0), data);
        assert_eq!(level(1), [mean(&[0, 1, 5, 6]) as u8, mean(&[2, 3, 7, 8]) as u8]);
        let (a, b) = (level(1)[0], level(1)[1]);
        assert_eq!(level(2), [(u32::from(a) + u32::from(b)).div_ceil(2) as u8]);
    }
    let floats = FloatImage::new(4, 2, ColorType::Gray, (0..8).map(|i| i as f32).collect()).unwrap();
    let bytes = floats
        .xencode(EncodeFloat::Ktx2Mips {
            half: false,
            zlib: false,
        })
        .unwrap();
    assert_eq!(decode_float(&bytes).unwrap(), floats);
    let levels = level_table(&bytes);
    let (at, len, _) = levels[1];
    let level1: Vec<f32> = bytes[at..at + len]
        .chunks(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(level1, [2.5, 4.5]);
    assert_eq!(levels.len(), 3);
}

#[test]
fn ktx2_zstd_mip_chain_round_trips() {
    use imagia::{FloatImage, Image};

    use crate::common::legacy::{Encode, EncodeFloat, XEncode, XEncodeFloat};
    let data: Vec<u8> = (0..15 * 9 * 4).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(15, 9, ColorType::Rgba, data).unwrap();
    let bytes = image.xencode(Encode::Ktx2ZstdMips).unwrap();
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    assert_eq!(
        u32::from_le_bytes(bytes[44..48].try_into().unwrap()),
        2,
        "supercompression scheme"
    );
    let levels = level_table(&bytes);
    assert_eq!(levels.iter().map(|l| l.2).collect::<Vec<_>>(), [540, 112, 24, 4]);
    let floats = FloatImage::new(4, 2, ColorType::Gray, (0..8).map(|i| i as f32).collect()).unwrap();
    let bytes = floats.xencode(EncodeFloat::Ktx2ZstdMips { half: false }).unwrap();
    assert_eq!(decode_float(&bytes).unwrap(), floats);
    assert_eq!(level_table(&bytes).len(), 3);
}

#[test]
fn ktx2_block_writer_round_trips_through_our_decoder() {
    use imagia::{BlockFormat, Image};

    use crate::common::legacy::{Encode, XEncode};
    let rgba: Vec<u8> = (0..13 * 9 * 4)
        .map(|i| ((i / 4 % 13) * 19 + (i % 4) * 7) as u8)
        .collect();
    let image = Image::from_u8(13, 9, ColorType::Rgba, rgba).unwrap();
    for format in [
        BlockFormat::Bc1,
        BlockFormat::Bc2,
        BlockFormat::Bc3,
        BlockFormat::Bc4,
        BlockFormat::Bc5,
        BlockFormat::Bc7,
    ] {
        let via_dds = Decode::new(&image.xencode(Encode::dds_block(format)).unwrap())
            .run()
            .unwrap();
        for (zlib, mips) in [(false, false), (true, false), (false, true), (true, true)] {
            let bytes = image
                .xencode(Encode::Ktx2Block {
                    format,
                    zlib,
                    mips,
                    srgb: false,
                })
                .unwrap();
            let back = Decode::new(&bytes).run().unwrap();
            assert_eq!(
                back.as_u8().unwrap(),
                via_dds.as_u8().unwrap(),
                "{format:?} zlib={zlib} mips={mips}"
            );
            let levels = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
            let expected = if mips {
                image.width().max(image.height()).ilog2() + 1
            } else {
                1
            };
            assert_eq!(levels, expected, "{format:?} level count");
            let bytes = image
                .xencode(Encode::Ktx2BlockZstd {
                    format,
                    mips,
                    srgb: false,
                })
                .unwrap();
            assert_eq!(
                u32::from_le_bytes(bytes[44..48].try_into().unwrap()),
                2,
                "{format:?} scheme"
            );
            let back = Decode::new(&bytes).run().unwrap();
            assert_eq!(
                back.as_u8().unwrap(),
                via_dds.as_u8().unwrap(),
                "{format:?} zstd mips={mips}"
            );
        }
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = image
        .xencode(Encode::Ktx2Block {
            format: BlockFormat::Bc7,
            zlib: false,
            mips: false,
            srgb: false,
        })
        .unwrap();
    std::fs::write(format!("{dir}/bc7.ktx2"), bytes).unwrap();
}

#[test]
fn ktx2_bc6h_blocks_decode_like_the_dds_encoder() {
    use imagia::FloatImage;

    use crate::common::legacy::{EncodeFloat, XEncodeFloat};
    let (w, h) = (13u32, 9u32);
    let data: Vec<f32> = (0..w * h * 3).map(|i| ((i * 37) % 101) as f32 * 0.07 - 2.0).collect();
    let image = FloatImage::new(w, h, ColorType::Rgb, data).unwrap();
    for signed in [false, true] {
        let dds = image
            .xencode(if signed {
                EncodeFloat::DDS_BC6H_SIGNED
            } else {
                EncodeFloat::DDS_BC6H
            })
            .unwrap();
        let expected = decode_float(&dds).unwrap();
        for (zlib, mips) in [(false, false), (true, false), (false, true)] {
            let bytes = image.xencode(EncodeFloat::Ktx2Bc6h { signed, zlib, mips }).unwrap();
            assert_eq!(&bytes[12..16], &(if signed { 144u32 } else { 143 }).to_le_bytes());
            assert_eq!(
                decode_float(&bytes).unwrap(),
                expected,
                "signed={signed} zlib={zlib} mips={mips}"
            );
            assert_eq!(level_table(&bytes).len(), if mips { 4 } else { 1 });
        }
    }
}

#[test]
#[cfg(feature = "pkm")]
fn ktx2_etc2_blocks_are_no_worse_than_the_pkm_etc1_encoder() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let rgb: Vec<u8> = (0..13 * 9 * 3)
        .map(|i| ((i / 3 % 13) * 17 + (i / 39) * 9 + (i % 3) * 40) as u8)
        .collect();
    let image = Image::from_u8(13, 9, ColorType::Rgb, rgb.clone()).unwrap();
    let via_pkm = Decode::new(&image.xencode(Encode::Pkm).unwrap()).run().unwrap();
    let squared_error = |pixels: &[u8]| -> u64 {
        pixels
            .iter()
            .zip(&rgb)
            .map(|(&a, &b)| u64::from(a.abs_diff(b)).pow(2))
            .sum()
    };
    let pkm_error = squared_error(via_pkm.as_u8().unwrap());
    for (zlib, mips) in [(false, false), (true, false), (false, true), (true, true)] {
        let bytes = image
            .xencode(Encode::Ktx2Etc1 {
                zlib,
                mips,
                alpha: false,
                srgb: false,
            })
            .unwrap();
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 147, "vkFormat");
        let back = Decode::new(&bytes).run().unwrap();
        if !mips {
            let error = squared_error(back.as_u8().unwrap());
            assert!(error <= pkm_error, "zlib={zlib}: {error} against {pkm_error}");
        }
        let levels = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
        assert_eq!(levels, if mips { 4 } else { 1 });
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        format!("{dir}/etc1.ktx2"),
        image
            .xencode(Encode::Ktx2Etc1 {
                zlib: false,
                mips: true,
                alpha: false,
                srgb: false,
            })
            .unwrap(),
    )
    .unwrap();
}

#[test]
fn ktx2_astc_blocks_decode_like_the_astc_encoder() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let rgb: Vec<u8> = (0..21 * 14 * 3)
        .map(|i| ((i / 3 % 21) * 11 + (i / 63) * 9 + (i % 3) * 40) as u8)
        .collect();
    let image = Image::from_u8(21, 14, ColorType::Rgb, rgb).unwrap();
    for (bw, bh, vk) in [(4u8, 4u8, 157u32), (6, 6, 165), (12, 10, 181)] {
        let via_astc = Decode::new(
            &image
                .xencode(Encode::Astc {
                    block_width: bw,
                    block_height: bh,
                })
                .unwrap(),
        )
        .run()
        .unwrap();
        for (zlib, mips) in [(false, false), (true, false), (false, true), (true, true)] {
            let bytes = image
                .xencode(Encode::Ktx2Astc {
                    block_width: bw,
                    block_height: bh,
                    srgb: false,
                    zlib,
                    mips,
                })
                .unwrap();
            assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), vk, "vkFormat");
            let back = Decode::new(&bytes).run().unwrap();
            assert_eq!(
                back.as_u8().unwrap(),
                via_astc.as_u8().unwrap(),
                "{bw}x{bh} zlib={zlib} mips={mips}"
            );
        }
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = image
        .xencode(Encode::Ktx2Astc {
            block_width: 6,
            block_height: 6,
            srgb: false,
            zlib: false,
            mips: true,
        })
        .unwrap();
    std::fs::write(format!("{dir}/astc.ktx2"), file).unwrap();
    let srgb = image
        .xencode(Encode::Ktx2Astc {
            block_width: 6,
            block_height: 6,
            srgb: true,
            zlib: false,
            mips: false,
        })
        .unwrap();
    assert_eq!(u32::from_le_bytes(srgb[12..16].try_into().unwrap()), 157 + 2 * 4 + 1);
    let plain = image
        .xencode(Encode::Ktx2Astc {
            block_width: 6,
            block_height: 6,
            srgb: false,
            zlib: false,
            mips: false,
        })
        .unwrap();
    // the sRGB profile rounds the decoded 16-bit values differently
    let (srgb, plain) = (Decode::new(&srgb).run().unwrap(), Decode::new(&plain).run().unwrap());
    let worst = srgb
        .as_u8()
        .unwrap()
        .iter()
        .zip(plain.as_u8().unwrap())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(1), "{worst:?}");
}

#[test]
fn ktx2_srgb_block_formats_only_change_the_tag() {
    use imagia::{BlockFormat, Image};

    use crate::common::legacy::{Encode, XEncode};
    let rgba: Vec<u8> = (0..13 * 9 * 4)
        .map(|i| ((i / 4 % 13) * 19 + (i % 4) * 7) as u8)
        .collect();
    let image = Image::from_u8(13, 9, ColorType::Rgba, rgba).unwrap();
    let vk = |b: &[u8]| u32::from_le_bytes(b[12..16].try_into().unwrap());
    for (format, unorm) in [
        (BlockFormat::Bc1, 133u32),
        (BlockFormat::Bc2, 135),
        (BlockFormat::Bc3, 137),
        (BlockFormat::Bc7, 145),
    ] {
        let encode = |srgb| {
            image
                .xencode(Encode::Ktx2Block {
                    format,
                    zlib: false,
                    mips: false,
                    srgb,
                })
                .unwrap()
        };
        let (linear, tagged) = (encode(false), encode(true));
        assert_eq!((vk(&linear), vk(&tagged)), (unorm, unorm + 1), "{format:?}");
        assert_eq!(
            Decode::new(&linear).run().unwrap().as_u8().unwrap(),
            Decode::new(&tagged).run().unwrap().as_u8().unwrap(),
            "{format:?}"
        );
    }
    for format in [BlockFormat::Bc4, BlockFormat::Bc5] {
        image
            .xencode(Encode::Ktx2BlockZstd {
                format,
                mips: false,
                srgb: true,
            })
            .unwrap_err();
    }
    #[cfg(feature = "pkm")]
    {
        let bytes = image
            .xencode(Encode::Ktx2Etc1 {
                zlib: false,
                mips: false,
                alpha: false,
                srgb: true,
            })
            .unwrap();
        assert_eq!(vk(&bytes), 148);
        Decode::new(&bytes).run().unwrap();
    }
}

#[test]
#[cfg(feature = "pkm")]
fn ktx2_etc2_rgba_blocks_keep_alpha() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let (w, h) = (13usize, 9usize);
    let rgba: Vec<u8> = (0..w * h * 4)
        .map(|i| match i % 4 {
            3 => ((i / 4 % w) * 15 + (i / 4 / w) * 7) as u8,
            c => ((i / 4 % w) * 17 + (i / 4 / w) * 9 + c * 40) as u8,
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgba, rgba.clone()).unwrap();
    let rgb_only = image
        .xencode(Encode::Ktx2Etc1 {
            zlib: false,
            mips: false,
            alpha: false,
            srgb: false,
        })
        .unwrap();
    let rgb_back = Decode::new(&rgb_only).run().unwrap();
    for (zlib, mips, srgb) in [(false, false, false), (true, false, true), (false, true, false)] {
        let bytes = image
            .xencode(Encode::Ktx2Etc1 {
                zlib,
                mips,
                alpha: true,
                srgb,
            })
            .unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            151 + u32::from(srgb),
            "vkFormat"
        );
        let back = Decode::new(&bytes).run().unwrap();
        assert_eq!(back.color(), ColorType::Rgba);
        let (got, colour) = (back.as_u8().unwrap(), rgb_back.as_u8().unwrap());
        if mips {
            continue;
        }
        let mut worst = 0;
        for p in 0..w * h {
            assert_eq!(
                got[p * 4..p * 4 + 3],
                colour[p * 3..p * 3 + 3],
                "colour blocks equal the RGB encoder"
            );
            worst = worst.max(got[p * 4 + 3].abs_diff(rgba[p * 4 + 3]));
        }
        assert!(worst <= 12, "alpha error {worst}");
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = image
        .xencode(Encode::Ktx2Etc1 {
            zlib: true,
            mips: true,
            alpha: true,
            srgb: false,
        })
        .unwrap();
    std::fs::write(format!("{dir}/etc2_rgba.ktx2"), file).unwrap();
}

#[test]
#[cfg(feature = "pkm")]
fn ktx2_etc2_punch_through_blocks_keep_the_cutout() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let (w, h) = (23usize, 14usize);
    let rgba: Vec<u8> = (0..w * h * 4)
        .map(|i| {
            let (x, y) = (i / 4 % w, i / 4 / w);
            match i % 4 {
                0 => (x * 11 + y * 3) as u8,
                1 => (255 - x * 9) as u8,
                2 => (y * 17) as u8,
                _ => {
                    if (x as i64 - 11).pow(2) + (y as i64 - 7).pow(2) < 40 {
                        255
                    } else {
                        0
                    }
                }
            }
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgba, rgba.clone()).unwrap();
    for (zlib, mips, srgb) in [(false, false, false), (true, false, true), (false, true, false)] {
        let bytes = image.xencode(Encode::Ktx2Etc2A1 { zlib, mips, srgb }).unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            149 + u32::from(srgb),
            "vkFormat"
        );
        let back = Decode::new(&bytes).run().unwrap();
        assert_eq!(back.color(), ColorType::Rgba);
        if mips {
            continue;
        }
        let got = back.as_u8().unwrap();
        let mut worst = 0;
        for p in 0..w * h {
            assert_eq!(got[p * 4 + 3], rgba[p * 4 + 3], "alpha of pixel {p}");
            if rgba[p * 4 + 3] != 0 {
                for c in 0..3 {
                    worst = worst.max(got[p * 4 + c].abs_diff(rgba[p * 4 + c]));
                }
            }
        }
        assert!(worst <= 40, "colour error {worst}");
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = image
        .xencode(Encode::Ktx2Etc2A1 {
            zlib: true,
            mips: true,
            srgb: false,
        })
        .unwrap();
    std::fs::write(format!("{dir}/etc2_a1.ktx2"), file).unwrap();
}

#[test]
#[cfg(feature = "pkm")]
fn ktx2_eac_r11_and_rg11_blocks_decode_close_to_the_source() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let (w, h) = (13usize, 9usize);
    let rgb: Vec<u8> = (0..w * h * 3)
        .map(|i| match i % 3 {
            0 => ((i / 3 % w) * 15 + (i / 3 / w) * 5) as u8,
            1 => (255 - (i / 3 % w) * 7 - (i / 3 / w) * 11) as u8,
            _ => 0,
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb.clone()).unwrap();
    for (two_channels, signed, zlib, mips) in [
        (false, false, false, false),
        (true, false, true, false),
        (true, false, false, true),
        (false, true, false, false),
        (true, true, true, false),
    ] {
        let bytes = image
            .xencode(Encode::Ktx2Eac {
                two_channels,
                signed,
                zlib,
                mips,
            })
            .unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            153 + u32::from(signed) + 2 * u32::from(two_channels),
            "vkFormat"
        );
        let back = Decode::new(&bytes).run().unwrap();
        assert_eq!((back.width() as usize, back.height() as usize), (w, h));
        if mips {
            continue;
        }
        let got = back.as_u16().unwrap();
        let stride = back.channels();
        assert_eq!(stride, if two_channels { 3 } else { 1 });
        let mut worst = 0u32;
        for p in 0..w * h {
            for c in 0..stride.min(2) {
                worst = worst.max(u32::from(got[p * stride + c]).abs_diff(u32::from(rgb[p * 3 + c]) * 257));
            }
        }
        assert!(
            worst <= 2600,
            "error {worst} of 65535 two={two_channels} signed={signed}"
        );
    }
    let dir = format!("{}/../tmp/test_out/ktx2", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = image
        .xencode(Encode::Ktx2Eac {
            two_channels: true,
            signed: false,
            zlib: false,
            mips: false,
        })
        .unwrap();
    std::fs::write(format!("{dir}/eac_rg11.ktx2"), file).unwrap();
}

#[test]
fn frames_hold_every_mip_level_of_ktx2() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let rgb: Vec<u8> = (0..21 * 14 * 3)
        .map(|i| ((i / 3 % 21) * 11 + (i / 63) * 9 + (i % 3) * 40) as u8)
        .collect();
    let image = Image::from_u8(21, 14, ColorType::Rgb, rgb.clone()).unwrap();
    for how in [
        Encode::Ktx2Mips { zlib: false },
        Encode::Ktx2Mips { zlib: true },
        Encode::Ktx2ZstdMips,
    ] {
        let bytes = image.xencode(how).unwrap();
        let frames = Decode::new(&bytes).frames().unwrap();
        let sizes: Vec<_> = frames.iter().map(|f| (f.image.width(), f.image.height())).collect();
        assert_eq!(sizes, [(21, 14), (10, 7), (5, 3), (2, 1), (1, 1)]);
        assert_eq!(frames[0].image, Decode::new(&bytes).run().unwrap());
        let level1 = frames[1].image.as_u8().unwrap();
        for (y, x, c) in [(0usize, 0usize, 0usize), (3, 4, 1), (6, 9, 2)] {
            let texel = |dy: usize, dx: usize| u32::from(rgb[((2 * y + dy) * 21 + 2 * x + dx) * 3 + c]);
            let mean = (texel(0, 0) + texel(0, 1) + texel(1, 0) + texel(1, 1) + 2) / 4;
            assert!(mean.abs_diff(u32::from(level1[(y * 10 + x) * 3 + c])) <= 1);
        }
    }
}

#[test]
fn frames_hold_every_cube_face_and_level_of_ktx1() {
    let mut file = Vec::new();
    file.extend_from_slice(&[0xAB, b'K', b'T', b'X', b' ', b'1', b'1', 0xBB, 0x0D, 0x0A, 0x1A, 0x0A]);
    for field in [0x0403_0201u32, 0x1401, 1, 0x1908, 0x8058, 0x1908, 2, 2, 0, 0, 6, 2, 0] {
        file.extend_from_slice(&field.to_le_bytes());
    }
    for (side, size) in [(2usize, 16u32), (1, 4)] {
        file.extend_from_slice(&size.to_le_bytes());
        for face in 0..6u8 {
            file.extend(std::iter::repeat_n([face * 40, side as u8, 7, 255], side * side).flatten());
        }
    }
    let frames = Decode::new(&file).frames().unwrap();
    assert_eq!(frames.len(), 12);
    for (index, frame) in frames.iter().enumerate() {
        let (side, face) = if index < 6 { (2, index) } else { (1, index - 6) };
        assert_eq!((frame.image.width(), frame.image.height()), (side, side));
        assert_eq!(
            &frame.image.as_u8().unwrap()[..4],
            &[face as u8 * 40, side as u8, 7, 255]
        );
    }
    assert_eq!(Decode::new(&file).run().unwrap(), frames[0].image);
}

#[test]
fn partial_decode_completes_cut_pixel_data() {
    for name in ["bc7_le.ktx", "bc1_be.ktx", "etc2_stored.ktx2", "rgb16_be_up.ktx"] {
        let bytes = read(name);
        let whole = Decode::new(&bytes).run().unwrap();
        let cut = &bytes[..bytes.len() - bytes.len() / 4];
        assert!(Decode::new(cut).run().is_err(), "{name}: strict accepted a cut file");
        let partial = Decode::new(cut)
            .partial(true)
            .run()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            (partial.width(), partial.height()),
            (whole.width(), whole.height()),
            "{name}"
        );
        let (a, b) = (whole.samples_u16(), partial.samples_u16());
        let equal = a.iter().zip(b.iter()).filter(|(x, y)| x == y).count();
        assert!(equal * 2 > a.len(), "{name}: only {equal} of {} samples kept", a.len());
    }
}

#[test]
fn partial_decode_keeps_the_start_of_supercompressed_levels() {
    use imagia::Image;

    use crate::common::legacy::{Encode, XEncode};
    let mut state = 12345_u32;
    let data: Vec<u8> = (0..400 * 400 * 4)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 24) as u8
        })
        .collect();
    let image = Image::from_u8(400, 400, ColorType::Rgba, data).unwrap();
    for how in [Encode::Ktx2Zlib, Encode::Ktx2Zstd] {
        let bytes = image.xencode(how).unwrap();
        let cut = &bytes[..bytes.len() - bytes.len() / 8];
        assert!(Decode::new(cut).run().is_err(), "{how:?}: strict accepted a cut file");
        let partial = Decode::new(cut)
            .partial(true)
            .run()
            .unwrap_or_else(|e| panic!("{how:?}: {e}"));
        let (a, b) = (image.as_u8().unwrap(), partial.as_u8().unwrap());
        let kept = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        assert!(
            kept * 10 > a.len() * 6,
            "{how:?}: only {kept} of {} bytes kept",
            a.len()
        );
    }
}

#[test]
fn float_frames_hold_every_mip_level_with_full_range() {
    use imagia::{FloatImage, Image};

    use crate::common::legacy::{Encode, EncodeFloat, XEncode, XEncodeFloat};
    let data: Vec<f32> = (0..8 * 6 * 3).map(|i| (i as f32 - 60.0) * 0.5).collect();
    let image = FloatImage::new(8, 6, ColorType::Rgb, data).unwrap();
    let bytes = image
        .xencode(EncodeFloat::Ktx2Mips {
            half: false,
            zlib: false,
        })
        .unwrap();
    let frames = frames_float(&bytes).unwrap();
    let sizes: Vec<_> = frames.iter().map(|f| (f.width(), f.height())).collect();
    assert_eq!(sizes, [(8, 6), (4, 3), (2, 1), (1, 1)]);
    assert_eq!(frames[0], image);
    assert!(frames[1].data().iter().any(|&v| v < -1.0));

    let rgb = Image::from_u8(5, 4, ColorType::Rgb, vec![200; 5 * 4 * 3]).unwrap();
    let bytes = rgb.xencode(Encode::Ktx2Mips { zlib: false }).unwrap();
    let frames = frames_float(&bytes).unwrap();
    assert_eq!(frames.len(), 3);
    assert!((frames[1].data()[0] - 200.0 / 255.0).abs() < 1e-3);

    let png = rgb.xencode(imagia::Encode::Png).unwrap();
    assert_eq!(frames_float(&png).unwrap().len(), 1);
}
