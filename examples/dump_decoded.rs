//! Writes the decoded pixels as PNG for comparing with other tools: `dump_decoded <input> <output.png>`.
#![allow(clippy::unwrap_used)]
use imgalifier::Decode;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    std::fs::write(&args[2], image.to_png().unwrap()).unwrap();
}
