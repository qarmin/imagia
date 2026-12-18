//! Decoders registered by the caller (`register_decoder`, `Decode::decoder`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use imagia::{ColorType, CustomContext, CustomDecoder, Decode, Error, ErrorKind, Image, Result, Scale};

struct Magic {
    name: &'static str,
    magic: &'static [u8],
    fail: bool,
    asked: AtomicUsize,
}

impl Magic {
    fn new(name: &'static str, magic: &'static [u8], fail: bool) -> Arc<Self> {
        Arc::new(Self {
            name,
            magic,
            fail,
            asked: AtomicUsize::new(0),
        })
    }
}

impl CustomDecoder for Magic {
    fn name(&self) -> &str {
        self.name
    }

    fn decode(&self, bytes: &[u8], _: &CustomContext) -> Option<Result<Image>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let rest = bytes.strip_prefix(self.magic)?;
        if self.fail {
            return Some(Err(Error::Corrupt {
                codec: "magic",
                message: "claimed and refused".into(),
                kind: ErrorKind::Corrupt,
            }));
        }
        let side = u32::from(rest[0]);
        Some(Image::from_u8(
            side,
            side,
            ColorType::Gray,
            vec![rest[1]; (side * side) as usize],
        ))
    }
}

#[test]
fn a_decoder_of_one_call_takes_its_files_and_ignores_the_rest() {
    let decoder = Magic::new("one", b"ONE!", false);
    let image = Decode::new(b"ONE!\x04\x09").decoder(decoder.clone()).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (4, 4, ColorType::Gray));
    assert!(matches!(
        Decode::new(b"other bytes").decoder(decoder.clone()).run(),
        Err(Error::UnknownFormat)
    ));
    assert_eq!(decoder.asked.load(Ordering::Relaxed), 2);
}

#[test]
fn a_claimed_file_fails_with_the_decoders_error_and_nothing_else_is_tried() {
    let failing = Magic::new("failing", b"BAD!", true);
    let later = Magic::new("later", b"BAD!", false);
    let result = Decode::new(b"BAD!\x02\x00")
        .decoder(failing)
        .decoder(later.clone())
        .run();
    assert!(matches!(result, Err(Error::Corrupt { codec: "magic", .. })));
    assert_eq!(later.asked.load(Ordering::Relaxed), 0);
}

#[test]
fn the_first_decoder_that_takes_the_file_wins() {
    let first = Magic::new("first", b"AB", false);
    let second = Magic::new("second", b"AB", false);
    let image = Decode::new(b"AB\x02\x07")
        .decoder(first)
        .decoder(second.clone())
        .run()
        .unwrap();
    assert_eq!(image.width(), 2);
    assert_eq!(second.asked.load(Ordering::Relaxed), 0);
}

#[test]
fn scale_limits_and_frames_apply_to_custom_images() {
    let decoder = Magic::new("scaled", b"SC", false);
    let half = Decode::new(b"SC\x08\x01")
        .decoder(decoder.clone())
        .scale(Scale::Half)
        .run()
        .unwrap();
    assert_eq!((half.width(), half.height()), (4, 4));

    let limits = imagia::Limits {
        max_side: 4,
        ..imagia::Limits::default()
    };
    let refused = Decode::new(b"SC\x08\x01").decoder(decoder.clone()).limits(limits).run();
    assert!(matches!(refused, Err(Error::LimitExceeded { .. })));

    let frames = Decode::new(b"SC\x08\x01")
        .decoder(decoder)
        .scale(Scale::Half)
        .frames()
        .unwrap();
    assert_eq!((frames.len(), frames[0].image.width()), (1, 8));
}

#[test]
fn a_forced_format_skips_custom_decoders() {
    let decoder = Magic::new("skipped", b"\x89PNG", false);
    let result = Decode::new(b"\x89PNG\x02\x00")
        .format(imagia::Format::Qoi)
        .decoder(decoder.clone())
        .run();
    result.unwrap_err();
    assert_eq!(decoder.asked.load(Ordering::Relaxed), 0);
}

#[test]
fn registered_decoders_work_across_calls_and_can_be_removed() {
    imagia::register_decoder(Magic::new("registered-test", b"REGTEST", false));
    let image = imagia::decode(b"REGTEST\x03\x05").unwrap();
    assert_eq!((image.width(), image.pixels().len()), (3, 9));
    let from_thread = std::thread::spawn(|| imagia::decode(b"REGTEST\x02\x05").unwrap().width())
        .join()
        .unwrap();
    assert_eq!(from_thread, 2);
    assert!(imagia::unregister_decoder("registered-test"));
    assert!(!imagia::unregister_decoder("registered-test"));
    assert!(matches!(imagia::decode(b"REGTEST\x03\x05"), Err(Error::UnknownFormat)));
}
