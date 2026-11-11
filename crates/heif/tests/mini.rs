//! `mini` box (brand `mif3`): every optional field of the bit stream, orientation, errors and truncation.

#![expect(clippy::indexing_slicing, reason = "test helpers on known-size buffers")]

mod common;

use std::sync::{Arc, Mutex};

use common::MiniSpec;
use imgalifier_heif::{
    ChromaFormat, CodecBackend, ColorInfo, Decoder, Error, FourCc, Limits, Result, RgbaImage, YuvImage,
};

/// Payload: `[width, height, cb, cr]` followed by the luma plane; chroma planes are flat.
#[derive(Default, Clone)]
struct PlaneCodec {
    seen: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl CodecBackend for PlaneCodec {
    fn handles(&self, item_type: FourCc) -> bool {
        matches!(&item_type, b"av01" | b"hvc1")
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        let [w, h, cb, cr, luma @ ..] = payload else {
            return Err(Error::Invalid("test payload"));
        };
        self.seen.lock().expect("test mutex").push(config.to_vec());
        let mut y = YuvImage::new(u32::from(*w), u32::from(*h), 8, ChromaFormat::Yuv444)?;
        y.color = ColorInfo {
            primaries: 99,
            transfer: 99,
            matrix: 99,
            full_range: false,
        };
        y.planes[0] = luma.iter().map(|&v| u16::from(v)).collect();
        y.planes[1].fill(u16::from(*cb));
        y.planes[2].fill(u16::from(*cr));
        Ok(y)
    }
}

fn payload(w: u8, h: u8, cb: u8, cr: u8, luma: &[u8]) -> Vec<u8> {
    let mut v = vec![w, h, cb, cr];
    v.extend_from_slice(luma);
    v
}

/// 4x2 test picture: gray values 20, 30, 40, 50 / 80, 90, 100, 110 (full range, neutral chroma).
const GRADIENT: [u8; 8] = [20, 30, 40, 50, 80, 90, 100, 110];

fn gradient_spec() -> MiniSpec {
    MiniSpec {
        main_data: payload(4, 2, 128, 128, &GRADIENT),
        ..MiniSpec::default()
    }
}

fn decode_with(codec: PlaneCodec, file: &[u8]) -> Result<RgbaImage> {
    Decoder::new(file, codec, Limits::default())?.decode_primary()
}

fn decode(file: &[u8]) -> Result<RgbaImage> {
    decode_with(PlaneCodec::default(), file)
}

fn gray(img: &RgbaImage) -> Vec<u8> {
    img.data.chunks_exact(4).map(|p| p[0]).collect()
}

#[test]
fn plain_picture_keeps_its_pixels() {
    let img = decode(&gradient_spec().file()).unwrap();
    assert_eq!((img.width, img.height), (4, 2));
    assert_eq!(gray(&img), GRADIENT);
    assert!(img.data.chunks_exact(4).all(|p| p[3] == 255));
}

/// EXIF orientation `o` applied to the 4x2 gradient, written out as (width, height, source (x, y) of every output pixel).
fn expected(o: u32) -> (u32, u32, Vec<u8>) {
    let src = |x: u32, y: u32| GRADIENT[(y * 4 + x) as usize];
    let (w, h) = (4u32, 2u32);
    let (ow, oh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = Vec::new();
    for y in 0..oh {
        for x in 0..ow {
            out.push(match o {
                1 => src(x, y),
                2 => src(w - 1 - x, y),
                3 => src(w - 1 - x, h - 1 - y),
                4 => src(x, h - 1 - y),
                5 => src(y, x),
                6 => src(y, h - 1 - x),
                7 => src(w - 1 - y, h - 1 - x),
                _ => src(w - 1 - y, x),
            });
        }
    }
    (ow, oh, out)
}

#[test]
fn every_exif_orientation_is_applied() {
    for o in 1..=8 {
        let spec = MiniSpec {
            orientation: o,
            ..gradient_spec()
        };
        let img = decode(&spec.file()).unwrap();
        let (w, h, pixels) = expected(o);
        assert_eq!((img.width, img.height), (w, h), "size for orientation {o}");
        assert_eq!(gray(&img), pixels, "pixels for orientation {o}");
    }
}

#[test]
fn info_reports_the_rotated_size_without_decoding() {
    let spec = MiniSpec {
        orientation: 6,
        ..gradient_spec()
    };
    let file = spec.file();
    let info = Decoder::new(&file, PlaneCodec::default(), Limits::default())
        .unwrap()
        .info()
        .unwrap();
    assert_eq!(
        (info.width, info.height, info.has_alpha, info.bit_depth),
        (2, 4, false, Some(8))
    );
}

#[test]
fn default_colour_is_bt601_full_range_and_cicp_overrides_it() {
    // Y 100, Cb 128, Cr 200: R = Y + 2 (1 - Kr) (Cr - 128) / 255 depends on the matrix.
    let red = |explicit_cicp| {
        let spec = MiniSpec {
            width: 1,
            height: 1,
            explicit_cicp,
            main_data: payload(1, 1, 128, 200, &[100]),
            ..MiniSpec::default()
        };
        decode(&spec.file()).unwrap().data[0]
    };
    let bt601 = red(None);
    assert_eq!(bt601, 201, "implicit matrix 6 (Kr 0.299)");
    assert_eq!(red(Some((1, 13, 1))), 213, "explicit matrix 1 (Kr 0.2126)");
    assert_eq!(red(Some((2, 2, 2))), bt601, "matrix 2 falls back to BT.601");
}

#[test]
fn limited_range_flag_expands_the_luma_range() {
    let spec = |full_range| MiniSpec {
        full_range,
        width: 2,
        height: 1,
        main_data: payload(2, 1, 128, 128, &[16, 235]),
        ..MiniSpec::default()
    };
    assert_eq!(gray(&decode(&spec(false).file()).unwrap()), [0, 255]);
    assert_eq!(gray(&decode(&spec(true).file()).unwrap()), [16, 235]);
}

#[test]
fn codec_configuration_reaches_the_codec_and_alpha_can_reuse_it() {
    let alpha_data = payload(4, 2, 128, 128, &[255, 255, 255, 255, 0, 0, 0, 0]);
    let spec = MiniSpec {
        alpha: Some((alpha_data.clone(), Vec::new())),
        ..gradient_spec()
    };
    let codec = PlaneCodec::default();
    let file = spec.file();
    let img = Decoder::new(&file, codec.clone(), Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!(gray(&img), GRADIENT);
    let alphas: Vec<u8> = img.data.chunks_exact(4).map(|p| p[3]).collect();
    assert_eq!(alphas, [255, 255, 255, 255, 0, 0, 0, 0]);
    let seen = codec.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter().all(|config| config == &[9, 8]),
        "alpha without its own config reuses the main one"
    );

    let own = MiniSpec {
        alpha: Some((alpha_data, vec![1, 2, 3])),
        ..gradient_spec()
    };
    let codec = PlaneCodec::default();
    let file = own.file();
    Decoder::new(&file, codec.clone(), Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    let configs: Vec<Vec<u8>> = codec.seen.lock().unwrap().clone();
    assert!(configs.contains(&vec![9, 8]) && configs.contains(&vec![1, 2, 3]));
}

#[test]
fn info_sees_the_alpha_item() {
    let spec = MiniSpec {
        alpha: Some((payload(4, 2, 128, 128, &[255; 8]), Vec::new())),
        ..gradient_spec()
    };
    let file = spec.file();
    let info = Decoder::new(&file, PlaneCodec::default(), Limits::default())
        .unwrap()
        .info()
        .unwrap();
    assert!(info.has_alpha);
}

#[test]
fn icc_exif_xmp_and_clli_do_not_shift_the_item_data() {
    let spec = MiniSpec {
        icc: Some(vec![0xAA; 300]),
        exif: Some(vec![0xBB; 17]),
        xmp: Some(vec![0xCC; 5]),
        clli: Some((1000, 400)),
        alpha: Some((payload(4, 2, 128, 128, &[235; 8]), vec![5])),
        ..gradient_spec()
    };
    let img = decode(&spec.file()).unwrap();
    assert_eq!(gray(&img), GRADIENT);
    assert!(
        img.data.chunks_exact(4).all(|p| p[3] == 255),
        "limited range alpha 235 is opaque"
    );
}

#[test]
fn explicit_codec_types_and_chroma_siting_bits_are_skipped() {
    for subsampling in 0..=3 {
        let spec = MiniSpec {
            explicit_codec_types: true,
            subsampling,
            ..gradient_spec()
        };
        assert_eq!(
            gray(&decode(&spec.file()).unwrap()),
            GRADIENT,
            "subsampling {subsampling}"
        );
    }
}

#[test]
fn large_fields_use_wider_bit_counts() {
    let big_config = vec![3u8; 1000];
    let spec = MiniSpec {
        large_dims: true,
        width: 300,
        height: 200,
        large_config: true,
        large_data: true,
        main_config: big_config,
        main_data: payload(4, 2, 128, 128, &GRADIENT),
        ..MiniSpec::default()
    };
    let file = spec.file();
    let decoder = Decoder::new(&file, PlaneCodec::default(), Limits::default()).unwrap();
    let info = decoder.info().unwrap();
    assert_eq!((info.width, info.height), (300, 200));
    let codec = PlaneCodec::default();
    Decoder::new(&file, codec.clone(), Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!(codec.seen.lock().unwrap()[0].len(), 1000);
}

#[test]
fn high_bit_depth_is_reported() {
    for depth in [9, 10, 12, 16] {
        let spec = MiniSpec {
            bit_depth: depth,
            ..gradient_spec()
        };
        let file = spec.file();
        let info = Decoder::new(&file, PlaneCodec::default(), Limits::default())
            .unwrap()
            .info()
            .unwrap();
        assert_eq!(info.bit_depth, Some(depth as u8));
    }
}

#[test]
fn heic_brand_selects_the_hevc_item_type() {
    struct OnlyHevc;
    impl CodecBackend for OnlyHevc {
        fn handles(&self, item_type: FourCc) -> bool {
            &item_type == b"hvc1"
        }

        fn decode(&self, config: &[u8], _payload: &[u8]) -> Result<YuvImage> {
            assert_eq!(config, [9, 8]);
            let mut y = YuvImage::new(1, 1, 8, ChromaFormat::Monochrome)?;
            y.color.full_range = true;
            y.planes[0][0] = 77;
            Ok(y)
        }
    }
    let heic = MiniSpec {
        minor_brand: *b"heic",
        ..gradient_spec()
    };
    let img = Decoder::new(&heic.file(), OnlyHevc, Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!(img.data[0], 77);
    Decoder::new(&gradient_spec().file(), OnlyHevc, Limits::default())
        .unwrap()
        .decode_primary()
        .expect_err("an AV1 mini file needs an AV1 backend");
}

#[test]
fn unsupported_variants_are_rejected_with_unsupported() {
    let cases = [
        (
            "unknown brand",
            MiniSpec {
                minor_brand: *b"zzzz",
                ..gradient_spec()
            },
        ),
        (
            "future version",
            MiniSpec {
                version: 1,
                ..gradient_spec()
            },
        ),
        (
            "float samples",
            MiniSpec {
                float: true,
                ..gradient_spec()
            },
        ),
    ];
    for (name, spec) in cases {
        let err = Decoder::new(&spec.file(), PlaneCodec::default(), Limits::default()).err();
        assert!(matches!(err, Some(Error::Unsupported(_))), "{name}: {err:?}");
    }
}

#[test]
fn truncation_at_every_length_is_an_error_not_a_panic() {
    let spec = MiniSpec {
        icc: Some(vec![1; 20]),
        alpha: Some((payload(4, 2, 128, 128, &[9; 8]), vec![4])),
        clli: Some((1, 2)),
        ..gradient_spec()
    };
    let file = spec.file();
    for cut in 0..file.len() {
        // the box header declares the full length, so a short file must fail while parsing or decoding
        let result =
            Decoder::new(&file[..cut], PlaneCodec::default(), Limits::default()).and_then(|d| d.decode_primary());
        result.expect_err(&format!("cut at {cut} of {} decoded", file.len()));
    }
    decode(&file).unwrap();
}

#[test]
fn declared_sizes_beyond_the_box_are_rejected() {
    let mut body = gradient_spec().body();
    // grow the main item size field (last 15 bits before the payload) is awkward, so cut the payload instead
    body.truncate(body.len() - 4);
    let mut file = common::bx(*b"ftyp", b"mif3avifmif3");
    file.extend(common::bx(*b"mini", &body));
    decode(&file).expect_err("must fail");
}

#[test]
fn mini_data_is_not_read_from_outside_the_box() {
    // trailing bytes after the mini box must not be mistaken for item data
    let mut file = gradient_spec().file();
    file.extend_from_slice(&[0xFF; 64]);
    assert_eq!(gray(&decode(&file).unwrap()), GRADIENT);
}
