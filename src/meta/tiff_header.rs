//! The smallest piece of TIFF parsing the container layer needs: the orientation tag of an EXIF block.

use crate::prelude::*;

const ORIENTATION: u16 = 0x0112;

fn u16_at(b: &[u8], at: usize, little: bool) -> Option<u16> {
    let v: [u8; 2] = crate::slices::part(b, at, 2)?.try_into().ok()?;
    Some(if little {
        u16::from_le_bytes(v)
    } else {
        u16::from_be_bytes(v)
    })
}

fn u32_at(b: &[u8], at: usize, little: bool) -> Option<u32> {
    let v: [u8; 4] = crate::slices::part(b, at, 4)?.try_into().ok()?;
    Some(if little {
        u32::from_le_bytes(v)
    } else {
        u32::from_be_bytes(v)
    })
}

/// The orientation (1..=8) in the first IFD of the classic TIFF block `tiff`.
pub(crate) fn orientation(tiff: &[u8]) -> Option<u16> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let ifd = usize::try_from(u32_at(tiff, 4, little)?).ok()?;
    let count = usize::from(u16_at(tiff, ifd, little)?);
    (0..count).find_map(|i| {
        let entry = ifd.checked_add(2 + i * 12)?;
        if u16_at(tiff, entry, little)? != ORIENTATION || u16_at(tiff, entry + 2, little)? != 3 {
            return None;
        }
        u16_at(tiff, entry + 8, little).filter(|v| (1..=8).contains(v))
    })
}

/// A little-endian TIFF block whose only tag is the orientation.
pub(crate) fn minimal_exif(orientation: u16) -> Vec<u8> {
    let mut out = b"II*\0\x08\0\0\0\x01\0".to_vec();
    out.extend_from_slice(&ORIENTATION.to_le_bytes());
    out.extend_from_slice(&3_u16.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&orientation.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(&[0; 4]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_block_reads_back() {
        for o in 1..=8 {
            assert_eq!(orientation(&minimal_exif(o)), Some(o));
        }
        assert_eq!(orientation(b"II*\0"), None);
    }
}
