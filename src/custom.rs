//! Decoders registered by the caller: for formats imagia does not know, or to override one it does.

use std::{
    fmt,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{Image, Limits, Result};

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
}

static REGISTERED: RwLock<Vec<Arc<dyn CustomDecoder>>> = RwLock::new(Vec::new());
static ANY_REGISTERED: AtomicBool = AtomicBool::new(false);

/// Adds a decoder for the whole process. Decoders are asked in registration order, before the built-in formats, after
/// the ones given to a single call with `Decode::decoder`; a call that sets `Decode::format` skips them all.
pub fn register_decoder(decoder: Arc<dyn CustomDecoder>) {
    let mut list = REGISTERED.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    list.push(decoder);
    ANY_REGISTERED.store(true, Ordering::Release);
}

/// Removes every registered decoder with this name; true when there was one.
pub fn unregister_decoder(name: &str) -> bool {
    let mut list = REGISTERED.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = list.len();
    list.retain(|d| d.name() != name);
    ANY_REGISTERED.store(!list.is_empty(), Ordering::Release);
    list.len() != before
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
        let from_call = self.0.iter().find_map(|d| d.decode(bytes, context));
        if from_call.is_some() || !ANY_REGISTERED.load(Ordering::Acquire) {
            return from_call;
        }
        let list = REGISTERED.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        list.iter().find_map(|d| d.decode(bytes, context))
    }
}

impl fmt::Debug for CustomList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.iter().map(|d| d.name())).finish()
    }
}
