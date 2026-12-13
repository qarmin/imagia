// Lists of implementations only grow when the C references are compiled in.
#![cfg_attr(not(feature = "c-reference"), allow(unused_mut))]

mod alloc;
mod bench;
mod codecs;
mod corpus;
mod encode_suite;
mod error;
mod image;
mod jpeg_suite;
mod matrix;
mod ref_decoders;
mod report;
mod resize_suite;

#[global_allocator]
static ALLOC: alloc::Counting = alloc::Counting;

use std::{path::PathBuf, time::Duration};

use crate::error::{BenchError, Result, ensure};

struct Args {
    manifest: PathBuf,
    out: PathBuf,
    frames: usize,
    runs: usize,
    jobs: usize,
    only: Vec<String>,
    skip: Vec<String>,
    synthetic12: bool,
    time_decoders: bool,
    cross_decode: bool,
    limit: Option<usize>,
    max_seconds: f64,
    per_category: Option<usize>,
}

fn parse() -> Result<(String, Args)> {
    let mut it = std::env::args().skip(1);
    let command = it.next().unwrap_or_else(|| "help".into());
    let mut a = Args {
        manifest: PathBuf::from("corpus.tsv"),
        out: PathBuf::from("tmp/bench/latest"),
        frames: 2,
        runs: 3,
        jobs: 1,
        only: Vec::new(),
        skip: Vec::new(),
        synthetic12: false,
        time_decoders: true,
        cross_decode: true,
        limit: None,
        max_seconds: 10.0,
        per_category: None,
    };
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| BenchError::MissingValue { flag: flag.clone() });
        match flag.as_str() {
            "--manifest" => a.manifest = value()?.into(),
            "--out" => a.out = value()?.into(),
            "--frames" => a.frames = value()?.parse()?,
            "--runs" => a.runs = value()?.parse()?,
            "--jobs" => a.jobs = value()?.parse()?,
            "--only" => a.only.extend(value()?.split(',').map(str::to_owned)),
            "--skip" => a.skip.extend(value()?.split(',').map(str::to_owned)),
            "--limit" => a.limit = Some(value()?.parse()?),
            "--max-seconds" => a.max_seconds = value()?.parse()?,
            "--synthetic12" => a.synthetic12 = true,
            "--no-decode-timing" => a.time_decoders = false,
            "--per-category" => a.per_category = Some(value()?.parse()?),
            "--quick" => {
                a.runs = 1;
                a.cross_decode = false;
                a.frames = 1;
                a.per_category = Some(1);
                a.max_seconds = 3.0;
                a.skip
                    .extend([" r3 ", " cb32", "b32x32", " d2 ", "nomct", "noct"].map(str::to_owned));
            }
            other if !other.starts_with("--") => {}
            other => {
                return Err(BenchError::Unknown {
                    kind: "flag",
                    name: other.to_string(),
                });
            }
        }
    }
    Ok((command, a))
}

fn selected(name: &str, a: &Args) -> bool {
    (a.only.is_empty() || a.only.iter().any(|o| name.contains(o.as_str())))
        && !a.skip.iter().any(|s| name.contains(s.as_str()))
}

