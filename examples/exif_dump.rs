//! Prints every EXIF entry `read_exif` finds as one tab-separated line: file, directory, tag id, values (`scripts/verify_exif_exiftool.py` compares them with exiftool).
#![allow(clippy::print_stdout, clippy::print_stderr)]

use imgalifier::{Ifd, Value, read_exif};

fn group(ifd: Ifd) -> &'static str {
    match ifd {
        Ifd::Primary => "IFD0",
        Ifd::Exif => "ExifIFD",
        Ifd::Gps => "GPS",
        Ifd::Interop => "InteropIFD",
        Ifd::Thumbnail => "IFD1",
    }
}

fn numbers<T: ToString>(values: &[T]) -> String {
    values.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
}

fn render(value: &Value) -> String {
    match value {
        Value::Ascii(s) => s.trim_end_matches('\0').replace(['\t', '\n', '\r'], " "),
        Value::Undefined(v) if !v.is_empty() && v.iter().all(u8::is_ascii_graphic) => String::from_utf8_lossy(v).into(),
        Value::Byte(v) | Value::Undefined(v) if v.len() <= 4 => numbers(v),
        Value::Byte(v) | Value::Undefined(v) => format!("<{} bytes>", v.len()),
        Value::Short(v) => numbers(v),
        Value::Long(v) => numbers(v),
        Value::SByte(v) => numbers(v),
        Value::SShort(v) => numbers(v),
        Value::SLong(v) => numbers(v),
        Value::Float(v) => numbers(v),
        Value::Double(v) => numbers(v),
        Value::Rational(v) => numbers(&v.iter().map(|&(n, d)| f64::from(n) / f64::from(d)).collect::<Vec<_>>()),
        Value::SRational(v) => numbers(&v.iter().map(|&(n, d)| f64::from(n) / f64::from(d)).collect::<Vec<_>>()),
    }
}

fn main() {
    for path in std::env::args().skip(1) {
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("{path}: unreadable");
            continue;
        };
        match read_exif(&bytes) {
            Ok(Some(exif)) => {
                for entry in exif.entries() {
                    println!(
                        "{path}\t{}\t{}\t{}",
                        group(entry.tag.ifd),
                        entry.tag.id,
                        render(&entry.value)
                    );
                }
            }
            Ok(None) => eprintln!("{path}: no EXIF"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}
