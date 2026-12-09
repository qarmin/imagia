//! Prints, for every corpus directory name given (the Cargo feature of a format), the selector byte that
//! `fuzz/fuzz_targets/by_format.rs` uses for it (index among the enabled formats, 0 when unknown). Used by `scripts/seed_by_format.sh`.
#![expect(clippy::print_stdout, reason = "developer tool")]

use imgalifier::Format;

fn main() {
    let enabled: Vec<Format> = Format::enabled().collect();
    for name in std::env::args().skip(1) {
        let index = enabled.iter().position(|f| f.feature() == name).unwrap_or(0);
        println!("{index}");
    }
}
