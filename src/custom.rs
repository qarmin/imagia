//! Decoders registered by the caller: for formats imagia does not know, or to override one it does.

use alloc::sync::Arc;
use core::{
    fmt,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{FloatImage, Frame, Image, Info, Limits, Result, prelude::*, sync::RwLock};

/// What a [`CustomDecoder`] is told about the call it serves.
#[derive(Debug, Clone, Copy)]
pub struct CustomContext {
    pub limits: Limits,
    pub threads: usize,
    pub strict: bool,
    pub partial: bool,
}

/// A decoder supplied by the caller. [`CustomDecoder::decode`] looks at the bytes and either takes the picture or
/// leaves it to the next decoder: `None` ignores it, `Some(Err(_))` claims it and fails (nothing else is tried).
/// The image is returned at full size: `Decode::scale` is applied afterwards by imagia, and so are no orientation and
/// no colour conversion.
pub trait CustomDecoder: Send + Sync {
    /// Identifies the decoder in [`unregister_decoder`].
    fn name(&self) -> &str;

    fn decode(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Image>>;

    /// The name of the format of `bytes` (`"pcx"`), which [`crate::custom_format_name`] returns for the files [`crate::info`] reports as [`crate::Format::Custom`]; `None` when the file is not this decoder's.
    fn format_name(&self, _bytes: &[u8]) -> Option<String> {
        None
    }

    /// What [`crate::info`] answers for `bytes` without decoding pixels: `None` leaves it to the next decoder. A decoder that does not override this still gets `info` right, because imagia decodes the file with [`CustomDecoder::decode`] and measures the picture.
    fn info(&self, _bytes: &[u8]) -> Option<Result<CustomInfo>> {
        None
    }

    /// What [`crate::frame_count`] answers; without it imagia decodes with [`CustomDecoder::frames`] or [`CustomDecoder::decode`] and counts.
    fn frame_count(&self, _bytes: &[u8]) -> Option<Result<usize>> {
        None
    }

    /// Every frame, page or mip level of the file for [`crate::Decode::frames`]; without it the picture of [`CustomDecoder::decode`] is the only frame.
    fn frames(&self, _bytes: &[u8], _context: &CustomContext) -> Option<Result<Vec<Frame>>> {
        None
    }

    /// The samples of the file unclamped for [`crate::decode_float`] and [`crate::Decode::run_float`]; without it the picture of [`CustomDecoder::decode`] is converted to 0..1.
    fn decode_float(&self, _bytes: &[u8], _context: &CustomContext) -> Option<Result<FloatImage>> {
        None
    }
}

/// The size and layout of a picture of a custom decoder (see [`CustomDecoder::info`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomInfo {
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    pub channels: usize,
}

impl CustomInfo {
    fn of(image: &Image) -> Self {
        Self {
            width: image.width(),
            height: image.height(),
            bits: image.bits(),
            channels: image.channels(),
        }
    }
}

static REGISTERED: RwLock<Vec<Arc<dyn CustomDecoder>>> = RwLock::new(Vec::new());
static ANY_REGISTERED: AtomicBool = AtomicBool::new(false);

/// Adds a decoder for the whole process. Decoders are asked in registration order, before the built-in formats, after
/// the ones given to a single call with `Decode::decoder`; a call that sets `Decode::format` skips them all.
pub fn register_decoder(decoder: Arc<dyn CustomDecoder>) {
    let mut list = REGISTERED.write();
    list.push(decoder);
    ANY_REGISTERED.store(true, Ordering::Release);
}

/// Removes every registered decoder with this name; true when there was one.
pub fn unregister_decoder(name: &str) -> bool {
    let mut list = REGISTERED.write();
    let before = list.len();
    list.retain(|d| d.name() != name);
    ANY_REGISTERED.store(!list.is_empty(), Ordering::Release);
    list.len() != before
}

/// The name of the format of `bytes` according to the registered decoders.
pub fn custom_format_name(bytes: &[u8]) -> Option<String> {
    if !ANY_REGISTERED.load(Ordering::Acquire) {
        return None;
    }
    let list = REGISTERED.read().clone();
    list.iter().find_map(|d| d.format_name(bytes))
}

/// The registered decoders' answer to [`crate::info`]: their own `info`, else a decode.
pub(crate) fn registered_info(bytes: &[u8]) -> Option<Result<Info>> {
    if !ANY_REGISTERED.load(Ordering::Acquire) {
        return None;
    }
    let list = REGISTERED.read().clone();
    let custom = |found: CustomInfo| Info {
        format: crate::Format::Custom,
        width: found.width,
        height: found.height,
        bits: found.bits,
        channels: found.channels,
    };
    if let Some(found) = list.iter().find_map(|d| d.info(bytes)) {
        return Some(found.map(custom));
    }
    let context = default_context();
    let decoded = list.iter().find_map(|d| d.decode(bytes, &context))?;
    Some(decoded.map(|image| custom(CustomInfo::of(&image))))
}

/// The registered decoders' answer to [`crate::frame_count`].
pub(crate) fn registered_frame_count(bytes: &[u8]) -> Option<Result<usize>> {
    if !ANY_REGISTERED.load(Ordering::Acquire) {
        return None;
    }
    let list = REGISTERED.read().clone();
    if let Some(count) = list.iter().find_map(|d| d.frame_count(bytes)) {
        return Some(count);
    }
    let context = default_context();
    list.iter().find_map(|d| {
        d.frames(bytes, &context)
            .map(|frames| frames.map(|f| f.len()))
            .or_else(|| d.decode(bytes, &context).map(|image| image.map(|_| 1)))
    })
}

fn default_context() -> CustomContext {
    CustomContext {
        limits: Limits::default(),
        threads: 1,
        strict: false,
        partial: false,
    }
}

/// The decoders of one call (`Decode::decoder`), tried before the registered ones.
#[derive(Clone, Default)]
pub(crate) struct CustomList(Vec<Arc<dyn CustomDecoder>>);

impl CustomList {
    pub(crate) fn push(&mut self, decoder: Arc<dyn CustomDecoder>) {
        self.0.push(decoder);
    }

    /// The first decoder that takes `bytes`: the picture or the error it claimed them with.
    pub(crate) fn decode(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Image>> {
        self.find(|d| d.decode(bytes, context))
    }
}

impl CustomList {
    /// The frames of the first decoder that has them.
    pub(crate) fn frames(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<Vec<Frame>>> {
        self.find(|d| d.frames(bytes, context))
    }

    /// The float picture of the first decoder that has it, or the decoded picture converted.
    pub(crate) fn decode_float(&self, bytes: &[u8], context: &CustomContext) -> Option<Result<FloatImage>> {
        if let Some(found) = self.find(|d| d.decode_float(bytes, context)) {
            return Some(found);
        }
        let image = self.decode(bytes, context)?;
        Some(image.map(|image| FloatImage::from_image(&image)))
    }

    fn find<T>(&self, ask: impl Fn(&Arc<dyn CustomDecoder>) -> Option<T>) -> Option<T> {
        let from_call = self.0.iter().find_map(&ask);
        if from_call.is_some() || !ANY_REGISTERED.load(Ordering::Acquire) {
            return from_call;
        }
        let list = REGISTERED.read().clone();
        list.iter().find_map(ask)
    }
}

impl fmt::Debug for CustomList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.iter().map(|d| d.name())).finish()
    }
}
