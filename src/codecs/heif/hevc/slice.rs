//! Slice segment header (H.265 §7.3.6.1).
//!
//! A picture is split into one or more slices; each starts with this header, followed by the
//! CABAC-coded slice data.

use crate::{
    codecs::heif::hevc::{
        Error,
        bitreader::BitReader,
        nal::{NalHeader, NalUnitType},
        params::{ParameterSets, Pps, Sps},
        refs::{LongTerm, PictureKind, ShortTermSet},
    },
    prelude::*,
};

/// `slice_type` (Table 7-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceType {
    /// Bi-predictive (0).
    B,
    /// Predictive (1).
    P,
    /// Intra (2).
    I,
}

/// Weight and offset of explicit weighted prediction (§7.4.7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weight {
    pub factor: i32,
    /// In steps of the bit depth of the picture.
    pub offset: i32,
}

/// `pred_weight_table()`: per list, reference index and colour component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredWeights {
    /// For luma and chroma.
    pub log2_denominator: [u8; 2],
    pub lists: [Vec<[Weight; 3]>; 2],
}

/// The part of the header only P and B slices have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterHeader {
    /// `num_ref_idx_l0_active_minus1 + 1` and the same for list 1 (0 in P slices).
    pub num_ref_idx: [u8; 2],
    /// `list_entry_l0` and `list_entry_l1`, when the lists are modified.
    pub list_entries: [Option<Vec<u8>>; 2],
    pub mvd_l1_zero_flag: bool,
    pub cabac_init_flag: bool,
    pub collocated_from_l0: bool,
    pub collocated_ref_idx: u8,
    pub weights: Option<PredWeights>,
    /// `MaxNumMergeCand`.
    pub max_num_merge_cand: u8,
}

impl Default for InterHeader {
    fn default() -> Self {
        Self {
            num_ref_idx: [0; 2],
            list_entries: [None, None],
            mvd_l1_zero_flag: false,
            cabac_init_flag: false,
            collocated_from_l0: true,
            collocated_ref_idx: 0,
            weights: None,
            max_num_merge_cand: 0,
        }
    }
}

impl InterHeader {
    fn parse(
        r: &mut BitReader<'_>,
        (sps, pps): (&Sps, &Pps),
        bi: bool,
        temporal_mvp: bool,
        total_references: usize,
    ) -> Result<Self, Error> {
        let sides = 1 + usize::from(bi);
        let mut h = Self {
            num_ref_idx: [pps.num_ref_idx_l0_default_active_minus1 + 1, 0],
            ..Self::default()
        };
        if bi {
            h.num_ref_idx[1] = pps.num_ref_idx_l1_default_active_minus1 + 1;
        }
        if r.flag()? {
            for count in &mut h.num_ref_idx[..sides] {
                *count = r.ue_max(14, "num_ref_idx_active_minus1")? as u8 + 1;
            }
        }
        if pps.lists_modification_present_flag && total_references > 1 {
            let bits = usize::BITS - (total_references - 1).leading_zeros();
            for side in 0..sides {
                if r.flag()? {
                    let entries = (0..h.num_ref_idx[side]).map(|_| r.bits(bits).map(|v| v as u8));
                    h.list_entries[side] = Some(entries.collect::<Result<_, _>>()?);
                }
            }
        }
        h.mvd_l1_zero_flag = bi && r.flag()?;
        h.cabac_init_flag = pps.cabac_init_present_flag && r.flag()?;
        if temporal_mvp {
            h.collocated_from_l0 = !bi || r.flag()?;
            let count = h.num_ref_idx[usize::from(!h.collocated_from_l0)];
            if count > 1 {
                h.collocated_ref_idx = r.ue_max(u32::from(count) - 1, "collocated_ref_idx")? as u8;
            }
        }
        if if bi {
            pps.weighted_bipred_flag
        } else {
            pps.weighted_pred_flag
        } {
            h.weights = Some(PredWeights::parse(r, sps, &h.num_ref_idx[..sides])?);
        }
        h.max_num_merge_cand = 5 - r.ue_max(4, "five_minus_max_num_merge_cand")? as u8;
        Ok(h)
    }
}

