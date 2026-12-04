//! Prints the best of 3 decode times of the files given as arguments.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let best = (0..3)
            .map(|_| {
                let start = Instant::now();
                imgalifier::decode(&bytes).unwrap();
                start.elapsed()
            })
            .min()
            .unwrap();
        println!("{path}: {best:?}");
    }
}
