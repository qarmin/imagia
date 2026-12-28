use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    codecs::{Decoder, Encoder, Format},
    corpus::Sample,
    error::{BenchError, Result},
    image::Image,
};

pub struct Settings {
    pub runs: usize,
    pub budget: Duration,
    pub jobs: usize,
    /// One encode or decode of one image longer than this makes the codec "too slow" for that size.
    pub max_seconds: f64,
    pub time_decoders: bool,
    /// Every decoder of the format on every stream; otherwise only the format's reference decoder.
    pub cross_decode: bool,
}

const REFERENCE_DECODERS: [&str; 2] = ["imagia", "zlib-rs"];

fn wanted(decoder: &dyn Decoder, settings: &Settings) -> bool {
    settings.cross_decode || REFERENCE_DECODERS.contains(&decoder.name().as_str())
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Ok,
    Mismatch(String),
    Error(String),
}

pub struct EncodeResult {
    pub sample: usize,
    pub encoder: usize,
    pub outcome: Result<Encoded, String>,
}

pub struct Encoded {
    pub size: usize,
    pub seconds: f64,
    pub peak_bytes: usize,
    pub hash: u64,
    /// JPEG: bytes after the SOS header (independent of `APPn` and component IDs); JPEG 2000 and HTJ2K: the
    /// codestream without COM segments (encoder name).
    pub normalized_hash: Option<u64>,
}

pub struct DecodeResult {
    pub sample: usize,
    pub encoder: usize,
    pub decoder: usize,
    pub outcome: Outcome,
    pub seconds: Option<f64>,
    pub peak_bytes: Option<usize>,
}

fn timed<T>(settings: &Settings, mut f: impl FnMut() -> Result<T>) -> Result<(T, f64)> {
    let start = Instant::now();
    let mut value = f()?;
    let mut best = start.elapsed().as_secs_f64();
    let mut total = best;
    for _ in 1..settings.runs {
        if Duration::from_secs_f64(total) > settings.budget {
            break;
        }
        let start = Instant::now();
        value = f()?;
        let t = start.elapsed().as_secs_f64();
        best = best.min(t);
        total += t;
    }
    Ok((value, best))
}

fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let what = p
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| p.downcast_ref::<String>().cloned());
        Err(BenchError::Panic(what.unwrap_or_default()))
    })
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn jpeg_scan(stream: &[u8]) -> Option<&[u8]> {
    let at = stream.windows(2).position(|w| w == [0xFF, 0xDA])?;
    let len = usize::from(u16::from_be_bytes([*stream.get(at + 2)?, *stream.get(at + 3)?]));
    stream.get(at + 2 + len..)
}

fn without_j2k_comments(stream: &[u8]) -> Option<Vec<u8>> {
    let mut out = stream.get(..2)?.to_vec();
    let mut at = 2;
    loop {
        let marker = stream.get(at..at + 2)?;
        if marker == [0xFF, 0x90] {
            out.extend_from_slice(&stream[at..]);
            return Some(out);
        }
        let len = usize::from(u16::from_be_bytes([*stream.get(at + 2)?, *stream.get(at + 3)?]));
        if marker != [0xFF, 0x64] {
            out.extend_from_slice(stream.get(at..at + 2 + len)?);
        }
        at += 2 + len;
    }
}

fn normalized(format: Format, stream: &[u8]) -> Option<Vec<u8>> {
    match format {
        Format::JpegLossless => jpeg_scan(stream).map(<[u8]>::to_vec),
        Format::Jpeg2000 | Format::Htj2k => without_j2k_comments(stream),
        _ => None,
    }
}

pub fn compare(expected: &Image, got: &Image) -> Outcome {
    if expected.shape != got.shape {
        return Outcome::Mismatch(format!("shape {:?}", got.shape));
    }
    match expected.samples.iter().zip(&got.samples).position(|(a, b)| a != b) {
        None => Outcome::Ok,
        Some(i) => {
            let wrong = expected
                .samples
                .iter()
                .zip(&got.samples)
                .filter(|(a, b)| a != b)
                .count();
            Outcome::Mismatch(format!(
                "{wrong} samples differ, first at {i}: {} != {}",
                got.samples[i], expected.samples[i]
            ))
        }
    }
}

