//! Reference picture sets (H.265 §7.3.7, §8.3.2), the decoded picture buffer and the reference picture lists (§8.3.4).

use alloc::sync::Arc;

use crate::{
    codecs::heif::hevc::{
        Error,
        bitreader::BitReader,
        motion::{RefPicture, Reference},
        params::Sps,
        recon::Frame,
        slice::{SliceHeader, SliceType},
    },
    prelude::*,
};

/// Most pictures the buffer may hold (`sps_max_dec_pic_buffering_minus1` is at most 15).
const MAX_PICTURES: usize = 16;

/// A picture of a short-term set: its distance in picture order count and whether the current picture uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distance {
    pub delta_poc: i32,
    pub used: bool,
}

/// `st_ref_pic_set()`: pictures shown before the current one, nearest first, and those shown after it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShortTermSet {
    pub before: Vec<Distance>,
    pub after: Vec<Distance>,
}

impl ShortTermSet {
    fn len(&self) -> usize {
        self.before.len() + self.after.len()
    }

    /// Reads the set that follows `known`; in a slice header `delta_idx_minus1` chooses the set it is predicted from,
    /// in the SPS it is always the previous one.
    pub fn parse(r: &mut BitReader<'_>, known: &[Self], in_slice_header: bool) -> Result<Self, Error> {
        let predicted = !known.is_empty() && r.flag()?;
        if !predicted {
            let before = r.ue_max(16, "num_negative_pics")?;
            let after = r.ue_max(16, "num_positive_pics")?;
            return Ok(Self {
                before: Self::parse_side(r, before, -1)?,
                after: Self::parse_side(r, after, 1)?,
            });
        }
        let back = if in_slice_header {
            r.ue_max(known.len() as u32 - 1, "delta_idx_minus1")? as usize + 1
        } else {
            1
        };
        let base = &known[known.len() - back];
        let negative = r.flag()?;
        let magnitude = r.ue_max(32767, "abs_delta_rps_minus1")? as i32 + 1;
        let shift = if negative { -magnitude } else { magnitude };
        // One entry per picture of the base set, those before it first, then one for the base picture itself.
        let mut kept = Vec::with_capacity(base.len() + 1);
        for _ in 0..=base.len() {
            let used = r.flag()?;
            let keep = used || r.flag()?;
            kept.push(keep.then_some(used));
        }
        let own = kept[base.len()].map(|used| Distance { delta_poc: shift, used });
        let moved = |d: &Distance, kept: Option<bool>| {
            kept.map(|used| Distance {
                delta_poc: d.delta_poc + shift,
                used,
            })
        };
        let (kept_before, kept_after) = kept[..base.len()].split_at(base.before.len());
        let before: Vec<_> = base.before.iter().zip(kept_before).map(|(d, &k)| moved(d, k)).collect();
        let after: Vec<_> = base.after.iter().zip(kept_after).map(|(d, &k)| moved(d, k)).collect();
        let set = Self {
            before: after
                .iter()
                .rev()
                .chain([&own])
                .chain(&before)
                .flatten()
                .copied()
                .filter(|d| d.delta_poc < 0)
                .collect(),
            after: before
                .iter()
                .rev()
                .chain([&own])
                .chain(&after)
                .flatten()
                .copied()
                .filter(|d| d.delta_poc > 0)
                .collect(),
        };
        if set.len() > MAX_PICTURES {
            return Err(Error::Invalid("reference picture set too large"));
        }
        Ok(set)
    }

    fn parse_side(r: &mut BitReader<'_>, count: u32, sign: i32) -> Result<Vec<Distance>, Error> {
        let mut delta_poc = 0;
        (0..count)
            .map(|_| {
                delta_poc += sign * (r.ue_max(32767, "delta_poc_minus1")? as i32 + 1);
                Ok(Distance {
                    delta_poc,
                    used: r.flag()?,
                })
            })
            .collect()
    }
}

/// A long-term reference picture of a slice header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LongTerm {
    pub poc_lsb: u32,
    /// `DeltaPocMsbCycleLt`; without it only the low bits of the picture order count are compared.
    pub msb_cycle: Option<u32>,
    pub used: bool,
}

/// The kind of picture as far as reference handling cares (Table 7-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureKind {
    nal_type: u8,
    temporal_id: u8,
}

impl PictureKind {
    pub fn new(nal_type: u8, temporal_id: u8) -> Self {
        Self { nal_type, temporal_id }
    }

    fn is_idr(self) -> bool {
        matches!(self.nal_type, 19 | 20)
    }

    fn is_irap(self) -> bool {
        matches!(self.nal_type, 16..=23)
    }