impl PredWeights {
    fn parse(r: &mut BitReader<'_>, sps: &Sps, counts: &[u8]) -> Result<Self, Error> {
        let chroma = sps.chroma_array_type() != 0;
        let high_precision = sps.range_extension.high_precision_offsets_enabled_flag;
        let half_range = |depth: u8| 1i32 << if high_precision { depth - 1 } else { 7 };
        let offset_shift = |depth: u8| if high_precision { 0 } else { depth - 8 };
        let (depth_y, depth_c) = (sps.bit_depth_luma, sps.bit_depth_chroma);
        let log2_luma = r.ue_max(7, "luma_log2_weight_denom")? as i32;
        let log2_chroma = if chroma {
            log2_luma + r.se_range(-log2_luma, 7 - log2_luma, "delta_chroma_log2_weight_denom")?
        } else {
            0
        };
        let mut lists = [Vec::new(), Vec::new()];
        for (list, &count) in lists.iter_mut().zip(counts) {
            let luma_flags = (0..count).map(|_| r.flag()).collect::<Result<Vec<_>, _>>()?;
            let chroma_flags = (0..count)
                .map(|_| Ok(chroma && r.flag()?))
                .collect::<Result<Vec<_>, Error>>()?;
            for (luma_coded, chroma_coded) in luma_flags.into_iter().zip(chroma_flags) {
                let default = |log2: i32| Weight {
                    factor: 1 << log2,
                    offset: 0,
                };
                let mut weights = [default(log2_luma), default(log2_chroma), default(log2_chroma)];
                if luma_coded {
                    let half = half_range(depth_y);
                    weights[0].factor += r.se_range(-128, 127, "delta_luma_weight")?;
                    weights[0].offset = r.se_range(-half, half - 1, "luma_offset")? << offset_shift(depth_y);
                }
                if chroma_coded {
                    let half = half_range(depth_c);
                    for w in &mut weights[1..] {
                        w.factor += r.se_range(-128, 127, "delta_chroma_weight")?;
                        let delta = r.se_range(-4 * half, 4 * (half - 1), "delta_chroma_offset")?;
                        let offset = half + delta - ((half * w.factor) >> log2_chroma);
                        w.offset = offset.clamp(-half, half - 1) << offset_shift(depth_c);
                    }
                }
                list.push(weights);
            }
        }
        Ok(Self {
            log2_denominator: [log2_luma as u8, log2_chroma as u8],
            lists,
        })
    }
}

/// A parsed slice segment header.
///
/// For dependent slice segments, the fields after `slice_segment_address` are copied from the
/// preceding independent slice segment, as required by the spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliceHeader {
    /// `first_slice_segment_in_pic_flag`.
    pub first_slice_segment_in_pic_flag: bool,
    /// `no_output_of_prior_pics_flag` (IRAP pictures only).
    pub no_output_of_prior_pics_flag: bool,
    /// `slice_pic_parameter_set_id`.
    pub slice_pic_parameter_set_id: u8,
    /// `dependent_slice_segment_flag`.
    pub dependent_slice_segment_flag: bool,
    /// `slice_segment_address`: address of the first CTB, in raster scan order.
    pub slice_segment_address: u32,
    /// `slice_type`.
    pub slice_type: SliceType,
    /// `pic_output_flag` (true when absent).
    pub pic_output_flag: bool,
    /// `colour_plane_id` (only with separate colour planes).
    pub colour_plane_id: u8,
    /// `slice_pic_order_cnt_lsb` (0 for IDR pictures).
    pub slice_pic_order_cnt_lsb: u32,
    pub kind: PictureKind,
    pub short_term: ShortTermSet,
    pub long_term: Vec<LongTerm>,
    pub slice_temporal_mvp_enabled_flag: bool,
    pub inter: InterHeader,
    /// `slice_sao_luma_flag`.
    pub slice_sao_luma_flag: bool,
    /// `slice_sao_chroma_flag`.
    pub slice_sao_chroma_flag: bool,
    /// `slice_qp_delta`.
    pub slice_qp_delta: i8,
    /// `slice_cb_qp_offset`.
    pub slice_cb_qp_offset: i8,
    /// `slice_cr_qp_offset`.
    pub slice_cr_qp_offset: i8,
    /// `cu_chroma_qp_offset_enabled_flag`.
    pub cu_chroma_qp_offset_enabled_flag: bool,
    /// `slice_deblocking_filter_disabled_flag` (inherited from the PPS when not overridden).
    pub slice_deblocking_filter_disabled_flag: bool,
    /// `slice_beta_offset_div2` (inherited from the PPS when not overridden).
    pub slice_beta_offset_div2: i8,
    /// `slice_tc_offset_div2` (inherited from the PPS when not overridden).
    pub slice_tc_offset_div2: i8,
    /// `slice_loop_filter_across_slices_enabled_flag` (inherited from the PPS when absent).
    pub slice_loop_filter_across_slices_enabled_flag: bool,
    /// `entry_point_offset_minus1[i] + 1`: sizes in bytes of each substream (tile or CTB row),
    /// counted in the NAL unit *including* emulation prevention bytes (§7.4.7.1).
    pub entry_point_offsets: Vec<u32>,
    /// Size of the header in bytes, i.e. offset of the slice data in the RBSP.
    pub header_size: usize,
}

