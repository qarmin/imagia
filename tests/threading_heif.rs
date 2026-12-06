use imgalifier::Decode;

/// The in-loop filters only split pictures of 4 megapixels or more, so this needs a real large HEIC:
/// `IMGALIFIER_BIG_HEIC=/path/to/photo.heic cargo test --features heif --test threading_heif`.
#[test]
fn heic_filter_bands_match_the_serial_decode() {
    let Ok(path) = std::env::var("IMGALIFIER_BIG_HEIC") else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let single = Decode::new(&bytes).threads(1).run().unwrap();
    for threads in [2, 5] {
        assert_eq!(
            single,
            Decode::new(&bytes).threads(threads).run().unwrap(),
            "{threads} threads"
        );
    }
}
