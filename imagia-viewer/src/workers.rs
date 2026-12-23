//! Work outside of the window thread, and what of it the end of the program waits for.

use std::{
    convert::Infallible,
    mem::ManuallyDrop,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

use zelazo::app::{Completed, Executor, Job, ThreadPool, Waker};

/// A trash on a slow disk may take a while, but the window has to close in the end.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// A pool whose threads end with the program: joining them would keep it alive until a large picture nobody will see is
/// decoded.
pub struct Workers<Msg: Send + 'static>(ManuallyDrop<ThreadPool<Msg>>);

impl<Msg: Send + 'static> Workers<Msg> {
    pub fn new(threads: usize, waker: &Waker) -> Self {
        Self(ManuallyDrop::new(ThreadPool::new(threads, Some(waker))))
    }
}

impl<Msg: Send + 'static> Executor<Msg> for Workers<Msg> {
    fn spawn(&mut self, job: Job<Msg>) {
        self.0.spawn(job);
    }

    fn poll(&mut self) -> Vec<Completed<Msg>> {
        self.0.poll()
    }

    fn pending(&self) -> usize {
        self.0.pending()
    }

    fn wait_idle(&mut self, timeout: Duration) -> bool {
        self.0.wait_idle(timeout)
    }
}

/// Work that has to be done even when the window closes meanwhile.
pub struct Errands {
    running: Option<Sender<Infallible>>,
    ended: Receiver<Infallible>,
}

/// Kept by an errand for as long as it runs.
pub struct Errand(#[expect(dead_code, reason = "its end is the signal")] Option<Sender<Infallible>>);

impl Default for Errands {
    fn default() -> Self {
        let (running, ended) = mpsc::channel();
        Self {
            running: Some(running),
            ended,
        }
    }
}

impl Errands {
    pub fn begin(&self) -> Errand {
        Errand(self.running.clone())
    }

    /// Waits until every errand is done; none can begin afterwards.
    pub fn finish(&mut self) {
        self.running = None;
        // Nothing is ever sent, so this returns when the last errand is gone.
        let _ = self.ended.recv_timeout(LONGEST_WAIT);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Instant,
    };

    use super::*;

    #[test]
    fn dropping_the_workers_does_not_wait_for_a_long_job() {
        let (release, blocked) = mpsc::channel::<()>();
        let (started, running) = mpsc::channel();
        let before = {
            let mut workers = Workers::<()>::new(1, &(Arc::new(|| ()) as Waker));
            workers.spawn(Box::new(move || {
                started.send(()).unwrap();
                let _ = blocked.recv_timeout(LONGEST_WAIT);
            }));
            running.recv().unwrap();
            Instant::now()
        };
        assert!(before.elapsed() < LONGEST_WAIT / 2);
        drop(release);
    }

    #[test]
    fn the_end_waits_for_errands() {
        let mut errands = Errands::default();
        let done = Arc::new(AtomicBool::new(false));
        let (errand, finished) = (errands.begin(), Arc::clone(&done));
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            finished.store(true, Ordering::SeqCst);
            drop(errand);
        });
        errands.finish();
        assert!(done.load(Ordering::SeqCst));
    }
}
