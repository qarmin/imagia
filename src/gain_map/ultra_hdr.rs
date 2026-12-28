//! Ultra HDR JPEG reader: the pictures of the MPF index and the gain map parameters of the second one.

use super::{CODEC, Error, GainMapImage, GainMapMetadata, Result};
use crate::prelude::*;

const APP2: u8 = 0xE2;
const SOS: u8 = 0xDA;
const EOI: u8 = 0xD9;
const MPF_SIGNATURE: &[u8] = b"MPF\0";
const ISO_SIGNATURE: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
const MP_ENTRY_TAG: usize = 0xB002;
const MP_ENTRY_LEN: usize = 16;

/// Marker, offset and body of every segment before the first scan.
fn header_segments(bytes: &[u8]) -> impl Iterator<Item = (u8, usize, &[u8])> {
    let mut at = 2;
    core::iter::from_fn(move || {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let &[0xFF, marker, high, low] = bytes.get(at..at + 4)? else {
            return None;
        };
        if matches!(marker, SOS | EOI) {
            return None;
        }
        let body_at = at + 4;
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
        Some((marker, body_at, bytes.get(body_at..at)?))
    })
}

struct MpIndex<'a> {
    tiff: &'a [u8],
    big_endian: bool,
}

impl MpIndex<'_> {
    fn u16(&self, at: usize) -> Option<usize> {
        let b = self.tiff.get(at..)?.first_chunk()?;
        let v = if self.big_endian {
            u16::from_be_bytes(*b)
        } else {
            u16::from_le_bytes(*b)
        };
        Some(usize::from(v))
    }

    fn u32(&self, at: usize) -> Option<usize> {
        let b = self.tiff.get(at..)?.first_chunk()?;
        let v = if self.big_endian {
            u32::from_be_bytes(*b)
        } else {
            u32::from_le_bytes(*b)
        };
        usize::try_from(v).ok()
    }

    /// Offset (from the start of this index) and length of every picture after the primary one.
    fn secondary_pictures(&self) -> Option<Vec<(usize, usize)>> {
        let ifd = self.u32(4)?;
        let entry = (0..self.u16(ifd)?)
            .map(|i| ifd + 2 + 12 * i)
            .find(|&at| self.u16(at) == Some(MP_ENTRY_TAG))?;
        let (length, data) = (self.u32(entry + 4)?, self.u32(entry + 8)?);
        (1..length / MP_ENTRY_LEN)
            .map(|i| data + i * MP_ENTRY_LEN)
            .map(|at| Some((self.u32(at + 8)?, self.u32(at + 4)?)))
            .collect()
    }
}

/// The JPEG streams after the primary one that the MPF index (APP2 `MPF\0`) lists.
fn mpf_pictures(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let (base, tiff) = header_segments(bytes)
        .filter(|(marker, ..)| *marker == APP2)
        .find_map(|(_, at, body)| Some((at + MPF_SIGNATURE.len(), body.strip_prefix(MPF_SIGNATURE)?)))?;
    let big_endian = match tiff.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let pictures = MpIndex { tiff, big_endian }.secondary_pictures()?;
    let picture = |(offset, len): (usize, usize)| {
        let start = base.checked_add(offset)?;
        let stream = bytes.get(start..start.saturating_add(len).min(bytes.len()))?;
        stream.starts_with(&[0xFF, 0xD8]).then_some(stream)
    };
    Some(pictures.into_iter().filter_map(picture).collect())
}

/// The stream that starts right after an end of image marker, for files without a usable index.
fn appended_picture(bytes: &[u8]) -> Option<&[u8]> {
    let end = bytes.windows(5).position(|w| w == [0xFF, 0xD9, 0xFF, 0xD8, 0xFF])?;
    bytes.get(end + 2..)
}

/// The gain map parameters of a picture; the ISO segment wins over the XMP packet, as in libultrahdr.
fn gain_map_metadata(picture: &[u8]) -> Result<GainMapMetadata> {
    let iso = header_segments(picture)
        .filter(|(marker, ..)| *marker == APP2)
        .find_map(|(_, _, body)| body.strip_prefix(ISO_SIGNATURE));
    if let Some(iso) = iso {
        return GainMapMetadata::from_iso21496_binary(iso);
    }
    let xmp = crate::metadata(picture)?
        .xmp
        .ok_or_else(|| Error::corrupt(CODEC, "the gain map image has no gain map metadata"))?;
    GainMapMetadata::from_xmp(&xmp)
}

