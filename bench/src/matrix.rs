//! Decodes every file of a manifest with every Rust decoder that can read it and prints one TSV line per
//! (file, decoder): `ok` (same pixels as imagia), `diff<N>` (largest 8-bit sample difference to imagia), `layout`
//! (other size or channel count), `ERR <message>` or `panic`. `scripts/format_matrix.py` turns it into `docs/results/FORMATS_MATRIX.md`.

use std::{
    fmt::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use crate::{
    error::{BenchError, Result},
    ref_decoders::{Decoder, Out, decoders},
};

fn compare(reference: &Out, other: &Out) -> String {
    if (reference.width, reference.height, reference.channels) != (other.width, other.height, other.channels)
        || reference.data.len() != other.data.len()
    {
        return format!("layout {}x{}x{}", other.width, other.height, other.channels);
    }
    let max = reference
        .data
        .iter()
        .zip(&other.data)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    if max == 0 { "ok".into() } else { format!("diff{max}") }
}

fn run(decoder: &Decoder, bytes: &[u8]) -> std::result::Result<Out, String> {
    match catch_unwind(AssertUnwindSafe(|| (decoder.decode)(bytes))) {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(e)) => Err(format!(
            "ERR {}",
            e.to_string()
                .replace(['\t', '\n'], " ")
                .chars()
                .take(80)
                .collect::<String>()
        )),
        Err(_) => Err("panic".into()),
    }
}

pub fn matrix(manifest: &Path, base: &Path) -> Result<String> {
    let decoders = decoders();
    let mut out = String::from("path\tdecoder\tresult\n");
    for (_, rel) in crate::corpus::read_manifest(manifest)? {
        let path = rel;
        let bytes = std::fs::read(&path).map_err(BenchError::file(&path))?;
        let name = path.strip_prefix(base).unwrap_or(&path).display().to_string();
        let reference = run(&decoders[0], &bytes);
        let folder = name.split('/').next().unwrap_or("");
        let applicable = |d: &&Decoder| {
            d.name == "imagia" || ((d.folders.is_empty() || d.folders.contains(&folder)) && (d.applies)(&bytes))
        };
        for d in decoders.iter().filter(applicable) {
            let result = match (&run(d, &bytes), &reference) {
                (Err(e), _) => e.clone(),
                (Ok(_), Err(_)) if d.name != "imagia" => "decoded (imagia failed)".into(),
                (Ok(_), _) if d.name == "imagia" => "ok".into(),
                (Ok(o), Ok(r)) => compare(r, o),
                (Ok(_), Err(_)) => unreachable!(),
            };
            let _ = writeln!(out, "{name}\t{}\t{result}", d.name);
        }
    }
    Ok(out)
}
