//! Decode time of the given files with 1, 2, 4 and 8 threads inside one picture, and the same files as a batch with a
//! budget of 8 threads split between the pictures and the threads of each: `cargo run --release --example
//! thread_scaling -- a.jpg b.png ...`. Nothing is written to disk.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::{fmt::Write, time::Instant};

use imagia::{Batch, Decode};

fn main() {
    let files: Vec<(String, Vec<u8>)> = std::env::args()
        .skip(1)
        .filter_map(|path| std::fs::read(&path).ok().map(|bytes| (path, bytes)))
        .collect();
    if files.is_empty() {
        eprintln!("usage: thread_scaling FILE...");
        return;
    }
    for (path, bytes) in &files {
        let mut line = format!("{path}:");
        for threads in [1usize, 2, 4, 8] {
            let start = Instant::now();
            let result = Decode::new(bytes).threads(threads).run();
            match result {
                Ok(_) => {
                    let _ = write!(
                        line,
                        "  {threads} thread(s) {:.1} ms",
                        start.elapsed().as_secs_f64() * 1e3
                    );
                }
                Err(e) => {
                    let _ = write!(line, "  error {e}");
                    break;
                }
            }
        }
        println!("{line}");
    }
    let inputs: Vec<&[u8]> = files.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    for (name, batch) in [
        ("budget 1", Batch::new().threads(1)),
        ("budget 8, 1 thread per image", Batch::new().threads(8).per_image(1)),
        ("budget 8, split automatically", Batch::new().threads(8)),
    ] {
        let start = Instant::now();
        let ok = batch.decode(&inputs, |d| d).iter().filter(|r| r.is_ok()).count();
        println!(
            "batch {name}: {ok}/{} decoded in {:.1} ms",
            inputs.len(),
            start.elapsed().as_secs_f64() * 1e3
        );
    }
}
