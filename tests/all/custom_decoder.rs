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

struct Pages;

impl Pages {
    const MAGIC: &'static [u8] = b"PAGES!";
}

impl CustomDecoder for Pages {
    fn name(&self) -> &'static str {
        "pages-test"
    }

    fn decode(&self, bytes: &[u8], _: &CustomContext) -> Option<Result<Image>> {
        bytes.strip_prefix(Self::MAGIC)?;
        Some(Image::from_u8(2, 3, ColorType::Gray, vec![7; 6]))
    }

    fn info(&self, bytes: &[u8]) -> Option<Result<imagia::CustomInfo>> {
        bytes.strip_prefix(Self::MAGIC)?;
        Some(Ok(imagia::CustomInfo {
            width: 2,
            height: 3,
            bits: 8,
            channels: 1,
        }))
    }

    fn frame_count(&self, bytes: &[u8]) -> Option<Result<usize>> {
        bytes.strip_prefix(Self::MAGIC)?;
        Some(Ok(bytes[Self::MAGIC.len()].into()))
    }

    fn frames(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Vec<imagia::Frame>>> {
        let count = usize::from(bytes.strip_prefix(Self::MAGIC)?[0]);
        let image = self.decode(bytes, context)?;
        Some(image.map(|image| {
            (0..count)
                .map(|_| imagia::Frame {
                    image: image.clone(),
                    delay_ms: 40,
                })
                .collect()
        }))
    }

    fn format_name(&self, bytes: &[u8]) -> Option<String> {
        bytes.strip_prefix(Self::MAGIC)?;
        Some("pages".into())
    }

    fn decode_float(&self, bytes: &[u8], _: &CustomContext) -> Option<Result<imagia::FloatImage>> {
        bytes.strip_prefix(Self::MAGIC)?;
        Some(imagia::FloatImage::new(1, 1, ColorType::Gray, vec![123.5]))
    }
}

#[test]
fn info_frame_count_frames_and_float_reach_registered_decoders() {
    imagia::register_decoder(Arc::new(Pages));
    let file = b"PAGES!\x03";
    let info = imagia::info(file).unwrap();
    assert_eq!(
        (info.format, info.width, info.height, info.bits, info.channels),
        (imagia::Format::Custom, 2, 3, 8, 1)
    );
    assert_eq!(imagia::frame_count(file).unwrap(), 3);
    assert_eq!(imagia::custom_format_name(file).as_deref(), Some("pages"));
    assert_eq!(imagia::custom_format_name(b"other"), None);
    assert_eq!(imagia::decode_float(file).unwrap().data(), [123.5]);
    let frames = Decode::new(file).frames().unwrap();
    assert_eq!((frames.len(), frames[0].delay_ms), (3, 40));
    let iterated: Vec<_> = Decode::new(file).frame_iter().unwrap().map(Result::unwrap).collect();
    assert_eq!(iterated, frames);
    let mut buffer = Vec::new();
    assert_eq!(Decode::new(file).run_into(&mut buffer).unwrap(), info);
    assert_eq!(buffer, [7; 6]);
    let rgba = Decode::new(file).run_rgba_into(&mut buffer).unwrap();
    assert_eq!((rgba.format, rgba.channels), (imagia::Format::Custom, 4));
    assert_eq!(buffer, [7, 7, 7, 255].repeat(6));
    imagia::unregister_decoder("pages-test");
}

#[test]
fn info_of_a_decoder_without_info_measures_its_picture() {
    imagia::register_decoder(Magic::new("info-by-decode", b"INFODEC", false));
    let info = imagia::info(b"INFODEC\x05\x01").unwrap();
    assert_eq!((info.format, info.width, info.height), (imagia::Format::Custom, 5, 5));
    assert_eq!(imagia::frame_count(b"INFODEC\x05\x01").unwrap(), 1);
    imagia::unregister_decoder("info-by-decode");
}
