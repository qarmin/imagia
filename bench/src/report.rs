use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;

use crate::bench::{DecodeResult, EncodeResult, Outcome, TOO_SLOW};
use crate::codecs::{Decoder, Encoder, Format};
use crate::corpus::Sample;

pub struct Run<'a> {
    pub samples: &'a [Sample],
    pub encoders: &'a [Box<dyn Encoder>],
    pub decoders: &'a [Box<dyn Decoder>],
    pub encoded: &'a [EncodeResult],
    pub decoded: &'a [DecodeResult],
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

pub fn write_csv(run: &Run<'_>, dir: &Path) -> Result<()> {
    let mut e = String::from(
        "sample,category,width,height,bits,components,native_bytes,encoder,format,transfer_syntax,library,lang,size,ratio,encode_ms,encode_peak_bytes,error\n",
    );
    for r in run.encoded {
        let s = &run.samples[r.sample];
        let enc = &run.encoders[r.encoder];
        let lib = enc.library();
        let sh = s.image.shape;
        let native = sh.native_bytes();
        let (size, ratio, ms, peak, err) = match &r.outcome {
            Ok(o) => (
                o.size.to_string(),
                format!("{:.4}", native as f64 / o.size as f64),
                format!("{:.3}", o.seconds * 1e3),
                o.peak_bytes.to_string(),
                String::new(),
            ),
            Err(m) => (String::new(), String::new(), String::new(), String::new(), m.clone()),
        };
        let fields = [
            s.id.clone(),
            s.category.clone(),
            sh.width.to_string(),
            sh.height.to_string(),
            sh.bits.to_string(),
            sh.components().to_string(),
            native.to_string(),
            enc.name(),
            enc.format().to_string(),
            enc.transfer_syntax().to_owned(),
            lib.name.to_owned(),
            lib.lang.to_string(),
            size,
            ratio,
            ms,
            peak,
            err,
        ];
        e.push_str(&fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        e.push('\n');
    }
    std::fs::write(dir.join("encode.csv"), e)?;

    let mut d = String::from(
        "sample,category,encoder,decoder,decoder_library,decoder_lang,outcome,detail,decode_ms,decode_peak_bytes\n",
    );
    for r in run.decoded {
        let s = &run.samples[r.sample];
        let dec = &run.decoders[r.decoder];
        let (outcome, detail) = match &r.outcome {
            Outcome::Ok => ("ok", String::new()),
            Outcome::Mismatch(m) => ("MISMATCH", m.clone()),
            Outcome::Error(m) if m.starts_with(TOO_SLOW) => ("too_slow", m.clone()),
            Outcome::Error(m) => ("error", m.clone()),
        };
        let fields = [
            s.id.clone(),
            s.category.clone(),
            run.encoders[r.encoder].name(),
            dec.name(),
            dec.library().name.to_owned(),
            dec.library().lang.to_string(),
            outcome.to_owned(),
            detail,
            r.seconds.map(|t| format!("{:.3}", t * 1e3)).unwrap_or_default(),
            r.peak_bytes.map(|p| p.to_string()).unwrap_or_default(),
        ];
        d.push_str(&fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        d.push('\n');
    }
    std::fs::write(dir.join("decode.csv"), d)?;
    let json: Vec<JsonRow> = run
        .encoded
        .iter()
        .filter_map(|r| {
            let o = r.outcome.as_ref().ok()?;
            Some(JsonRow {
                key: format!("encode {}", run.encoders[r.encoder].name()),
                sample: run.samples[r.sample].id.clone(),
                ms: o.seconds * 1e3,
                bytes: Some(o.size),
                peak_bytes: Some(o.peak_bytes),
            })
        })
        .chain(run.decoded.iter().filter_map(|r| {
            Some(JsonRow {
                key: format!(
                    "decode {} <- {}",
                    run.decoders[r.decoder].name(),
                    run.encoders[r.encoder].name()
                ),
                sample: run.samples[r.sample].id.clone(),
                ms: r.seconds? * 1e3,
                bytes: None,
                peak_bytes: r.peak_bytes,
            })
        }))
        .collect();
    std::fs::write(
        dir.join("lossless.json"),
        serde_json::to_string_pretty(&json).map_err(|e| anyhow::anyhow!(e))?,
    )?;
    Ok(())
}

/// Common shape of every suite's JSON, for `compare`.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct JsonRow {
    pub key: String,
    pub sample: String,
    pub ms: f64,
    pub bytes: Option<usize>,
    pub peak_bytes: Option<usize>,
}

#[derive(Default)]
struct Agg {
    native: u64,
    compressed: u64,
    pixels: u64,
    seconds: f64,
    images: usize,
    errors: usize,
    too_slow: usize,
    peak: usize,
}

#[derive(Default)]
struct DecAgg {
    pixels: u64,
    seconds: f64,
    ok: usize,
    mismatch: usize,
    error: usize,
    too_slow: usize,
}

fn mps(pixels: u64, seconds: f64) -> String {
    if seconds > 0.0 {
        format!("{:.1}", pixels as f64 / seconds / 1e6)
    } else {
        "-".into()
    }
}

pub fn markdown(run: &Run<'_>, header: &str) -> String {
    let mut out = String::new();
    out.push_str(header);

    let _ = writeln!(out, "\n## Implementacje\n");
    let _ = writeln!(
        out,
        "| koder | format | transfer syntax | biblioteka | wersja | język | `forbid(unsafe)` |\n|---|---|---|---|---|---|---|"
    );
    for e in run.encoders {
        let l = e.library();
        let _ = writeln!(
            out,
            "| `{}` | {} | `{}` | {} | {} | {} | {} |",
            e.name(),
            e.format(),
            e.transfer_syntax(),
            l.name,
            l.version,
            l.lang,
            if l.safe { "tak" } else { "nie" }
        );
    }
    let _ = writeln!(
        out,
        "\n| dekoder | format | biblioteka | wersja | język | `forbid(unsafe)` |\n|---|---|---|---|---|---|"
    );
    for d in run.decoders {
        let l = d.library();
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} |",
            d.name(),
            d.format(),
            l.name,
            l.version,
            l.lang,
            if l.safe { "tak" } else { "nie" }
        );
    }

    let categories: BTreeSet<&str> = run.samples.iter().map(|s| s.category.as_str()).collect();
    let _ = writeln!(
        out,
        "\n## Korpus\n\n| kategoria | obrazów (klatek) | wymiary | bity | kanały | MB natywnie |\n|---|---|---|---|---|---|"
    );
    for cat in &categories {
        let ss: Vec<&Sample> = run.samples.iter().filter(|s| s.category == *cat).collect();
        let dims: BTreeSet<String> = ss
            .iter()
            .map(|s| format!("{}x{}", s.image.shape.width, s.image.shape.height))
            .collect();
        let bits: BTreeSet<u8> = ss.iter().map(|s| s.image.shape.bits).collect();
        let comps: BTreeSet<usize> = ss.iter().map(|s| s.image.shape.components()).collect();
        let bytes: usize = ss.iter().map(|s| s.image.shape.native_bytes()).sum();
        let _ = writeln!(
            out,
            "| {cat} | {} | {} | {:?} | {:?} | {:.1} |",
            ss.len(),
            dims.into_iter().collect::<Vec<_>>().join(", "),
            bits,
            comps,
            bytes as f64 / 1e6
        );
    }

    for cat in &categories {
        let _ = writeln!(out, "\n## {cat}\n");
        let _ = writeln!(
            out,
            "Współczynnik = suma bajtów natywnych / suma bajtów skompresowanych. MP/s = megapiksele na sekundę, jeden wątek, najlepszy z powtórzeń.\n"
        );
        let _ = writeln!(
            out,
            "| koder | język | współczynnik | kodowanie MP/s | szczyt pamięci kodowania MB | dekodowanie MP/s (dekoder) | weryfikacja |\n|---|---|---|---|---|---|---|"
        );
        let mut aggs: BTreeMap<usize, Agg> = BTreeMap::new();
        for r in run.encoded.iter().filter(|r| run.samples[r.sample].category == *cat) {
            let a = aggs.entry(r.encoder).or_default();
            let sh = run.samples[r.sample].image.shape;
            match &r.outcome {
                Ok(o) => {
                    a.native += sh.native_bytes() as u64;
                    a.compressed += o.size as u64;
                    a.pixels += sh.pixels() as u64;
                    a.seconds += o.seconds;
                    a.images += 1;
                    a.peak = a.peak.max(o.peak_bytes);
                }
                Err(m) if m.starts_with(TOO_SLOW) => a.too_slow += 1,
                Err(_) => a.errors += 1,
            }
        }
        let mut decs: BTreeMap<(usize, usize), DecAgg> = BTreeMap::new();
        for r in run.decoded.iter().filter(|r| run.samples[r.sample].category == *cat) {
            let a = decs.entry((r.encoder, r.decoder)).or_default();
            match &r.outcome {
                Outcome::Ok => a.ok += 1,
                Outcome::Mismatch(_) => a.mismatch += 1,
                Outcome::Error(m) if m.starts_with(TOO_SLOW) => a.too_slow += 1,
                Outcome::Error(_) => a.error += 1,
            }
            if let (Outcome::Ok, Some(t)) = (&r.outcome, r.seconds) {
                a.pixels += run.samples[r.sample].image.shape.pixels() as u64;
                a.seconds += t;
            }
        }
        let mut rows: Vec<(f64, String)> = Vec::new();
        for (ei, a) in &aggs {
            let enc = &run.encoders[*ei];
            let ratio = if a.compressed > 0 {
                a.native as f64 / a.compressed as f64
            } else {
                0.0
            };
            let dec_cells: Vec<String> = decs
                .iter()
                .filter(|((e, _), _)| e == ei)
                .map(|((_, d), da)| format!("{} ({})", mps(da.pixels, da.seconds), run.decoders[*d].name()))
                .collect();
            let (ok, bad, err): (usize, usize, usize) = decs
                .iter()
                .filter(|((e, _), _)| e == ei)
                .fold((0, 0, 0), |acc, (_, da)| {
                    (acc.0 + da.ok, acc.1 + da.mismatch, acc.2 + da.error)
                });
            let mut verify = format!("{ok} ok");
            if bad > 0 {
                let _ = write!(verify, ", **{bad} NIEZGODNYCH**");
            }
            if err > 0 {
                let _ = write!(verify, ", {err} błędów dekodera");
            }
            let slow_dec: usize = decs
                .iter()
                .filter(|((e, _), _)| e == ei)
                .map(|(_, da)| da.too_slow)
                .sum();
            if slow_dec > 0 {
                let _ = write!(verify, ", dekoder za wolny: {slow_dec}");
            }
            if a.too_slow > 0 {
                let _ = write!(
                    verify,
                    ", **za wolny na {}/{} obrazach** (współczynnik tylko z mniejszych)",
                    a.too_slow,
                    a.too_slow + a.images
                );
            }
            if a.errors > 0 {
                let _ = write!(verify, ", **{} błędów kodera**", a.errors);
            }
            rows.push((
                ratio,
                format!(
                    "| `{}` | {} | {:.3} | {} | {} | {} | {} |",
                    enc.name(),
                    enc.library().lang,
                    ratio,
                    mps(a.pixels, a.seconds),
                    if enc.library().lang == crate::codecs::Lang::Rust {
                        format!("{:.1}", a.peak as f64 / 1e6)
                    } else {
                        "n/d".into()
                    },
                    dec_cells.join("<br>"),
                    verify
                ),
            ));
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, row) in rows {
            let _ = writeln!(out, "{row}");
        }
    }

    out.push_str(&too_slow(run));
    out.push_str(&verification(run));
    out.push_str(&identical(run));
    out
}