    fn is_broken_link(self) -> bool {
        matches!(self.nal_type, 16..=18)
    }

    /// A leading picture that may refer to pictures before the random access point.
    fn is_skipped_leading(self) -> bool {
        matches!(self.nal_type, 8 | 9)
    }

    /// Whether later pictures count their order from this one (`prevTid0Pic`).
    fn anchors_order(self) -> bool {
        let leading = matches!(self.nal_type, 6..=9);
        let sub_layer_non_reference = self.nal_type < 16 && self.nal_type % 2 == 0;
        self.temporal_id == 0 && !leading && !sub_layer_non_reference
    }
}

/// The decoded pictures later ones may refer to.
#[derive(Debug, Default)]
pub struct PictureBuffer {
    pictures: Vec<Reference>,
    /// Picture order count of `prevTid0Pic`.
    anchor: i32,
    started: bool,
    /// The last random access point started the sequence, so its RASL pictures lack their references (`NoRaslOutputFlag`).
    skips_leading: bool,
}

/// Pictures the current one may refer to, by list order.
#[derive(Debug, Default)]
pub struct CurrentReferences {
    before: Vec<Reference>,
    after: Vec<Reference>,
    long_term: Vec<Reference>,
}

impl PictureBuffer {
    /// Starts a picture: returns its order count (§8.3.1) and drops the pictures nothing refers to any more (§8.3.2).
    /// `None` for a picture to leave out (§8.1.3): a leading one of the random access point the sequence starts with.
    /// A missing reference is an error, unless `conceal` is set; a gray picture stands for it then.
    pub fn start_picture(
        &mut self,
        kind: PictureKind,
        header: &SliceHeader,
        sps: &Sps,
        conceal: bool,
    ) -> Result<Option<(i32, CurrentReferences)>, Error> {
        if kind.is_skipped_leading() && self.skips_leading {
            return Ok(None);
        }
        let starts_sequence = kind.is_irap() && (kind.is_idr() || kind.is_broken_link() || !self.started);
        let lsb = header.slice_pic_order_cnt_lsb as i32;
        let period = 1i32 << sps.log2_max_pic_order_cnt_lsb;
        let msb = if starts_sequence {
            0
        } else {
            let anchor_lsb = self.anchor & (period - 1);
            let anchor_msb = self.anchor.wrapping_sub(anchor_lsb);
            if lsb < anchor_lsb && anchor_lsb - lsb >= period / 2 {
                anchor_msb.wrapping_add(period)
            } else if lsb > anchor_lsb && lsb - anchor_lsb > period / 2 {
                anchor_msb.wrapping_sub(period)
            } else {
                anchor_msb
            }
        };
        let poc = msb.wrapping_add(lsb);
        if kind.anchors_order() {
            self.anchor = poc;
        }
        self.started = true;
        if kind.is_irap() {
            self.skips_leading = starts_sequence;
        }
        if starts_sequence {
            self.pictures.clear();
        }

        let mut kept = Vec::new();
        let mut current = CurrentReferences::default();
        for reference in &header.long_term {
            let full = reference.msb_cycle.map(|cycle| {
                (reference.poc_lsb as i32)
                    .wrapping_add(poc)
                    .wrapping_sub((cycle as i32).wrapping_mul(period))
                    .wrapping_sub(lsb)
            });
            let found = self.pictures.iter().find(|p| match full {
                Some(full) => p.picture.poc == full,
                None => p.picture.poc & (period - 1) == reference.poc_lsb as i32,
            });
            let wanted = full.unwrap_or(reference.poc_lsb as i32);
            let entry = match found {
                Some(p) => Arc::clone(&p.picture),
                None if !reference.used => continue,
                None => stand_in(wanted, sps, conceal)?,
            };
            let entry = Reference {
                picture: entry,
                long_term: true,
            };
            if reference.used {
                current.long_term.push(entry.clone());
            }
            kept.push(entry);
        }
        let set = &header.short_term;
        for (distances, list) in [(&set.before, &mut current.before), (&set.after, &mut current.after)] {
            for distance in distances {
                let wanted = poc.wrapping_add(distance.delta_poc);
                let found = self.pictures.iter().find(|p| p.picture.poc == wanted && !p.long_term);
                let entry = match found {
                    Some(p) => Arc::clone(&p.picture),
                    None if !distance.used => continue,
                    None => stand_in(wanted, sps, conceal)?,
                };
                let entry = Reference {
                    picture: entry,
                    long_term: false,
                };
                if distance.used {
                    list.push(entry.clone());
                }
                kept.push(entry);
            }
        }
        if kept.len() > MAX_PICTURES {
            return Err(Error::Invalid("too many reference pictures"));
        }
        self.pictures = kept;
        Ok(Some((poc, current)))
    }

