//! Gain maps: an SDR base picture plus a (usually smaller) map of per-pixel log2 gains that turns it into an HDR
//! picture (Ultra HDR JPEG, Adobe gain map XMP `hdrgm:*`, ISO 21496-1 metadata). `GainMapImage::to_hdr` applies the map;
//! `decode_gain_map_jpeg` reads an Ultra HDR JPEG (base image, MPF-linked gain map image, `hdrgm` XMP of the latter).

use crate::{ColorType, Error, FloatImage, Image, Result};

const CODEC: &str = "gain map";

/// The parameters of a gain map; every `[f32; 3]` is per colour channel (a single-channel map uses the first value for
/// all). Gains are log2 values, `gamma` encodes the map, the offsets keep dark pixels finite.
#[derive(Debug, Clone, PartialEq)]
pub struct GainMapMetadata {
    pub min_log2: [f32; 3],
    pub max_log2: [f32; 3],
    pub gamma: [f32; 3],
    pub offset_sdr: [f32; 3],
    pub offset_hdr: [f32; 3],
    /// log2 of the display headroom (HDR peak over SDR white) at which the map starts to apply.
    pub hdr_capacity_min: f32,
    /// log2 of the display headroom at which the map applies in full.
    pub hdr_capacity_max: f32,
    /// The base picture is the HDR rendition and the map goes back to SDR.
    pub base_is_hdr: bool,
}

impl Default for GainMapMetadata {
    fn default() -> Self {
        Self {
            min_log2: [0.0; 3],
            max_log2: [1.0; 3],
            gamma: [1.0; 3],
            offset_sdr: [1.0 / 64.0; 3],
            offset_hdr: [1.0 / 64.0; 3],
            hdr_capacity_min: 0.0,
            hdr_capacity_max: 1.0,
            base_is_hdr: false,
        }
    }
}

impl GainMapMetadata {
    /// Reads the `hdrgm:` attributes (or elements, with `rdf:Seq` lists for per-channel values) of an XMP packet.
    pub fn from_xmp(xmp: &[u8]) -> Result<Self> {
        let text = String::from_utf8_lossy(xmp);
        if !text.contains("hdrgm:") {
            return Err(Error::corrupt(CODEC, "no hdrgm metadata in the XMP packet"));
        }
        let mut meta = Self::default();
        let three = |name: &str, target: &mut [f32; 3]| {
            if let Some(v) = xmp_values(&text, name) {
                *target = match v.as_slice() {
                    [a] => [*a; 3],
                    [a, b, c, ..] => [*a, *b, *c],
                    _ => return,
                };
            }
        };
        three("GainMapMin", &mut meta.min_log2);
        three("GainMapMax", &mut meta.max_log2);
        three("Gamma", &mut meta.gamma);
        three("OffsetSDR", &mut meta.offset_sdr);
        three("OffsetHDR", &mut meta.offset_hdr);
        if let Some(v) = xmp_values(&text, "HDRCapacityMin").and_then(|v| v.first().copied()) {
            meta.hdr_capacity_min = v;
        }
        if let Some(v) = xmp_values(&text, "HDRCapacityMax").and_then(|v| v.first().copied()) {
            meta.hdr_capacity_max = v;
        }
        meta.base_is_hdr = xmp_text(&text, "BaseRenditionIsHDR").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        meta.validate()?;
        Ok(meta)
    }

