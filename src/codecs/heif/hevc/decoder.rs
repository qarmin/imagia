//! Decoding of complete pictures from HEVC Annex B bitstreams.

use alloc::sync::Arc;

use crate::{
    codecs::heif::hevc::{
        Error,
        motion::{InterSlice, RefPicture},
        nal::{NalUnit, NalUnitType, split_annex_b},
        params::ParameterSets,
        recon::{Frame, Reconstructor},
        refs::{CurrentReferences, PictureBuffer},
        sei::{PictureHash, parse_picture_hash},
        slice::{SliceHeader, SliceType},
        syntax::{Picture, decode_slice_segment},
    },
    prelude::*,
};

/// Options for [`decode_picture`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DecodeOptions {
    /// Skip the in-loop filters (deblocking and SAO). Useful for debugging.
    pub skip_loop_filters: bool,
    /// Check the decoded picture against the hash SEI message, when the stream has one, and
    /// fail with [`Error::HashMismatch`] if it differs.
    pub verify_hash: bool,
    /// Maximum picture size, in luma samples, accepted before allocating memory (protects
    /// against malicious streams). `0` means [`DEFAULT_MAX_PIXELS`].
    pub max_pixels: u64,
    /// Upper bound of the threads of the in-loop filters of a large picture; 0 uses all CPUs, 1 stays on the calling thread.
    pub threads: usize,
    /// Keep what a damaged stream gives: units and slices that fail are left out, their area stays mid gray.
    pub conceal: bool,
}

/// A picture decoded with [`DecodeOptions::conceal`].
pub struct Concealed {
    pub frame: Frame,
    /// Leading luma rows that are the same as in the undamaged picture.
    pub valid_rows: u32,
}

/// Luma rows above a missing CTB that its loop filters would have changed: deblocking changes 3 luma rows or 1 chroma
/// row, SAO reads one more row of either.
const FILTER_REACH: u32 = 4;

/// Default limit on the picture size: 2^27 luma samples (e.g. 16384×8192), well above the
/// largest HEVC level (8192×4320) and HEIF tiles.
pub const DEFAULT_MAX_PIXELS: u64 = 1 << 27;

/// Result of the decoded picture hash check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashCheck {
    /// The stream has no decoded picture hash for this picture, or checking was not requested.
    NotChecked,
    /// The decoded picture matches the hash (MD5, CRC or checksum).
    Verified(&'static str),
}

/// Decodes the first picture of an HEVC Annex B bitstream (as produced by
/// `heifer_isobmff::HeifFile::hevc_bitstream`), cropped to its conformance window.
pub fn decode_picture(stream: &[u8], options: DecodeOptions) -> Result<Frame, Error> {
    decode_picture_checked(stream, options).map(|(frame, _)| frame)
}

/// Like [`decode_picture`], also reporting whether the decoded picture hash was verified.
pub fn decode_picture_checked(stream: &[u8], options: DecodeOptions) -> Result<(Frame, HashCheck), Error> {
    StreamDecoder::still(options)
        .decode(stream)?
        .map(|(picture, check)| (picture.frame, check))
        .ok_or(NO_PICTURE)
}

/// The first picture of a damaged stream, as far as it can be decoded; fails when no CTB can.
pub fn decode_picture_concealed(stream: &[u8], mut options: DecodeOptions) -> Result<Concealed, Error> {
    options.conceal = true;
    StreamDecoder::still(options)
        .decode(stream)?
        .map(|(picture, _)| picture)
        .ok_or(NO_PICTURE)
}

const NO_PICTURE: Error = Error::Invalid("no slice in bitstream");

/// Pictures in a row that a stream may hold without showing them: they cost time but no limit on the output counts them.
const MAX_HIDDEN: u32 = 16;

/// Deepest samples the 16-bit intermediate values of motion compensation hold.
const MAX_INTER_BIT_DEPTH: u8 = 12;

