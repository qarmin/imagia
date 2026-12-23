//! Frame counting from the container structure of GIF, PNG and WebP without decoding any pixels.

use crate::format::Format;

const GIF_HEADER_LEN: usize = 6;
const GIF_SCREEN_DESCRIPTOR_LEN: usize = 7;
const GIF_IMAGE_DESCRIPTOR_LEN: usize = 9;
const GIF_COLOR_TABLE_FLAG: u8 = 0x80;
const GIF_COLOR_TABLE_SIZE_MASK: u8 = 0x07;
const GIF_EXTENSION: u8 = 0x21;
const GIF_IMAGE: u8 = 0x2C;
const GIF_TRAILER: u8 = 0x3B;

const PNG_SIGNATURE_LEN: usize = 8;
const PNG_CHUNK_OVERHEAD: usize = 12;

const RIFF_HEADER_LEN: usize = 12;
const RIFF_CHUNK_HEADER_LEN: usize = 8;

/// `None` when the format has no cheap path or the structure is unusual; the caller then decodes.
pub(crate) fn quick_frame_count(format: Format, bytes: &[u8]) -> Option<usize> {
    match format {
        Format::Gif => gif(bytes),
        Format::Png => png(bytes),
        Format::Webp => webp(bytes),
        _ => None,
    }
}

fn skip_sub_blocks(bytes: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let len = usize::from(*bytes.get(pos)?);
        pos += 1 + len;
        if len == 0 {
            return Some(pos);
        }
    }
}

fn color_table_len(flags: u8) -> usize {
    if flags & GIF_COLOR_TABLE_FLAG == 0 {
        0
    } else {
        3 << ((flags & GIF_COLOR_TABLE_SIZE_MASK) + 1)
    }
}

fn gif(bytes: &[u8]) -> Option<usize> {
    let screen_flags = *bytes.get(GIF_HEADER_LEN + 4)?;
    let mut pos = GIF_HEADER_LEN + GIF_SCREEN_DESCRIPTOR_LEN + color_table_len(screen_flags);
    let mut frames = 0;
    loop {
        match *bytes.get(pos)? {
            GIF_EXTENSION => pos = skip_sub_blocks(bytes, pos + 2)?,
            GIF_IMAGE => {
                let flags = *bytes.get(pos + GIF_IMAGE_DESCRIPTOR_LEN)?;
                pos += 1 + GIF_IMAGE_DESCRIPTOR_LEN + color_table_len(flags);
                pos = skip_sub_blocks(bytes, pos + 1)?;
                frames += 1;
            }
            GIF_TRAILER => return (frames > 0).then_some(frames),
            _ => return None,
        }
    }
}

fn be32(bytes: &[u8], pos: usize) -> Option<usize> {
    let raw: [u8; 4] = bytes.get(pos..pos + 4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(raw)).ok()
}

fn png(bytes: &[u8]) -> Option<usize> {
    let mut pos = PNG_SIGNATURE_LEN;
    let mut animation_frames = None;
    let mut frame_control_seen = false;
    loop {
        let len = be32(bytes, pos)?;
        match bytes.get(pos + 4..pos + 8)? {
            b"acTL" => animation_frames = Some(be32(bytes, pos + 8)?),
            b"fcTL" => frame_control_seen = true,
            b"IDAT" => {
                return match animation_frames {
                    None | Some(0) => Some(1),
                    Some(n) if frame_control_seen => Some(n),
                    Some(_) => None,
                };
            }
            _ => {}
        }
        pos = pos.checked_add(len)?.checked_add(PNG_CHUNK_OVERHEAD)?;
    }
}

fn webp(bytes: &[u8]) -> Option<usize> {
    let mut pos = RIFF_HEADER_LEN;
    let mut frames = 0;
    let mut other_images = 0;
    while pos + RIFF_CHUNK_HEADER_LEN <= bytes.len() {
        let len = usize::try_from(u32::from_le_bytes(bytes.get(pos + 4..pos + 8)?.try_into().ok()?)).ok()?;
        match bytes.get(pos..pos + 4)? {
            b"ANMF" => frames += 1,
            b"VP8 " | b"VP8L" => other_images += 1,
            _ => {}
        }
        // a length near u32::MAX would wrap back into the file on 32-bit targets
        pos = pos
            .saturating_add(len)
            .saturating_add(RIFF_CHUNK_HEADER_LEN + (len & 1))
            .min(bytes.len());
    }
    match (frames, other_images) {
        (0, 1) => Some(1),
        (n, 0) if n > 0 => Some(n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lengths that lead back to the chunk itself when the position wraps at 32 bits.
    #[test]
    fn a_chunk_length_near_the_largest_ends_the_walk() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&0u32.wrapping_sub(PNG_CHUNK_OVERHEAD as u32).to_be_bytes());
        png.extend_from_slice(b"abCd\0\0\0\0");
        assert_eq!(quick_frame_count(Format::Png, &png), None);
        let mut webp = b"RIFF\x10\0\0\0WEBPVP8 ".to_vec();
        webp.extend_from_slice(&0u32.wrapping_sub(RIFF_CHUNK_HEADER_LEN as u32).to_le_bytes());
        assert_eq!(quick_frame_count(Format::Webp, &webp), Some(1));
    }
}