fn too_slow(run: &Run<'_>) -> String {
    let mut first: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut note = |name: String, si: usize| {
        let sh = run.samples[si].image.shape;
        let label = format!("{}x{} {}-bit {}c", sh.width, sh.height, sh.bits, sh.components());
        let slot = first.entry(name).or_insert((usize::MAX, String::new()));
        if sh.samples() < slot.0 {
            *slot = (sh.samples(), label);
        }
    };
    for r in run.encoded {
        if r.outcome.as_ref().is_err_and(|m| m.starts_with(TOO_SLOW)) {
            note(format!("koder `{}`", run.encoders[r.encoder].name()), r.sample);
        }
    }
    for r in run.decoded {
        if matches!(&r.outcome, Outcome::Error(m) if m.starts_with(TOO_SLOW)) {
            note(
                format!(
                    "dekoder `{}` (strumienie `{}`)",
                    run.decoders[r.decoder].name(),
                    run.encoders[r.encoder].name()
                ),
                r.sample,
            );
        }
    }
    if first.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n## Za wolne\n\nPrzekroczony limit czasu jednej operacji na jednym obrazie (przewidziany z mniejszych obrazów albo zmierzony); od tego rozmiaru wzwyż nie są uruchamiane.\n\n| co | za wolne od obrazu |\n|---|---|\n",
    );
    for (name, (_, label)) in first {
        let _ = writeln!(out, "| {name} | {label} |");
    }
    out
}

