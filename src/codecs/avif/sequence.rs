//! Animated AVIF (`avis`) from frames of one size.

use super::{
    enc::{self, Options, animation_specs, encode_animation, invalid, too_large},
    mux::Animation,
    mux_sequence,
    planes::SharedPlanes,
};
use crate::{AvifAlpha, Encode, Frame, Result, threading};

/// The smallest side the encoder takes for inter coded frames.
const MIN_SIDE: u32 = 16;

pub(crate) fn encode_frames(frames: &[Frame], how: Encode, plays: u16) -> Result<Vec<u8>> {
    let options = Options::new(how, 0).ok_or_else(|| invalid("not an AVIF encoder"))?;
    options.check()?;
    let first = match frames {
        [] => return Err(invalid("an animation needs frames")),
        [still] => return enc::encode(&still.image, how, options.threads),
        [first, ..] => &first.image,
    };
    let (width, height) = (first.width(), first.height());
    if frames
        .iter()
        .any(|frame| (frame.image.width(), frame.image.height()) != (width, height))
    {
        return Err(invalid("the frames of an AVIF animation have one size"));
    }
    if width < MIN_SIDE || height < MIN_SIDE {
        return Err(invalid(format!(
            "an AVIF animation needs at least {MIN_SIDE}x{MIN_SIDE} pixels"
        )));
    }

    let shared = SharedPlanes::of(frames.iter().map(|frame| &frame.image));
    let [color, alpha] = animation_specs((width as usize, height as usize), shared.gray, &options);
    let mut jobs = vec![(color, false)];
    if shared.alpha {
        jobs.push((alpha, true));
    }
    let threads = threading::resolve(options.threads);
    let mut tracks = threading::map_parallel(&jobs, threads, |(spec, is_alpha)| {
        encode_animation(spec, frames.len(), |index| {
            let planes = shared.coded(&frames[index].image, &options);
            if *is_alpha {
                planes.alpha.into_iter().collect()
            } else {
                planes.color
            }
        })
    })
    .into_iter();
    let color = tracks.next().ok_or_else(|| invalid("no colour track"))??;
    let alpha = tracks.next().transpose()?;
    // a sample must last, or the duration of the track is no longer the end of its last frame
    let durations_ms: Vec<u32> = frames.iter().map(|frame| frame.delay_ms.max(1)).collect();
    mux_sequence::write(&Animation {
        size: (width, height),
        color: &color,
        alpha: alpha.as_ref(),
        durations_ms: &durations_ms,
        plays,
        bits: options.bits,
        color_channels: if shared.gray { 1 } else { 3 },
        premultiplied: options.alpha == AvifAlpha::Premultiplied,
    })
    .ok_or_else(too_large)
}
