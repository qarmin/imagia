use super::broken;
use crate::{Error, Result, prelude::*};

const TAG_SUB_IFDS: u64 = 330;
const TAG_EXIF_IFD: u64 = 34665;
const TAG_GPS_IFD: u64 = 34853;
const TAG_INTEROP_IFD: u64 = 40965;

/// The IFD chain and the sub-IFDs (`SubIFDs`, Exif, GPS, interoperability) stay inside the file and have no loop, every entry's out-of-line value lies inside the file, and so does every strip and tile (offset plus byte count).
pub(super) fn check(bytes: &[u8]) -> Result<()> {
    anomalies(bytes).into_iter().next().map_or(Ok(()), Err)
}

/// Every out-of-line value and every strip or tile list outside the file, then the structural error that ended the walk, if any.
pub(super) fn anomalies(bytes: &[u8]) -> Vec<Error> {
    let mut found = Vec::new();
    if let Err(error) = walk(bytes, &mut found) {
        found.push(error);
    }
    found
}

fn walk(bytes: &[u8], found: &mut Vec<Error>) -> Result<()> {
    let bad = |m: &str| broken("tiff", m);
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(bad("bad byte order mark")),
    };
    let u16_at = |at: usize| -> Result<u64> {
        let b = bytes
            .get(at..at + 2)
            .ok_or_else(|| bad("truncated IFD").with_kind(crate::ErrorKind::Truncated))?;
        Ok(u64::from(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }))
    };
    let u32_at = |at: usize| -> Result<u64> {
        let b: [u8; 4] = bytes
            .get(at..at + 4)
            .ok_or_else(|| bad("truncated IFD").with_kind(crate::ErrorKind::Truncated))?
            .try_into()
            .unwrap_or_default();
        Ok(u64::from(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }))
    };
    let u64_at = |at: usize| -> Result<u64> {
        let b: [u8; 8] = bytes
            .get(at..at + 8)
            .ok_or_else(|| bad("truncated IFD").with_kind(crate::ErrorKind::Truncated))?
            .try_into()
            .unwrap_or_default();
        Ok(if little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    };
    let big = match u16_at(2)? {
        42 => false,
        43 => true,
        _ => return Err(bad("bad version")),
    };
    let (first, inline) = if big { (u64_at(8)?, 8) } else { (u32_at(4)?, 4) };
    let entry_len = if big { 20 } else { 12 };
    let mut seen = Vec::new();
    let mut pending = vec![first];
    while let Some(next) = pending.pop() {
        if next == 0 {
            continue;
        }
        if seen.contains(&next) {
            return Err(bad("loop in the IFD chain"));
        }
        seen.push(next);
        let at = usize::try_from(next).map_err(|_| bad("IFD offset out of range"))?;
        let (count, head) = if big { (u64_at(at)?, 8) } else { (u16_at(at)?, 2) };
        let entries = at + head;
        let mut chunks: [Vec<u64>; 4] = Default::default();
        for i in 0..usize::try_from(count).map_err(|_| bad("too many entries"))? {
            let entry = entries + i * entry_len;
            let kind = u16_at(entry + 2)?;
            let (n, value) = if big {
                (u64_at(entry + 4)?, entry + 12)
            } else {
                (u32_at(entry + 4)?, entry + 8)
            };
            let unit = match kind {
                1 | 2 | 6 | 7 | 16 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 | 17 | 18 => 8,
                _ => continue,
            };
            let total = n.checked_mul(unit).ok_or_else(|| bad("entry too large"))?;
            let data = if total > inline {
                let offset = if big { u64_at(value)? } else { u32_at(value)? };
                if offset.checked_add(total).is_none_or(|end| end > bytes.len() as u64) {
                    found.push(bad("entry value outside the file").with_kind(crate::ErrorKind::Truncated));
                    continue;
                }
                usize::try_from(offset).map_err(|_| bad("entry offset out of range"))?
            } else {
                value
            };
            let tag = u16_at(entry)?;
            if matches!(tag, TAG_SUB_IFDS | TAG_EXIF_IFD | TAG_GPS_IFD | TAG_INTEROP_IFD)
                && matches!(kind, 4 | 13 | 16 | 18)
            {
                for k in 0..usize::try_from(n).map_err(|_| bad("too many entries"))? {
                    let at = data + k * usize::try_from(unit).unwrap_or(1);
                    pending.push(if unit == 8 { u64_at(at)? } else { u32_at(at)? });
                }
                continue;
            }
            let slot = match tag {
                273 => 0,
                279 => 1,
                324 => 2,
                325 => 3,
                _ => continue,
            };
            let width = usize::try_from(unit).unwrap_or(1);
            if !matches!(kind, 3 | 4 | 16) {
                continue;
            }
            for k in 0..usize::try_from(n).map_err(|_| bad("too many entries"))? {
                let at = data + k * width;
                chunks[slot].push(match width {
                    2 => u16_at(at)?,
                    4 => u32_at(at)?,
                    _ => u64_at(at)?,
                });
            }
        }
        for (offsets, lengths) in [(&chunks[0], &chunks[1]), (&chunks[2], &chunks[3])] {
            if offsets.len() == lengths.len()
                && offsets
                    .iter()
                    .zip(lengths)
                    .any(|(&o, &l)| o.checked_add(l).is_none_or(|end| end > bytes.len() as u64))
            {
                found.push(bad("strip or tile outside the file").with_kind(crate::ErrorKind::Truncated));
            }
        }
        let link = entries + usize::try_from(count).map_err(|_| bad("too many entries"))? * entry_len;
        pending.push(if big { u64_at(link)? } else { u32_at(link)? });
    }
    Ok(())
}