impl SliceHeader {
    /// Parses the slice segment header at the start of a slice NAL unit's RBSP.
    ///
    /// `previous` is the last independent slice segment header of the same picture, needed for
    /// dependent slice segments.
    pub fn parse(
        rbsp: &[u8],
        nal: &NalHeader,
        sets: &ParameterSets,
        previous: Option<&SliceHeader>,
    ) -> Result<Self, Error> {
        let nal_type = match nal.unit_type {
            NalUnitType::IrapSlice(t) | NalUnitType::OtherSlice(t) => t,
            _ => return Err(Error::Invalid("not a slice NAL unit")),
        };
        let mut r = BitReader::new(rbsp);
        let first_slice_segment_in_pic_flag = r.flag()?;
        let no_output_of_prior_pics_flag = matches!(nal.unit_type, NalUnitType::IrapSlice(_)) && r.flag()?;
        let pps_id = r.ue_max(63, "slice_pic_parameter_set_id")?;
        let (pps, sps) = sets.get(pps_id as usize)?;

        let mut dependent_slice_segment_flag = false;
        let mut slice_segment_address = 0;
        if !first_slice_segment_in_pic_flag {
            if pps.dependent_slice_segments_enabled_flag {
                dependent_slice_segment_flag = r.flag()?;
            }
            let (w, h) = sps.pic_size_in_ctbs();
            let pic_size_in_ctbs = w * h;
            let bits = u32::BITS - (pic_size_in_ctbs - 1).leading_zeros(); // Ceil(Log2(PicSizeInCtbsY))
            slice_segment_address = r.bits(bits)?;
            if slice_segment_address >= pic_size_in_ctbs {
                return Err(Error::Invalid("slice_segment_address out of range"));
            }
        }

        let mut h = if dependent_slice_segment_flag {
            let prev = previous.ok_or(Error::Invalid("dependent slice segment without a preceding slice"))?;
            Self {
                first_slice_segment_in_pic_flag,
                dependent_slice_segment_flag,
                slice_segment_address,
                entry_point_offsets: Vec::new(),
                header_size: 0,
                ..prev.clone()
            }
        } else {
            r.skip(usize::from(pps.num_extra_slice_header_bits))?; // slice_reserved_flag
            let slice_type = match r.ue_max(2, "slice_type")? {
                0 => SliceType::B,
                1 => SliceType::P,
                _ => SliceType::I,
            };
            let pic_output_flag = !pps.output_flag_present_flag || r.flag()?;
            let colour_plane_id = if sps.separate_colour_plane_flag {
                r.bits(2)? as u8
            } else {
                0
            };

            let mut slice_pic_order_cnt_lsb = 0;
            let mut short_term = ShortTermSet::default();
            let mut long_term = Vec::new();
            let mut slice_temporal_mvp_enabled_flag = false;
            let is_idr = nal_type == 19 || nal_type == 20;
            if !is_idr {
                slice_pic_order_cnt_lsb = r.bits(u32::from(sps.log2_max_pic_order_cnt_lsb))?;
                let sets = &sps.short_term_ref_pic_sets;
                let short_term_ref_pic_set_sps_flag = r.flag()?;
                short_term = if !short_term_ref_pic_set_sps_flag {
                    ShortTermSet::parse(&mut r, sets, true)?
                } else {
                    let index = if sets.len() > 1 {
                        r.bits(usize::BITS - (sets.len() - 1).leading_zeros())?
                    } else {
                        0
                    };
                    sets.get(index as usize)
                        .cloned()
                        .ok_or(Error::Invalid("short_term_ref_pic_set_idx out of range"))?
                };
                if sps.long_term_ref_pics_present_flag {
                    long_term = parse_long_term_refs(&mut r, sps)?;
                }
                if sps.sps_temporal_mvp_enabled_flag {
                    slice_temporal_mvp_enabled_flag = r.flag()?;
                }
            }

            let (mut slice_sao_luma_flag, mut slice_sao_chroma_flag) = (false, false);
            if sps.sample_adaptive_offset_enabled_flag {
                slice_sao_luma_flag = r.flag()?;
                if sps.chroma_array_type() != 0 {
                    slice_sao_chroma_flag = r.flag()?;
                }
            }

            let inter = if slice_type == SliceType::I {
                InterHeader::default()
            } else {
                let short = short_term.before.iter().chain(&short_term.after);
                let total = short.filter(|d| d.used).count() + long_term.iter().filter(|l| l.used).count();
                let bi = slice_type == SliceType::B;
                InterHeader::parse(&mut r, (sps, pps), bi, slice_temporal_mvp_enabled_flag, total)?
            };

            let qp_bd_offset = 6 * (i32::from(sps.bit_depth_luma) - 8);
            let init_qp = 26 + i32::from(pps.init_qp_minus26);
            let slice_qp_delta = r.se_range(-qp_bd_offset - init_qp, 51 - init_qp, "slice_qp_delta")? as i8;

            let (mut slice_cb_qp_offset, mut slice_cr_qp_offset) = (0, 0);
            if pps.pps_slice_chroma_qp_offsets_present_flag {
                slice_cb_qp_offset = r.se_range(-12, 12, "slice_cb_qp_offset")? as i8;
                slice_cr_qp_offset = r.se_range(-12, 12, "slice_cr_qp_offset")? as i8;
                if !(-12..=12).contains(&(pps.pps_cb_qp_offset + slice_cb_qp_offset))
                    || !(-12..=12).contains(&(pps.pps_cr_qp_offset + slice_cr_qp_offset))
                {
                    return Err(Error::Invalid("chroma QP offset out of range"));
                }
            }
            let cu_chroma_qp_offset_enabled_flag =
                pps.range_extension.diff_cu_chroma_qp_offset_depth.is_some() && r.flag()?;

            let deblocking_filter_override_flag = pps.deblocking_filter_override_enabled_flag && r.flag()?;
            let mut slice_deblocking_filter_disabled_flag = pps.pps_deblocking_filter_disabled_flag;
            let mut slice_beta_offset_div2 = pps.pps_beta_offset_div2;
            let mut slice_tc_offset_div2 = pps.pps_tc_offset_div2;
            if deblocking_filter_override_flag {
                slice_deblocking_filter_disabled_flag = r.flag()?;
                if !slice_deblocking_filter_disabled_flag {
                    slice_beta_offset_div2 = r.se_range(-6, 6, "slice_beta_offset_div2")? as i8;
                    slice_tc_offset_div2 = r.se_range(-6, 6, "slice_tc_offset_div2")? as i8;
                }
            }
            let mut slice_loop_filter_across_slices_enabled_flag = pps.pps_loop_filter_across_slices_enabled_flag;
            if pps.pps_loop_filter_across_slices_enabled_flag
                && (slice_sao_luma_flag || slice_sao_chroma_flag || !slice_deblocking_filter_disabled_flag)
            {
                slice_loop_filter_across_slices_enabled_flag = r.flag()?;
            }

            Self {
                first_slice_segment_in_pic_flag,
                no_output_of_prior_pics_flag,
                slice_pic_parameter_set_id: pps_id as u8,
                dependent_slice_segment_flag,
                slice_segment_address,
                slice_type,
                pic_output_flag,
                colour_plane_id,
                slice_pic_order_cnt_lsb,
                kind: PictureKind::new(nal_type, nal.temporal_id),
                short_term,
                long_term,
                slice_temporal_mvp_enabled_flag,
                inter,
                slice_sao_luma_flag,
                slice_sao_chroma_flag,
                slice_qp_delta,
                slice_cb_qp_offset,
                slice_cr_qp_offset,
                cu_chroma_qp_offset_enabled_flag,
                slice_deblocking_filter_disabled_flag,
                slice_beta_offset_div2,
                slice_tc_offset_div2,
                slice_loop_filter_across_slices_enabled_flag,
                entry_point_offsets: Vec::new(),
                header_size: 0,
            }
        };

        if pps.tiles.is_some() || pps.entropy_coding_sync_enabled_flag {
            let (w, hc) = sps.pic_size_in_ctbs();
            let max = match (&pps.tiles, pps.entropy_coding_sync_enabled_flag) {
                (None, true) => hc - 1,
                (Some(t), false) => t.num_columns * t.num_rows - 1,
                (Some(t), true) => t.num_columns * hc - 1,
                (None, false) => unreachable!(),
            };
            let n = r.ue_max(max.min(w * hc), "num_entry_point_offsets")?;
            if n > 0 {
                let offset_len = r.ue_max(31, "offset_len_minus1")? + 1;
                h.entry_point_offsets = (0..n)
                    .map(|_| r.bits(offset_len).map(|v| v.saturating_add(1)))
                    .collect::<Result<_, _>>()?;
            }
        }

        if pps.slice_segment_header_extension_present_flag {
            let len = r.ue_max(256, "slice_segment_header_extension_length")?;
            r.skip(len as usize * 8)?;
        }

        // byte_alignment(): a one bit, then zero bits up to the byte boundary.
        r.rbsp_trailing_bits()
            .map_err(|_| Error::Invalid("bad slice header byte alignment"))?;
        h.header_size = r.position() / 8;
        Ok(h)
    }

