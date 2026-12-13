//! One benchmark item in its own process, driven by `scripts/bench_run.py`; prints one JSON line.
//!
//! ```text
//! bench_item decode <impl> <file> [--threads N] [--warmup W] [--iters I] [--limit-ms L] [--ref <impl>]
//! bench_item encode <impl> <source file> [--fmt <name>] [--threads N] [--warmup W] [--iters I] [--limit-ms L]
//! bench_item check <ref impl> <file> <pnm>      external decoder output against an in-process decode
//! bench_item check-enc <source file> <encoded>  decode an external encoder's output with imagia
//! bench_item to-pnm <file> <out.pnm>            source picture for external encoders
//! ```

#[path = "../error.rs"]
#[expect(dead_code, unused_imports, unused_macros, reason = "shared with the other binaries")]
mod error;
#[path = "../ref_decoders.rs"]
mod ref_decoders;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Instant,
};

use imagia::{ColorType, Encode, Image};
use ref_decoders::Out;
use serde_json::{Value, json};

use crate::error::{BenchError, Result, bail};

struct Opts {
    threads: usize,
    warmup: usize,
    iters: usize,
    limit_ms: f64,
    reference: Option<String>,
    fmt: String,
}

fn parse_opts(args: &[String]) -> Result<Opts> {
    let mut o = Opts {
        threads: 1,
        warmup: 0,
        iters: 1,
        limit_ms: f64::MAX,
        reference: None,
        fmt: String::new(),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| BenchError::MissingValue { flag: flag.clone() });
        match flag.as_str() {
            "--threads" => o.threads = value()?.parse()?,
            "--warmup" => o.warmup = value()?.parse()?,
            "--iters" => o.iters = value()?.parse()?,
            "--limit-ms" => o.limit_ms = value()?.parse()?,
            "--ref" => o.reference = Some(value()?.clone()),
            "--fmt" => o.fmt = value()?.clone(),
            other => {
                return Err(BenchError::Unknown {
                    kind: "flag",
                    name: other.to_string(),
                });
            }
        }
    }
    Ok(o)
}

struct Timing {
    times_ms: Vec<f64>,
    limit_hit: bool,
}

/// Same policy as the orchestrator uses for external tools: stop as soon as the limit is spent.
fn measure(o: &Opts, mut f: impl FnMut() -> Result<()>) -> Result<Timing> {
    let start = Instant::now();
    let spent = || start.elapsed().as_secs_f64() * 1000.0;
    let mut times_ms = Vec::new();
    for _ in 0..o.warmup {
        let t = Instant::now();
        f()?;
        if spent() > o.limit_ms {
            times_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            return Ok(Timing {
                times_ms,
                limit_hit: true,
            });
        }
    }
    for i in 0..o.iters.max(1) {
        let t = Instant::now();
        f()?;
        times_ms.push(t.elapsed().as_secs_f64() * 1000.0);
        if spent() > o.limit_ms && i + 1 < o.iters {
            return Ok(Timing {
                times_ms,
                limit_hit: true,
            });
        }
    }
    Ok(Timing {
        times_ms,
        limit_hit: false,
    })
}

fn timing_json(t: &mut Timing, extra: Value) -> Value {
    t.times_ms.sort_by(f64::total_cmp);
    let mut v = json!({
        "status": if t.limit_hit { "limit_hit" } else { "ok" },
        "iterations": t.times_ms.len(),
        "median_ms": t.times_ms[t.times_ms.len() / 2],
        "min_ms": t.times_ms[0],
        "note": if t.limit_hit { format!("limit hit, {} iteration(s)", t.times_ms.len()) } else { String::new() },
    });
    if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        m.extend(e.clone());
    }
    v
}

fn norm_image(image: &Image) -> Out {
    let shift = image.bits().saturating_sub(8);
    let max = u32::from(image.max_value()).max(1);
    let data = if image.bits() < 8 {
        image
            .samples_u16()
            .iter()
            .map(|&v| (u32::from(v) * 255 / max) as u8)
            .collect()
    } else {
        image.samples_u16().iter().map(|&v| (v >> shift) as u8).collect()
    };
    Out {
        width: image.width() as usize,
        height: image.height() as usize,
        channels: image.channels(),
        data,
    }
}