fn verification(run: &Run<'_>) -> String {
    let mut out = String::from(
        "\n## Weryfikacja krzyżowa\n\nKażdy strumień dekodowany każdym dekoderem swojego formatu i porównany próbka po próbce z oryginałem.\n\n",
    );
    let _ = writeln!(
        out,
        "| format | dekoder | ok | niezgodne | błąd dekodera | przykładowy błąd |\n|---|---|---|---|---|---|"
    );
    /// ok, mismatched, decoder errors, first error message
    type Tally = (usize, usize, usize, Option<String>);
    let mut agg: BTreeMap<(Format, usize), Tally> = BTreeMap::new();
    for r in run.decoded {
        let a = agg.entry((run.decoders[r.decoder].format(), r.decoder)).or_default();
        match &r.outcome {
            Outcome::Ok => a.0 += 1,
            Outcome::Mismatch(m) => {
                a.1 += 1;
                a.3.get_or_insert_with(|| format!("{}: {m}", run.encoders[r.encoder].name()));
            }
            Outcome::Error(m) if m.starts_with(TOO_SLOW) => {}
            Outcome::Error(m) => {
                a.2 += 1;
                a.3.get_or_insert_with(|| {
                    format!(
                        "{}: {}",
                        run.encoders[r.encoder].name(),
                        m.chars().take(120).collect::<String>()
                    )
                });
            }
        }
    }
    for ((format, d), (ok, bad, err, example)) in agg {
        let _ = writeln!(
            out,
            "| {format} | `{}` | {ok} | {bad} | {err} | {} |",
            run.decoders[d].name(),
            example.unwrap_or_default().replace('|', "/")
        );
    }
    let failures: Vec<&EncodeResult> = run
        .encoded
        .iter()
        .filter(|r| r.outcome.as_ref().is_err_and(|m| !m.starts_with(TOO_SLOW)))
        .collect();
    if !failures.is_empty() {
        let _ = writeln!(out, "\nBłędy koderów:\n");
        let mut seen = BTreeSet::new();
        for r in failures {
            let name = run.encoders[r.encoder].name();
            if seen.insert(name.clone()) {
                let _ = writeln!(
                    out,
                    "- `{name}` na `{}`: {}",
                    run.samples[r.sample].id,
                    r.outcome.as_ref().err().map(String::as_str).unwrap_or("")
                );
            }
        }
    }
    out
}