    /// `SliceQpY = 26 + init_qp_minus26 + slice_qp_delta`.
    pub fn slice_qp_y(&self, sets: &ParameterSets) -> Result<i32, Error> {
        let (pps, _) = sets.get(usize::from(self.slice_pic_parameter_set_id))?;
        Ok(26 + i32::from(pps.init_qp_minus26) + i32::from(self.slice_qp_delta))
    }
}

/// The long-term reference picture part of a slice header (§7.4.7.1).
fn parse_long_term_refs(r: &mut BitReader<'_>, sps: &Sps) -> Result<Vec<LongTerm>, Error> {
    let known = &sps.long_term_ref_pics;
    let from_sps = if known.is_empty() {
        0
    } else {
        r.ue_max(known.len() as u32, "num_long_term_sps")?
    };
    let own = r.ue_max(32, "num_long_term_pics")?;
    let mut out = Vec::new();
    let mut cycle = 0u32;
    for i in 0..from_sps + own {
        let (poc_lsb, used) = if i < from_sps {
            let index = if known.len() > 1 {
                r.bits(usize::BITS - (known.len() - 1).leading_zeros())?
            } else {
                0
            };
            *known
                .get(index as usize)
                .ok_or(Error::Invalid("lt_idx_sps out of range"))?
        } else {
            (r.bits(u32::from(sps.log2_max_pic_order_cnt_lsb))?, r.flag()?)
        };
        let msb_present = r.flag()?;
        let delta = if msb_present { r.ue()? } else { 0 };
        let restarts = i == 0 || i == from_sps;
        cycle = if restarts { delta } else { cycle.wrapping_add(delta) };
        out.push(LongTerm {
            poc_lsb,
            msb_cycle: msb_present.then_some(cycle),
            used,
        });
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::codecs::heif::hevc::{nal::NalUnit, params::tests::small_sps, testutil::BitWriter};

    /// SPS from the params tests (2×2 CTBs of 32, one short-term RPS, SAO on) and a PPS with
    /// dependent slices, slice-level chroma QP offsets and deblocking override.
    pub(crate) fn sets() -> ParameterSets {
        parameter_sets([(33, small_sps()), (34, pps(0))])
    }

    pub(crate) fn pps(id: u32) -> Vec<u8> {
        let mut w = BitWriter::default();
        w.ue(id).ue(0).bit(true).bit(false).bits(0, 3).bit(true).bit(true);
        w.ue(0).ue(0).se(0).bit(false).bit(false).bit(false);
        w.se(0).se(0).bit(true).bit(false).bit(false).bit(false);
        w.bit(false).bit(false); // no tiles, no WPP
        w.bit(true).bit(true).bit(true).bit(false).se(1).se(-1);
        w.bit(false).bit(false).ue(0).bit(false).bit(false);
        w.finish()
    }

    fn parameter_sets(units: [(u8, Vec<u8>); 2]) -> ParameterSets {
        let mut sets = ParameterSets::default();
        for (t, rbsp) in units {
            let mut nal = vec![t << 1, 1];
            nal.extend_from_slice(&rbsp);
            sets.add(&NalUnit::parse(&nal).unwrap()).unwrap();
        }
        sets
    }

    pub(crate) fn cra() -> NalHeader {
        NalHeader::parse(&[21 << 1, 1]).unwrap()
    }

    pub(crate) fn cra_slice() -> Vec<u8> {
        let mut w = BitWriter::default();
        w.bit(true).bit(false).ue(0).ue(2); // first, no_output, pps 0, I slice
        w.bits(5, 8); // slice_pic_order_cnt_lsb
        // st_ref_pic_set coded in the slice, predicted from SPS set 0 (which has 1 picture).
        w.bit(false).bit(true).ue(0).bit(false).ue(0);
        w.bit(true).bit(false).bit(false);
        w.bit(true).bit(false); // SAO luma on, chroma off
        w.se(-3).se(2).se(-1); // slice_qp_delta, cb, cr offsets
        w.bit(true).bit(false).se(3).se(-2); // deblocking override
        w.bit(false); // slice_loop_filter_across_slices_enabled_flag
        w.finish()
    }

    #[test]
    fn independent_cra_slice() {
        let sets = sets();
        let h = SliceHeader::parse(&cra_slice(), &cra(), &sets, None).unwrap();
        assert_eq!(h.slice_type, SliceType::I);
        assert_eq!(h.slice_pic_order_cnt_lsb, 5);
        assert!(h.slice_sao_luma_flag && !h.slice_sao_chroma_flag);
        assert_eq!(h.slice_qp_delta, -3);
        assert_eq!(h.slice_qp_y(&sets), Ok(23));
        assert_eq!((h.slice_cb_qp_offset, h.slice_cr_qp_offset), (2, -1));
        assert_eq!((h.slice_beta_offset_div2, h.slice_tc_offset_div2), (3, -2));
        assert!(!h.slice_loop_filter_across_slices_enabled_flag);
        assert_eq!(h.header_size, cra_slice().len());
    }

    #[test]
    fn a_pps_may_come_before_its_sps() {
        let sets = parameter_sets([(34, pps(0)), (33, small_sps())]);
        assert!(SliceHeader::parse(&cra_slice(), &cra(), &sets, None).is_ok());
    }

    #[test]
    fn dependent_slice_copies_previous_header() {
        let sets = sets();
        let first = SliceHeader::parse(&cra_slice(), &cra(), &sets, None).unwrap();
        let mut w = BitWriter::default();
        w.bit(false).bit(false).ue(0).bit(true).bits(3, 2); // not first, dependent, address 3
        let h = SliceHeader::parse(&w.finish(), &cra(), &sets, Some(&first)).unwrap();
        assert!(h.dependent_slice_segment_flag);
        assert_eq!(h.slice_segment_address, 3);
        assert_eq!(h.slice_qp_delta, -3);
        assert_eq!(h.slice_beta_offset_div2, 3);
        assert!(SliceHeader::parse(&w.finish(), &cra(), &sets, None).is_err());
    }

    #[test]
    fn p_slice_reads_its_reference_lists() {
        let mut w = BitWriter::default();
        w.bit(true).ue(0).ue(1).bits(6, 8).bit(true); // first, pps 0, P slice, order count 6, set 0 of the SPS
        w.bit(true).bit(false); // SAO luma on, chroma off
        w.bit(true).ue(2); // num_ref_idx_active_override_flag, 3 entries
        w.bit(true).ue(3); // cabac_init_flag, MaxNumMergeCand 2
        w.se(0).se(0).se(0).bit(false).bit(false);
        let trailing = NalHeader::parse(&[1 << 1, 1]).unwrap();
        let bytes = w.finish();
        let h = SliceHeader::parse(&bytes, &trailing, &sets(), None).unwrap();
        assert_eq!(h.slice_type, SliceType::P);
        assert_eq!(h.inter.num_ref_idx, [3, 0]);
        assert_eq!(h.inter.max_num_merge_cand, 2);
        assert!(h.inter.cabac_init_flag);
        assert_eq!(h.short_term.before.len(), 1);
        assert_eq!(h.header_size, bytes.len());
    }

    #[test]
    fn rejects_bad_addresses() {
        let sets = sets();
        let mut w = BitWriter::default();
        w.bit(false).bit(false).ue(0).bit(false).bits(3, 2).ue(2); // address 3 is valid...
        assert!(SliceHeader::parse(&w.finish(), &cra(), &sets, None).is_err()); // ...but header truncated
    }
}
