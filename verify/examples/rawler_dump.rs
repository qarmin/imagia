//! Writes the sensor samples that `rawler` decodes as a 16-bit PGM, for comparing an own decoder against a second
//! reference when LibRaw cannot read a file, and with its default development as a 16-bit PPM:
//! `rawler_dump <file> <mosaic.pgm> [developed.ppm]`. Needs the `raw-reference` feature; the library never uses rawler.
#![allow(clippy::print_stderr)]
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() == 3 || args.len() == 4,
        "usage: rawler_dump file mosaic.pgm [developed.ppm]"
    );
    let bytes = std::fs::read(&args[1]).expect("read file");
    let source = rawler::rawsource::RawSource::new_from_slice(&bytes);
    let raw = rawler::decode(&source, &rawler::decoders::RawDecodeParams::default()).expect("rawler decode");
    let rawler::rawimage::RawImageData::Integer(samples) = &raw.data else {
        panic!("float samples");
    };
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[2]).expect("create"));
    write!(out, "P5\n{} {}\n65535\n", raw.width * raw.cpp, raw.height).expect("write");
    for s in samples {
        out.write_all(&s.to_be_bytes()).expect("write");
    }
    out.flush().expect("flush");
    if let Some(path) = args.get(3) {
        let developed = rawler::imgop::develop::RawDevelop::default()
            .develop_intermediate(&raw)
            .expect("develop")
            .to_dynamic_image()
            .expect("developed image")
            .into_rgb16();
        let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("create"));
        write!(out, "P6\n{} {}\n65535\n", developed.width(), developed.height()).expect("write");
        for s in developed.as_raw() {
            out.write_all(&s.to_be_bytes()).expect("write");
        }
        out.flush().expect("flush");
    }
    eprintln!(
        "{}x{} cpp {} black {:?} white {:?}",
        raw.width, raw.height, raw.cpp, raw.blacklevel, raw.whitelevel
    );
}