fn main() -> Result<()> {
    let (command, args) = parse()?;
    let mut encoders = codecs::all_encoders();
    let decoders = codecs::all_decoders();
    match command.as_str() {
        "matrix" => {
            let base = args
                .manifest
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_default();
            print!("{}", matrix::matrix(&args.manifest, &base)?);
        }
        "list" => {
            for e in &encoders {
                let l = e.library();
                println!(
                    "enc {:<36} {:<28} {:<26} {} {}",
                    e.name(),
                    e.format().to_string(),
                    e.transfer_syntax(),
                    l.lang,
                    l.name
                );
            }
            for d in &decoders {
                println!(
                    "dec {:<36} {:<28} {} {}",
                    d.name(),
                    d.format().to_string(),
                    d.library().lang,
                    d.library().name
                );
            }
        }
        "verify" => {
            // Every lossless JPEG frame of the manifest: imagia against jpeg-decoder, sample for sample.
            let (mut same, mut differ, mut skipped) = (0, 0, 0);
            for (_, path) in corpus::read_manifest(&args.manifest)? {
                let Ok(bytes) = corpus::load_jpeg(&path) else {
                    continue;
                };
                if imagia::Format::detect(&bytes) != Some(imagia::Format::JpegLossless) {
                    skipped += 1;
                    continue;
                }
                let ours = imagia::decode(&bytes).map(|i| i.samples_u16());
                let mut d = jpeg_decoder::Decoder::new(std::io::Cursor::new(&bytes));
                let theirs = d.decode().map(|p| {
                    let n = ours.as_ref().map_or(0, Vec::len);
                    if p.len() == n * 2 {
                        p.as_chunks::<2>()
                            .0
                            .iter()
                            .map(|&b| u16::from_ne_bytes(b))
                            .collect::<Vec<u16>>()
                    } else {
                        p.into_iter().map(u16::from).collect()
                    }
                });
                match (ours, theirs) {
                    (Ok(a), Ok(b)) if a == b => same += 1,
                    (a, b) => {
                        differ += 1;
                        eprintln!(
                            "DIFFER {}: ours {:?} theirs {:?}",
                            path.display(),
                            a.map(|v| v.len()),
                            b.map(|v| v.len())
                        );
                    }
                }
            }
            println!(
                "lossless JPEG frames: {same} identical to jpeg-decoder, {differ} different, {skipped} other formats skipped"
            );
            // Every encapsulated DICOM file: imagia's dicom-rs adapter against dicom-pixeldata, frame 0.
            let (mut same, mut differ, mut other) = (0, 0, 0);
            let mut lossy_diffs: Vec<(u8, f64)> = Vec::new();
            for (_, path) in corpus::read_manifest(&args.manifest)? {
                if path.extension().is_none_or(|e| e != "dcm") {
                    continue;
                }
                let Ok(obj) = dicom_object::open_file(&path) else {
                    continue;
                };
                let Some(adapter) = imagia::dicom_rs::Adapter::for_uid(obj.meta().transfer_syntax()) else {
                    other += 1;
                    continue;
                };
                let mut ours = Vec::new();
                use dicom_encoding::adapters::PixelDataReader as _;
                let ours_ok = adapter.decode_frame(&obj, 0, &mut ours);
                use dicom_pixeldata::PixelDecoder as _;
                let theirs = obj.decode_pixel_data_frame(0).map(|d| d.data().to_vec());
                let lossy = !imagia::dicom::TransferSyntax::from_uid(obj.meta().transfer_syntax())
                    .is_some_and(|ts| ts.is_lossless());
                match (ours_ok, theirs) {
                    (Ok(()), Ok(t)) if t == ours => same += 1,
                    (Ok(()), Ok(t)) if lossy && t.len() == ours.len() => {
                        let max = t.iter().zip(&ours).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
                        let mean = t
                            .iter()
                            .zip(&ours)
                            .map(|(&a, &b)| f64::from(a.abs_diff(b)))
                            .sum::<f64>()
                            / t.len() as f64;
                        lossy_diffs.push((max, mean));
                    }
                    (a, b) => {
                        differ += 1;
                        eprintln!(
                            "DIFFER {} ({}): ours {:?} theirs {:?}",
                            path.display(),
                            obj.meta().transfer_syntax(),
                            a.map(|_| ours.len()).map_err(|e| e.to_string()),
                            b.map(|v| v.len()).map_err(|e| e.to_string())
                        );
                    }
                }
            }
            println!(
                "DICOM frames through the dicom-rs adapter: {same} identical to dicom-pixeldata, {differ} different, {other} native"
            );
            if !lossy_diffs.is_empty() {
                let max = lossy_diffs.iter().map(|d| d.0).max().unwrap_or(0);
                let mean = lossy_diffs.iter().map(|d| d.1).sum::<f64>() / lossy_diffs.len() as f64;
                println!(
                    "lossy frames ({}): IDCT/upsampling differences to dicom-pixeldata (jpeg-decoder), max {max}, mean {mean:.3} per sample",
                    lossy_diffs.len()
                );
            }
        }
        "make-corpus" => {
            // Sources (`category<TAB>path`, absolute) to `--out`: JPEG frames only, metadata stripped,
            // `--frames N` evenly spaced frames per multi-frame file, plus `manifest.tsv` with relative paths.
            std::fs::create_dir_all(&args.out)?;
            let mut manifest = String::from(
                "# built by `imagia-bench make-corpus`; JPEG frames without APPn/COM segments, no DICOM headers\n",
            );
            let mut counters: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let frames = corpus::jpeg_frames(&path)?;
                let picks: Vec<usize> = if frames.len() <= args.frames {
                    (0..frames.len()).collect()
                } else {
                    (0..args.frames)
                        .map(|k| k * frames.len() / args.frames + frames.len() / (2 * args.frames))
                        .collect()
                };
                let dir = args.out.join(&category);
                std::fs::create_dir_all(&dir)?;
                for i in picks {
                    let jpeg = corpus::strip_jpeg_metadata(&frames[i]);
                    ensure!(
                        imagia::decode(&jpeg).is_ok(),
                        "{} frame {i} does not decode",
                        path.display()
                    );
                    let n = counters.entry(category.clone()).or_default();
                    *n += 1;
                    let name = format!("{:02}.jpg", *n);
                    std::fs::write(dir.join(&name), jpeg)?;
                    manifest.push_str(&format!("{category}\t{category}/{name}\n"));
                }
            }
            std::fs::write(args.out.join("manifest.tsv"), manifest)?;
            println!("written {}", args.out.display());
        }
        "seeds" => {
            // Small images in every format, as fuzzing seeds (`fuzz/corpus/decode`).
            use imagia::{ColorType, Encode, Image};
            std::fs::create_dir_all(&args.out)?;
            let mut n = 0;
            for (w, h, bits, color) in [
                (16_u32, 9_u32, 8_u8, ColorType::Gray),
                (13, 17, 8, ColorType::Rgb),
                (12, 12, 12, ColorType::Gray),
                (9, 7, 16, ColorType::Rgb),
                (33, 2, 8, ColorType::Rgba),
            ] {
                let max = imagia::max_value(bits);
                let samples = (0..w * h * color.channels() as u32)
                    .map(|i| ((i * 2654435761) >> 7) as u16 & max)
                    .collect();
                let image = Image::from_samples(w, h, bits, color, samples)?;
                let encodings = [
                    Encode::JPEG_DEFAULT,
                    Encode::JPEG_LOSSLESS_SV1,
                    Encode::JpegLossless { predictor: 6 },
                    Encode::JpegLs,
                    Encode::Png,
                    Encode::Tiff,
                    Encode::Webp,
                    Encode::JPEG2000_DEFAULT,
                    Encode::HTJ2K_DEFAULT,
                    Encode::Jxl,
                ];
                for how in encodings {
                    if let Ok(bytes) = image.encode(how) {
                        // The fuzz target reads a selector byte first (scale and forced format).
                        let mut seed = vec![0_u8];
                        seed.extend_from_slice(&bytes);
                        std::fs::write(args.out.join(format!("{n:03}_{:?}", how.format())), seed)?;
                        n += 1;
                    }
                }
            }
            println!("{n} seeds in {}", args.out.display());
        }
        #[cfg(feature = "c-reference")]
        "dec-identity" => {
            let mut sources = Vec::new();
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let t = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *t >= max) {
                    continue;
                }
                *t += 1;
                let Ok(mut s) = corpus::load(&category, &path, 1) else {
                    continue;
                };
                let original = corpus::load_jpeg(&path)
                    .ok()
                    .filter(|b| imagia::Format::detect(b) == Some(imagia::Format::Jpeg));
                let sample = s.remove(0);
                sources.push((sample.id.clone(), sample.image.to_imagia(), original));
            }
            let mut inputs = jpeg_suite::inputs(&sources)?;
            inputs.extend(jpeg_suite::identity_extra_inputs(&inputs)?);
            print!("{}", jpeg_suite::decoder_identity(&inputs)?);
        }
        #[cfg(feature = "c-reference")]
        "progressive" => {
            // `progressive <in.jpg> <out.jpg> [quality] [sequential]`: libjpeg-turbo's progressive re-encode, for `prof`.
            let pos: Vec<String> = std::env::args().skip(2).filter(|a| !a.starts_with("--")).collect();
            let [input, output, rest @ ..] = pos.as_slice() else {
                return Err(BenchError::Usage(
                    "progressive <in.jpg> <out.jpg> [quality] [sequential]",
                ));
            };
            let q: i32 = rest.first().map_or(Ok(90), |s| s.parse())?;
            let progressive = rest.get(1).is_none_or(|s| s != "sequential");
            std::fs::write(output, jpeg_suite::reencode(&std::fs::read(input)?, q, progressive)?)?;
        }
        #[cfg(feature = "c-reference")]
        "enc-identity" => {
            let mut sources = Vec::new();
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let t = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *t >= max) {
                    continue;
                }
                *t += 1;
                for s in corpus::load(&category, &path, 1)? {
                    sources.push((s.id.clone(), s.image.to_imagia()));
                }
            }
            print!("{}", jpeg_suite::encoder_identity(&sources)?);
        }
        "prof" => {
            // `prof <op> <file> [iterations]`: one operation in a loop, for `perf record`. Ops: decode, half,
            // quarter, eighth, encode, thumb; `turbo-*` runs libjpeg-turbo's equivalent (c-reference builds).
            let pos: Vec<String> = std::env::args().skip(2).filter(|a| !a.starts_with("--")).collect();
            let [op, file, rest @ ..] = pos.as_slice() else {
                return Err(BenchError::Usage("prof <op> <file> [iterations]"));
            };
            let n: usize = rest.first().map_or(Ok(20), |s| s.parse())?;
            let bytes = std::fs::read(file)?;
            let decoded = imagia::decode(&bytes)?;
            let half = imagia::decode_scaled(&bytes, imagia::Scale::Half)?;
            #[cfg(feature = "c-reference")]
            let (pix_full, pix_half) = (
                jpeg_suite::Pixels::from_imagia(&decoded)?,
                jpeg_suite::Pixels::from_imagia(&half)?,
            );
            let start = std::time::Instant::now();
            let mut sink = 0_usize;
            for _ in 0..n {
                sink += match op.as_str() {
                    "decode" => imagia::decode(&bytes)?.pixel_count(),
                    "half" => imagia::decode_scaled(&bytes, imagia::Scale::Half)?.pixel_count(),
                    "quarter" => imagia::decode_scaled(&bytes, imagia::Scale::Quarter)?.pixel_count(),
                    "eighth" => imagia::decode_scaled(&bytes, imagia::Scale::Eighth)?.pixel_count(),
                    "encode" => decoded.to_jpeg(90)?.len(),
                    "thumb" => imagia::thumbnail(&bytes, 512, 90)?.len(),
                    "encode-half" => half.to_jpeg(90)?.len(),
                    #[cfg(feature = "c-reference")]
                    op if op.starts_with("turbo-") => jpeg_suite::turbo_op(
                        &op[6..],
                        &bytes,
                        if op.ends_with("-half") { &pix_half } else { &pix_full },
                    )?,
                    other => {
                        return Err(BenchError::Unknown {
                            kind: "op",
                            name: other.to_string(),
                        });
                    }
                };
            }
            let ms = start.elapsed().as_secs_f64() * 1e3 / n as f64;
            println!("{op} {file}: {ms:.2} ms per run ({sink})");
        }
        "probe" => {
            // Any files: detected format, decoded size, time; files without a signature are tried as camera raw.
            for path in std::env::args().skip(2).filter(|a| !a.starts_with("--")) {
                let bytes = std::fs::read(&path)?;
                let format = imagia::Format::detect(&bytes).unwrap_or(imagia::Format::Raw);
                let start = std::time::Instant::now();
                let result = imagia::Decode::new(&bytes)
                    .format(format)
                    .limits(imagia::Limits::none())
                    .run();
                let ms = start.elapsed().as_secs_f64() * 1e3;
                match result {
                    Ok(i) => println!(
                        "{path}: {format:?} {}x{} {}-bit {:?}, {ms:.1} ms",
                        i.width(),
                        i.height(),
                        i.bits(),
                        i.color()
                    ),
                    Err(e) => println!("{path}: {format:?} error: {e}"),
                }
            }
        }
        "compare" => {
            let files: Vec<String> = std::env::args().skip(2).filter(|a| !a.starts_with("--")).collect();
            let [a, b] = files.as_slice() else {
                return Err(BenchError::Usage("compare <before.json> <after.json>"));
            };
            print!("{}", compare(a, b)?);
        }
        "jpeg" => {
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            let mut sources = Vec::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let n = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *n >= max) {
                    continue;
                }
                *n += 1;
                let sample = match corpus::load(&category, &path, 1) {
                    Ok(mut s) if !s.is_empty() => s.remove(0),
                    Ok(_) => continue,
                    Err(e) => {
                        eprintln!("skip {}: {e:#}", path.display());
                        continue;
                    }
                };
                let original = corpus::load_jpeg(&path)
                    .ok()
                    .filter(|b| imagia::Format::detect(b) == Some(imagia::Format::Jpeg));
                sources.push((sample.id.clone(), sample.image.to_imagia(), original));
            }
            #[allow(unused_mut)]
            let mut inputs = jpeg_suite::inputs(&sources)?;
            #[cfg(feature = "c-reference")]
            inputs.extend(jpeg_suite::turbo_progressive_variants(&inputs)?);
            eprintln!("{} JPEG inputs", inputs.len());
            let rows = jpeg_suite::bench(&inputs, args.runs, args.max_seconds)?;
            std::fs::create_dir_all(&args.out)?;
            let header = format!(
                "# JPEG: dekodowanie (także skalowane w DCT), kodowanie, miniatury\n\nPolecenie: `{}`. Jeden obraz naraz, jeden wątek, najlepszy z {} powtórzeń, limit {} s na operację, CPU: {}. PSNR (cały obraz) i SSIMULACRA2 (środkowy wycinek 768x768) względem pełnego dekodowania jpeg-decoder (dla mniejszych wyników zmniejszonego Lanczos3); dla kodowania względem wejścia. Pamięć: szczyt sterty w trakcie operacji (biblioteki C alokują poza nią: n/d).\n",
                std::env::args().collect::<Vec<_>>().join(" "),
                args.runs,
                args.max_seconds,
                cpu_name()
            );
            std::fs::write(args.out.join("jpeg.md"), jpeg_suite::markdown(&rows, &header))?;
            std::fs::write(args.out.join("jpeg.json"), serde_json::to_string_pretty(&rows)?)?;
            eprintln!("written {}", args.out.display());
        }
        "resize" => {
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            let mut sources = Vec::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let n = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *n >= max) {
                    continue;
                }
                *n += 1;
                match corpus::load(&category, &path, 1) {
                    Ok(mut s) if !s.is_empty() => {
                        let sample = s.remove(0);
                        sources.push((sample.id.clone(), sample.image.to_imagia()));
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("skip {}: {e:#}", path.display()),
                }
            }
            let table = resize_suite::bench(&sources, args.runs)?;
            std::fs::create_dir_all(&args.out)?;
            let header = format!(
                "# Resize: imagia, fast_image_resize, pic-scale-safe (Lanczos3, 8 bit)\n\nCommand: `{}`. One thread, best of {} runs, CPU: {}.\n\n",
                std::env::args().collect::<Vec<_>>().join(" "),
                args.runs,
                cpu_name()
            );
            std::fs::write(args.out.join("resize.md"), format!("{header}{table}"))?;
            eprintln!("written {}", args.out.display());
        }
        "encoders" => {
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            let mut sources = Vec::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let n = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *n >= max) {
                    continue;
                }
                *n += 1;
                match corpus::load(&category, &path, 1) {
                    Ok(mut s) if !s.is_empty() => {
                        let sample = s.remove(0);
                        sources.push((sample.id.clone(), sample.image.to_imagia()));
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("skip {}: {e:#}", path.display()),
                }
            }
            let table = encode_suite::bench(&sources, args.runs)?;
            std::fs::create_dir_all(&args.out)?;
            let header = format!(
                "# Lossless encoders: imagia against the Rust alternatives (8 bit)\n\nCommand: `{}`. One thread, bit-exactness checked by decoding with imagia, best of {} runs, CPU: {}.\n\n",
                std::env::args().collect::<Vec<_>>().join(" "),
                args.runs,
                cpu_name()
            );
            std::fs::write(args.out.join("encoders.md"), format!("{header}{table}"))?;
            eprintln!("written {}", args.out.display());
        }
        "dump" => {
            encoders.retain(|e| selected(&e.name(), &args));
            std::fs::create_dir_all(&args.out)?;
            let mut n = 0;
            let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let t = taken.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|max| *t >= max) {
                    continue;
                }
                *t += 1;
                for sample in corpus::load(&category, &path, args.frames)? {
                    if args.limit.is_some_and(|l| n >= l) {
                        return Ok(());
                    }
                    let s = sample.image.shape;
                    let base = format!("{n:03}_{}x{}_{}b_{}c", s.width, s.height, s.bits, s.components());
                    std::fs::write(args.out.join(format!("{base}.native")), sample.image.native_bytes())?;
                    for e in encoders.iter().filter(|e| e.supports(s)) {
                        let stream = e.encode(&sample.image)?;
                        std::fs::write(
                            args.out.join(format!("{base}__{}.bin", e.name().replace(' ', "_"))),
                            stream,
                        )?;
                    }
                    n += 1;
                }
            }
        }
        "bench" => {
            encoders.retain(|e| selected(&e.name(), &args));
            let mut samples = Vec::new();
            let mut per_category: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (category, path) in corpus::read_manifest(&args.manifest)? {
                let taken = per_category.entry(category.clone()).or_default();
                if args.per_category.is_some_and(|n| *taken >= n) {
                    continue;
                }
                *taken += 1;
                match corpus::load(&category, &path, args.frames) {
                    Ok(s) => samples.extend(s),
                    Err(e) => eprintln!("skip {}: {e:#}", path.display()),
                }
            }
            if args.synthetic12 {
                let extra: Vec<_> = samples.iter().filter_map(corpus::synthetic_12bit).collect();
                samples.extend(extra);
            }
            if let Some(limit) = args.limit {
                samples.truncate(limit);
            }
            eprintln!(
                "{} images, {} encoders, {} decoders",
                samples.len(),
                encoders.len(),
                decoders.len()
            );
            let settings = bench::Settings {
                runs: args.runs,
                budget: Duration::from_secs(3),
                jobs: args.jobs,
                time_decoders: args.time_decoders,
                cross_decode: args.cross_decode,
                max_seconds: args.max_seconds,
            };
            std::fs::create_dir_all(&args.out)?;
            let header = format!(
                "# Benchmark bezstratnych kodeków DICOM\n\nPolecenie: `{}`. Powtórzeń: {} (najlepszy czas), równoległych zadań: {}, limit na jedną operację: {} s, weryfikacja: {}, CPU: {}.\n",
                std::env::args().collect::<Vec<_>>().join(" "),
                args.runs,
                args.jobs,
                args.max_seconds,
                if args.cross_decode {
                    "każdy dekoder formatu"
                } else {
                    "tylko dekoder referencyjny formatu (tryb --quick)"
                },
                cpu_name()
            );
            let write = |encoded: &[bench::EncodeResult], decoded: &[bench::DecodeResult]| -> Result<()> {
                let run = report::Run {
                    samples: &samples,
                    encoders: &encoders,
                    decoders: &decoders,
                    encoded,
                    decoded,
                };
                report::write_csv(&run, &args.out)?;
                std::fs::write(args.out.join("report.md"), report::markdown(&run, &header))?;
                Ok(())
            };
            let (encoded, decoded) = if args.jobs == 1 {
                bench::run_sequential(&samples, &encoders, &decoders, &settings, |e, d| {
                    if let Err(err) = write(e, d) {
                        eprintln!("partial report: {err:#}");
                    }
                })
            } else {
                bench::run(&samples, &encoders, &decoders, &settings)
            };
            write(&encoded, &decoded)?;
            eprintln!("written {}", args.out.display());
        }
        _ => {
            eprintln!(
                "imagia-bench list | encoders [--manifest] [--runs] [--out] [--per-category N] | resize [--manifest] [--runs] [--out] [--per-category N] | compare <before.json> <after.json> | jpeg [--manifest] [--runs] [--out] [--per-category N] | bench [--manifest corpus.tsv] [--out DIR] [--frames N] [--runs N] [--jobs N] [--only a,b] [--skip a,b] [--limit N] [--synthetic12] [--no-decode-timing] [--max-seconds S (default 10)] [--per-category N] [--quick: 1 file and 1 frame per category, runs 1, --max-seconds 3, no J2K/HTJ2K option variants, only the reference decoder of each format]"
            );
        }
    }
    Ok(())
}

