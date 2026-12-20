//! Hierarchical JPEG (T.81 annex J), the parts shared by the DCT and the lossless decoders: the DHP and EXP markers,
//! cutting the file into frames that the frame decoders read as standalone streams, the J.1.1.2 upsampling filter and
//! the reconstruction of reference components.

use crate::{Error, Result, prelude::*};

fn corrupt(m: &str) -> Error {
    Error::corrupt("jpeg", m)
}

/// A component of the DHP segment: identifier and sampling factors.
pub(crate) struct DhpComponent {
    pub id: u8,
    pub h: usize,
    pub v: usize,
}

pub(crate) struct Dhp {
    pub precision: u8,
    /// Transform byte of an Adobe APP14 segment, if the file has one.
    #[cfg_attr(not(feature = "jpeg"), expect(dead_code))]
    pub adobe_transform: Option<u8>,
    pub width: usize,
    pub height: usize,
    pub comps: Vec<DhpComponent>,
}

impl Dhp {
    pub fn max_factors(&self) -> (usize, usize) {
        (
            self.comps.iter().map(|c| c.h).max().unwrap_or(1),
            self.comps.iter().map(|c| c.v).max().unwrap_or(1),
        )
    }

    /// Samples across and down of a component of the final image (T.81 A.1.1).
    pub fn component_size(&self, c: &DhpComponent) -> (usize, usize) {
        let (hmax, vmax) = self.max_factors();
        ((self.width * c.h).div_ceil(hmax), (self.height * c.v).div_ceil(vmax))
    }
}

/// One frame of a hierarchical file.
pub(crate) struct HierFrame {
    /// The SOF marker (0xC0 to 0xCF).
    pub marker: u8,
    /// Horizontal and vertical expansion of the reference components from the EXP segment before the frame.
    pub expand: (bool, bool),
    /// SOI, every table segment defined before the frame, the frame itself and EOI: a stream the frame decoders read.
    pub stream: Vec<u8>,
}

impl HierFrame {
    pub fn differential(&self) -> bool {
        matches!(self.marker, 0xC5..=0xC7 | 0xCD..=0xCF)
    }

    pub fn lossless(&self) -> bool {
        matches!(self.marker, 0xC3 | 0xC7 | 0xCB | 0xCF)
    }
}

fn is_sof(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
}

/// True when a DHP marker comes before the first frame.
pub(crate) fn is_hierarchical(data: &[u8]) -> bool {
    let mut at = 2;
    while let (Some(&0xFF), Some(&marker)) = (data.get(at), data.get(at + 1)) {
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xDE {
            return true;
        }
        if is_sof(marker) || marker == 0xDA || marker == 0xD9 {
            return false;
        }
        let Some(len) = data
            .get(at + 2..at + 4)
            .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
        else {
            return false;
        };
        at += 2 + len;
    }
    false
}

/// The DHP segment and the frames of a hierarchical file, in stream order.
const MAX_WORK_PER_PIXEL: usize = 6;