fn find_matrix(name: &str) -> Result<ref_decoders::Decoder> {
    ref_decoders::decoders()
        .into_iter()
        .find(|d| d.name == name)
        .ok_or_else(|| BenchError::Invalid(format!("no in-process decoder {name}")))
}

fn matrix_name(id: &str) -> Result<&'static str> {
    Ok(match id {
        "zune-jpeg" => "zune-jpeg",
        "jpeg-decoder" => "jpeg-decoder",
        "image" => "image (png)",
        "png" => "png",
        "tiff" => "tiff",
        "image-webp" => "image-webp",
        "jxl-oxide" => "jxl-oxide",
        "codecsls" => "codecsls",
        "dcmnorm-jpegls" => "dcmnorm-jpegls",
        "openjp2" => "openjp2",
        "hayro-jpeg2000" => "hayro-jpeg2000",
        other => {
            return Err(BenchError::Unknown {
                kind: "in-process decoder",
                name: other.to_string(),
            });
        }
    })
}

fn jxl_oxide_render(bytes: &[u8], threads: usize) -> Result<usize> {
    let pool = if threads == 1 {
        jxl_oxide::JxlThreadPool::none()
    } else {
        jxl_oxide::JxlThreadPool::rayon(Some(threads))
    };
    let image = jxl_oxide::JxlImage::builder()
        .pool(pool)
        .read(std::io::Cursor::new(bytes))
        .map_err(|e| BenchError::decoder(&e))?;
    let render = image.render_frame(0).map_err(|e| BenchError::decoder(&e))?;
    Ok(render.image_all_channels().width())
}

/// The timed decode of an implementation, without conversions only needed for comparing.
fn decode_fn<'a>(id: &str, bytes: &'a [u8], threads: usize) -> Result<Box<dyn FnMut() -> Result<()> + 'a>> {
    Ok(match id {
        "imagia" => Box::new(move || {
            imagia::Decode::new(bytes)
                .threads(threads)
                .run()
                .map(drop)
                .map_err(Into::into)
        }),
        "jxl-oxide" => Box::new(move || jxl_oxide_render(bytes, threads).map(drop)),
        other => {
            let d = find_matrix(matrix_name(other)?)?;
            Box::new(move || (d.decode)(bytes).map(drop))
        }
    })
}

fn decode_norm(id: &str, bytes: &[u8], threads: usize) -> Result<Out> {
    match id {
        "imagia" => Ok(norm_image(&imagia::Decode::new(bytes).threads(threads).run()?)),
        other => (find_matrix(matrix_name(other)?)?.decode)(bytes),
    }
}

fn rgb(o: &Out) -> Vec<u8> {
    match o.channels {
        1 => o.data.iter().flat_map(|&g| [g, g, g]).collect(),
        2 => o
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0]])
            .collect(),
        3 => o.data.clone(),
        0 => Vec::new(),
        n => o.data.chunks_exact(n).flat_map(|p| [p[0], p[1], p[2]]).collect(),
    }
}

/// `exact`, `psnr <dB>` (8-bit, mismatch below 35 dB) or `size mismatch`; the bool is whether the item is fine.
fn compare(reference: &Out, other: &Out) -> (String, bool) {
    if (reference.width, reference.height) != (other.width, other.height) {
        return (
            format!(
                "size mismatch {}x{} vs {}x{}",
                other.width, other.height, reference.width, reference.height
            ),
            false,
        );
    }
    let (a, b) = if reference.channels == other.channels {
        (reference.data.clone(), other.data.clone())
    } else {
        (rgb(reference), rgb(other))
    };
    if a.len() != b.len() {
        return ("sample count mismatch".into(), false);
    }
    let sq: u64 = a.iter().zip(&b).map(|(x, y)| u64::from(x.abs_diff(*y)).pow(2)).sum();
    if sq == 0 {
        return ("exact".into(), true);
    }
    let psnr = 10.0 * (255.0f64 * 255.0 * a.len() as f64 / sq as f64).log10();
    (format!("psnr {psnr:.1}"), psnr >= 35.0)
}

fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(BenchError::Panic(String::new())))
}

fn check_against(reference: &str, bytes: &[u8], other: &Out) -> (String, bool) {
    match guarded(|| decode_norm(reference, bytes, 1)) {
        Ok(r) => compare(&r, other),
        Err(e) => (
            format!(
                "reference {reference} failed: {}",
                e.to_string().chars().take(60).collect::<String>()
            ),
            true,
        ),
    }
}

fn run_decode(id: &str, file: &str, o: &Opts) -> Result<Value> {
    let bytes = std::fs::read(file)?;
    let mut f = decode_fn(id, &bytes, o.threads)?;
    let mut t = guarded(|| measure(o, &mut f))?;
    let normalized = guarded(|| decode_norm(id, &bytes, o.threads))?;
    let (check, fine) = match o.reference.as_deref() {
        Some(r) if r == id => ("reference".to_owned(), true),
        Some(r) => check_against(r, &bytes, &normalized),
        None => ("n/a".to_owned(), true),
    };
    let mut v = timing_json(
        &mut t,
        json!({ "width": normalized.width, "height": normalized.height, "check": check }),
    );
    if !fine {
        v["status"] = "mismatch".into();
    }
    Ok(v)
}

fn plain(image: &Image) -> Result<(u32, u32, usize, &[u8])> {
    let channels = match image.color() {
        ColorType::Gray => 1,
        ColorType::Rgb => 3,
        _ => bail!("source must be 8-bit gray or RGB"),
    };
    Ok((
        image.width(),
        image.height(),
        channels,
        image.as_u8().ok_or(BenchError::Missing("source must be 8-bit"))?,
    ))
}

fn ours_encode(fmt: &str) -> Result<Encode> {
    use imagia::{Subsampling, TiffCompression};
    Ok(match fmt {
        "jpeg" => Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S420,
        },
        "jpeg-optimized" => Encode::JpegOptimized {
            quality: 90,
            subsampling: Subsampling::S420,
        },
        "jpeg-progressive" => Encode::JpegProgressive {
            quality: 90,
            subsampling: Subsampling::S420,
        },
        "png" => Encode::Png,
        "png-optimized" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Adaptive,
        },
        "tiff" => Encode::Tiff,
        "tiff-lzw" => Encode::TiffWith {
            compression: TiffCompression::Lzw,
        },
        "webp" => Encode::Webp,
        "webp-fast" => Encode::WebpFast,
        "webp-lossy" => Encode::WebpLossy { quality: 75 },
        "jxl" => Encode::Jxl,
        "jpeg2000" => Encode::JPEG2000_DEFAULT,
        "htj2k" => Encode::HTJ2K_DEFAULT,
        "jpeg-ls" => Encode::JpegLs,
        "qoi" => Encode::Qoi,
        "bmp" => Encode::Bmp,
        "tga" => Encode::Tga,
        "pnm" => Encode::Pnm,
        "farbfeld" => Encode::Farbfeld,
        "psd" => Encode::Psd,
        "sgi" => Encode::Sgi,
        "sun" => Encode::Sun,
        "miff" => Encode::Miff,
        "dds" => Encode::Dds,
        "pcx" => Encode::Pcx,
        other => {
            return Err(BenchError::Unknown {
                kind: "imagia encoder",
                name: other.to_string(),
            });
        }
    })
}

