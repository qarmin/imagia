//! Runtime thread control shared by every codec: each call states how many threads it may use (`Decode::threads`,
//! `Image::encode_threaded`, [`Batch`]), 1 never spawns anything, 0 means all CPUs. By default the loops run on scoped
//! std threads; with the cargo feature `rayon` they run on rayon's pool instead (any `n` above 1 only switches the
//! parallelism on, the pool size decides how many workers there are, 0 means the size of the current pool).

use alloc::collections::VecDeque;
#[cfg(all(feature = "std", not(feature = "rayon")))]
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::{Decode, Encode, EncodeFloat, FloatImage, Image, Result, prelude::*, sync::Mutex};

/// Jobs smaller than this are not worth the cost of spawning threads.
#[allow(dead_code, reason = "which codecs use it depends on the enabled features")]
pub(crate) const MIN_PARALLEL_BYTES: usize = 1 << 20;

/// False on WebAssembly without threads, where spawning one fails: any number of threads then means 1.
pub(crate) const CAN_SPAWN: bool =
    !cfg!(target_family = "wasm") || cfg!(all(target_feature = "atomics", not(target_os = "unknown")));

/// The number of threads a call may use: 0 asks for the available parallelism.
pub(crate) fn resolve(requested: usize) -> usize {
    match requested {
        _ if !CAN_SPAWN => 1,
        #[cfg(feature = "rayon")]
        0 => rayon::current_num_threads(),
        #[cfg(all(feature = "std", not(feature = "rayon")))]
        0 => std::thread::available_parallelism().map_or(1, usize::from),
        #[cfg(not(feature = "std"))]
        0 => 1,
        n => n,
    }
}

/// Splits a thread budget between `jobs` images decoded side by side (outer) and the threads each image may use
/// (inner), so that `outer * inner` stays within the budget.
pub(crate) fn split_budget(total: usize, jobs: usize) -> (usize, usize) {
    let total = resolve(total);
    let outer = total.min(jobs).max(1);
    (outer, (total / outer).max(1))
}

/// `f` over `items` on up to `threads` threads, results in the order of `items`; with 1 thread or one item nothing is
/// spawned. A panic in `f` is re-raised on the calling thread.
#[allow(dead_code, reason = "which codecs use it depends on the enabled features")]
pub(crate) fn map_parallel<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = resolve(threads).min(items.len());
    if workers <= 1 {
        return items.iter().map(f).collect();
    }
    #[cfg(feature = "rayon")]
    {
        use rayon::prelude::*;
        items.par_iter().map(&f).collect()
    }
    #[cfg(all(feature = "std", not(feature = "rayon")))]
    {
        map_scoped(items, workers, f)
    }
    #[cfg(not(feature = "std"))]
    {
        items.iter().map(f).collect()
    }
}

#[cfg(all(feature = "std", not(feature = "rayon")))]
fn map_scoped<T: Sync, R: Send>(items: &[T], workers: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let (next_ref, f_ref) = (&next, &f);
    let parts: Vec<Vec<(usize, R)>> = std::thread::scope(|scope| {
        // every worker has to be spawned before the first join
        #[allow(clippy::needless_collect)]
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let n = next_ref.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(n) else { break };
                        done.push((n, f_ref(item)));
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    let mut flat: Vec<(usize, R)> = parts.into_iter().flatten().collect();
    flat.sort_unstable_by_key(|(n, _)| *n);
    flat.into_iter().map(|(_, r)| r).collect()
}

/// `f(index, chunk)` for every `chunk_len` sized piece of `data`, pieces handed out to up to `threads` threads.
#[allow(dead_code, reason = "which codecs use it depends on the enabled features")]
pub(crate) fn for_each_chunk_mut<T: Send>(
    data: &mut [T],
    chunk_len: usize,
    threads: usize,
    f: impl Fn(usize, &mut [T]) + Sync,
) {
    let chunk_len = chunk_len.max(1);
    let workers = resolve(threads).min(data.len().div_ceil(chunk_len));
    if workers <= 1 {
        for (n, chunk) in data.chunks_mut(chunk_len).enumerate() {
            f(n, chunk);
        }
        return;
    }
    #[cfg(feature = "rayon")]
    {
        use rayon::prelude::*;
        data.par_chunks_mut(chunk_len)
            .enumerate()
            .for_each(|(n, chunk)| f(n, chunk));
    }
    #[cfg(all(feature = "std", not(feature = "rayon")))]
    {
        chunks_scoped(data, chunk_len, workers, f);
    }
    #[cfg(not(feature = "std"))]
    {
        for (n, chunk) in data.chunks_mut(chunk_len).enumerate() {
            f(n, chunk);
        }
    }
}

#[cfg(all(feature = "std", not(feature = "rayon")))]
fn chunks_scoped<T: Send>(data: &mut [T], chunk_len: usize, workers: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let queue = Mutex::new(data.chunks_mut(chunk_len).enumerate());
    let (queue_ref, f_ref) = (&queue, &f);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(move || {
                    loop {
                        let job = queue_ref.lock().next();
                        let Some((n, chunk)) = job else { break };
                        f_ref(n, chunk);
                    }
                })
            })
            .collect();
        for h in handles {
            if let Err(panic) = h.join() {
                std::panic::resume_unwind(panic);
            }
        }
    });
}