pub const TOO_SLOW: &str = "TOO SLOW";

/// Seconds per sample measured so far for an encoder or a (encoder, decoder) pair: the worst seen.
#[derive(Default)]
struct Rates(std::collections::HashMap<(usize, Option<usize>), f64>);

impl Rates {
    fn predict(&self, key: (usize, Option<usize>), samples: usize) -> Option<f64> {
        self.0.get(&key).map(|rate| rate * samples as f64)
    }

    fn record(&mut self, key: (usize, Option<usize>), seconds: f64, samples: usize) {
        let rate = seconds / samples as f64;
        let slot = self.0.entry(key).or_insert(0.0);
        *slot = slot.max(rate);
    }
}

/// One image at a time, smallest first; a codec predicted to exceed `max_seconds` is not run.
/// `progress` runs after every image with everything measured so far (the caller writes partial reports).
pub fn run_sequential(
    samples: &[Sample],
    encoders: &[Box<dyn Encoder>],
    decoders: &[Box<dyn Decoder>],
    settings: &Settings,
    mut progress: impl FnMut(&[EncodeResult], &[DecodeResult]),
) -> (Vec<EncodeResult>, Vec<DecodeResult>) {
    let mut order: Vec<usize> = (0..samples.len()).collect();
    order.sort_by_key(|&si| samples[si].image.shape.samples());
    let mut rates = Rates::default();
    let mut encoded = Vec::new();
    let mut decoded = Vec::new();
    let started = Instant::now();
    for (k, &si) in order.iter().enumerate() {
        let sample = &samples[si];
        let shape = sample.image.shape;
        let n = shape.samples();
        for (ei, encoder) in encoders.iter().enumerate() {
            if !encoder.supports(shape) {
                continue;
            }
            if let Some(p) = rates.predict((ei, None), n).filter(|&p| p > settings.max_seconds) {
                encoded.push(EncodeResult {
                    sample: si,
                    encoder: ei,
                    outcome: Err(format!("{TOO_SLOW}: encode ~{p:.0} s predicted")),
                });
                continue;
            }
            let (result, peak_bytes) =
                crate::alloc::peak_during(|| timed(settings, || guarded(|| encoder.encode(&sample.image))));
            let (stream, seconds) = match result {
                Ok(v) => v,
                Err(e) => {
                    encoded.push(EncodeResult {
                        sample: si,
                        encoder: ei,
                        outcome: Err(format!("{e:#}")),
                    });
                    continue;
                }
            };
            rates.record((ei, None), seconds, n);
            let normalized_hash = normalized(encoder.format(), &stream).map(|b| hash(&b));
            encoded.push(EncodeResult {
                sample: si,
                encoder: ei,
                outcome: Ok(Encoded {
                    size: stream.len(),
                    seconds,
                    peak_bytes,
                    hash: hash(&stream),
                    normalized_hash,
                }),
            });
            for (di, decoder) in decoders.iter().enumerate() {
                if decoder.format() != encoder.format()
                    || !decoder.supports(shape)
                    || !wanted(decoder.as_ref(), settings)
                {
                    continue;
                }
                if let Some(p) = rates.predict((ei, Some(di)), n).filter(|&p| p > settings.max_seconds) {
                    let outcome = Outcome::Error(format!("{TOO_SLOW}: decode ~{p:.0} s predicted"));
                    decoded.push(DecodeResult {
                        sample: si,
                        encoder: ei,
                        decoder: di,
                        outcome,
                        seconds: None,
                        peak_bytes: None,
                    });
                    continue;
                }
                let (attempt, peak) =
                    crate::alloc::peak_during(|| timed(settings, || guarded(|| decoder.decode(&stream, shape))));
                let (outcome, seconds) = match attempt {
                    Ok((img, t)) => {
                        rates.record((ei, Some(di)), t, n);
                        (compare(&sample.image, &img), Some(t))
                    }
                    Err(e) => (Outcome::Error(format!("{e:#}")), None),
                };
                decoded.push(DecodeResult {
                    sample: si,
                    encoder: ei,
                    decoder: di,
                    outcome,
                    seconds,
                    peak_bytes: Some(peak),
                });
            }
        }
        eprintln!(
            "[{}/{}] {} {:.0} s",
            k + 1,
            order.len(),
            sample.id,
            started.elapsed().as_secs_f64()
        );
        progress(&encoded, &decoded);
    }
    (encoded, decoded)
}

