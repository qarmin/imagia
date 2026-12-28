//! Where pictures may start inside a file whose own start is unknown or damaged.

use crate::{Format, prelude::*};

const MOST: usize = 8;

/// Offsets after the start where a strong image signature begins (at most [`MOST`], in file order).
pub(super) fn offsets(bytes: &[u8]) -> Vec<usize> {
    (1..bytes.len())
        .filter(|&at| is_signature(bytes, at))
        .take(MOST)
        .collect()
}

fn is_signature(bytes: &[u8], at: usize) -> bool {
    let rest = &bytes[at..];
    let starts = |signature: &[u8]| rest.starts_with(signature);
    match rest[0] {
        0x89 => starts(b"\x89PNG\r\n\x1a\n"),
        b'G' => starts(b"GIF87a") || starts(b"GIF89a"),
        0xFF => starts(b"\xFF\xD8\xFF") || starts(b"\xFF\x4F\xFF\x51"),
        b'q' => starts(b"qoif"),
        b'B' => crate::format::is_bmp(rest),
        b'8' => starts(b"8BPS"),
        b'D' => starts(b"DDS "),
        b'R' => starts(b"RIFF") && rest.get(8..12) == Some(b"WEBP"),
        b'I' => starts(b"II*\0") && !is_exif(bytes, at),
        b'M' => starts(b"MM\0*") && !is_exif(bytes, at),
        0x76 => starts(b"\x76\x2F\x31\x01"),
        0 => {
            starts(b"\0\0\0\x0CJXL \r\n\x87\n")
                || starts(b"\0\0\0\x0CjP  \r\n\x87\n")
                || rest.get(4..8) == Some(b"ftyp") && matches!(Format::detect(rest), Some(Format::Avif | Format::Heif))
        }
        _ => false,
    }
}

/// Metadata has the header of a TIFF file, but holds no picture other than a thumbnail with its own signature.
fn is_exif(bytes: &[u8], at: usize) -> bool {
    /// The name of the chunk, box or segment and at most a size, a checksum and an offset after it.
    const NAME_WITHIN: usize = 12;
    bytes[at.saturating_sub(NAME_WITHIN)..at]
        .windows(4)
        .any(|name| name.eq_ignore_ascii_case(b"exif"))
}
