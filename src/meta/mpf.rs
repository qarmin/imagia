//! The Multi-Picture Format index (CIPA DC-007) of JPEG files that carry further pictures behind the first one (gain
//! maps, previews, stereo pairs). It stores the size of the first picture and the distance from the index to the others,
//! so it has to follow when metadata segments between them grow or disappear.

const PREFIX: &[u8] = b"MPF\0";
const TAG_MP_ENTRY: u16 = 0xB002;
const ENTRY_SIZE: usize = 16;
const SIZE_AT: usize = 4;
const OFFSET_AT: usize = 8;

struct Index {
    /// Position of the TIFF header the offsets are relative to.
    base: usize,
    little: bool,
    /// Position and number of the `MPEntry` records.
    entries: usize,
    count: usize,
}

impl Index {
    fn find(file: &[u8]) -> Option<Self> {
        let mut at = 2;
        loop {
            let &[0xFF, marker] = file.get(at..at + 2)? else {
                return None;
            };
            match marker {
                0xFF => at += 1,
                0x01 | 0xD0..=0xD8 => at += 2,
                0xD9 | 0xDA => return None,
                _ => {
                    let len = usize::from(u16::from_be_bytes([*file.get(at + 2)?, *file.get(at + 3)?]));
                    if marker == 0xE2 && file.get(at + 4..at + 8) == Some(PREFIX) {
                        return Self::parse(file, at + 8, at + 2 + len);
                    }
                    at += 2 + len;
                }
            }
        }
    }

    fn parse(file: &[u8], base: usize, end: usize) -> Option<Self> {
        let little = match file.get(base..base + 4)? {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return None,
        };
        let mut index = Self {
            base,
            little,
            entries: 0,
            count: 0,
        };
        let ifd = base.checked_add(index.u32(file, base + 4)? as usize)?;
        let tags = usize::from(index.u16(file, ifd)?);
        let field = (0..tags)
            .map(|i| ifd + 2 + 12 * i)
            .find(|&at| index.u16(file, at) == Some(TAG_MP_ENTRY))?;
        let size = index.u32(file, field + 4)? as usize;
        index.entries = base.checked_add(index.u32(file, field + 8)? as usize)?;
        index.count = size / ENTRY_SIZE;
        (index.entries.checked_add(size)? <= end.min(file.len())).then_some(index)
    }

    fn u16(&self, file: &[u8], at: usize) -> Option<u16> {
        let raw = file.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(raw)
        } else {
            u16::from_be_bytes(raw)
        })
    }

    fn u32(&self, file: &[u8], at: usize) -> Option<u32> {
        let raw = file.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(raw)
        } else {
            u32::from_be_bytes(raw)
        })
    }

    /// Adds `delta` to the number at `at`.
    fn shift(&self, file: &mut [u8], at: usize, delta: i64) {
        if let Some(value) = self.u32(file, at)
            && let Ok(new) = u32::try_from(i64::from(value) + delta)
        {
            file[at..at + 4].copy_from_slice(&if self.little {
                new.to_le_bytes()
            } else {
                new.to_be_bytes()
            });
        }
    }
}

/// Corrects the index of `new`, which is `old` with other segments in front of the first scan. An index that did not
/// lead to pictures before is left alone.
pub(crate) fn follow_moved_pictures(old: &[u8], new: &mut [u8]) {
    let (Some(before), Some(after)) = (Index::find(old), Index::find(new)) else {
        return;
    };
    let grown = new.len() as i64 - old.len() as i64;
    let index_moved = after.base as i64 - before.base as i64;
    let points_at_picture = |record: usize| {
        before
            .u32(old, record + OFFSET_AT)
            .and_then(|offset| before.base.checked_add(offset as usize))
            .and_then(|at| old.get(at..at + 2))
            == Some(&[0xFF, 0xD8])
    };
    for i in 0..before.count.min(after.count) {
        let (old_record, record) = (before.entries + i * ENTRY_SIZE, after.entries + i * ENTRY_SIZE);
        if i == 0 {
            after.shift(new, record + SIZE_AT, grown);
        } else if points_at_picture(old_record) {
            after.shift(new, record + OFFSET_AT, grown - index_moved);
        }
    }
}
