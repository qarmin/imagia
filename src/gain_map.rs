//! Gain maps: an SDR base picture plus a (usually smaller) map of per-pixel log2 gains that turns it into an HDR
//! picture (Ultra HDR JPEG, Adobe gain map XMP `hdrgm:*`, ISO 21496-1 metadata). `GainMapImage::to_hdr` applies the map;
//! `decode_gain_map_jpeg` reads an Ultra HDR JPEG (base image, MPF-linked gain map image, ISO 21496-1 or `hdrgm` XMP parameters of the latter).

use crate::{ColorType, Error, FloatImage, Image, Result, prelude::*};

const CODEC: &str = "gain map";
/// Flag of the ISO 21496-1 metadata: parameters for each colour channel.
const ISO_MULTI_CHANNEL: u8 = 0x80;
/// Flag of the ISO 21496-1 metadata: one denominator in front, then numerators only (libultrahdr writes it).
const ISO_COMMON_DENOMINATOR: u8 = 0x08;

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
        match data.split_first() {
            Some((0, metadata)) => Self::from_iso21496_binary(metadata),
            Some(_) => Err(Error::unsupported(CODEC, "ISO 21496-1 metadata version")),
            None => Err(truncated()),
        }
    }

    /// The part a `tmap` payload shares with the APP2 segment of a JPEG, which has no version byte in front.
    fn from_iso21496_binary(data: &[u8]) -> Result<Self> {
        let mut r = Cursor {
            data,
            at: 0,
            common_denominator: None,
        };
        if r.bytes(2)? != [0, 0] {
            return Err(Error::unsupported(CODEC, "ISO 21496-1 metadata version"));
        }
        r.bytes(2)?;
        let flags = r.bytes(1)?[0];
        let channels = if flags & ISO_MULTI_CHANNEL != 0 { 3 } else { 1 };
        if flags & ISO_COMMON_DENOMINATOR != 0 {
            r.common_denominator = Some(r.denominator()?);
        }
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
        if meta.base_is_hdr {
            // the file stores the offset of the base first, whichever rendition that is
            core::mem::swap(&mut meta.offset_sdr, &mut meta.offset_hdr);
        }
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
        .chain([&self.hdr_capacity_min, &self.hdr_capacity_max])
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

fn truncated() -> Error {
    Error::corrupt(CODEC, "truncated ISO 21496-1 metadata").with_kind(crate::ErrorKind::Truncated)
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
    common_denominator: Option<f32>,
}

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n);
        let part = end.and_then(|e| self.data.get(self.at..e));
        let part = part.ok_or_else(truncated)?;
        self.at += n;
        Ok(part)
    }

    fn denominator(&mut self) -> Result<f32> {
        let d = self.bytes(4)?;
        match u32::from_be_bytes([d[0], d[1], d[2], d[3]]) {
            0 => Err(Error::corrupt(CODEC, "zero denominator in ISO 21496-1 metadata")),
            denominator => Ok(denominator as f32),
        }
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
        let denominator = match self.common_denominator {
            Some(common) => common,
            None => self.denominator()?,
        };
        Ok(numerator / denominator)
    }
}

/// The text of the first `hdrgm:name` attribute or element.
fn xmp_text<'a>(xmp: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("hdrgm:{name}");
    let mut remaining = xmp;
    while let Some((_, after)) = remaining.split_once(&key) {
        remaining = after;
        if let Some(rest) = after.strip_prefix('=') {
            let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'')?;
            let (value, _) = rest.strip_prefix(quote)?.split_once(quote)?;
            return Some(value);
        }
        if let Some(content) = after.strip_prefix('>') {
            return content.split_once(&format!("</{key}>")).map(|(text, _)| text);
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
    /// the map fully, towards SDR when the base is the HDR rendition. The result is linear sRGB primaries with 1.0 at SDR white, alpha passed through.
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
        // the gains always go from SDR to HDR
        let (weight, base_offset, alternate_offset) = if m.base_is_hdr {
            (-weight, m.offset_hdr, m.offset_sdr)
        } else {
            (weight, m.offset_sdr, m.offset_hdr)
        };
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
                        (linear + base_offset[k]) * (log_boost * weight).exp2() - alternate_offset[k];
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
mod ultra_hdr;
#[cfg(feature = "jpeg")]
mod ultra_hdr_encode;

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
        ..Default::default()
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
        GainMapMetadata::from_xmp(b"<x/>").unwrap_err();
    }

    /// ISO 21496-1 metadata of a single-channel map without the version byte of `tmap`.
    fn iso_metadata(flags: u8, numbers: &[i32]) -> Vec<u8> {
        let mut out = vec![0, 0, 0, 0, flags];
        out.extend(numbers.iter().flat_map(|n| n.to_be_bytes()));
        out
    }

    #[test]
    fn iso_metadata_with_a_common_denominator() {
        let separate = [0, 1, 6, 2, -1, 4, 5, 2, 2, 1, 1, 64, 3, 64];
        let common = [64, 0, 192, -16, 160, 128, 1, 3];
        let expected = GainMapMetadata::from_iso21496_binary(&iso_metadata(0, &separate)).unwrap();
        assert_eq!((expected.min_log2, expected.max_log2), ([-0.25; 3], [2.5; 3]));
        assert_eq!((expected.gamma, expected.hdr_capacity_max), ([2.0; 3], 3.0));
        assert_eq!(
            GainMapMetadata::from_iso21496_binary(&iso_metadata(ISO_COMMON_DENOMINATOR, &common)).unwrap(),
            expected
        );
        let mut tmap = vec![0];
        tmap.extend(iso_metadata(0, &separate));
        assert_eq!(GainMapMetadata::from_iso21496(&tmap).unwrap(), expected);
    }

    #[test]
    fn a_map_on_an_hdr_base_leads_back_to_sdr() {
        // base headroom 1, alternate 0, gain 0 to 1, base (HDR) offset 1/2, alternate (SDR) offset 1/4
        let metadata =
            GainMapMetadata::from_iso21496_binary(&iso_metadata(0, &[1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 2, 1, 4]))
                .unwrap();
        assert!(metadata.base_is_hdr);
        assert_eq!((metadata.offset_hdr, metadata.offset_sdr), ([0.5; 3], [0.25; 3]));
        let pair = GainMapImage {
            base: Image::from_u8(1, 1, ColorType::Rgb, vec![255; 3]).unwrap(),
            gain_map: Image::from_u8(1, 1, ColorType::Gray, vec![255]).unwrap(),
            metadata,
        };
        // (1 + 1/2) / 2 - 1/4
        assert_eq!(pair.to_hdr(pair.metadata.weight_for(0.0)).unwrap().data(), [0.5; 3]);
        assert_eq!(pair.to_hdr(pair.metadata.weight_for(1.0)).unwrap().data(), [1.25; 3]);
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
        crate::decode(&file).unwrap();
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