    /// Reads the binary metadata of an ISO 21496-1 `tmap` payload (HEIF and AVIF gain map items).
    pub fn from_iso21496(data: &[u8]) -> Result<Self> {
        let mut r = Cursor { data, at: 0 };
        if r.bytes(1)?[0] != 0 || r.bytes(2)? != [0, 0] {
            return Err(Error::unsupported(CODEC, "ISO 21496-1 metadata version"));
        }
        r.bytes(2)?;
        let flags = r.bytes(1)?[0];
        let channels = if flags & 0x80 != 0 { 3 } else { 1 };
        let base_headroom = r.fraction(false)?;
        let alternate_headroom = r.fraction(false)?;
        let mut meta = Self::default();
        for c in 0..channels {
            meta.min_log2[c] = r.fraction(true)?;
            meta.max_log2[c] = r.fraction(true)?;
            meta.gamma[c] = r.fraction(false)?;
            meta.offset_sdr[c] = r.fraction(true)?;
            meta.offset_hdr[c] = r.fraction(true)?;
        }
        if channels == 1 {
            for values in [
                &mut meta.min_log2,
                &mut meta.max_log2,
                &mut meta.gamma,
                &mut meta.offset_sdr,
                &mut meta.offset_hdr,
            ] {
                values[1] = values[0];
                values[2] = values[0];
            }
        }
        meta.base_is_hdr = base_headroom > alternate_headroom;
        meta.hdr_capacity_min = base_headroom.min(alternate_headroom);
        meta.hdr_capacity_max = base_headroom.max(alternate_headroom);
        meta.validate()?;
        Ok(meta)
    }

    fn validate(&self) -> Result<()> {
        let finite = [
            self.min_log2,
            self.max_log2,
            self.gamma,
            self.offset_sdr,
            self.offset_hdr,
        ]
        .iter()
        .flatten()
        .all(|v| v.is_finite());
        if !finite || self.gamma.iter().any(|&g| g <= 0.0) {
            return Err(Error::corrupt(CODEC, "gain map parameters out of range"));
        }
        if self.hdr_capacity_max < self.hdr_capacity_min {
            return Err(Error::corrupt(CODEC, "HDR capacity range is reversed"));
        }
        Ok(())
    }

    /// The weight (0 to 1) of the map for a display whose peak is `2^display_headroom_log2` times SDR white.
    pub fn weight_for(&self, display_headroom_log2: f32) -> f32 {
        let span = self.hdr_capacity_max - self.hdr_capacity_min;
        let w = if span > 0.0 {
            ((display_headroom_log2 - self.hdr_capacity_min) / span).clamp(0.0, 1.0)
        } else if display_headroom_log2 >= self.hdr_capacity_max {
            1.0
        } else {
            0.0
        };
        if self.base_is_hdr { 1.0 - w } else { w }
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n);
        let part = end.and_then(|e| self.data.get(self.at..e));
        let part = part.ok_or_else(|| Error::corrupt(CODEC, "truncated ISO 21496-1 metadata"))?;
        self.at += n;
        Ok(part)
    }

    /// A numerator (signed or not) over an unsigned denominator, both big-endian 32-bit.
    fn fraction(&mut self, signed: bool) -> Result<f32> {
        let n = self.bytes(4)?;
        let n = [n[0], n[1], n[2], n[3]];
        let numerator = if signed {
            i32::from_be_bytes(n) as f32
        } else {
            u32::from_be_bytes(n) as f32
        };
        let d = self.bytes(4)?;
        let denominator = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
        if denominator == 0 {
            return Err(Error::corrupt(CODEC, "zero denominator in ISO 21496-1 metadata"));
        }
        Ok(numerator / denominator as f32)
    }
}

/// The text of the first `hdrgm:name` attribute or element.
fn xmp_text<'a>(xmp: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("hdrgm:{name}");
    let mut from = 0;
    while let Some(found) = xmp[from..].find(&key) {
        let at = from + found;
        let after = &xmp[at + key.len()..];
        from = at + key.len();
        if after.starts_with(['=']) {
            let rest = &after[1..];
            let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'')?;
            let end = rest[1..].find(quote)?;
            return Some(&rest[1..1 + end]);
        }
        if after.starts_with('>') {
            let end = after.find(&format!("</{key}>"))?;
            return Some(&after[1..end]);
        }
    }
    None
}