/// Decodes the pictures of a stream one by one.
#[derive(Debug, Default)]
pub struct StreamDecoder {
    options: DecodeOptions,
    sets: ParameterSets,
    /// `None` when the pictures are stills nothing refers to.
    buffer: Option<PictureBuffer>,
    /// Pictures decoded since the last one that was shown.
    hidden: u32,
}

/// A picture being decoded.
struct Current<'a> {
    picture: Picture<'a>,
    recon: Reconstructor<'a>,
    poc: i32,
    references: CurrentReferences,
    /// `pic_output_flag`, only for sequences: a still is always wanted.
    shown: bool,
}

impl StreamDecoder {
    fn still(options: DecodeOptions) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    /// For pictures that may be predicted from earlier ones.
    pub fn sequence(options: DecodeOptions) -> Self {
        Self {
            options,
            buffer: Some(PictureBuffer::default()),
            ..Self::default()
        }
    }

    /// Decodes the first picture of `stream`, the next one in decoding order; `None` when it is not to be shown.
    pub fn decode(&mut self, stream: &[u8]) -> Result<Option<(Concealed, HashCheck)>, Error> {
        let Self {
            options,
            sets,
            buffer,
            hidden,
        } = self;
        let nals: Vec<NalUnit<'_>> = split_annex_b(stream)
            .map(NalUnit::parse)
            .filter(|nal| nal.is_ok() || !options.conceal)
            .collect::<Result<_, _>>()?;
        let first_slice = nals.iter().position(|n| n.header.unit_type.is_slice());
        let (before, after) = nals.split_at(first_slice.unwrap_or(nals.len()));
        let ends = |units: &[NalUnit<'_>]| units.iter().any(|n| n.header.unit_type == NalUnitType::EndOfSequence);
        if let Some(buffer) = buffer.as_mut().filter(|_| ends(before)) {
            buffer.end_sequence();
        }
        let picture = decode_next(&nals, *options, sets, buffer.as_mut(), hidden);
        if let Some(buffer) = buffer.as_mut().filter(|_| ends(after)) {
            buffer.end_sequence();
        }
        picture
    }
}

fn start_picture<'a>(
    header: &SliceHeader,
    sets: &'a ParameterSets,
    options: DecodeOptions,
    buffer: Option<&mut PictureBuffer>,
) -> Result<Option<Current<'a>>, Error> {
    let (pps, sps) = sets.get(usize::from(header.slice_pic_parameter_set_id))?;
    let max_pixels = if options.max_pixels == 0 {
        DEFAULT_MAX_PIXELS
    } else {
        options.max_pixels
    };
    if u64::from(sps.pic_width_in_luma_samples) * u64::from(sps.pic_height_in_luma_samples) > max_pixels {
        return Err(Error::Unimplemented("picture larger than the configured size limit"));
    }
    let shown = buffer.is_none() || header.pic_output_flag;
    let (poc, references) = match buffer {
        Some(buffer) => match buffer.start_picture(header.kind, header, sps, options.conceal)? {
            Some(started) => started,
            None => return Ok(None),
        },
        None => Default::default(),
    };
    Ok(Some(Current {
        picture: Picture::new(sps, pps),
        recon: Reconstructor::new(sps, pps),
        poc,
        references,
        shown,
    }))
}

fn inter_slice(header: &SliceHeader, current: &Current<'_>) -> Result<Option<Arc<InterSlice>>, Error> {
    if header.slice_type == SliceType::I {
        return Ok(None);
    }
    let sps = current.picture.sps;
    if sps.bit_depth_luma.max(sps.bit_depth_chroma) > MAX_INTER_BIT_DEPTH {
        return Err(Error::Unimplemented("inter prediction of more than 12 bits"));
    }
    let lists = current.references.lists(header, sps)?;
    Ok(Some(Arc::new(InterSlice::new(header, current.poc, lists))))
}