/// Passes finished results to one callback without making a worker wait for it: whoever finishes while the callback runs
/// leaves the result in the queue for the thread that is running it. Holding a lock around the callback instead would
/// deadlock on rayon when the callback uses the pool and its thread takes over another item meanwhile.
struct Handover<R, F> {
    queue: Mutex<HandoverQueue<R>>,
    done: Mutex<F>,
}

struct HandoverQueue<R> {
    ready: VecDeque<(usize, R)>,
    delivering: bool,
}

impl<R, F: FnMut(usize, R)> Handover<R, F> {
    fn new(done: F) -> Self {
        Self {
            queue: Mutex::new(HandoverQueue {
                ready: VecDeque::new(),
                delivering: false,
            }),
            done: Mutex::new(done),
        }
    }

    fn give(&self, index: usize, result: R) {
        {
            let mut queue = self.queue.lock();
            queue.ready.push_back((index, result));
            if queue.delivering {
                return;
            }
            queue.delivering = true;
        }
        let mut done = self.done.lock();
        while let Some((index, result)) = self.next() {
            done(index, result);
        }
    }

    fn next(&self) -> Option<(usize, R)> {
        let mut queue = self.queue.lock();
        let next = queue.ready.pop_front();
        queue.delivering = next.is_some();
        next
    }
}

/// Rows per band when `rows` rows are split over `threads` threads.
#[allow(dead_code, reason = "which codecs use it depends on the enabled features")]
pub(crate) fn rows_per_band(rows: usize, threads: usize) -> usize {
    rows.div_ceil(resolve(threads).clamp(1, rows.max(1))).max(1)
}

/// Decodes or encodes many images at once. The thread budget is split between the two levels: images side by side
/// and the threads inside one image, so a batch never runs more than `threads` workers in total.
///
/// `threads` is the whole budget (0 = all CPUs, 1 = everything on the calling thread). `per_image` fixes the threads
/// each image may use (0 = the budget divided by the number of images, at least 1): with `per_image(1)` N images are
/// decoded on N threads, with a budget of 8 and 2 images every image gets 4 threads.
#[derive(Debug, Clone, Copy, Default)]
pub struct Batch {
    threads: usize,
    per_image: usize,
}

