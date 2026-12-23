//! AVIF decoding through imagia-avif (pure Rust, AV1 by a vendored rav1d). 8-bit RGB(A) output.

use crate::{Error, Image, Result, codecs::DecodeOptions};

const CODEC: &str = "avif";

pub(crate) fn limits(options: &DecodeOptions) -> crate::codecs::avif::Limits {
    crate::codecs::avif::Limits {
        max_pixels: options.limits.max_pixels,
        max_threads: options.threads,
        partial: options.partial,
        ..Default::default()
    }
}

/// rav1d threads only when the caller asked for more than one explicitly: 0 (all CPUs) would spawn a pool even for
/// small pictures that decode in a millisecond.
fn av1_threads(options: &DecodeOptions) -> u32 {
    u32::try_from(options.threads).unwrap_or(u32::MAX).max(1)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    let info = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(info.width, info.height, 4, 1)?;
    if info.bit_depth.is_some_and(|d| d > 8)
        && let Ok(wide) = decoder.decode_primary_16()
    {
        crate::codecs::strict::declared_size(options, CODEC, (info.width, info.height), (wide.width, wide.height))?;
        return crate::codecs::heif::rgba16_to_image(
            wide.width,
            wide.height,
            wide.data,
            info.has_alpha,
            info.monochrome,
        );
    }
    let rgba = decoder.decode_primary().map_err(|e| Error::corrupt(CODEC, e))?;
    crate::codecs::strict::declared_size(options, CODEC, (info.width, info.height), (rgba.width, rgba.height))?;
    from_rgba(rgba.width, rgba.height, rgba.data, info.has_alpha, info.monochrome)
}

/// Size and layout from the item properties, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let options = DecodeOptions::default();
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::MAX,
        threads: av1_threads(&options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits(&options)).ok()?;
    crate::codecs::heif::header_info(crate::Format::Avif, &decoder)
}

pub(crate) fn from_rgba(width: u32, height: u32, data: Vec<u8>, alpha: bool, mono: bool) -> Result<Image> {
    crate::codecs::heif::rgba8_to_image(width, height, data, alpha, mono)
}

/// The `tmap` gain map of an AVIF file: base picture, gain map picture and ISO 21496-1 parameters.
pub(crate) fn decode_gain_map(bytes: &[u8], options: &DecodeOptions) -> Result<crate::GainMapImage> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    let (base, gain, payload) = decoder
        .decode_gain_map()
        .map_err(|e| Error::corrupt(CODEC, e))?
        .ok_or_else(|| Error::unsupported(CODEC, "no tmap gain map item"))?;
    let alpha = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?.has_alpha;
    for side in [&base, &gain] {
        options.limits.check(side.width, side.height, 4, 1)?;
    }
    Ok(crate::GainMapImage {
        base: from_rgba(base.width, base.height, base.data, alpha, false)?,
        gain_map: from_rgba(gain.width, gain.height, gain.data, false, false)?,
        metadata: crate::GainMapMetadata::from_iso21496(&payload)?,
    })
}

/// Decodes the frames of an AVIF image sequence one after the other (a file without a sequence gives its one picture): `start` sees the frame count with the bytes of one frame and may refuse the file, `emit` gets every frame or the error that ends the stream and returns false to stop early.
fn for_each_frame(
    bytes: &[u8],
    options: &DecodeOptions,
    start: impl FnOnce(usize, u64) -> Result<()>,
    mut emit: impl FnMut(Result<crate::Frame>) -> bool,
) -> Result<()> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    let Some(frames) = decoder.sequence_frames().map_err(|e| Error::corrupt(CODEC, e))? else {
        let image = decode(bytes, options)?;
        start(1, image.native_len() as u64)?;
        emit(Ok(crate::Frame { image, delay_ms: 0 }));
        return Ok(());
    };
    let info = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(info.width, info.height, 4, 1)?;
    start(frames.len(), u64::from(info.width) * u64::from(info.height) * 4)?;
    let (alpha, timescale) = (frames.has_alpha(), u64::from(frames.timescale().max(1)));
    for (produced, frame) in frames.enumerate() {
        let item = match frame {
            Ok((rgba, duration)) => {
                let delay_ms = u32::try_from(u64::from(duration) * 1000 / timescale).unwrap_or(u32::MAX);
                from_rgba(rgba.width, rgba.height, rgba.data, alpha, false)
                    .map(|image| crate::Frame { image, delay_ms })
            }
            Err(_) if options.partial && produced > 0 => break,
            Err(e) => Err(Error::corrupt(CODEC, e)),
        };
        let failed = item.is_err();
        if !emit(item) || failed {
            break;
        }
    }
    Ok(())
}

/// Every frame of an AVIF image sequence with its delay in milliseconds; a file without a sequence gives its one picture.
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let mut out = Vec::new();
    let mut failure = None;
    for_each_frame(
        bytes,
        options,
        |count, frame_bytes| crate::animation::check_total(count, frame_bytes, options),
        |item| match item {
            Ok(frame) => {
                out.push(frame);
                true
            }
            Err(e) => {
                failure = Some(e);
                false
            }
        },
    )?;
    failure.map_or(Ok(out), Err)
}

const FRAMES_IN_FLIGHT: usize = 1;

/// Frames of an AVIF sequence decoded on a helper thread that stays at most [`FRAMES_IN_FLIGHT`] frames ahead (the decoder borrows the file, so it cannot live inside the iterator); dropping the iterator stops the thread.
pub(crate) struct Frames {
    receiver: std::sync::mpsc::Receiver<Result<crate::Frame>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let (setup_tx, setup_rx) = std::sync::mpsc::channel::<Result<()>>();
        let (frame_tx, receiver) = std::sync::mpsc::sync_channel(FRAMES_IN_FLIGHT);
        let (owned, options) = (bytes.to_vec(), *options);
        let worker = std::thread::Builder::new()
            .name("imagia-avif-frames".into())
            .spawn(move || {
                let started = setup_tx.clone();
                let result = crate::error::guard(CODEC, || {
                    for_each_frame(
                        &owned,
                        &options,
                        |_, _| {
                            let _ = started.send(Ok(()));
                            Ok(())
                        },
                        |item| frame_tx.send(item).is_ok(),
                    )
                });
                if let Err(e) = result {
                    let _ = setup_tx.send(Err(e));
                }
            })
            .map_err(|e| Error::unsupported(CODEC, format!("cannot start the frame thread: {e}")))?;
        match setup_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                receiver,
                worker: Some(worker),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(Error::corrupt(CODEC, "the frame thread ended without a result")),
        }
    }
}

impl Iterator for Frames {
    type Item = Result<crate::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        self.receiver.recv().ok()
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let (_, closed) = std::sync::mpsc::sync_channel(0);
        drop(core::mem::replace(&mut self.receiver, closed));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
