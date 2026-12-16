//! Replacement of rayon: jobs run on scoped std threads, and not at all on extra threads when one thread is asked for.

use std::sync::Mutex;
use std::thread;

/// Runs `job` for every item and returns the results in the order of the items; at most `threads` run at once.
pub(crate) fn map_jobs<T: Send, R: Send>(
  items: Vec<T>, threads: usize, job: impl Fn(T) -> R + Sync,
) -> Vec<R> {
  let workers = threads.min(items.len());
  if workers <= 1 {
    return items.into_iter().map(job).collect();
  }
  let count = items.len();
  let queue = Mutex::new(items.into_iter().enumerate());
  let results = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<R>>>());
  thread::scope(|scope| {
    for _ in 0..workers {
      scope.spawn(|| {
        loop {
          let next = queue.lock().unwrap().next();
          let Some((index, item)) = next else { break };
          let result = job(item);
          results.lock().unwrap()[index] = Some(result);
        }
      });
    }
  });
  results.into_inner().unwrap().into_iter().map(|r| r.expect("every job ran")).collect()
}
