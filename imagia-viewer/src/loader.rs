//! Reading and decoding of one file, on a worker thread.

use std::{
    fs,
    panic::{self, AssertUnwindSafe},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

use imagia::{Decode, Format, FrameIter, Image, Limits, SvgTree};
use zelazo::assets::SharedAssets;

use crate::{memory::Memory, tiles::Tiles};

/// What browsers show a frame for that asks for no time at all.
const DELAY_OF_HURRIED_FRAMES_MS: u64 = 100;
/// How much of a file is read to tell what it is.
const HEADER_BYTES: u64 = 4096;
/// What a file is taken for whose size only decoding tells.
const PIXELS_WHEN_UNKNOWN: u64 = 25_000_000;

#[derive(Clone, Debug)]
pub struct Frame {
    pub tiles: Arc<Tiles>,
    pub delay_ms: u64,
    /// It can be drawn again at any size (`Drawing`).
    pub is_drawing: bool,
}

impl Frame {
    pub fn new(assets: &SharedAssets, image: Image, delay_ms: u32) -> Result<Self, LoadError> {
        Ok(Self {
            tiles: Arc::new(Tiles::new(assets, image).ok_or(LoadError::Empty)?),
            delay_ms: match u64::from(delay_ms) {
                0 => DELAY_OF_HURRIED_FRAMES_MS,
                delay => delay,
            },
            is_drawing: false,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error(transparent)]
    Decode(#[from] imagia::Error),
    #[error("the picture has no pixels")]
    Empty,
    #[error("the picture is too large to be decoded ahead")]
    Postponed,
    #[error("the decoder panicked: {0}")]
    Panicked(String),
}

/// A panic of a decoder counts as a failure: without any answer the picture would be waited for without end.
pub fn caught<T>(work: impl FnOnce() -> Result<T, LoadError>) -> Result<T, LoadError> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| {
        let message = payload.downcast_ref::<String>().map(String::as_str);
        let message = message.or_else(|| payload.downcast_ref::<&str>().copied());
        Err(LoadError::Panicked(message.unwrap_or("no message").to_owned()))
    })
}

/// What a picture is decoded for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// To be shown.
    Wanted,
    /// It may be the next one; `LoadError::Postponed` when it is too large for that.
    Ahead,
}

/// Tells a running decoder that nobody waits for it any more.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|metadata| metadata.modified()).ok()
}

/// The format by the content, by the name for what the content does not tell (camera files).
fn format_of(header: &[u8], path: &Path) -> Option<Format> {
    Format::detect(header).or_else(|| format_by_name(path))
}

fn format_by_name(path: &Path) -> Option<Format> {
    Format::from_extension(path.extension()?.to_str()?)
}

/// Whether the viewer lists the file: by its name, and by its first bytes when the name says nothing.
pub fn is_picture(path: &Path) -> bool {
    use std::io::Read;
    if let Some(format) = format_by_name(path) {
        return format.is_enabled();
    }
    // Opening a pipe would wait for somebody to write into it.
    if !fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }
    let mut header = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(HEADER_BYTES).read_to_end(&mut header));
    read.is_ok() && Format::detect(&header).is_some_and(Format::is_enabled)
}

fn is_animated(format: Format) -> bool {
    matches!(
        format,
        Format::Gif | Format::Png | Format::Webp | Format::Jxl | Format::Avif
    )
}

/// Whether `imagia::info` answers from the header alone.
fn tells_its_size(format: Format) -> bool {
    !matches!(
        format,
        Format::Raw
            | Format::Ico
            | Format::Icns
            | Format::Avif
            | Format::Heif
            | Format::Dds
            | Format::Tiff
            | Format::Svg
    )
}

/// About how many pixels are in the file, for sharing the memory.
fn expected_pixels(bytes: &[u8], format: Option<Format>, memory: &Memory) -> u64 {
    let info = format
        .filter(|format| tells_its_size(*format))
        .and_then(|_| imagia::info(bytes).ok());
    let pixels = info.map_or_else(
        || PIXELS_WHEN_UNKNOWN.max(bytes.len() as u64),
        |info| u64::from(info.width) * u64::from(info.height),
    );
    pixels.min(memory.most_pixels(bytes.len() as u64))
}

