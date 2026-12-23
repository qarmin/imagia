//! How much memory decoded pictures may take: the ones that are kept, and the ones being decoded at the same time.

use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};

use sysinfo::{MemoryRefreshKind, RefreshKind, System};

use crate::loader::Cancel;

/// The share of the machine's memory the kept pictures may take, and once more those being decoded.
const SHARE_OF_MEMORY: u64 = 16;
const LEAST_CAPACITY: u64 = 1 << 30;
/// The share of that the frames kept of one animation may take: it, its neighbours and still pictures have to fit.
const SHARE_OF_AN_ANIMATION: u64 = 4;
const RGBA: u64 = 4;
/// What a decoder holds, its result turned to RGBA and the tiles cut from that exist together.
const COPIES: u64 = 3;
/// A file of any size may hold this many pixels, solid pictures and drawings are small files.
const PIXELS_OF_ANY_FILE: u64 = 100_000_000;
/// Compressed photographs stay far below this; more is claimed by damaged headers.
const PIXELS_PER_BYTE: u64 = 1000;
const LOOK_FOR_CANCEL: Duration = Duration::from_millis(50);

#[derive(Clone, Debug)]
pub struct Memory {
    capacity: u64,
    decoding: Arc<Decoding>,
}

#[derive(Debug, Default)]
struct Decoding {
    taken: Mutex<u64>,
    freed: Condvar,
}

/// A part of the memory for decoding, free again when dropped.
#[derive(Debug)]
pub struct Reservation {
    bytes: u64,
    decoding: Arc<Decoding>,
}

/// A sixteenth of the machine's memory, a gibibyte at least.
pub fn default_capacity() -> u64 {
    let memory = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
    let total = System::new_with_specifics(memory).map_or(0, |system| system.total_memory());
    (total / SHARE_OF_MEMORY).max(LEAST_CAPACITY)
}

const fn decoding_bytes(pixels: u64) -> u64 {
    pixels.saturating_mul(RGBA * COPIES)
}

impl Memory {
    pub fn new(capacity: u64) -> Self {
        Self {
            capacity,
            decoding: Arc::default(),
        }
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn most_of_an_animation(&self) -> u64 {
        self.capacity / SHARE_OF_AN_ANIMATION
    }

    /// The most pixels a picture out of a file of this size may have.
    pub fn most_pixels(&self, file_bytes: u64) -> u64 {
        let plausible = file_bytes.saturating_mul(PIXELS_PER_BYTE).max(PIXELS_OF_ANY_FILE);
        plausible.min(self.capacity / RGBA)
    }

    /// Whether a picture of so many pixels is small enough to be decoded before anybody asks for it.
    pub fn holds_ahead(&self, pixels: u64) -> bool {
        decoding_bytes(pixels) <= self.capacity
    }

    /// Waits until a picture of so many pixels fits next to those being decoded; one that never would gets its turn
    /// alone. `None` when nobody waits for it any more.
    pub fn reserve(&self, pixels: u64, cancel: &Cancel) -> Option<Reservation> {
        let bytes = decoding_bytes(pixels).min(self.capacity);
        let mut taken = self.decoding.taken.lock().unwrap_or_else(PoisonError::into_inner);
        while *taken + bytes > self.capacity {
            if cancel.is_cancelled() {
                return None;
            }
            let woken = self.decoding.freed.wait_timeout(taken, LOOK_FOR_CANCEL);
            taken = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        *taken += bytes;
        Some(Reservation {
            bytes,
            decoding: Arc::clone(&self.decoding),
        })
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        *self.decoding.taken.lock().unwrap_or_else(PoisonError::into_inner) -= self.bytes;
        self.decoding.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread};

    use super::*;

    const CAPACITY: u64 = 1200;

    #[test]
    fn pictures_decoded_together_stay_below_the_capacity() {
        let memory = Memory::new(CAPACITY);
        let small = memory.reserve(50, &Cancel::default()).unwrap();
        let (sender, receiver) = mpsc::channel();
        let waiting = memory.clone();
        let enormous = thread::spawn(move || {
            let reservation = waiting.reserve(u64::MAX, &Cancel::default()).unwrap();
            sender.send(reservation.bytes).unwrap();
        });
        receiver.recv_timeout(LOOK_FOR_CANCEL * 2).unwrap_err();
        drop(small);
        assert_eq!(receiver.recv().unwrap(), CAPACITY, "alone it may take everything");
        enormous.join().unwrap();
        assert_eq!(*memory.decoding.taken.lock().unwrap(), 0);
    }

    #[test]
    fn waiting_ends_when_nobody_needs_the_picture() {
        let memory = Memory::new(CAPACITY);
        let _all = memory.reserve(100, &Cancel::default()).unwrap();
        let cancel = Cancel::default();
        cancel.cancel();
        assert!(memory.reserve(1, &cancel).is_none());
    }

    #[test]
    fn a_small_file_does_not_hold_an_enormous_picture_and_a_large_photograph_is_allowed() {
        let memory = Memory::new(2 << 30);
        assert_eq!(memory.most_pixels(3000), PIXELS_OF_ANY_FILE);
        assert!(memory.most_pixels(20_000_000) > 400_000_000);
        assert!(memory.most_pixels(u64::MAX) * RGBA <= 2 << 30);
    }
}