impl Batch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    pub fn per_image(mut self, threads: usize) -> Self {
        self.per_image = threads;
        self
    }

    fn plan(&self, jobs: usize) -> (usize, usize) {
        let (outer, inner) = split_budget(self.threads, jobs);
        if self.per_image == 0 {
            (outer, inner)
        } else {
            let per_image = self.per_image;
            ((resolve(self.threads) / per_image).clamp(1, jobs.max(1)), per_image)
        }
    }

    /// `work(item, threads)` for every item, results in order; `threads` is the share of the budget one item may use
    /// (1 when the items already fill every worker). For any work that is not a plain decode or encode, e.g.
    /// decode, resize and encode in one step.
    pub fn run<T: Sync, R: Send>(&self, items: &[T], work: impl Fn(&T, usize) -> R + Sync) -> Vec<R> {
        let (outer, inner) = self.plan(items.len());
        map_parallel(items, outer, |item| work(item, inner))
    }

    /// [`Batch::run`] that hands over each result as soon as it is ready instead of all of them at the end:
    /// `done(index, result)` is called once per item, in the order the items finish, never twice at the same time, on
    /// whichever worker is free (on the calling thread with a budget of 1). A slow `done` does not hold up the other
    /// workers, their results wait in memory. Returns after the last call. To stop early let `work` check a flag.
    pub fn run_each<T: Sync, R: Send>(
        &self,
        items: &[T],
        work: impl Fn(&T, usize) -> R + Sync,
        done: impl FnMut(usize, R) + Send,
    ) {
        let (outer, inner) = self.plan(items.len());
        let handover = Handover::new(done);
        let numbered: Vec<(usize, &T)> = items.iter().enumerate().collect();
        map_parallel(&numbered, outer, |&(index, item)| {
            handover.give(index, work(item, inner));
        });
    }

    /// One result per input, in order. `configure` adjusts the options of every image (scale, limits, ...); the
    /// thread count it sets is replaced by the share of the batch.
    pub fn decode<'a>(
        &self,
        inputs: &[&'a [u8]],
        configure: impl Fn(Decode<'a>) -> Decode<'a> + Sync,
    ) -> Vec<Result<Image>> {
        self.run(inputs, |bytes, inner| {
            configure(Decode::new(bytes)).threads(inner).run()
        })
    }

    /// [`Batch::decode`] that hands over each picture as soon as it is decoded, e.g. for a list of thumbnails; see
    /// [`Batch::run_each`] for when and where `done` is called.
    pub fn decode_each<'a>(
        &self,
        inputs: &[&'a [u8]],
        configure: impl Fn(Decode<'a>) -> Decode<'a> + Sync,
        done: impl FnMut(usize, Result<Image>) + Send,
    ) {
        self.run_each(
            inputs,
            |bytes, inner| configure(Decode::new(bytes)).threads(inner).run(),
            done,
        );
    }

    /// Like [`Batch::decode`] for floating point pictures.
    pub fn decode_float<'a>(
        &self,
        inputs: &[&'a [u8]],
        configure: impl Fn(Decode<'a>) -> Decode<'a> + Sync,
    ) -> Vec<Result<FloatImage>> {
        self.run(inputs, |bytes, inner| {
            configure(Decode::new(bytes)).threads(inner).run_float()
        })
    }

    /// One encoded file per image, in order; `how` picks the encoder for each image.
    pub fn encode(&self, images: &[&Image], how: impl Fn(&Image) -> Encode + Sync) -> Vec<Result<Vec<u8>>> {
        self.run(images, |image, inner| image.encode_threaded(how(image), inner))
    }

    /// Like [`Batch::encode`] for floating point pictures.
    pub fn encode_float(
        &self,
        images: &[&FloatImage],
        how: impl Fn(&FloatImage) -> EncodeFloat + Sync,
    ) -> Vec<Result<Vec<u8>>> {
        self.run(images, |image, inner| image.encode_threaded(how(image), inner))
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn map_parallel_keeps_order() {
        let items: Vec<usize> = (0..100).collect();
        for threads in [1, 2, 7, 0] {
            let out = map_parallel(&items, threads, |&n| n * 2);
            assert_eq!(out, items.iter().map(|n| n * 2).collect::<Vec<_>>());
        }
    }

    #[test]
    fn single_thread_spawns_nothing() {
        let caller = std::thread::current().id();
        let ids = map_parallel(&[1, 2, 3], 1, |_| std::thread::current().id());
        assert!(ids.iter().all(|&id| id == caller));
    }

    #[test]
    fn chunks_cover_the_slice_once() {
        let mut data = vec![0usize; 1000];
        for_each_chunk_mut(&mut data, 64, 4, |n, chunk| {
            for v in chunk {
                *v = n + 1;
            }
        });
        for (i, v) in data.iter().enumerate() {
            assert_eq!(*v, i / 64 + 1);
        }
    }

    #[test]
    fn batch_run_hands_out_the_inner_share() {
        let items = [1, 2, 3, 4];
        let shares = Batch::new().threads(8).run(&items, |_, inner| inner);
        assert!(shares.iter().all(|&s| s == 2));
        let single = Batch::new().threads(1).run(&items, |&n, inner| (n, inner));
        assert_eq!(single, vec![(1, 1), (2, 1), (3, 1), (4, 1)]);
    }

    /// Every worker waits in `work` for the first result to have been handed over, which never happens when results
    /// come at the end; the callback uses the thread pool itself while the others finish.
    #[test]
    fn results_are_handed_over_while_other_items_still_run() {
        const ITEMS: usize = 12;
        let items: Vec<usize> = (0..ITEMS).collect();
        let handed_over = AtomicUsize::new(0);
        let mut seen = Vec::new();
        Batch::new().threads(3).run_each(
            &items,
            |&n, inner| {
                if n > 0 {
                    let start = std::time::Instant::now();
                    while handed_over.load(Ordering::SeqCst) == 0 {
                        assert!(start.elapsed().as_secs() < 60, "no result before the end");
                        std::thread::yield_now();
                    }
                }
                (n * 2, inner)
            },
            |index, (value, inner)| {
                assert_eq!((value, inner), (index * 2, 1));
                handed_over.fetch_add(1, Ordering::SeqCst);
                map_parallel(&[0u8; 8], 4, |_| {
                    std::thread::sleep(core::time::Duration::from_millis(1));
                });
                seen.push(index);
            },
        );
        assert_eq!(seen[0], 0);
        seen.sort_unstable();
        assert_eq!(seen, items);
    }

    #[test]
    fn a_budget_of_one_hands_over_in_order_on_the_calling_thread() {
        let caller = std::thread::current().id();
        let mut log = Vec::new();
        let working = AtomicUsize::new(0);
        Batch::new().threads(1).run_each(
            &["a", "b", "c"],
            |&name, inner| {
                working.fetch_add(1, Ordering::SeqCst);
                (name, inner)
            },
            |index, (name, inner)| {
                assert_eq!(std::thread::current().id(), caller);
                assert_eq!(inner, 1);
                log.push((index, name, working.load(Ordering::SeqCst)));
            },
        );
        assert_eq!(log, [(0, "a", 1), (1, "b", 2), (2, "c", 3)]);
    }

    #[test]
    fn a_panic_in_the_callback_reaches_the_caller() {
        let result = std::panic::catch_unwind(|| {
            Batch::new()
                .threads(3)
                .run_each(&[1, 2, 3, 4], |&n, _| n, |_, n| assert_ne!(n, 2, "boom"));
        });
        result.unwrap_err();
    }

    #[test]
    fn budget_is_not_oversubscribed() {
        assert_eq!(split_budget(8, 2), (2, 4));
        assert_eq!(split_budget(8, 100), (8, 1));
        assert_eq!(split_budget(1, 5), (1, 1));
        assert_eq!(split_budget(3, 2), (2, 1));
    }

    #[test]
    fn bands_cover_all_rows() {
        assert_eq!(rows_per_band(10, 3), 4);
        assert_eq!(rows_per_band(0, 4), 1);
        assert_eq!(rows_per_band(5, 100), 1);
    }

    #[test]
    fn per_image_plan_fits_the_budget() {
        let batch = Batch::new().threads(8).per_image(2);
        assert_eq!(batch.plan(10), (4, 2));
        assert_eq!(batch.plan(2), (2, 2));
    }

    #[test]
    fn plan_handles_empty_input_and_explicit_oversized_shares() {
        assert_eq!(Batch::new().threads(4).plan(0), (1, 4));
        assert_eq!(Batch::new().threads(1).per_image(3).plan(5), (1, 3));
        assert_eq!(Batch::new().threads(8).per_image(3).plan(10), (2, 3));
    }

    #[test]
    fn nested_levels_never_exceed_the_budget() {
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let enter = || {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(core::time::Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
        };
        let items = [0usize; 6];
        let run = || {
            Batch::new().threads(4).run(&items, |_, inner| {
                let parts = [0usize; 8];
                map_parallel(&parts, inner, |_| enter());
            });
        };
        #[cfg(feature = "rayon")]
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap()
            .install(run);
        #[cfg(not(feature = "rayon"))]
        run();
        assert!(peak.load(Ordering::SeqCst) <= 4);
        peak.store(0, Ordering::SeqCst);
        Batch::new().threads(1).run(&items, |_, inner| {
            map_parallel(&[0usize; 3], inner, |_| enter());
        });
        assert_eq!(peak.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn empty_inputs_and_zero_sized_chunks_are_fine() {
        let none: [usize; 0] = [];
        assert!(map_parallel(&none, 4, |&n| n).is_empty());
        let mut empty: Vec<u8> = Vec::new();
        for_each_chunk_mut(&mut empty, 0, 4, |_, _| panic!("no chunk expected"));
        let mut data = vec![0u8; 5];
        for_each_chunk_mut(&mut data, 0, 3, |n, chunk| chunk[0] = n as u8 + 1);
        assert_eq!(data, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn zero_threads_resolves_to_at_least_one() {
        assert!(resolve(0) >= 1);
        assert_eq!(resolve(5), 5);
        let (outer, inner) = split_budget(0, 3);
        assert!(outer >= 1 && inner >= 1 && outer * inner <= resolve(0).max(1));
    }

    #[test]
    fn a_panic_in_a_worker_reaches_the_caller() {
        let result = std::panic::catch_unwind(|| {
            map_parallel(&[1, 2, 3, 4], 3, |&n| {
                assert_ne!(n, 3, "boom");
                n
            })
        });
        result.unwrap_err();
    }
}
