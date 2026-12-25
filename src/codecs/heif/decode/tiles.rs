//! Grid tiles decoded on several threads.

#[cfg(not(feature = "rayon"))]
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(not(feature = "rayon"))]
use std::sync::mpsc;

use super::Planes;
use crate::{
    codecs::heif::error::{Error, PANICKED, Result},
    prelude::*,
};

#[cfg(feature = "rayon")]
pub(super) fn decode_parallel(
    ids: &[u32],
    workers: usize,
    one: &(impl Fn(u32) -> Result<Option<Planes>> + Sync),
    mut place: impl FnMut(usize, Option<Planes>) -> Result<()>,
) -> Result<()> {
    use rayon::prelude::*;
    for (batch, batch_ids) in ids.chunks(workers.max(1)).enumerate() {
        let decoded = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            batch_ids.par_iter().map(|&id| one(id)).collect::<Vec<_>>()
        }))
        .map_err(|_| Error::Invalid(PANICKED))?;
        for (k, tile) in decoded.into_iter().enumerate() {
            place(batch * workers.max(1) + k, tile?)?;
        }
    }
    Ok(())
}

#[cfg(not(feature = "rayon"))]
pub(super) fn decode_parallel(
    ids: &[u32],
    workers: usize,
    one: &(impl Fn(u32) -> Result<Option<Planes>> + Sync),
    mut place: impl FnMut(usize, Option<Planes>) -> Result<()>,
) -> Result<()> {
    let next = AtomicUsize::new(0);
    let abort = AtomicBool::new(false);
    let (sender, receiver) = mpsc::channel();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                let sender = sender.clone();
                let (next, abort) = (&next, &abort);
                scope.spawn(move || {
                    while !abort.load(Ordering::Relaxed) {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&id) = ids.get(n) else { break };
                        if sender.send((n, one(id))).is_err() {
                            break;
                        }
                    }
                })
            })
            .collect();
        drop(sender);
        let mut first_error: Option<(usize, Error)> = None;
        let mut received = 0;
        for (n, result) in receiver {
            received += 1;
            let outcome = match result {
                Ok(tile) if first_error.is_none() => place(n, tile),
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            };
            if let Err(e) = outcome {
                abort.store(true, Ordering::Relaxed);
                if first_error.as_ref().is_none_or(|(m, _)| n < *m) {
                    first_error = Some((n, e));
                }
            }
        }
        let panicked = handles.into_iter().map(|h| h.join().is_err()).fold(false, |a, b| a | b);
        match first_error {
            Some((_, e)) => Err(e),
            None if panicked || received < ids.len() => Err(Error::Invalid(PANICKED)),
            None => Ok(()),
        }
    })
}