pub(crate) fn split(data: &[u8]) -> Result<(Dhp, Vec<HierFrame>)> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI"));
    }
    let mut tables: Vec<u8> = Vec::new();
    let mut dhp: Option<Dhp> = None;
    let mut frames: Vec<HierFrame> = Vec::new();
    let mut current: Option<HierFrame> = None;
    let mut expand = (false, false);
    let mut adobe_transform = None;
    let mut work = 0_usize;
    let mut at = 2;
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = match data.get(at..at + 2) {
            Some([0xFF, m]) => *m,
            None if !frames.is_empty() || current.is_some() => 0xD9,
            _ => return Err(corrupt("expected a marker")),
        };
        if marker == 0xD9 {
            break;
        }
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            at += 2;
            continue;
        }
        let len = data
            .get(at + 2..at + 4)
            .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
            .filter(|&len| len >= 2)
            .ok_or_else(|| corrupt("truncated marker").with_kind(crate::ErrorKind::Truncated))?;
        let segment = data
            .get(at..at + 2 + len)
            .ok_or_else(|| corrupt("segment past the end").with_kind(crate::ErrorKind::Truncated))?;
        let body = &segment[4..];
        let mut next = at + 2 + len;
        match marker {
            0xDE => {
                if dhp.is_some() || !frames.is_empty() || current.is_some() {
                    return Err(corrupt("DHP after the first frame"));
                }
                if body.len() < 6 || body.len() < 6 + 3 * usize::from(body[5]) || body[5] == 0 {
                    return Err(corrupt("short DHP").with_kind(crate::ErrorKind::Truncated));
                }
                let comps = (0..usize::from(body[5]))
                    .map(|i| DhpComponent {
                        id: body[6 + 3 * i],
                        h: usize::from(body[7 + 3 * i] >> 4),
                        v: usize::from(body[7 + 3 * i] & 15),
                    })
                    .collect::<Vec<_>>();
                if comps.iter().any(|c| !(1..=4).contains(&c.h) || !(1..=4).contains(&c.v)) {
                    return Err(corrupt("DHP sampling factors"));
                }
                let d = Dhp {
                    precision: body[0],
                    adobe_transform,
                    height: usize::from(u16::from_be_bytes([body[1], body[2]])),
                    width: usize::from(u16::from_be_bytes([body[3], body[4]])),
                    comps,
                };
                if d.width == 0 || d.height == 0 {
                    return Err(corrupt("DHP size"));
                }
                dhp = Some(d);
            }
            0xEE if body.starts_with(b"Adobe") && body.len() >= 12 => adobe_transform = Some(body[11]),
            0xDF => {
                let e = *body
                    .first()
                    .ok_or_else(|| corrupt("short EXP").with_kind(crate::ErrorKind::Truncated))?;
                expand = (e >> 4 == 1, e & 15 == 1);
                frames.extend(current.take());
            }
            0xC4 | 0xCC | 0xDB | 0xDD => {
                tables.extend_from_slice(segment);
                if let Some(f) = current.as_mut() {
                    f.stream.extend_from_slice(segment);
                }
            }
            m if is_sof(m) => {
                let d = dhp.as_ref().ok_or_else(|| corrupt("frame before DHP"))?;
                let size = body
                    .get(1..5)
                    .map(|s| {
                        let height = usize::from(u16::from_be_bytes([s[0], s[1]]));
                        let width = usize::from(u16::from_be_bytes([s[2], s[3]]));
                        (width, height)
                    })
                    .ok_or_else(|| corrupt("short SOF").with_kind(crate::ErrorKind::Truncated))?;
                if size.0 > d.width || size.1 > d.height {
                    return Err(corrupt("frame larger than DHP"));
                }
                // Each frame decodes in full; a pyramid needs at most 4/3 of the final area plus refinements.
                work += size.0.max(1) * size.1.max(1);
                if work > MAX_WORK_PER_PIXEL * d.width * d.height {
                    return Err(Error::unsupported(
                        "jpeg",
                        "more hierarchical frames than a pyramid with refinements",
                    ));
                }
                frames.extend(current.take());
                let mut stream = vec![0xFF, 0xD8];
                stream.extend_from_slice(&tables);
                stream.extend_from_slice(segment);
                current = Some(HierFrame {
                    marker: m,
                    expand: core::mem::take(&mut expand),
                    stream,
                });
            }
            0xDA => {
                let f = current.as_mut().ok_or_else(|| corrupt("scan outside a frame"))?;
                while next + 1 < data.len()
                    && (data[next] != 0xFF || matches!(data[next + 1], 0x00 | 0xFF | 0xD0..=0xD7))
                {
                    next += 1;
                }
                if next + 1 >= data.len() {
                    next = data.len();
                }
                f.stream.extend_from_slice(&data[at..next]);
            }
            _ => {}
        }
        at = next;
    }
    frames.extend(current);
    for f in &mut frames {
        f.stream.extend_from_slice(&[0xFF, 0xD9]);
    }
    let dhp = dhp.ok_or_else(|| corrupt("no DHP"))?;
    if frames.is_empty() {
        return Err(corrupt("no frame"));
    }
    if frames[0].differential() {
        return Err(corrupt("first hierarchical frame is differential"));
    }
    Ok((dhp, frames))
}

/// A reference component: `width` x `height` samples.
#[derive(Clone)]
pub(crate) struct Plane {
    pub width: usize,
    pub height: usize,
    pub samples: Vec<i32>,
}

