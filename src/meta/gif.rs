use super::util::corrupt;
use super::{Kind, Segment};
use crate::Result;

const CODEC: &str = "gif metadata";

/// The end of the sub-block chain starting at `at`, including the terminator.
fn skip_sub_blocks(bytes: &[u8], mut at: usize) -> Result<usize> {
    loop {
        let len = usize::from(*bytes.get(at).ok_or_else(|| corrupt(CODEC, "truncated sub-block"))?);
        at += 1 + len;
        if len == 0 {
            return Ok(at);
        }
        if at > bytes.len() {
            return Err(corrupt(CODEC, "truncated sub-block"));
        }
    }
}

fn color_table(flags: u8) -> usize {
    if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 7) + 1) }
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let flags = *bytes.get(10).ok_or_else(|| corrupt(CODEC, "truncated header"))?;
    let mut at = 13 + color_table(flags);
    while let Some(&introducer) = bytes.get(at) {
        match introducer {
            0x3B => return Ok(()),
            0x21 => {
                let label = *bytes.get(at + 1).ok_or_else(|| corrupt(CODEC, "truncated extension"))?;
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
                        let id_len =
                            usize::from(*bytes.get(at + 2).ok_or_else(|| corrupt(CODEC, "truncated extension"))?);
                        let id_end = at + 3 + id_len;
                        let id = bytes
                            .get(at + 3..id_end)
                            .ok_or_else(|| corrupt(CODEC, "truncated extension"))?;
                        let end = skip_sub_blocks(bytes, id_end)?;
                        let kind = match id {
                            b"XMP DataXMP" => Some((Kind::Xmp, "XMP DataXMP")),
                            b"ICCRGBG1012" => Some((Kind::Icc, "ICCRGBG1012")),
                            _ => None,
                        };
                        if let Some((kind, label)) = kind {
                            out.push(Segment {
                                kind,
                                label,
                                range: at..end,
                                payload: id_end..end,
                            });
                        }
                        at = end;
                    }
                    _ => at = skip_sub_blocks(bytes, at + 2)?,
                }
            }
            0x2C => {
                let flags = *bytes
                    .get(at + 9)
                    .ok_or_else(|| corrupt(CODEC, "truncated image descriptor"))?;
                at = skip_sub_blocks(bytes, at + 11 + color_table(flags))?;
            }
            _ => return Err(corrupt(CODEC, "unknown block")),
        }
    }
    Ok(())
}