fn decode_next(
    nals: &[NalUnit<'_>],
    options: DecodeOptions,
    sets: &mut ParameterSets,
    mut buffer: Option<&mut PictureBuffer>,
    hidden: &mut u32,
) -> Result<Option<(Concealed, HashCheck)>, Error> {
    // Parameter sets are activated in stream order: those sent before the first slice are
    // used for the first picture (later ones may redefine the same IDs for following pictures).
    for nal in nals.iter().take_while(|n| !n.header.unit_type.is_slice()) {
        let added = sets.add(nal);
        if !options.conceal {
            added?;
        }
    }
    let sets = &*sets;

    let mut state: Option<Current<'_>> = None;
    let mut inter: Option<Arc<InterSlice>> = None;
    let mut previous: Option<SliceHeader> = None;
    let mut hash: Option<PictureHash> = None;
    let mut failure: Option<Error> = None;
    for nal in nals {
        match nal.header.unit_type {
            // The hash of a picture is sent in a suffix SEI after its slices.
            NalUnitType::SuffixSei if state.is_some() && hash.is_none() && options.verify_hash => {
                let components = if sets.sps.iter().flatten().any(|s| s.chroma_format_idc == 0) {
                    1
                } else {
                    3
                };
                hash = parse_picture_hash(&nal.rbsp, components)?;
                continue;
            }
            t if !t.is_slice() => continue,
            _ => {}
        }
        // first_slice_segment_in_pic_flag is the first bit.
        let first_in_pic = nal.rbsp.first().is_some_and(|b| b & 0x80 != 0);
        if first_in_pic && state.is_some() {
            break; // Only the first picture is decoded.
        }
        let header = match SliceHeader::parse(&nal.rbsp, &nal.header, sets, previous.as_ref()) {
            Err(e) if options.conceal => {
                failure.get_or_insert(e);
                continue;
            }
            header => header?,
        };
        let current = match &mut state {
            // §7.4.7.1: all slices of a picture use the same PPS
            Some(current)
                if !core::ptr::eq(
                    current.picture.pps,
                    sets.get(header.slice_pic_parameter_set_id.into())?.0,
                ) =>
            {
                let error = Error::Invalid("slices of one picture with different parameter sets");
                if !options.conceal {
                    return Err(error);
                }
                failure.get_or_insert(error);
                continue;
            }
            Some(current) => current,
            None => match start_picture(&header, sets, options, buffer.as_deref_mut())? {
                Some(started) => state.insert(started),
                None => return Ok(None),
            },
        };
        if !header.dependent_slice_segment_flag {
            inter = match inter_slice(&header, current) {
                Err(e) if options.conceal => {
                    failure.get_or_insert(e);
                    previous = Some(header);
                    continue;
                }
                slice => slice?,
            };
        }
        let Current {
            picture: pic, recon, ..
        } = current;
        pic.conceal = options.conceal;
        recon.start_slice(&header, inter.clone());
        let data = &nal.rbsp[header.header_size..];
        let decoded = decode_slice_segment(pic, &header, header.slice_qp_y(sets)?, data, inter.as_deref(), recon);
        if let Some(e) = decoded.err().or_else(|| recon.error.take()) {
            if !options.conceal {
                return Err(e);
            }
            failure.get_or_insert(e);
        }
        if !header.dependent_slice_segment_flag {
            previous = Some(header);
        }
    }
    let Some(Current {
        picture: pic,
        recon,
        poc,
        shown,
        ..
    }) = state
    else {
        return Err(failure.unwrap_or(NO_PICTURE));
    };
    if !pic.is_complete() && (!options.conceal || pic.decoded_ctbs == 0) {
        return Err(failure.unwrap_or(Error::Invalid("picture is incomplete")));
    }
    let sps = pic.sps;
    let top = sps.conf_win_offsets[2] * sps.chroma_subsampling().1;
    let complete_rows = pic.complete_rows();
    let valid_rows = if complete_rows == sps.pic_height_in_luma_samples {
        complete_rows
    } else {
        complete_rows.saturating_sub(FILTER_REACH)
    };
    let motion_width = pic.w4;
    let (frame, motion) = recon.finish(options.skip_loop_filters, options.threads);
    let check = match &hash {
        Some(expected) if !options.skip_loop_filters && !options.conceal => {
            if !expected.matches(&frame) {
                return Err(Error::HashMismatch(expected.kind()));
            }
            HashCheck::Verified(expected.kind())
        }
        _ => HashCheck::NotChecked,
    };
    let uncropped = sps.conf_win_offsets == [0; 4];
    let frame = match buffer {
        Some(buffer) => {
            let visible = shown.then(|| if uncropped { frame.clone() } else { frame.cropped(sps) });
            buffer.store(RefPicture::new(poc, frame, &motion, motion_width));
            let Some(visible) = visible else {
                *hidden += 1;
                if *hidden > MAX_HIDDEN {
                    return Err(Error::Invalid("too many pictures that are not shown"));
                }
                return Ok(None);
            };
            *hidden = 0;
            visible
        }
        // Most pictures have no conformance window: avoid copying them.
        None if uncropped => frame,
        None => frame.cropped(sps),
    };
    let valid_rows = valid_rows.saturating_sub(top).min(frame.heights[0]);
    Ok(Some((Concealed { frame, valid_rows }, check)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::heif::hevc::{
        params::tests::small_sps,
        slice::tests::{cra_slice, pps},
        testutil::BitWriter,
    };

    /// A valid slice that ends before the last coding tree unit.
    const SLICE_DATA: [[u8; 2]; 100] = [[0x01, 0x85]; 100];

    fn unit(kind: u8, body: &[u8]) -> Vec<u8> {
        [&[0, 0, 1, kind << 1, 1], body].concat()
    }

    /// The error for a picture whose second slice uses the picture parameter set `second`.
    fn error_with(second: u32) -> Error {
        let mut slice = BitWriter::default();
        slice.bit(false).bit(false).ue(second).bit(false).bits(3, 2).ue(2);
        slice.bits(5, 8).bit(true).bit(false).bit(false);
        slice.se(0).se(0).se(0).bit(false).bit(false);
        let stream = [
            unit(33, &small_sps()),
            unit(34, &pps(0)),
            unit(34, &pps(1)),
            unit(21, &[&cra_slice()[..], SLICE_DATA.as_flattened()].concat()),
            unit(21, &[&slice.finish()[..], SLICE_DATA.as_flattened()].concat()),
        ];
        decode_picture(&stream.concat(), DecodeOptions::default()).unwrap_err()
    }

    /// A picture whose `pic_output_flag` is off.
    fn hidden_picture() -> Vec<u8> {
        const DATA: [[u8; 2]; 200] = [[0x01, 0x43]; 200];
        let mut pps = BitWriter::default();
        pps.ue(0).ue(0).bit(false).bit(true).bits(0, 3).bit(false).bit(false);
        pps.ue(0).ue(0).se(0).bit(false).bit(false).bit(false);
        pps.se(0).se(0).bit(false).bit(false).bit(false).bit(false);
        pps.bit(false).bit(false);
        pps.bit(false).bit(false);
        pps.bit(false).bit(false).ue(0).bit(false).bit(false);
        let mut slice = BitWriter::default();
        slice.bit(true).bit(false).ue(0).ue(2).bit(false);
        slice.bit(false).bit(false).se(0);
        [
            unit(33, &small_sps()),
            unit(34, &pps.finish()),
            unit(19, &[&slice.finish()[..], DATA.as_flattened()].concat()),
        ]
        .concat()
    }

    #[test]
    fn a_stream_may_not_hide_pictures_for_ever() {
        let picture = hidden_picture();
        let mut decoder = StreamDecoder::sequence(DecodeOptions::default());
        for _ in 0..MAX_HIDDEN {
            assert!(decoder.decode(&picture).unwrap().is_none());
        }
        assert!(decoder.decode(&picture).is_err());
    }

    #[test]
    fn slices_of_a_picture_share_its_parameter_set() {
        let refused = Error::Invalid("slices of one picture with different parameter sets");
        assert_ne!(error_with(0), refused);
        assert_eq!(error_with(1), refused);
    }
}