impl Plane {
    /// Nearest neighbour resize, for showing a coarse reference where its refinements are missing.
    pub(crate) fn stretched_to(&self, width: usize, height: usize) -> Self {
        let mut samples = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = &self.samples[(y * self.height / height) * self.width..][..self.width];
            samples.extend((0..width).map(|x| row[x * self.width / width]));
        }
        Self { width, height, samples }
    }
}

/// J.1.1.2: doubles the width and/or the height by bilinear interpolation with truncation, the last column and row
/// repeated; horizontal first.
pub(crate) fn expand(p: &Plane, (h, v): (bool, bool)) -> Plane {
    let mut p = p.clone();
    if h {
        let w = p.width;
        let mut out = Vec::with_capacity(2 * w * p.height);
        for row in p.samples.chunks_exact(w) {
            for x in 0..w {
                let (a, b) = (row[x], row[(x + 1).min(w - 1)]);
                out.extend([a, (a + b) >> 1]);
            }
        }
        p = Plane {
            width: 2 * w,
            height: p.height,
            samples: out,
        };
    }
    if v {
        let w = p.width;
        let mut out = Vec::with_capacity(2 * w * p.height);
        for y in 0..p.height {
            let (a, b) = (
                &p.samples[y * w..(y + 1) * w],
                &p.samples[(y + 1).min(p.height - 1) * w..][..w],
            );
            out.extend_from_slice(a);
            out.extend(a.iter().zip(b).map(|(&a, &b)| (a + b) >> 1));
        }
        p = Plane {
            width: w,
            height: 2 * p.height,
            samples: out,
        };
    }
    p
}

/// Adds a differential component to the (expanded) reference, modulo 2^16 for lossless frames; the reference must
/// cover the differential component.
pub(crate) fn reconstruct(reference: &Plane, diff: &Plane, lossless: bool) -> Result<Plane> {
    if reference.width < diff.width || reference.height < diff.height {
        return Err(corrupt("differential frame larger than its reference"));
    }
    let mut samples = Vec::with_capacity(diff.width * diff.height);
    for y in 0..diff.height {
        let r = &reference.samples[y * reference.width..][..diff.width];
        let d = &diff.samples[y * diff.width..][..diff.width];
        if lossless {
            samples.extend(r.iter().zip(d).map(|(&r, &d)| (r + d) & 0xFFFF));
        } else {
            samples.extend(r.iter().zip(d).map(|(&r, &d)| r + d));
        }
    }
    Ok(Plane {
        width: diff.width,
        height: diff.height,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansion_truncates_after_each_direction() {
        let p = Plane {
            width: 2,
            height: 2,
            samples: vec![0, 3, 1, 5],
        };
        let e = expand(&p, (true, true));
        assert_eq!((e.width, e.height), (4, 4));
        // Row 1 averages rows 0 and 2 of the horizontal result [0, 1, 3, 3] and [1, 3, 5, 5].
        assert_eq!(e.samples, vec![0, 1, 3, 3, 0, 2, 4, 4, 1, 3, 5, 5, 1, 3, 5, 5]);
    }

    #[test]
    fn lossless_reconstruction_wraps_modulo_65536() {
        let reference = Plane {
            width: 2,
            height: 1,
            samples: vec![65535, 10],
        };
        let diff = Plane {
            width: 1,
            height: 1,
            samples: vec![2],
        };
        assert_eq!(reconstruct(&reference, &diff, true).unwrap().samples, vec![1]);
    }

    #[test]
    fn frames_larger_than_dhp_are_corrupt() {
        let dhp = [0xFF, 0xDE, 0, 11, 8, 0, 4, 0, 4, 1, 1, 0x11, 0];
        let sof = [0xFF, 0xC3, 0, 11, 8, 0, 5, 0, 4, 1, 1, 0x11, 0];
        let data: Vec<u8> = [&[0xFF, 0xD8][..], &dhp, &sof, &[0xFF, 0xD9]].concat();
        assert!(split(&data).is_err());
    }

    #[test]
    fn segment_lengths_below_two_are_corrupt() {
        assert!(split(&[0xFF, 0xD8, 0xFF, 0xDE, 0, 0, 0xFF, 0xD9]).is_err());
        assert!(split(&[0xFF, 0xD8, 0xFF, 0xDE, 0, 1]).is_err());
    }
}