/// One number, or the `rdf:li` list inside the element.
fn xmp_values(xmp: &str, name: &str) -> Option<Vec<f32>> {
    let text = xmp_text(xmp, name)?;
    if text.contains("rdf:li") {
        let values: Vec<f32> = text
            .split("<rdf:li")
            .skip(1)
            .filter_map(|item| {
                let body = item.split_once('>')?.1;
                body.split("</").next()?.trim().parse().ok()
            })
            .collect();
        (!values.is_empty()).then_some(values)
    } else {
        text.trim().parse().ok().map(|v| vec![v])
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A base picture, its gain map and the parameters.
#[derive(Debug, Clone)]
pub struct GainMapImage {
    /// The base rendition, sRGB encoded (SDR unless `metadata.base_is_hdr`).
    pub base: Image,
    pub gain_map: Image,
    pub metadata: GainMapMetadata,
}

impl GainMapImage {
    /// The picture for a display with the given `weight` of the map (see [`GainMapMetadata::weight_for`]); 1.0 applies
    /// the map fully. The result is linear sRGB primaries with 1.0 at SDR white, alpha passed through.
    pub fn to_hdr(&self, weight: f32) -> Result<FloatImage> {
        self.metadata.validate()?;
        let alpha = self.base.color().has_alpha();
        let base = self.base.to_color(if alpha { ColorType::Rgba } else { ColorType::Rgb });
        let gain = self.gain_map.to_color(ColorType::Rgb);
        let (w, h) = (base.width() as usize, base.height() as usize);
        let (gw, gh) = (gain.width() as usize, gain.height() as usize);
        let channels = base.channels();
        let base_samples = base.samples_u16();
        let base_max = f32::from(base.max_value());
        let gain_samples = gain.samples_u16();
        let gain_max = f32::from(gain.max_value());
        let single = self.gain_map.channels() < 3;
        let m = &self.metadata;
        let mut out = vec![0f32; w * h * channels];
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * gh as f32 / h as f32 - 0.5).clamp(0.0, (gh - 1) as f32);
            let (y0, ty) = (fy.floor() as usize, fy.fract());
            let y1 = (y0 + 1).min(gh - 1);
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * gw as f32 / w as f32 - 0.5).clamp(0.0, (gw - 1) as f32);
                let (x0, tx) = (fx.floor() as usize, fx.fract());
                let x1 = (x0 + 1).min(gw - 1);
                for c in 0..3 {
                    let at = |xx: usize, yy: usize| f32::from(gain_samples[(yy * gw + xx) * 3 + c]) / gain_max;
                    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
                    let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
                    let recovery = (top * (1.0 - ty) + bottom * ty).clamp(0.0, 1.0);
                    let k = if single { 0 } else { c };
                    let log_recovery = recovery.powf(1.0 / m.gamma[k]);
                    let log_boost = m.min_log2[k] * (1.0 - log_recovery) + m.max_log2[k] * log_recovery;
                    let linear = srgb_to_linear(f32::from(base_samples[(y * w + x) * channels + c]) / base_max);
                    out[(y * w + x) * channels + c] =
                        (linear + m.offset_sdr[k]) * (log_boost * weight).exp2() - m.offset_hdr[k];
                }
                if alpha {
                    out[(y * w + x) * channels + 3] = f32::from(base_samples[(y * w + x) * channels + 3]) / base_max;
                }
            }
        }
        FloatImage::new(w as u32, h as u32, base.color(), out)
    }
}

#[cfg(feature = "jpeg")]
mod ultra_hdr {
    use super::{CODEC, Error, GainMapImage, GainMapMetadata, Result};