    /// The next random access point starts a new sequence.
    pub fn end_sequence(&mut self) {
        self.started = false;
    }

    pub fn store(&mut self, picture: RefPicture) {
        self.pictures.push(Reference {
            picture: Arc::new(picture),
            long_term: false,
        });
    }
}

fn stand_in(poc: i32, sps: &Sps, conceal: bool) -> Result<Arc<RefPicture>, Error> {
    if !conceal {
        return Err(Error::Invalid("missing reference picture"));
    }
    Ok(Arc::new(RefPicture::new(poc, Frame::new(sps), &[], 0)))
}

impl CurrentReferences {
    /// `RefPicList0` and `RefPicList1` of a slice (§8.3.4).
    pub fn lists(&self, header: &SliceHeader, sps: &Sps) -> Result<[Vec<Reference>; 2], Error> {
        let mut lists = [Vec::new(), Vec::new()];
        let count = match header.slice_type {
            SliceType::I => 0,
            SliceType::P => 1,
            SliceType::B => 2,
        };
        let orders = [
            [&self.before, &self.after, &self.long_term],
            [&self.after, &self.before, &self.long_term],
        ];
        for ((list, order), side) in lists.iter_mut().zip(orders).zip(0..count) {
            let all: Vec<&Reference> = order.into_iter().flatten().collect();
            if all.is_empty() {
                return Err(Error::Invalid("inter slice without reference pictures"));
            }
            let fits = |r: &Reference| {
                let f = &r.picture.frame;
                f.widths[0] == sps.pic_width_in_luma_samples
                    && f.heights[0] == sps.pic_height_in_luma_samples
                    && f.bit_depth == [sps.bit_depth_luma, sps.bit_depth_chroma]
                    && f.chroma_format == sps.chroma_format_idc
            };
            if !all.iter().all(|r| fits(r)) {
                return Err(Error::Invalid("reference picture of another size or format"));
            }
            let entries = header.inter.list_entries[side].as_deref();
            *list = (0..usize::from(header.inter.num_ref_idx[side]))
                .map(|i| {
                    let at = entries.map_or(i % all.len(), |e| usize::from(e[i]));
                    all.get(at).map(|&r| r.clone())
                })
                .collect::<Option<_>>()
                .ok_or(Error::Invalid("reference list entry out of range"))?;
        }
        Ok(lists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::heif::hevc::{
        slice::tests::{cra, cra_slice, sets},
        testutil::BitWriter,
    };

    fn distances(side: &[Distance]) -> Vec<(i32, bool)> {
        side.iter().map(|d| (d.delta_poc, d.used)).collect()
    }

    #[test]
    fn leading_pictures_are_left_out_only_where_the_sequence_starts() {
        const CRA: u8 = 21;
        const RASL: u8 = 8;
        let sets = sets();
        let header = SliceHeader::parse(&cra_slice(), &cra(), &sets, None).unwrap();
        let sps = sets.get(0).unwrap().1;
        let mut buffer = PictureBuffer::default();
        let mut is_shown = |nal_type: u8, ends: bool| {
            if ends {
                buffer.end_sequence();
            }
            let started = buffer.start_picture(PictureKind::new(nal_type, 0), &header, sps, true);
            started.unwrap().is_some()
        };
        assert!(is_shown(CRA, false));
        assert!(!is_shown(RASL, false));
        assert!(is_shown(CRA, false));
        assert!(is_shown(RASL, false));
        assert!(is_shown(CRA, true));
        assert!(!is_shown(RASL, false));
    }

    #[test]
    fn a_set_predicted_from_another_one_is_shifted_and_filtered() {
        // Base set: -1 and -3 before, +2 after. Shift +1, the picture at +2 is kept without being used.
        let mut w = BitWriter::default();
        w.ue(2).ue(1).ue(0).bit(true).ue(1).bit(true).ue(1).bit(true);
        w.bit(true).bit(false).ue(0);
        w.bit(true).bit(true).bit(false).bit(true).bit(true);
        let bits = w.finish();
        let mut r = BitReader::new(&bits);
        let base = ShortTermSet::parse(&mut r, &[], false).unwrap();
        assert_eq!(distances(&base.before), [(-1, true), (-3, true)]);
        assert_eq!(distances(&base.after), [(2, true)]);
        let set = ShortTermSet::parse(&mut r, &[base], false).unwrap();
        // -1 + 1 is the picture itself and drops out.
        assert_eq!(distances(&set.before), [(-2, true)]);
        assert_eq!(distances(&set.after), [(1, true), (3, false)]);
    }
}