fn decode<'a>(bytes: &'a [u8], path: &Path, memory: &Memory) -> (Option<Format>, Decode<'a>) {
    let format = format_of(bytes, path);
    let limits = Limits {
        max_side: u32::MAX,
        max_pixels: memory.most_pixels(bytes.len() as u64),
        max_bytes: memory.capacity(),
    };
    let mut decode = Decode::new(bytes).orient(true).partial(true).limits(limits);
    if let Some(format) = format {
        decode = decode.format(format);
    }
    if format == Some(Format::Svg)
        && let Some(folder) = path.parent()
    {
        decode = decode.svg_base_dir(folder);
    }
    (format, decode)
}

/// How much of a file `load` handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Whole,
    /// The first frames of an animation that is too long to be kept.
    Beginning,
}

/// All frames of the file from its first one.
pub fn frames(path: &Path, memory: &Memory) -> Result<FrameIter, LoadError> {
    let bytes = imagia::read_file(path, memory.capacity())?;
    let (_, decode) = decode(&bytes, path, memory);
    Ok(decode.frame_iter()?)
}

/// The parsed drawing, for drawing it at other sizes than its own.
pub fn svg_tree(path: &Path, memory: &Memory) -> Result<SvgTree, LoadError> {
    let bytes = imagia::read_file(path, memory.capacity())?;
    Ok(decode(&bytes, path, memory).1.svg_tree()?)
}

/// Hands the frames of the file to `each` as they are decoded, the only one of a still picture as well. Stops without an
/// error when cancelled, and when the next frame would take more than an animation may.
pub fn load(
    path: &Path,
    assets: &SharedAssets,
    memory: &Memory,
    purpose: Purpose,
    cancel: &Cancel,
    mut each: impl FnMut(Frame),
) -> Result<Extent, LoadError> {
    if cancel.is_cancelled() {
        return Ok(Extent::Whole);
    }
    let bytes = imagia::read_file(path, memory.capacity())?;
    let (format, decode) = decode(&bytes, path, memory);
    let expected = expected_pixels(&bytes, format, memory);
    if purpose == Purpose::Ahead && !memory.holds_ahead(expected) {
        return Err(LoadError::Postponed);
    }
    let Some(_reservation) = memory.reserve(expected, cancel) else {
        return Ok(Extent::Whole);
    };
    if !format.is_some_and(is_animated) {
        let frame = Frame::new(assets, decode.run()?, 0)?;
        each(Frame {
            is_drawing: format == Some(Format::Svg),
            ..frame
        });
        return Ok(Extent::Whole);
    }
    let mut taken = 0;
    let mut largest = 0;
    for frame in decode.frame_iter()? {
        if cancel.is_cancelled() {
            return Ok(Extent::Whole);
        }
        let frame = match frame {
            Ok(frame) => frame,
            // The frames before the damage still make an animation.
            Err(_) if taken > 0 => return Ok(Extent::Whole),
            Err(error) => return Err(error.into()),
        };
        if taken + largest > memory.most_of_an_animation() {
            return Ok(Extent::Beginning);
        }
        let frame = Frame::new(assets, frame.image, frame.delay_ms)?;
        let size = frame.tiles.bytes();
        each(frame);
        taken += size;
        largest = largest.max(size);
    }
    if taken == 0 {
        Err(LoadError::Empty)
    } else {
        Ok(Extent::Whole)
    }
}

/// The picture as a PNG file, for the clipboard.
pub fn png(path: &Path, memory: &Memory) -> Result<Vec<u8>, LoadError> {
    let bytes = imagia::read_file(path, memory.capacity())?;
    let (format, decode) = decode(&bytes, path, memory);
    let _reservation = memory.reserve(expected_pixels(&bytes, format, memory), &Cancel::default());
    Ok(decode.run()?.to_png()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_of_a_decoder_is_a_failure() {
        let failed = caught::<()>(|| panic!("at {}", 7)).unwrap_err();
        assert_eq!(failed.to_string(), "the decoder panicked: at 7");
        let failed = caught::<()>(|| panic!("plain")).unwrap_err();
        assert_eq!(failed.to_string(), "the decoder panicked: plain");
    }
}