/// Reads an Ultra HDR JPEG: the primary image is the base, the gain map is the first further image (found through the MPF index, else by
/// the next SOI) with gain map parameters, as ISO 21496-1 metadata in APP2 or as `hdrgm` XMP.
pub fn decode_gain_map_jpeg(bytes: &[u8]) -> Result<GainMapImage> {
    let mut pictures = mpf_pictures(bytes).unwrap_or_default();
    if pictures.is_empty() {
        pictures.extend(appended_picture(bytes));
    }
    let mut failure = Error::corrupt(CODEC, "no second image in the JPEG");
    for picture in pictures {
        match gain_map_metadata(picture) {
            Ok(metadata) => {
                return Ok(GainMapImage {
                    base: crate::decode(bytes)?,
                    gain_map: crate::decode(picture)?,
                    metadata,
                });
            }
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{ColorType, Encode, Image};

    fn jpeg(width: u32, segments: &[(&[u8], &[u8])]) -> Vec<u8> {
        let gray = Image::from_u8(width, 8, ColorType::Gray, vec![255; width as usize * 8]).unwrap();
        let file = gray.encode(Encode::JPEG_DEFAULT).unwrap();
        let mut out = file[..2].to_vec();
        for (signature, body) in segments {
            out.extend_from_slice(&[0xFF, APP2]);
            out.extend_from_slice(&((2 + signature.len() + body.len()) as u16).to_be_bytes());
            out.extend_from_slice(signature);
            out.extend_from_slice(body);
        }
        out.extend_from_slice(&file[2..]);
        out
    }

    /// A little-endian index with an entry for the primary picture and one for each `(offset, length)`.
    fn mp_index(pictures: &[(usize, usize)]) -> Vec<u8> {
        let mut out = b"II\x2A\0\x08\0\0\0\x01\0\x02\xB0\x07\0".to_vec();
        out.extend_from_slice(&((1 + pictures.len()) as u32 * 16).to_le_bytes());
        out.extend_from_slice(&26u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        for &(offset, len) in [(0, 0)].iter().chain(pictures) {
            for field in [0, len as u32, offset as u32, 0] {
                out.extend_from_slice(&field.to_le_bytes());
            }
        }
        out
    }

    fn iso_metadata() -> Vec<u8> {
        let mut out = vec![0; 5];
        for number in [0u32, 1, 2, 1, 0, 1, 2, 1, 1, 1, 0, 1, 0, 1] {
            out.extend_from_slice(&number.to_be_bytes());
        }
        out
    }

    #[test]
    fn iso_metadata_of_an_appended_picture_is_used() {
        let mut file = jpeg(16, &[]);
        file.extend(jpeg(8, &[(ISO_SIGNATURE, &iso_metadata())]));
        let pair = decode_gain_map_jpeg(&file).unwrap();
        assert_eq!((pair.base.width(), pair.gain_map.width()), (16, 8));
        assert_eq!(
            (pair.metadata.max_log2, pair.metadata.hdr_capacity_max),
            ([2.0; 3], 2.0)
        );
        assert!(pair.to_hdr(1.0).unwrap().data().iter().all(|v| (v - 4.0).abs() < 0.1));
    }

    #[test]
    fn the_gain_map_is_found_behind_another_picture() {
        let preview = jpeg(24, &[]);
        let map = jpeg(8, &[(ISO_SIGNATURE, &iso_metadata())]);
        let primary_len = jpeg(16, &[(MPF_SIGNATURE, &mp_index(&[(0, 0), (0, 0)]))]).len();
        // offsets count from the byte after the signature: SOI, marker, length and signature are 10 bytes
        let first = primary_len - 10;
        let index = mp_index(&[(first, preview.len()), (first + preview.len(), map.len())]);
        let file = [jpeg(16, &[(MPF_SIGNATURE, &index)]), preview, map].concat();
        assert_eq!(decode_gain_map_jpeg(&file).unwrap().gain_map.width(), 8);
    }

    #[test]
    fn a_picture_without_gain_map_parameters_is_an_error() {
        let file = [jpeg(16, &[]), jpeg(8, &[])].concat();
        assert!(
            decode_gain_map_jpeg(&file)
                .unwrap_err()
                .to_string()
                .contains("no gain map metadata")
        );
        decode_gain_map_jpeg(&jpeg(16, &[])).unwrap_err();
    }
}