    /// Start and length of the second image according to the MPF index (APP2 `MPF\0` of the primary image).
    fn mpf_second_image(bytes: &[u8]) -> Option<(usize, usize)> {
        let mut at = 2;
        while at + 4 <= bytes.len() && bytes[at] == 0xFF {
            let marker = bytes[at + 1];
            if marker == 0xDA || marker == 0xD9 {
                return None;
            }
            let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
            let body = bytes.get(at + 4..at + 2 + len)?;
            if marker == 0xE2 && body.starts_with(b"MPF\0") {
                let base = at + 8;
                let tiff = &body[4..];
                let big = match tiff.get(..2)? {
                    b"MM" => true,
                    b"II" => false,
                    _ => return None,
                };
                let u16_at = |p: usize| -> Option<usize> {
                    let b = [*tiff.get(p)?, *tiff.get(p + 1)?];
                    let v = if big {
                        u16::from_be_bytes(b)
                    } else {
                        u16::from_le_bytes(b)
                    };
                    Some(usize::from(v))
                };
                let u32_at = |p: usize| -> Option<usize> {
                    let b = [*tiff.get(p)?, *tiff.get(p + 1)?, *tiff.get(p + 2)?, *tiff.get(p + 3)?];
                    let v = if big {
                        u32::from_be_bytes(b)
                    } else {
                        u32::from_le_bytes(b)
                    };
                    Some(v as usize)
                };
                let ifd = u32_at(4)?;
                let entries = u16_at(ifd)?;
                for i in 0..entries {
                    let e = ifd + 2 + 12 * i;
                    if u16_at(e)? == 0xB002 {
                        let count = u32_at(e + 4)?;
                        let data = u32_at(e + 8)?;
                        if count < 32 {
                            return None;
                        }
                        let size = u32_at(data + 16 + 4)?;
                        let offset = u32_at(data + 16 + 8)?;
                        return Some((base.checked_add(offset)?, size));
                    }
                }
                return None;
            }
            at += 2 + len;
        }
        None
    }

    fn second_image(bytes: &[u8]) -> Result<&[u8]> {
        if let Some((start, size)) = mpf_second_image(bytes) {
            if let Some(slice) = bytes.get(start..start.checked_add(size).unwrap_or(usize::MAX).min(bytes.len())) {
                if slice.starts_with(&[0xFF, 0xD8]) {
                    return Ok(slice);
                }
            }
        }
        bytes
            .windows(5)
            .position(|w| w == [0xFF, 0xD9, 0xFF, 0xD8, 0xFF])
            .map(|p| &bytes[p + 2..])
            .ok_or_else(|| Error::corrupt(CODEC, "no second image in the JPEG"))
    }

    /// Reads an Ultra HDR JPEG: the primary image is the base, the second image (found through the MPF index, else by
    /// the next SOI) the gain map whose XMP carries the `hdrgm` parameters.
    pub fn decode_gain_map_jpeg(bytes: &[u8]) -> Result<GainMapImage> {
        let second = second_image(bytes)?;
        let xmp = crate::metadata(second)?
            .xmp
            .ok_or_else(|| Error::corrupt(CODEC, "the gain map image has no XMP"))?;
        let metadata = GainMapMetadata::from_xmp(&xmp)?;
        let primary_end = bytes.len() - second.len();
        Ok(GainMapImage {
            base: crate::decode(&bytes[..primary_end])?,
            gain_map: crate::decode(second)?,
            metadata,
        })
    }
}

#[cfg(feature = "jpeg")]
mod ultra_hdr_encode {
    use super::{ColorType, Error, FloatImage, Image, Result};
    use crate::{Encode, Metadata, Subsampling};

    const OFFSET: f32 = 1.0 / 64.0;
    /// MPF APP2 segment with two images: marker, length, `MPF\0`, TIFF header, IFD of three entries, two MPEntry records.
    const MPF_SEGMENT: usize = 90;

    fn linear_to_srgb(v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }

    fn rgb_of(image: &FloatImage) -> Vec<f32> {
        let ch = image.channels();
        image
            .data()
            .chunks_exact(ch)
            .flat_map(|p| match image.color() {
                ColorType::Gray | ColorType::GrayAlpha => [p[0]; 3],
                _ => [p[0], p[1], p[2]],
            })
            .collect()
    }