fn encode_once(id: &str, fmt: &str, image: &Image, threads: usize) -> Result<Vec<u8>> {
    let (width, height, channels, data) = plain(image)?;
    Ok(match id {
        "imagia" => image.encode_threaded(ours_encode(fmt)?, threads)?,
        "png" => {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, width, height);
            e.set_color(if channels == 1 {
                png::ColorType::Grayscale
            } else {
                png::ColorType::Rgb
            });
            e.set_depth(png::BitDepth::Eight);
            e.write_header()?.write_image_data(data)?;
            out
        }
        "tiff" => {
            use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};
            let mut cursor = std::io::Cursor::new(Vec::new());
            let mut e = TiffEncoder::new(&mut cursor)?.with_compression(Compression::Deflate(DeflateLevel::default()));
            if channels == 1 {
                e.write_image::<colortype::Gray8>(width, height, data)?;
            } else {
                e.write_image::<colortype::RGB8>(width, height, data)?;
            }
            cursor.into_inner()
        }
        "image-webp" => {
            let mut out = Vec::new();
            let color = if channels == 1 {
                image_webp::ColorType::L8
            } else {
                image_webp::ColorType::Rgb8
            };
            image_webp::WebPEncoder::new(&mut out).encode(data, width, height, color)?;
            out
        }
        "jxl-encoder" => {
            use jxl_encoder::{LosslessConfig, PixelLayout};
            let layout = if channels == 1 {
                PixelLayout::Gray8
            } else {
                PixelLayout::Rgb8
            };
            LosslessConfig::new()
                .with_effort(3)
                .with_threads(threads)
                .encode(data, width, height, layout)
                .map_err(|e| BenchError::decoder_debug(&e))?
        }
        "jpeg-encoder" => {
            let mut out = Vec::new();
            let mut e = jpeg_encoder::Encoder::new(&mut out, 90);
            e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
            let color = if channels == 1 {
                jpeg_encoder::ColorType::Luma
            } else {
                jpeg_encoder::ColorType::Rgb
            };
            e.encode(data, u16::try_from(width)?, u16::try_from(height)?, color)?;
            out
        }
        "mozjpeg-rs" => {
            let e = mozjpeg_rs::Encoder::new(mozjpeg_rs::Preset::BaselineBalanced)
                .quality(90)
                .subsampling(mozjpeg_rs::Subsampling::S420);
            let out = if channels == 1 {
                e.encode_gray(data, width, height)
            } else {
                e.encode_rgb(data, width, height)
            };
            out.map_err(|e| BenchError::decoder_debug(&e))?
        }
        other => {
            return Err(BenchError::Unknown {
                kind: "in-process encoder",
                name: other.to_string(),
            });
        }
    })
}

fn run_encode(id: &str, file: &str, o: &Opts) -> Result<Value> {
    let source = imagia::decode(&std::fs::read(file)?)?;
    let mut size = 0;
    let mut t = guarded(|| {
        measure(o, || {
            size = encode_once(id, &o.fmt, &source, o.threads)?.len();
            Ok(())
        })
    })?;
    let encoded = encode_once(id, &o.fmt, &source, o.threads)?;
    let (check, fine) = check_encoded(&source, &encoded);
    let mut v = timing_json(&mut t, json!({ "output_bytes": size, "check": check }));
    if !fine {
        v["status"] = "mismatch".into();
    }
    Ok(v)
}

fn check_encoded(source: &Image, encoded: &[u8]) -> (String, bool) {
    match guarded(|| imagia::decode(encoded).map_err(Into::into)) {
        Ok(back) => compare(&norm_image(source), &norm_image(&back)),
        Err(e) => (
            format!(
                "imagia cannot decode the output: {}",
                e.to_string().chars().take(60).collect::<String>()
            ),
            true,
        ),
    }
}

fn read_pnm(path: &str) -> Result<Out> {
    let bytes = std::fs::read(path)?;
    let mut pos = 0;
    let mut token = || -> Result<String> {
        loop {
            while bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
                pos += 1;
            }
            if bytes.get(pos) == Some(&b'#') {
                while bytes.get(pos).is_some_and(|&b| b != b'\n') {
                    pos += 1;
                }
            } else {
                break;
            }
        }
        let start = pos;
        while bytes.get(pos).is_some_and(|b| !b.is_ascii_whitespace()) {
            pos += 1;
        }
        Ok(String::from_utf8(
            bytes
                .get(start..pos)
                .ok_or(BenchError::Missing("truncated header"))?
                .to_vec(),
        )?)
    };
    let magic = token()?;
    if magic == "P7" {
        return read_pam(&bytes[pos + 1..]);
    }
    let channels = match magic.as_str() {
        "P4" | "P5" => 1,
        "P6" => 3,
        other => bail!("unsupported PNM {other}"),
    };
    let width: usize = token()?.parse()?;
    let height: usize = token()?.parse()?;
    if magic == "P4" {
        let row = width.div_ceil(8);
        let body = bytes.get(pos + 1..).ok_or(BenchError::Missing("truncated bitmap"))?;
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            let line = body
                .get(y * row..(y + 1) * row)
                .ok_or(BenchError::Missing("truncated bitmap"))?;
            data.extend((0..width).map(|x| if line[x / 8] >> (7 - x % 8) & 1 == 1 { 0 } else { 255 }));
        }
        return Ok(Out {
            width,
            height,
            channels,
            data,
        });
    }
    let max: usize = token()?.parse()?;
    let body = &bytes[pos + 1..];
    let data = pnm_samples(body, max);
    Ok(Out {
        width,
        height,
        channels,
        data,
    })
}

