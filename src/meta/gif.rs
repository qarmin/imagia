use super::{Kind, Segment, util::corrupt};
use crate::{Result, prelude::*};

const CODEC: &str = "gif metadata";
const XMP_ID: &[u8] = b"XMP DataXMP";
const TRAILER_LEN: usize = 258;

/// The XMP packet of a GIF is raw bytes followed by a trailer that reads as sub-blocks of length 255 down to 0.
pub(super) fn magic_trailer() -> Vec<u8> {
    let mut trailer = vec![0x01];
    trailer.extend((0..=255_u8).rev());
    trailer.push(0);
    trailer
}

fn find_trailer(data: &[u8]) -> Option<usize> {
    let trailer = magic_trailer();
    data.windows(trailer.len()).position(|w| w == trailer.as_slice())
}

pub(super) fn frame_xmp(xml: &[u8]) -> Vec<u8> {
    let mut out = vec![0x21, 0xFF, 0x0B];
    out.extend_from_slice(XMP_ID);
    out.extend_from_slice(xml);
    out.extend_from_slice(&magic_trailer());
    out
}

/// Only version 89a files may contain extension blocks.
pub(super) fn require_extensions(file: &mut [u8]) {
    if let Some(version) = file.get_mut(3..6)
        && version == b"87a"
    {
        version.copy_from_slice(b"89a");
    }
}

/// Right behind the logical screen descriptor and the global colour table.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    let at = 13 + color_table(*bytes.get(10)?);
    (at <= bytes.len()).then_some(at)
}

/// The end of the sub-block chain starting at `at`, including the terminator.
fn skip_sub_blocks(bytes: &[u8], mut at: usize) -> Result<usize> {
    loop {
        let len = usize::from(
            *bytes
                .get(at)
                .ok_or_else(|| corrupt(CODEC, "truncated sub-block").with_kind(crate::ErrorKind::Truncated))?,
        );
        at += 1 + len;
        if len == 0 {
            return Ok(at);
        }
        if at > bytes.len() {
            return Err(corrupt(CODEC, "truncated sub-block").with_kind(crate::ErrorKind::Truncated));
        }
    }
}

fn color_table(flags: u8) -> usize {
    if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 7) + 1) }
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let flags = *bytes
        .get(10)
        .ok_or_else(|| corrupt(CODEC, "truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let mut at = 13 + color_table(flags);
    while let Some(&introducer) = bytes.get(at) {
        match introducer {
            0x3B => return Ok(()),
            0x21 => {
                let label = *bytes
                    .get(at + 1)
                    .ok_or_else(|| corrupt(CODEC, "truncated extension").with_kind(crate::ErrorKind::Truncated))?;
                match label {
                    0xFE => {
                        let end = skip_sub_blocks(bytes, at + 2)?;
                        out.push(Segment {
                            kind: Kind::Comment,
                            label: "Comment",
                            range: at..end,
                            payload: at + 2..end,
                        });
                        at = end;
                    }
                    0xFF => {
                        let id_len = usize::from(*bytes.get(at + 2).ok_or_else(|| {
                            corrupt(CODEC, "truncated extension").with_kind(crate::ErrorKind::Truncated)
                        })?);
                        let id_end = at + 3 + id_len;
                        let id = bytes.get(at + 3..id_end).ok_or_else(|| {
                            corrupt(CODEC, "truncated extension").with_kind(crate::ErrorKind::Truncated)
                        })?;
                        let (end, payload_end) = if id == XMP_ID {
                            let trailer = find_trailer(&bytes[id_end..]).ok_or_else(|| {
                                corrupt(CODEC, "XMP block without its magic trailer")
                                    .with_kind(crate::ErrorKind::BadHeader)
                            })?;
                            (id_end + trailer + TRAILER_LEN, id_end + trailer)
                        } else {
                            let end = skip_sub_blocks(bytes, id_end)?;
                            (end, end)
                        };
                        let kind = match id {
                            XMP_ID => Some((Kind::Xmp, "XMP DataXMP")),
                            b"ICCRGBG1012" => Some((Kind::Icc, "ICCRGBG1012")),
                            _ => None,
                        };
                        if let Some((kind, label)) = kind {
                            out.push(Segment {
                                kind,
                                label,
                                range: at..end,
                                payload: id_end..payload_end,
                            });
                        }
                        at = end;
                    }
                    _ => at = skip_sub_blocks(bytes, at + 2)?,
                }
            }
            0x2C => {
                let flags = *bytes.get(at + 9).ok_or_else(|| {
                    corrupt(CODEC, "truncated image descriptor").with_kind(crate::ErrorKind::Truncated)
                })?;
                at = skip_sub_blocks(bytes, at + 11 + color_table(flags))?;
            }
            _ => return Err(corrupt(CODEC, "unknown block")),
        }
    }
    Ok(())
}