    fn mpf_segment(primary_size: usize, secondary_size: usize, tiff_base: usize) -> Vec<u8> {
        let mut out = vec![0xFF, 0xE2];
        out.extend_from_slice(&((MPF_SEGMENT - 2) as u16).to_be_bytes());
        out.extend_from_slice(b"MPF\0");
        out.extend_from_slice(b"MM\0\x2A\0\0\0\x08");
        out.extend_from_slice(&3u16.to_be_bytes());
        let entry = |out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: [u8; 4]| {
            out.extend_from_slice(&tag.to_be_bytes());
            out.extend_from_slice(&kind.to_be_bytes());
            out.extend_from_slice(&count.to_be_bytes());
            out.extend_from_slice(&value);
        };
        entry(&mut out, 0xB000, 7, 4, *b"0100");
        entry(&mut out, 0xB001, 4, 1, 2u32.to_be_bytes());
        entry(&mut out, 0xB002, 7, 32, 50u32.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        for (attribute, size, offset) in [
            (0x0003_0000u32, primary_size, 0usize),
            (0, secondary_size, primary_size - tiff_base),
        ] {
            out.extend_from_slice(&attribute.to_be_bytes());
            out.extend_from_slice(&(size as u32).to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&[0, 0, 0, 0]);
        }
        debug_assert_eq!(out.len(), MPF_SEGMENT);
        out
    }

    /// Writes an Ultra HDR JPEG from a linear HDR picture (1.0 = SDR white): the SDR base is the picture clipped to
    /// 0..1 and sRGB encoded, the second image a per-channel gain map (log2 gains scaled between their extremes, gamma 1,
    /// offsets 1/64) described by `hdrgm` XMP, both linked by an MPF index.
    pub fn encode_ultra_hdr(hdr: &FloatImage, quality: u8) -> Result<Vec<u8>> {
        encode_ultra_hdr_with(hdr, quality, 1)
    }

    /// [`encode_ultra_hdr`] with a gain map `gain_downscale` times smaller than the base in each direction (box
    /// averaged log gains; 1 keeps the full size, 4 is what phones usually write).
    pub fn encode_ultra_hdr_with(hdr: &FloatImage, quality: u8, gain_downscale: u32) -> Result<Vec<u8>> {
        if gain_downscale == 0 {
            return Err(Error::InvalidArgument("gain map downscale of 0".into()));
        }
        let (w, h) = (hdr.width(), hdr.height());
        let linear = rgb_of(hdr);
        if linear.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidArgument("non-finite samples in an HDR picture".into()));
        }
        let sdr: Vec<f32> = linear.iter().map(|&v| v.clamp(0.0, 1.0)).collect();
        let base_pixels: Vec<u8> = sdr.iter().map(|&v| (linear_to_srgb(v) * 255.0 + 0.5) as u8).collect();
        let gains: Vec<f32> = linear
            .iter()
            .zip(&sdr)
            .map(|(&hv, &sv)| ((hv.max(0.0) + OFFSET) / (sv + OFFSET)).log2())
            .collect();
        let n = gain_downscale as usize;
        let (gw, gh) = (w.div_ceil(gain_downscale), h.div_ceil(gain_downscale));
        let gains = if n == 1 {
            gains
        } else {
            let (fw, fh) = (w as usize, h as usize);
            let mut small = Vec::with_capacity(gw as usize * gh as usize * 3);
            for by in 0..gh as usize {
                for bx in 0..gw as usize {
                    let (x1, y1) = ((bx * n + n).min(fw), (by * n + n).min(fh));
                    for c in 0..3 {
                        let mut sum = 0.0f32;
                        for y in by * n..y1 {
                            for x in bx * n..x1 {
                                sum += gains[(y * fw + x) * 3 + c];
                            }
                        }
                        small.push(sum / ((x1 - bx * n) * (y1 - by * n)) as f32);
                    }
                }
            }
            small
        };
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (i, &g) in gains.iter().enumerate() {
            min[i % 3] = min[i % 3].min(g);
            max[i % 3] = max[i % 3].max(g);
        }
        for c in 0..3 {
            if max[c] - min[c] < 1e-4 {
                max[c] = min[c] + 1e-4;
            }
        }
        let gain_pixels: Vec<u8> = gains
            .iter()
            .enumerate()
            .map(|(i, &g)| (((g - min[i % 3]) / (max[i % 3] - min[i % 3])).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
            .collect();
        let capacity = max.iter().copied().fold(0.0f32, f32::max);

        let jpeg = |width: u32, height: u32, pixels: Vec<u8>| -> Result<Vec<u8>> {
            Image::from_u8(width, height, ColorType::Rgb, pixels)?.encode(Encode::Jpeg {
                quality,
                subsampling: Subsampling::S444,
            })
        };
        let seq = |name: &str, v: [f32; 3]| {
            format!(
                "<hdrgm:{name}><rdf:Seq><rdf:li>{}</rdf:li><rdf:li>{}</rdf:li><rdf:li>{}</rdf:li></rdf:Seq></hdrgm:{name}>",
                v[0], v[1], v[2]
            )
        };
        let gain_xmp = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\" hdrgm:Gamma=\"1\" hdrgm:OffsetSDR=\"{OFFSET}\" hdrgm:OffsetHDR=\"{OFFSET}\" hdrgm:HDRCapacityMin=\"0\" hdrgm:HDRCapacityMax=\"{capacity}\" hdrgm:BaseRenditionIsHDR=\"False\">{}{}</rdf:Description></rdf:RDF></x:xmpmeta>",
            seq("GainMapMin", min),
            seq("GainMapMax", max)
        );
        let secondary = crate::embed_metadata(
            &jpeg(gw, gh, gain_pixels)?,
            &Metadata {
                xmp: Some(gain_xmp.into_bytes()),
                ..Metadata::default()
            },
        )?;
        let primary_xmp = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\"><Container:Directory><rdf:Seq><rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li><rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>",
            secondary.len()
        );
        let primary = crate::embed_metadata(
            &jpeg(w, h, base_pixels)?,
            &Metadata {
                xmp: Some(primary_xmp.into_bytes()),
                ..Metadata::default()
            },
        )?;
        let insert_at = if primary.get(2..4) == Some(&[0xFF, 0xE0]) {
            2 + 2 + usize::from(u16::from_be_bytes([primary[4], primary[5]]))
        } else {
            2
        };
        let total = primary.len() + MPF_SEGMENT;
        let mut out = primary[..insert_at].to_vec();
        out.extend_from_slice(&mpf_segment(total, secondary.len(), insert_at + 8));
        out.extend_from_slice(&primary[insert_at..]);
        out.extend_from_slice(&secondary);
        Ok(out)
    }
}