/// 8-bit samples of a PNM body: 16-bit samples are scaled from `max` (the high byte for the usual 65535).
fn pnm_samples(body: &[u8], max: usize) -> Vec<u8> {
    match max {
        0..=255 => body.to_vec(),
        65535 => body.as_chunks::<2>().0.iter().map(|c| c[0]).collect(),
        _ => body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| ((usize::from(c[0]) << 8 | usize::from(c[1])) * 255 / max).min(255) as u8)
            .collect(),
    }
}

fn read_pam(rest: &[u8]) -> Result<Out> {
    let end = rest
        .windows(7)
        .position(|w| w == b"ENDHDR\n")
        .ok_or(BenchError::Missing("PAM without ENDHDR"))?;
    let header = std::str::from_utf8(&rest[..end])?;
    let field = |name: &str| -> Result<usize> {
        let line = header
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .ok_or_else(|| BenchError::Invalid(format!("PAM without {name}")))?;
        Ok(line.trim().parse()?)
    };
    let (width, height, channels, max) = (field("WIDTH")?, field("HEIGHT")?, field("DEPTH")?, field("MAXVAL")?);
    let body = &rest[end + 7..];
    let data = pnm_samples(body, max);
    Ok(Out {
        width,
        height,
        channels,
        data,
    })
}

fn write_pnm(image: &Image, path: &str) -> Result<()> {
    let out = norm_image(image);
    let out = if out.channels == 1 || out.channels == 3 {
        out
    } else {
        Out {
            channels: 3,
            data: rgb(&out),
            ..out
        }
    };
    let mut bytes = format!(
        "P{}\n{} {}\n255\n",
        if out.channels == 1 { 5 } else { 6 },
        out.width,
        out.height
    )
    .into_bytes();
    bytes.extend_from_slice(&out.data);
    std::fs::write(path, bytes)?;
    Ok(())
}

fn real_main(args: &[String]) -> Result<Value> {
    let [cmd, rest @ ..] = args else {
        return Err(BenchError::Usage("bench_item decode|encode|check|check-enc|to-pnm ..."));
    };
    match (cmd.as_str(), rest) {
        ("decode", [id, file, opts @ ..]) => run_decode(id, file, &parse_opts(opts)?),
        ("encode", [id, file, opts @ ..]) => run_encode(id, file, &parse_opts(opts)?),
        ("check", [reference, file, pnm]) => {
            let bytes = std::fs::read(file)?;
            let (check, fine) = check_against(reference, &bytes, &read_pnm(pnm)?);
            Ok(json!({ "check": check, "status": if fine { "ok" } else { "mismatch" } }))
        }
        ("check-enc", [source, encoded]) => {
            let (check, fine) = check_encoded(&imagia::decode(&std::fs::read(source)?)?, &std::fs::read(encoded)?);
            Ok(json!({ "check": check, "status": if fine { "ok" } else { "mismatch" } }))
        }
        ("to-pnm", [file, out]) => {
            write_pnm(&imagia::decode(&std::fs::read(file)?)?, out)?;
            Ok(json!({ "status": "ok" }))
        }
        _ => bail!("bad arguments"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let v = match real_main(&args) {
        Ok(v) => v,
        Err(e) => {
            json!({ "status": "error", "note": e.to_string().replace('\n', " ").chars().take(200).collect::<String>() })
        }
    };
    println!("{v}");
}
