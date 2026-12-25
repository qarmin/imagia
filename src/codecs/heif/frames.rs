//! `Decode::frames` and `Decode::frame_iter` of image sequences, shared by the HEIF and AVIF adapters.

use super::{
    CodecBackend, Decoder,
    decode::{SequencePicture, SequenceSamples},
    rgba8_to_image, rgba16_to_image,
};
#[cfg(feature = "std")]
use crate::threading::CAN_SPAWN;
use crate::{Error, Frame, Image, Result, codecs::DecodeOptions, prelude::*};

/// Sees the frame count with the bytes of one frame and may refuse the file.
type Start<'s> = &'s mut dyn FnMut(usize, u64) -> Result<()>;
/// Gets every frame or the error that ends the stream, returns false to stop early.
type Emit<'s> = &'s mut dyn FnMut(Result<Frame>) -> bool;
/// Decodes the frames of a file one after the other.
pub(crate) type ForEachFrame = fn(&[u8], &DecodeOptions, Start<'_>, Emit<'_>) -> Result<()>;

/// Decodes the frames of the sequence of a file; a file without one gives its one picture, by `still`.
pub(crate) fn for_each<B: CodecBackend>(
    codec: &'static str,
    decoder: &Decoder<'_, B>,
    options: &DecodeOptions,
    still: &dyn Fn() -> Result<Image>,
    start: Start<'_>,
    emit: Emit<'_>,
) -> Result<()> {
    let corrupt = |e| Error::corrupt(codec, e);
    let Some(mut frames) = decoder.sequence_frames().map_err(corrupt)? else {
        let image = still()?;
        start(1, image.native_len() as u64)?;
        emit(Ok(Frame { image, delay_ms: 0 }));
        return Ok(());
    };
    let (width, height) = frames.size();
    options.limits.check(width, height, 4, 1)?;
    let sample_bytes = if frames.bit_depth().is_some_and(|d| d > 8) {
        2
    } else {
        1
    };
    start(frames.len(), u64::from(width) * u64::from(height) * 4 * sample_bytes)?;
    let (alpha, timescale) = (frames.has_alpha(), u64::from(frames.timescale().max(1)));
    let mut produced = 0;
    while let Some(picture) = frames.next_picture() {
        let item = match picture {
            Ok(picture) => {
                let delay_ms = u32::try_from(u64::from(picture.duration) * 1000 / timescale).unwrap_or(u32::MAX);
                to_image(picture, alpha).map(|image| Frame { image, delay_ms })
            }
            Err(_) if options.partial && produced > 0 => break,
            Err(e) => Err(corrupt(e)),
        };
        let failed = item.is_err();
        if !emit(item) || failed {
            return Ok(());
        }
        produced += 1;
    }
    if produced == 0 {
        return Err(Error::corrupt(codec, "the sequence shows no picture"));
    }
    Ok(())
}

fn to_image(picture: SequencePicture, alpha: bool) -> Result<Image> {
    let mono = picture.monochrome;
    match picture.samples {
        SequenceSamples::Eight(p) => rgba8_to_image(p.width, p.height, p.data, alpha, mono),
        SequenceSamples::Sixteen(p) => rgba16_to_image(p.width, p.height, p.data, alpha, mono),
    }
}

/// Every frame with its delay in milliseconds.
pub(crate) fn decode_all(for_each: ForEachFrame, bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Frame>> {
    let mut out: Vec<Frame> = Vec::new();
    let mut failure = None;
    let mut largest = 0;
    for_each(
        bytes,
        options,
        &mut |count, frame_bytes| crate::animation::check_total(count, frame_bytes, options),
        &mut |item| match item {
            Ok(frame) => {
                // the pictures may be larger than the track says
                largest = largest.max(frame.image.native_len() as u64);
                out.push(frame);
                failure = crate::animation::check_total(out.len(), largest, options).err();
                failure.is_none()
            }
            Err(e) => {
                failure = Some(e);
                false
            }
        },
    )?;
    failure.map_or(Ok(out), Err)
}

/// The frames for `Decode::frame_iter`, from a helper thread where one can be started, otherwise all decoded at the start.
pub(crate) enum Frames {
    #[cfg(feature = "std")]
    Threaded(threaded::Frames),
    Decoded(vec::IntoIter<Result<Frame>>),
}

impl Frames {
    pub(crate) fn open(
        codec: &'static str,
        for_each: ForEachFrame,
        bytes: &[u8],
        options: &DecodeOptions,
    ) -> Result<Self> {
        #[cfg(feature = "std")]
        if CAN_SPAWN {
            return threaded::Frames::open(codec, for_each, bytes, options).map(Self::Threaded);
        }
        let mut frames = Vec::new();
        crate::error::guard(codec, || {
            for_each(
                bytes,
                options,
                &mut |count, frame_bytes| crate::animation::check_total(count, frame_bytes, options),
                &mut |item| {
                    frames.push(item);
                    true
                },
            )
        })?;
        Ok(Self::Decoded(frames.into_iter()))
    }
}

impl Iterator for Frames {
    type Item = Result<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            #[cfg(feature = "std")]
            Self::Threaded(frames) => frames.next(),
            Self::Decoded(frames) => frames.next(),
        }
    }
}

#[cfg(feature = "std")]
mod threaded {
    use std::{
        sync::mpsc::{Receiver, channel, sync_channel},
        thread::JoinHandle,
    };

    use super::ForEachFrame;
    use crate::{Error, Frame, Result, codecs::DecodeOptions, prelude::*};

    const FRAMES_IN_FLIGHT: usize = 1;

    /// Frames decoded on a helper thread that stays at most [`FRAMES_IN_FLIGHT`] frames ahead (the decoder borrows the file, so it cannot live inside the iterator); dropping the iterator stops the thread.
    pub(crate) struct Frames {
        receiver: Receiver<Result<Frame>>,
        worker: Option<JoinHandle<()>>,
    }

    impl Frames {
        pub(super) fn open(
            codec: &'static str,
            for_each: ForEachFrame,
            bytes: &[u8],
            options: &DecodeOptions,
        ) -> Result<Self> {
            let (setup_tx, setup_rx) = channel::<Result<()>>();
            let (frame_tx, receiver) = sync_channel(FRAMES_IN_FLIGHT);
            let (owned, options) = (bytes.to_vec(), *options);
            let worker = std::thread::Builder::new()
                .name(format!("imagia-{codec}-frames"))
                .spawn(move || {
                    let started = setup_tx.clone();
                    let result = crate::error::guard(codec, || {
                        for_each(
                            &owned,
                            &options,
                            &mut |_, _| {
                                let _ = started.send(Ok(()));
                                Ok(())
                            },
                            &mut |item| frame_tx.send(item).is_ok(),
                        )
                    });
                    if let Err(e) = result {
                        let _ = setup_tx.send(Err(e));
                    }
                })
                .map_err(|e| Error::unsupported(codec, format!("cannot start the frame thread: {e}")))?;
            match setup_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    receiver,
                    worker: Some(worker),
                }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(Error::corrupt(codec, "the frame thread ended without a result")),
            }
        }
    }

    impl Iterator for Frames {
        type Item = Result<Frame>;

        fn next(&mut self) -> Option<Self::Item> {
            self.receiver.recv().ok()
        }
    }

    impl Drop for Frames {
        fn drop(&mut self) {
            let (_, closed) = sync_channel(0);
            drop(core::mem::replace(&mut self.receiver, closed));
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }
}
