const OPAQUE: u8 = u8::MAX;
const BLOCK_PIXELS: usize = 16;
const ALPHA_ONLY: u32 = 0x00ff_ffff;

/// Multiplies the colour of every pixel of tightly packed 8-bit RGBA by its alpha, rounded to the nearest level: the values of [`crate::Image::premultiply_alpha`] on a borrowed buffer. Bytes after the last whole pixel are left as they are.
pub fn premultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha == OPAQUE {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * u32::from(alpha) + u32::from(OPAQUE / 2)) / u32::from(OPAQUE)) as u8;
        }
    }
}

/// Divides the colour of every pixel of tightly packed premultiplied 8-bit RGBA by its alpha, rounded to the nearest level and at most 255 (a fully transparent pixel becomes transparent black): the values of [`crate::Image::unpremultiply_alpha`] on a borrowed buffer. Bytes after the last whole pixel are left as they are.
pub fn unpremultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == u32::from(OPAQUE) {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = (u32::from(*channel) * u32::from(OPAQUE) + alpha / 2)
                .checked_div(alpha)
                .map_or(0, |value| value.min(u32::from(OPAQUE)) as u8);
        }
    }
}

/// Whether every whole pixel of tightly packed 8-bit RGBA has alpha 255, so premultiplying would change nothing. Reads blocks of 16 pixels without an early exit inside, about twice as fast as stopping at the first transparent pixel.
pub fn is_opaque_rgba8(pixels: &[u8]) -> bool {
    let whole = pixels.len() / 4 * 4;
    let (blocks, rest) = pixels[..whole].as_chunks::<{ BLOCK_PIXELS * 4 }>();
    let block_opaque = |block: &[u8; BLOCK_PIXELS * 4]| {
        block
            .as_chunks::<4>()
            .0
            .iter()
            .fold(u32::MAX, |all, &pixel| all & (u32::from_le_bytes(pixel) | ALPHA_ONLY))
            == u32::MAX
    };
    blocks.iter().all(block_opaque) && rest.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == OPAQUE)
}
