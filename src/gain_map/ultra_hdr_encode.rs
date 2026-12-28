//! Ultra HDR JPEG writer: SDR base, gain map with `hdrgm` XMP and the MPF index that links them.

use super::{ColorType, Error, FloatImage, Image, Result};
use crate::{Encode, Metadata, Subsampling, prelude::*};

const OFFSET: f32 = 1.0 / 64.0;
/// MPF APP2 segment with two images: marker, length, `MPF\0`, TIFF header, IFD of three entries, two `MPEntry` records.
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
