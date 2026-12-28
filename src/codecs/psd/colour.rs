//! Colours of the merged picture: the white matte of transparent composites and CMYK.

use crate::prelude::*;

/// Undoes Photoshop's blending of a transparent composite with white (all ones in every mode, as CMYK is stored inverted).
pub(super) fn remove_white_matte(samples: &mut [u16], channels: usize, max: u32) {
    // ImageMagick writes straight colours with the transparency flag; a colour darker than the white matte
    // allows tells them apart from Photoshop's blended composites
    let blended = |pixel: &[u16]| {
        let floor = max.saturating_sub(u32::from(pixel[channels - 1]) + 1);
        pixel[..channels - 1].iter().all(|&v| u32::from(v) >= floor)
    };
    if !samples.chunks_exact(channels).all(blended) {
        return;
    }
    // as OpenImageIO: (stored - (1 - alpha) * white) / alpha, truncated
    let scale = 1.0 / max as f32;
    for pixel in samples.chunks_exact_mut(channels) {
        let alpha = f32::from(pixel[channels - 1]) * scale;
        for v in &mut pixel[..channels - 1] {
            *v = if alpha > 0.0 {
                ((f32::from(*v) - (1.0 - alpha) / scale) / alpha).clamp(0.0, max as f32) as u16
            } else {
                0
            };
        }
    }
}

/// RGB of pixels whose first four samples are inverted CMYK (`max` means no ink).
pub(super) fn cmyk_to_rgb(samples: &[u16], channels: usize, max: u32) -> Vec<u16> {
    samples
        .chunks_exact(channels)
        .flat_map(|p| [p[0], p[1], p[2]].map(|c| (u32::from(c) * u32::from(p[3]) / max) as u16))
        .collect()
}

/// [`cmyk_to_rgb`] through the ICC profile of the file, `None` when it is not usable.
pub(super) fn cmyk_with_profile(
    samples: &[u16],
    channels: usize,
    (w, h, bits): (u32, u32, u8),
    icc: &[u8],
    intent: crate::RenderingIntent,
) -> Option<Vec<u16>> {
    let max = crate::image::max_value(bits);
    let inks: Vec<u16> = samples
        .chunks_exact(channels)
        .flat_map(|p| [p[0], p[1], p[2], p[3]].map(|v| max - v))
        .collect();
    let image = crate::cmyk_to_srgb_with(w, h, bits, &inks, icc, intent).ok()?;
    Some(image.samples_u16())
}

/// RGB triplets followed by the last sample of every `channels`-sample source pixel.
pub(super) fn with_alpha(rgb: &[u16], source: &[u16], channels: usize) -> Vec<u16> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .zip(source.chunks_exact(channels))
        .flat_map(|(p, s)| [p[0], p[1], p[2], s[channels - 1]])
        .collect()
}
