use std::{path::PathBuf, time::Instant};

use imagia::{Decode, Format, Metadata};

use crate::{
    encoder::Encoder,
    error::{CliError, Result},
    source::describe,
};

/// Prints each file; `false` when any of them could not be read.
pub fn run(files: &[PathBuf]) -> bool {
    let mut all_ok = true;
    for path in files {
        if let Err(e) = show(path) {
            println!("{}: error: {e:#}", path.display());
            all_ok = false;
        }
    }
    all_ok
}

fn show(path: &PathBuf) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|source| CliError::Read {
        path: path.clone(),
        source,
    })?;
    println!("{}", path.display());
    println!("  file:      {} bytes", bytes.len());
    let format = Format::detect(&bytes);
    match format {
        Some(f) => println!("  format:    {f:?} ({}, feature `{}`)", f.mime_type(), f.feature()),
        None => println!("  format:    not detected from the bytes"),
    }
    if let Ok(info) = imagia::info(&bytes) {
        println!(
            "  header:    {}x{}, {} bits, {} channels",
            info.width, info.height, info.bits, info.channels
        );
    }
    let start = Instant::now();
    let (image, metadata) = Decode::new(&bytes).run_with_metadata().map_err(CliError::Decode)?;
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    println!("  decoded:   {} in {elapsed:.1} ms", describe(&image));
    if let Ok(frames) = Decode::new(&bytes).frame_iter() {
        let (count, total) = frames
            .map_while(Result::ok)
            .fold((0_usize, 0_u64), |(count, total), f| {
                (count + 1, total + u64::from(f.delay_ms))
            });
        if count > 1 {
            println!("  frames:    {count} ({total} ms)");
        }
    }
    print_metadata(&metadata);
    Ok(())
}

fn print_metadata(m: &Metadata) {
    let size = |b: &Option<Vec<u8>>| b.as_ref().map(|b| format!("{} bytes", b.len()));
    let mut fields: Vec<(&str, String)> = Vec::new();
    if let Some(s) = size(&m.exif) {
        fields.push(("exif", s));
    }
    if let Some(s) = size(&m.icc) {
        fields.push(("icc", s));
    }
    if let Some(s) = size(&m.xmp) {
        fields.push(("xmp", s));
    }
    if let Some(o) = m.orientation {
        fields.push(("orientation", format!("{o:?}")));
    }
    if let Some(c) = &m.cicp {
        fields.push(("cicp", format!("{c:?}")));
    }
    if let Some(s) = &m.software {
        fields.push(("software", s.clone()));
    }
    if let Some(s) = &m.created {
        fields.push(("created", s.clone()));
    }
    for c in &m.comments {
        fields.push(("comment", c.clone()));
    }
    for (name, value) in fields {
        println!("  {:<10} {value}", format!("{name}:"));
    }
}

pub fn formats() {
    println!(
        "{:<12} {:<13} {:<4} {:<24} encoders",
        "format", "group", "on", "extensions"
    );
    for &format in Format::ALL {
        let encoders: Vec<String> = Encoder::all()
            .iter()
            .filter(|e| e.format() == format)
            .map(|e| e.name())
            .collect();
        println!(
            "{:<12} {:<13} {:<4} {:<24} {}",
            format!("{format:?}"),
            format!("{:?}", format.group()),
            if format.is_enabled() { "yes" } else { "no" },
            format.extensions().join(","),
            encoders.join(" ")
        );
    }
}
