//! Decodes every path read from stdin and prints one tab-separated line per file: `path OK w h channels bits pixel-hash` or `path ERR message`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::hash::{Hash, Hasher};
use std::io::{BufRead, Write};

use imgalifier::{Decode, Pixels};

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let path = line.unwrap();
        let result = std::panic::catch_unwind(|| {
            let data = std::fs::read(&path).map_err(|e| e.to_string())?;
            let image = Decode::new(&data).run().map_err(|e| e.to_string())?;
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            match image.pixels() {
                Pixels::U8(v) => v.hash(&mut hasher),
                Pixels::U16(v) => v.hash(&mut hasher),
            }
            Ok::<_, String>(format!(
                "OK\t{}\t{}\t{}\t{}\t{:016x}",
                image.width(),
                image.height(),
                image.channels(),
                image.bits(),
                hasher.finish()
            ))
        });
        let text = match result {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => format!("ERR\t{}", e.replace(['\n', '\t'], " ")),
            Err(_) => "PANIC".to_string(),
        };
        writeln!(out, "{path}\t{text}").unwrap();
        out.flush().unwrap();
    }
}