pub fn run(
    samples: &[Sample],
    encoders: &[Box<dyn Encoder>],
    decoders: &[Box<dyn Decoder>],
    settings: &Settings,
) -> (Vec<EncodeResult>, Vec<DecodeResult>) {
    let mut tasks: Vec<(usize, usize)> = samples
        .iter()
        .enumerate()
        .flat_map(|(si, s)| {
            encoders
                .iter()
                .enumerate()
                .filter(|(_, e)| e.supports(s.image.shape))
                .map(move |(ei, _)| (si, ei))
        })
        .collect();
    tasks.sort_by_key(|&(si, _)| std::cmp::Reverse(samples[si].image.shape.samples()));
    let next = AtomicUsize::new(0);
    let encoded = Mutex::new(Vec::new());
    let decoded = Mutex::new(Vec::new());
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..settings.jobs {
            scope.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(si, ei)) = tasks.get(k) else { break };
                    let (e, d) = run_task(si, &samples[si], ei, encoders[ei].as_ref(), decoders, settings);
                    encoded
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(e);
                    decoded
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .extend(d);
                    if (k + 1).is_multiple_of(100) || k + 1 == tasks.len() {
                        eprintln!("[{}/{}] {:.0} s", k + 1, tasks.len(), started.elapsed().as_secs_f64());
                    }
                }
            });
        }
    });
    (
        encoded.into_inner().unwrap_or_default(),
        decoded.into_inner().unwrap_or_default(),
    )
}

fn run_task(
    si: usize,
    sample: &Sample,
    ei: usize,
    encoder: &dyn Encoder,
    decoders: &[Box<dyn Decoder>],
    settings: &Settings,
) -> (EncodeResult, Vec<DecodeResult>) {
    let shape = sample.image.shape;
    let (stream, seconds) = match timed(settings, || guarded(|| encoder.encode(&sample.image))) {
        Ok(v) => v,
        Err(e) => {
            return (
                EncodeResult {
                    sample: si,
                    encoder: ei,
                    outcome: Err(format!("{e:#}")),
                },
                Vec::new(),
            );
        }
    };
    let normalized_hash = normalized(encoder.format(), &stream).map(|b| hash(&b));
    let enc = EncodeResult {
        sample: si,
        encoder: ei,
        outcome: Ok(Encoded {
            size: stream.len(),
            seconds,
            peak_bytes: 0,
            hash: hash(&stream),
            normalized_hash,
        }),
    };
    let mut dec_results = Vec::new();
    for (di, decoder) in decoders.iter().enumerate() {
        if decoder.format() != encoder.format() || !decoder.supports(shape) || !wanted(decoder.as_ref(), settings) {
            continue;
        }
        let attempt = if settings.time_decoders {
            timed(settings, || guarded(|| decoder.decode(&stream, shape))).map(|(img, t)| (img, Some(t)))
        } else {
            guarded(|| decoder.decode(&stream, shape)).map(|img| (img, None))
        };
        let (outcome, seconds) = match attempt {
            Ok((img, t)) => (compare(&sample.image, &img), t),
            Err(e) => (Outcome::Error(format!("{e:#}")), None),
        };
        dec_results.push(DecodeResult {
            sample: si,
            encoder: ei,
            decoder: di,
            outcome,
            seconds,
            peak_bytes: None,
        });
    }
    (enc, dec_results)
}
