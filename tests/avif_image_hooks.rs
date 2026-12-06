//! See the HEIC counterpart: tests that need a real file are skipped unless IMGALIFIER_SAMPLES points at the Czkawka `zune_heic_test/samples` directory.

#![cfg(feature = "image")]

use std::path::PathBuf;
use std::sync::Once;

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| assert!(imgalifier::codecs::avif::register_decoding_hooks()));
}

fn sample(rel: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("IMGALIFIER_SAMPLES")?).join(rel);
    path.exists().then_some(path)
}

#[test]
fn image_crate_opens_avif_through_the_hook() {
    let Some(path) = sample("link-u_avif-sample-images/kimono.avif") else {
        return;
    };
    register();
    let img = image::open(&path).unwrap();
    let reference = imgalifier::codecs::avif::decode_avif(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((img.width(), img.height()), (reference.width, reference.height));
}

#[test]
fn limits_stop_the_decode_before_it_starts() {
    let Some(path) = sample("link-u_avif-sample-images/kimono.avif") else {
        return;
    };
    register();
    let mut reader = image::ImageReader::open(&path).unwrap();
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(1024);
    reader.limits(limits);
    assert!(matches!(reader.decode(), Err(image::ImageError::Limits(_))));
}

mod bundled {
    //! The same hook through the fixtures that ship with the repository, so no sample directory is needed.

    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/avif_fixtures/encoded")
            .join(name)
    }

    #[test]
    fn colour_type_follows_the_alpha_item() {
        super::register();
        let plain = image::open(fixture("blocks_420_8bit_full.avif")).unwrap();
        assert_eq!((plain.width(), plain.height()), (32, 32));
        assert_eq!(plain.color(), image::ColorType::Rgb8);
        let alpha = image::open(fixture("blocks_420_alpha.avif")).unwrap();
        assert_eq!(alpha.color(), image::ColorType::Rgba8);
    }

    #[test]
    fn hook_output_equals_the_direct_decoder() {
        super::register();
        let path = fixture("blocks_420_alpha.avif");
        let via_image = image::open(&path).unwrap().into_rgba8();
        let direct = imgalifier::codecs::avif::decode_avif(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(via_image.as_raw(), &direct.data);
    }

    #[test]
    fn allocation_limit_stops_the_decode() {
        super::register();
        let mut reader = image::ImageReader::open(fixture("blocks_420_8bit_full.avif")).unwrap();
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(16);
        reader.limits(limits);
        assert!(matches!(reader.decode(), Err(image::ImageError::Limits(_))));
    }

    #[test]
    fn a_file_that_is_not_avif_is_left_to_other_decoders() {
        super::register();
        let dir = std::env::temp_dir().join("imgalifier_avif_hook_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("not_really.avif");
        std::fs::write(&path, b"BM not an avif at all").unwrap();
        image::open(&path).expect_err("not an AVIF file");
    }
}