fn identical(run: &Run<'_>) -> String {
    let mut out = String::from(
        "\n## Identyczność bajtów między implementacjami\n\nPary koderów tego samego formatu, które na wszystkich wspólnych obrazach dały te same bajty oraz po normalizacji: dla JPEG lossless dane po nagłówku SOS (ten sam strumień entropijny niezależnie od segmentów APPn i identyfikatorów składowych), dla JPEG 2000 i HTJ2K codestream bez segmentów COM z nazwą kodera.\n\n| koder A | koder B | identyczne pliki | identyczne po normalizacji | wspólnych obrazów |\n|---|---|---|---|---|\n",
    );
    let mut by_sample: BTreeMap<usize, Vec<(usize, u64, Option<u64>)>> = BTreeMap::new();
    for r in run.encoded {
        if let Ok(o) = &r.outcome {
            by_sample
                .entry(r.sample)
                .or_default()
                .push((r.encoder, o.hash, o.normalized_hash));
        }
    }
    let mut pairs: BTreeMap<(String, String), (usize, usize, usize)> = BTreeMap::new();
    for list in by_sample.values() {
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                let (ea, eb) = (&run.encoders[a.0], &run.encoders[b.0]);
                if ea.format() != eb.format() || ea.library().name == eb.library().name {
                    continue;
                }
                let (na, nb) = (ea.name(), eb.name());
                let key = if na <= nb { (na, nb) } else { (nb, na) };
                let p = pairs.entry(key).or_default();
                p.2 += 1;
                if a.1 == b.1 {
                    p.0 += 1;
                }
                if a.2.is_some() && a.2 == b.2 {
                    p.1 += 1;
                }
            }
        }
    }
    for ((a, b), (same, same_scan, common)) in pairs {
        if same == 0 && same_scan == 0 {
            continue;
        }
        let _ = writeln!(out, "| `{a}` | `{b}` | {same} | {same_scan} | {common} |");
    }
    out
}
