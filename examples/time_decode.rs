//! Best of 5 decode time: `time_decode <file>`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::time::Instant;

use imgalifier::Decode;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let best = (0..5)
        .map(|_| {
            let start = Instant::now();
            Decode::new(&bytes).run().unwrap();
            start.elapsed()
        })
        .min()
        .unwrap();
    println!("{path}: {best:?}");
}