#[cfg(feature = "jpeg")]
pub use ultra_hdr::decode_gain_map_jpeg;
#[cfg(feature = "jpeg")]
pub use ultra_hdr_encode::{encode_ultra_hdr, encode_ultra_hdr_with};

/// Reads the base picture, gain map and parameters of an Ultra HDR JPEG or of a HEIC or AVIF file with a `tmap` item.
pub fn decode_gain_map(bytes: &[u8]) -> Result<GainMapImage> {
    let options = crate::codecs::DecodeOptions {
        scale: crate::Scale::Full,
        limits: crate::Limits::default(),
        threads: 0,
        partial: false,
    };
    match crate::Format::detect(bytes).ok_or(Error::UnknownFormat)? {
        #[cfg(feature = "jpeg")]
        crate::Format::Jpeg => decode_gain_map_jpeg(bytes),
        #[cfg(feature = "heif")]
        crate::Format::Heif => crate::codecs::heif::adapter::decode_gain_map(bytes, &options),
        #[cfg(feature = "avif")]
        crate::Format::Avif => crate::codecs::avif::adapter::decode_gain_map(bytes, &options),
        other => {
            let _ = &options;
            Err(Error::unsupported(CODEC, format!("gain maps in {other:?} files")))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn xmp_attributes_and_sequences() {
        let attrs = br#"<rdf:Description hdrgm:Version="1.0" hdrgm:GainMapMin="-1" hdrgm:GainMapMax="2.5" hdrgm:Gamma="1.2" hdrgm:OffsetSDR="0" hdrgm:OffsetHDR="0" hdrgm:HDRCapacityMin="0" hdrgm:HDRCapacityMax="3" hdrgm:BaseRenditionIsHDR="False"/>"#;
        let m = GainMapMetadata::from_xmp(attrs).unwrap();
        assert_eq!(m.min_log2, [-1.0; 3]);
        assert_eq!(m.max_log2, [2.5; 3]);
        assert_eq!(m.gamma, [1.2; 3]);
        assert_eq!(m.hdr_capacity_max, 3.0);
        assert!(!m.base_is_hdr);
        let seq = br#"<hdrgm:GainMapMax><rdf:Seq><rdf:li>1</rdf:li><rdf:li>2</rdf:li><rdf:li>3</rdf:li></rdf:Seq></hdrgm:GainMapMax> hdrgm:Version="1.0""#;
        assert_eq!(GainMapMetadata::from_xmp(seq).unwrap().max_log2, [1.0, 2.0, 3.0]);
        assert!(GainMapMetadata::from_xmp(b"<x/>").is_err());
    }

    #[test]
    fn full_gain_doubles_white() {
        let base = Image::from_u8(2, 1, ColorType::Rgb, vec![255; 6]).unwrap();
        let gain = Image::from_u8(1, 1, ColorType::Gray, vec![255]).unwrap();
        let metadata = GainMapMetadata {
            min_log2: [0.0; 3],
            max_log2: [1.0; 3],
            offset_sdr: [0.0; 3],
            offset_hdr: [0.0; 3],
            ..GainMapMetadata::default()
        };
        let hdr = GainMapImage {
            base,
            gain_map: gain,
            metadata,
        }
        .to_hdr(1.0)
        .unwrap();
        assert!(hdr.data().iter().all(|&v| (v - 2.0).abs() < 1e-4), "{:?}", hdr.data());
    }

    #[cfg(feature = "jpeg")]
    #[test]
    fn ultra_hdr_round_trip() {
        let (w, h) = (48u32, 32u32);
        let data: Vec<f32> = (0..(w * h) as usize)
            .flat_map(|i| {
                let (x, y) = ((i as u32 % w) as f32 / w as f32, (i as u32 / w) as f32 / h as f32);
                [0.1 + 3.0 * x, 0.2 + 0.5 * y, 0.05 + 1.5 * x * y]
            })
            .collect();
        let hdr = FloatImage::new(w, h, ColorType::Rgb, data.clone()).unwrap();
        let file = encode_ultra_hdr(&hdr, 95).unwrap();
        let pair = decode_gain_map_jpeg(&file).unwrap();
        assert_eq!((pair.base.width(), pair.gain_map.width()), (w, w));
        let back = pair.to_hdr(1.0).unwrap();
        let worst = back
            .data()
            .iter()
            .zip(&data)
            .map(|(a, b)| (a - b).abs() / b.max(0.25))
            .fold(0.0f32, f32::max);
        assert!(worst < 0.2, "worst relative error {worst}");
        assert!(crate::decode(&file).is_ok());
    }

    #[cfg(feature = "jpeg")]
    #[test]
    fn smaller_gain_map_round_trips() {
        let (w, h) = (50u32, 34u32);
        let data: Vec<f32> = (0..(w * h) as usize)
            .flat_map(|i| {
                let x = (i as u32 % w) as f32 / w as f32;
                [0.1 + 2.0 * x, 0.3, 0.2 + x]
            })
            .collect();
        let hdr = FloatImage::new(w, h, ColorType::Rgb, data.clone()).unwrap();
        let file = encode_ultra_hdr_with(&hdr, 95, 4).unwrap();
        let pair = decode_gain_map_jpeg(&file).unwrap();
        assert_eq!((pair.gain_map.width(), pair.gain_map.height()), (13, 9));
        let back = pair.to_hdr(1.0).unwrap();
        assert_eq!((back.width(), back.height()), (w, h));
        let worst = back
            .data()
            .iter()
            .zip(&data)
            .map(|(a, b)| (a - b).abs() / b.max(0.25))
            .fold(0.0f32, f32::max);
        assert!(worst < 0.3, "worst relative error {worst}");
        encode_ultra_hdr_with(&hdr, 95, 0).unwrap_err();
    }

    #[test]
    fn weight_follows_the_display_headroom() {
        let m = GainMapMetadata {
            hdr_capacity_min: 0.0,
            hdr_capacity_max: 2.0,
            ..GainMapMetadata::default()
        };
        assert_eq!(m.weight_for(-1.0), 0.0);
        assert_eq!(m.weight_for(1.0), 0.5);
        assert_eq!(m.weight_for(5.0), 1.0);
    }
}
