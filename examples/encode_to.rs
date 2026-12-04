//! Re-encodes a decoded file: `encode_to <input> <format> <output>` (formats as in `Encode`, only miff for now).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]
use imgalifier::{Decode, Encode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    assert_eq!(args[2], "miff", "only miff is wired");
    std::fs::write(&args[3], image.encode(Encode::Miff).unwrap()).unwrap();
}