/// Per key (operation + implementation): summed time over the samples both runs have, and its change.
fn compare(before: &str, after: &str) -> Result<String> {
    use std::{collections::BTreeMap, fmt::Write as _};
    /// (key, sample) -> (ms, bytes)
    type Runs = BTreeMap<(String, String), (f64, Option<f64>)>;
    fn load(path: &str) -> Result<Runs> {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).map_err(BenchError::file(path))?)?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let key = match r.get("key").and_then(|k| k.as_str()) {
                    Some(k) => k.to_owned(),
                    None => format!("{} {}", r.get("op")?.as_str()?, r.get("implementation")?.as_str()?),
                };
                let sample = r.get("sample").or_else(|| r.get("input"))?.as_str()?.to_owned();
                let ms = r.get("ms")?.as_f64()?;
                let bytes = r.get("bytes").and_then(serde_json::Value::as_f64);
                Some(((key, sample), (ms, bytes)))
            })
            .collect())
    }
    let (a, b) = (load(before)?, load(after)?);
    let mut totals: BTreeMap<String, (f64, f64, f64, f64, usize)> = BTreeMap::new();
    for ((key, sample), (ms_a, bytes_a)) in &a {
        if let Some((ms_b, bytes_b)) = b.get(&(key.clone(), sample.clone())) {
            let t = totals.entry(key.clone()).or_default();
            t.0 += ms_a;
            t.1 += ms_b;
            t.2 += bytes_a.unwrap_or(0.0);
            t.3 += bytes_b.unwrap_or(0.0);
            t.4 += 1;
        }
    }
    let mut rows: Vec<_> = totals.into_iter().collect();
    rows.sort_by(|x, y| ((y.1.1 / y.1.0) - 1.0).abs().total_cmp(&((x.1.1 / x.1.0) - 1.0).abs()));
    let mut out = "| klucz | próbek | przed ms | po ms | zmiana czasu | zmiana rozmiaru |\n|---|---|---|---|---|---|\n"
        .to_string();
    for (key, (ta, tb, ba, bb, n)) in rows {
        let size = if ba > 0.0 {
            format!("{:+.2}%", (bb / ba - 1.0) * 100.0)
        } else {
            "-".into()
        };
        let _ = writeln!(
            out,
            "| {key} | {n} | {ta:.1} | {tb:.1} | {:+.1}% | {size} |",
            (tb / ta - 1.0) * 100.0
        );
    }
    Ok(out)
}

fn cpu_name() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_owned())
        })
        .unwrap_or_default()
}
