//! Scoped threads over the chunks of a buffer, for the texture decoders.

use std::thread;

/// Jobs smaller than this are not worth the cost of spawning threads.
pub(crate) const MIN_PARALLEL_BYTES: usize = 1 << 20;

fn workers(requested: usize) -> usize {
    match requested {
        0 => thread::available_parallelism().map_or(1, usize::from),
        n => n,
    }
}

/// `f(index, chunk)` for every `chunk_len` sized piece of `data`, pieces dealt out to up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub(crate) fn for_each_chunk_mut<T: Send>(
    data: &mut [T],
    chunk_len: usize,
    threads: usize,
    f: impl Fn(usize, &mut [T]) + Sync,
) {
    let chunk_len = chunk_len.max(1);
    let pieces = data.len().div_ceil(chunk_len);
    let workers = workers(threads).min(pieces);
    if workers <= 1 {
        for (n, chunk) in data.chunks_mut(chunk_len).enumerate() {
            f(n, chunk);
        }
        return;
    }
    let per_worker = pieces.div_ceil(workers) * chunk_len;
    thread::scope(|scope| {
        for (w, part) in data.chunks_mut(per_worker).enumerate() {
            let f = &f;
            let first = w * per_worker / chunk_len;
            scope.spawn(move || {
                for (n, chunk) in part.chunks_mut(chunk_len).enumerate() {
                    f(first + n, chunk);
                }
            });
        }
    });
}
