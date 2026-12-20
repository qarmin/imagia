//! Work buffers kept per thread.

use core::cell::RefCell;

const MAX_KEPT_BYTES: usize = 1 << 26;
const MAX_KEPT_BUFFERS: usize = 12;

thread_local! {
    static KEPT: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Work buffers kept per thread: fresh large allocations are mapped and zeroed by the kernel on every call.
pub(super) struct Scratch;

impl Scratch {
    pub(super) fn take(len: usize) -> Vec<u8> {
        let mut buffer = KEPT.with(|kept| kept.borrow_mut().pop()).unwrap_or_default();
        buffer.clear();
        buffer.resize(len, 0);
        buffer
    }

    pub(super) fn give(buffer: Vec<u8>) {
        if buffer.capacity() <= MAX_KEPT_BYTES {
            KEPT.with(|kept| {
                let mut kept = kept.borrow_mut();
                if kept.len() < MAX_KEPT_BUFFERS {
                    kept.push(buffer);
                }
            });
        }
    }
}
