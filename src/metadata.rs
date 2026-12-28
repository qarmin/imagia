//! Embedded metadata as raw bytes, read from the headers without decoding pixels: EXIF (starting at the TIFF
//! header, without the `Exif\0\0` prefix), the ICC profile and XMP packet, plus the EXIF orientation and the pixel density.
//! Supported: JPEG, PNG (`png` feature for the ICC profile and compressed XMP), WebP, TIFF and DNG (profile, XMP,
//! orientation from IFD0), camera raw containers (CR3, MRW: their TIFF block as EXIF; RAF, RW2: the EXIF of the embedded JPEG), GIF (XMP application extension), BMP (embedded ICC profile of V5 headers), JPEG XL containers (EXIF and XMP boxes), PSD image resources, JP2 boxes (ICC and XMP), `OpenEXR` attributes (EXIF and XMP as darktable stores them); `comments` come from GIF, JPEG, PNG, TGA and `OpenEXR`. Other formats give an empty result.

use crate::prelude::*;

pub(crate) mod big_tiff;
mod resolution;

pub use resolution::{Resolution, ResolutionUnit};

use crate::{Error, Format, Result, meta::Kind, ops::Orientation};

/// Coding-independent code points of ISO 23091-2 (PNG `cICP`, the `nclx` colour information of HEIF and AVIF).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cicp {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
    /// IPTC-IIM datasets as [`crate::meta::Iptc::to_bytes`] writes them (JPEG, TIFF, PSD resource 0x0404, WebP `IPTC` chunk and PNG `Raw profile type iptc`; the Photoshop wrapper is removed).
    pub iptc: Option<Vec<u8>>,
    pub orientation: Option<Orientation>,
    /// Free text comments: GIF comment extensions, JPEG COM segments, PNG `Comment` text chunks, the TGA image ID and the comment lines of its extension area, the `OpenEXR` `comments` attribute.
    pub comments: Vec<String>,
    /// Name of the program that wrote the file when the container says so outside EXIF (the TGA extension area, `OpenEXR` attributes).
    pub software: Option<String>,
    /// Creation time as `YYYY-MM-DD hh:mm:ss` from the TGA extension area or the `capDate` attribute of `OpenEXR`; no time zone, as stored.
    pub created: Option<String>,
    /// Colour code points when the file states them (PNG `cICP`, HEIF and AVIF `nclx`, the JXL enum colour encoding).
    pub cicp: Option<Cicp>,
    /// Physical pixel density: TIFF `XResolution`/`YResolution`, PNG `pHYs`, the JFIF density of JPEG, BMP pixels per
    /// metre; the resolution tags of the EXIF IFD0 when the container gives none or only an aspect ratio (as Pillow).
    /// Read only: writing metadata ignores it.
    pub resolution: Option<Resolution>,
}

impl Metadata {
    /// The EXIF block parsed into typed entries; `None` when the file carries no EXIF.
    pub fn parsed_exif(&self) -> Option<Result<crate::meta::Exif>> {
        self.exif.as_deref().map(crate::meta::Exif::parse)
    }

    /// The metadata of a file after its picture was rotated by `orientation`, to go with the new pixels (for example into
    /// `EncodeOptions::metadata`): the EXIF and XMP orientation becomes 1 and the EXIF thumbnail, which shows the old
    /// rotation, is dropped. Metadata that does not parse is kept as it is.
    #[cfg(feature = "metadata")]
    #[must_use]
    pub fn after_transform(mut self) -> Self {
        use crate::meta::{Tag, Xmp};
        if let Some(mut exif) = self.exif.as_deref().and_then(|e| crate::meta::Exif::parse(e).ok()) {
            if exif.get(Tag::ORIENTATION).is_some() {
                let _ = exif.set(Tag::ORIENTATION, 1_u16);
            }
            exif.remove_thumbnail();
            self.exif = Some(exif.into_bytes());
        }
        if let Some(mut xmp) = self.xmp.as_deref().and_then(|x| Xmp::parse(x).ok())
            && xmp.get("tiff:Orientation").is_some()
        {
            let _ = xmp.set("tiff:Orientation", "1");
            self.xmp = Some(xmp.into_bytes());
        }
        self.orientation = self.orientation.map(|_| Orientation::Normal);
        self
    }

    /// The raw `MakerNote` of the EXIF block; its layout depends on the camera maker.
    pub fn maker_note(&self) -> Option<Vec<u8>> {
        crate::meta::Exif::parse(self.exif.as_deref()?).ok()?.maker_note()
    }
}

/// Reads the metadata of a file whose format is recognised from its first bytes.
pub fn metadata(bytes: &[u8]) -> Result<Metadata> {
    let format = Format::detect(bytes).ok_or(Error::UnknownFormat)?;
    let mut meta = match format {
        Format::Jpeg | Format::JpegLossless => jpeg(bytes),
        Format::Png => png(bytes),
        Format::Webp => webp(bytes),
        Format::Tiff => tiff(bytes),
        Format::Raw => camera_raw(bytes),
        Format::Jxl => jxl(bytes),
        Format::Psd => psd(bytes),
        Format::Jpeg2000 | Format::Htj2k => jp2(bytes),
        Format::Heif | Format::Avif => heif_family(bytes),
        Format::Gif => gif(bytes),
        Format::Bmp => bmp(bytes),
        Format::Tga => tga(bytes),
        Format::Pnm => pnm(bytes),
        Format::Exr => exr(bytes),
        _ => Metadata::default(),
    };
    if matches!(format, Format::Jpeg | Format::Tiff | Format::Webp) {
        meta.iptc = crate::meta::read_iptc(bytes).ok().flatten().map(|iptc| iptc.to_bytes());
    }
    if meta.orientation.is_none() {
        meta.orientation = meta.exif.as_deref().and_then(exif_orientation);
    }
    if meta.resolution.is_none_or(|r| r.unit == ResolutionUnit::Aspect)
        && let Some(exif) = meta
            .exif
            .as_deref()
            .and_then(tiff_reader)
            .and_then(|r| resolution::from_ifd0(&r))
    {
        meta.resolution = Some(exif);
    }
    Ok(meta)
}

struct Reader<'a> {
    data: &'a [u8],
    little: bool,
}

impl Reader<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b = self.data.get(at..at.checked_add(2)?)?;
        Some(if self.little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b = self.data.get(at..at.checked_add(4)?)?;
        let b = [b[0], b[1], b[2], b[3]];
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }
}

fn tiff_reader(data: &[u8]) -> Option<Reader<'_>> {
    let little = match data.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    Some(Reader { data, little })
}

/// The values of IFD0 entries: (tag, type, count, value offset field position).
fn ifd0_entries(r: &Reader) -> Vec<(u16, u16, u32, usize)> {
    let mut out = Vec::new();
    let Some(ifd) = r.u32(4).map(|o| o as usize) else {
        return out;
    };
    let Some(count) = r.u16(ifd) else { return out };
    for i in 0..usize::from(count) {
        let at = ifd + 2 + 12 * i;
        if let (Some(tag), Some(kind), Some(n)) = (r.u16(at), r.u16(at + 2), r.u32(at + 4)) {
            out.push((tag, kind, n, at + 8));
        }
    }
    out
}

fn exif_orientation(exif: &[u8]) -> Option<Orientation> {
    let r = tiff_reader(exif)?;
    let entry = ifd0_entries(&r)
        .into_iter()
        .find(|e| e.0 == 0x0112 && e.1 == 3 && e.2 == 1)?;
    Orientation::from_exif(r.u16(entry.3)?)
}

fn tiff(bytes: &[u8]) -> Metadata {
    if big_tiff::is_big(bytes) {
        return big_tiff::read(bytes);
    }
    let mut meta = Metadata::default();
    let Some(r) = tiff_reader(bytes) else { return meta };
    for (tag, kind, count, field) in ifd0_entries(&r) {
        let size = match kind {
            1 | 2 | 7 => count as usize,
            _ => continue,
        };
        let data = if size <= 4 {
            bytes.get(field..field + size)
        } else {
            r.u32(field)
                .and_then(|o| bytes.get(o as usize..(o as usize).checked_add(size)?))
        };
        match (tag, data) {
            (34675, Some(d)) => meta.icc = Some(d.to_vec()),
            (700, Some(d)) => meta.xmp = Some(d.to_vec()),
            _ => {}
        }
    }
    meta.orientation = ifd0_entries(&r)
        .into_iter()
        .find(|e| e.0 == 0x0112 && e.1 == 3 && e.2 == 1)
        .and_then(|e| r.u16(e.3))
        .and_then(Orientation::from_exif);
    meta.resolution = resolution::from_ifd0(&r);
    meta
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// Camera raw containers that are not plain TIFF: Fujifilm RAF (the EXIF of the JPEG the header points at), Minolta
/// MRW (the `TTW` block is a TIFF), Canon CR3 (`CMT1` in the Canon box of `moov` is a TIFF with IFD0), Panasonic RW2
/// (the EXIF of the `JpgFromRaw` JPEG, tag `0x2E`); TIFF based raws as TIFF.
fn camera_raw(bytes: &[u8]) -> Metadata {
    if bytes.starts_with(b"FUJIFILMCCD-RAW") {
        let jpeg_bytes = be32(bytes, 84)
            .zip(be32(bytes, 88))
            .and_then(|(at, len)| bytes.get(at..at.checked_add(len)?));
        return jpeg_bytes.map(jpeg).unwrap_or_default();
    }
    if bytes.starts_with(b"\0MRM") {
        let end = be32(bytes, 4).map_or(0, |l| l.saturating_add(8)).min(bytes.len());
        let mut at = 8;
        while at + 8 <= end {
            let len = be32(bytes, at + 4).unwrap_or(usize::MAX);
            let Some(body) = bytes.get(at + 8..at.saturating_add(8).saturating_add(len)) else {
                break;
            };
            if &bytes[at..at + 4] == b"\0TTW" {
                return Metadata {
                    exif: Some(body.to_vec()),
                    ..tiff(body)
                };
            }
            at += 8 + len;
        }
        return Metadata::default();
    }
    if bytes.get(4..12) == Some(b"ftypcrx ") {
        return match cr3_cmt(bytes) {
            Some([Some(ifd0), exif, gps]) => Metadata {
                exif: crate::meta::Exif::joined(ifd0, exif, gps)
                    .ok()
                    .or_else(|| Some(ifd0.to_vec())),
                ..tiff(ifd0)
            },
            _ => Metadata::default(),
        };
    }
    if bytes.starts_with(b"IIU\0") {
        let r = Reader {
            data: bytes,
            little: true,
        };
        let blob = ifd0_entries(&r)
            .into_iter()
            .find(|e| e.0 == 0x2E && e.1 == 7)
            .and_then(|(_, _, count, field)| {
                let at = r.u32(field)? as usize;
                bytes.get(at..at.checked_add(count as usize)?)
            });
        return blob.map(jpeg).unwrap_or_default();
    }
    Metadata {
        exif: crate::meta::Exif::standalone_from_file(bytes).ok(),
        ..tiff(bytes)
    }
}

/// The `CMT1` (IFD0), `CMT2` (Exif) and `CMT4` (GPS) boxes of a CR3 file: `moov`, then the `uuid` box
/// `85c0b687-820f-11e0-8111-f4ce462b6a48`.
fn cr3_cmt(bytes: &[u8]) -> Option<[Option<&[u8]>; 3]> {
    const CANON: [u8; 16] = [
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48,
    ];
    let find = |data: &'_ [u8], kind: &[u8; 4], uuid: Option<&[u8; 16]>| -> Option<(usize, usize)> {
        let mut at = 0;
        while at + 8 <= data.len() {
            let size = be32(data, at)?;
            if size < 8 || at.checked_add(size)? > data.len() {
                return None;
            }
            let body = (at + 8, at + size);
            if &data[at + 4..at + 8] == kind && uuid.is_none_or(|u| data.get(at + 8..at + 24) == Some(&u[..])) {
                return Some(body);
            }
            at += size;
        }
        None
    };
    let (ms, me) = find(bytes, b"moov", None)?;
    let moov = &bytes[ms..me];
    let (us, ue) = find(moov, b"uuid", Some(&CANON))?;
    let canon = moov.get(us + 16..ue)?;
    Some([b"CMT1", b"CMT2", b"CMT4"].map(|kind| find(canon, kind, None).and_then(|(cs, ce)| canon.get(cs..ce))))
}

const XMP_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

fn jpeg(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let mut icc_chunks: Vec<(u8, u8, &[u8])> = Vec::new();
    let mut at = 2;
    while let (Some(&0xFF), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        at += 2;
        match marker {
            0xFF => at -= 1,
            0xD9 | 0xDA => break,
            0x01 | 0xD0..=0xD8 => {}
            _ => {
                let Some(len) = bytes
                    .get(at..at + 2)
                    .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
                else {
                    break;
                };
                let Some(segment) = bytes.get(at + 2..at + len.max(2)) else {
                    break;
                };
                at += len.max(2);
                if marker == 0xFE {
                    meta.comments.push(text_of(segment));
                } else if marker == 0xE0
                    && let Some(density) = segment.strip_prefix(b"JFIF\0")
                {
                    meta.resolution = meta.resolution.or_else(|| resolution::from_jfif(density));
                } else if marker == 0xE1 {
                    if let Some(exif) = segment.strip_prefix(b"Exif\0\0") {
                        meta.exif.get_or_insert_with(|| exif.to_vec());
                    } else if let Some(xmp) = segment.strip_prefix(XMP_JPEG) {
                        meta.xmp.get_or_insert_with(|| xmp.to_vec());
                    }
                } else if marker == 0xE2
                    && let Some([seq, count, rest @ ..]) = segment.strip_prefix(b"ICC_PROFILE\0")
                {
                    icc_chunks.push((*seq, *count, rest));
                }
            }
        }
    }
    if let Some(&(_, count, _)) = icc_chunks.first() {
        icc_chunks.sort_by_key(|c| c.0);
        let complete = icc_chunks.len() == usize::from(count)
            && icc_chunks
                .iter()
                .enumerate()
                .all(|(i, c)| usize::from(c.0) == i + 1 && c.1 == count);
        if complete {
            meta.icc = Some(icc_chunks.iter().flat_map(|c| c.2.iter().copied()).collect());
        }
    }
    meta
}

fn png(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let mut at = 8;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(body) = crate::slices::part(bytes, at + 8, len) else {
            break;
        };
        match &head[4..8] {
            b"eXIf" => meta.exif = Some(body.to_vec()),
            b"pHYs" => meta.resolution = resolution::from_phys(body),
            b"cICP" if body.len() == 4 => {
                meta.cicp = Some(Cicp {
                    primaries: u16::from(body[0]),
                    transfer: u16::from(body[1]),
                    matrix: u16::from(body[2]),
                    full_range: body[3] != 0,
                });
            }
            b"tEXt" => {
                if let Some(text) = body.strip_prefix(b"Comment\0") {
                    meta.comments.push(text.iter().map(|&b| char::from(b)).collect());
                } else if let Some(iptc) = crate::meta::png_raw_profile_iptc(b"tEXt", body) {
                    meta.iptc = Some(iptc);
                } else {
                    raw_png_profile(&mut meta, b"tEXt", body);
                }
            }
            b"zTXt" => {
                if let Some(iptc) = crate::meta::png_raw_profile_iptc(b"zTXt", body) {
                    meta.iptc = Some(iptc);
                } else {
                    raw_png_profile(&mut meta, b"zTXt", body);
                }
            }
            b"iTXt" => {
                if let Some(rest) = body.strip_prefix(b"XML:com.adobe.xmp\0") {
                    meta.xmp = png_itxt_text(rest);
                } else if let Some(iptc) = crate::meta::png_raw_profile_iptc(b"iTXt", body) {
                    meta.iptc = Some(iptc);
                } else {
                    raw_png_profile(&mut meta, b"iTXt", body);
                }
            }
            #[cfg(feature = "png")]
            b"iCCP" => {
                if let Some(name_end) = body.iter().position(|&b| b == 0) {
                    let packed = body.get(name_end + 2..).unwrap_or_default();
                    meta.icc = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, 1 << 26).ok();
                }
            }
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    meta
}

/// EXIF and XMP that `ImageMagick` writes as text chunks, when the file has no chunk of its own for them.
fn raw_png_profile(meta: &mut Metadata, kind: &[u8], body: &[u8]) {
    if meta.exif.is_none() {
        meta.exif = crate::meta::png_raw_profile_exif(kind, body);
    }
    if meta.xmp.is_none() {
        meta.xmp = crate::meta::png_xmp_packet(kind, body);
    }
}

/// The text of an iTXt chunk after the keyword: compression flag and method, language tag, translated keyword.
fn png_itxt_text(rest: &[u8]) -> Option<Vec<u8>> {
    let (&compressed, rest) = rest.split_first()?;
    let rest = rest.get(1..)?;
    let lang_end = rest.iter().position(|&b| b == 0)?;
    let rest = &rest[lang_end + 1..];
    let key_end = rest.iter().position(|&b| b == 0)?;
    let text = &rest[key_end + 1..];
    match compressed {
        0 => Some(text.to_vec()),
        #[cfg(feature = "png")]
        1 => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(text, 1 << 26).ok(),
        _ => None,
    }
}

fn webp(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let mut at = 12;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let Some(body) = crate::slices::part(bytes, at + 8, len) else {
            break;
        };
        match &head[..4] {
            b"EXIF" => meta.exif = Some(body.strip_prefix(b"Exif\0\0").unwrap_or(body).to_vec()),
            b"XMP " => meta.xmp = Some(body.to_vec()),
            b"ICCP" => meta.icc = Some(body.to_vec()),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    meta
}

/// The EXIF and XMP attributes of an `OpenEXR` file, and the standard ones with a comment, the program and the time.
fn exr(bytes: &[u8]) -> Metadata {
    const COMMENTS: &str = "comments";
    const CAPTURE_DATE: &str = "capDate";
    const PROGRAMS: [&str; 3] = ["Software", "software", "writer"];
    let mut meta = Metadata::default();
    let segments = crate::meta::inspect(bytes).map(|r| r.segments).unwrap_or_default();
    for segment in segments {
        let value = bytes.get(segment.payload).unwrap_or_default();
        match (segment.kind, segment.label) {
            (Kind::Exif, "exif") => meta.exif = meta.exif.or_else(|| Some(value.to_vec())),
            (Kind::Xmp, "xmp") => meta.xmp = meta.xmp.or_else(|| Some(value.to_vec())),
            (Kind::Comment, COMMENTS) => meta.comments.push(text_of(value)),
            (Kind::Exif, CAPTURE_DATE) => meta.created = meta.created.or_else(|| exif_date(&text_of(value))),
            (Kind::Exif, label) if PROGRAMS.contains(&label) => {
                meta.software = meta.software.or_else(|| Some(text_of(value)));
            }
            _ => {}
        }
    }
    meta
}

/// `YYYY:MM:DD hh:mm:ss` as `YYYY-MM-DD hh:mm:ss`.
fn exif_date(text: &str) -> Option<String> {
    let (date, time) = text.split_once(' ')?;
    (date.len() == 10 && time.len() == 8).then(|| format!("{} {time}", date.replace(':', "-")))
}

/// Image resources of a PSD file: 0x040F ICC profile, 0x0422 EXIF, 0x0424 XMP.
fn psd(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let be32 =
        |at: usize| crate::slices::part(bytes, at, 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(mode_len) = be32(26) else { return meta };
    let resources_at = 30usize.saturating_add(mode_len);
    let Some(resources_len) = be32(resources_at) else {
        return meta;
    };
    let start = resources_at + 4;
    let Some(resources) = bytes.get(start..start.saturating_add(resources_len)) else {
        return meta;
    };
    let mut at = 0;
    while resources
        .get(at..)
        .is_some_and(|rest| crate::meta::RESOURCE_SIGNATURES.iter().any(|s| rest.starts_with(*s)))
    {
        let Some(id) = resources.get(at + 4..at + 6).map(|b| u16::from_be_bytes([b[0], b[1]])) else {
            break;
        };
        let Some(&name_len) = resources.get(at + 6) else { break };
        let size_at = at + 6 + (1 + usize::from(name_len)).next_multiple_of(2);
        let Some(size) = resources
            .get(size_at..size_at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        else {
            break;
        };
        let Some(data) = resources.get(size_at + 4..(size_at + 4).saturating_add(size)) else {
            break;
        };
        match id {
            0x040F => meta.icc = Some(data.to_vec()),
            0x0422 => meta.exif = Some(data.strip_prefix(b"Exif\0\0").unwrap_or(data).to_vec()),
            0x0404 => meta.iptc = crate::meta::Iptc::parse(data).ok().map(|iptc| iptc.to_bytes()),
            0x0424 => meta.xmp = Some(data.to_vec()),
            _ => {}
        }
        at = size_at + 4 + size.next_multiple_of(2);
    }
    meta
}

/// JP2 boxes: the ICC profile of `colr` (method 2) inside `jp2h`, and the EXIF, XMP and IPTC `uuid` boxes.
fn jp2(bytes: &[u8]) -> Metadata {
    fn boxes(data: &[u8], meta: &mut Metadata, depth: u32) {
        let mut at = 0;
        while let Some(head) = data.get(at..at + 8) {
            let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let (header, total) = match size {
                0 => (8, data.len() - at),
                1 => {
                    let Some(ext) = data.get(at + 8..at + 16) else { return };
                    let big = u64::from_be_bytes([ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7]]);
                    (16, usize::try_from(big).unwrap_or(usize::MAX))
                }
                n => (8, n),
            };
            if total < header {
                return;
            }
            let Some(body) = data.get(at + header..at.saturating_add(total)) else {
                return;
            };
            match &head[4..8] {
                b"jp2h" if depth == 0 => boxes(body, meta, depth + 1),
                b"colr" if body.first() == Some(&2) && body.len() > 3 => meta.icc = Some(body[3..].to_vec()),
                b"uuid" => match body.split_first_chunk::<16>() {
                    Some((&crate::meta::jp2_uuids::XMP, xml)) => meta.xmp = Some(xml.to_vec()),
                    Some((&crate::meta::jp2_uuids::EXIF, tiff)) => meta.exif = Some(tiff.to_vec()),
                    Some((&crate::meta::jp2_uuids::IPTC, iptc)) => meta.iptc = Some(iptc.to_vec()),
                    _ => {}
                },
                _ => {}
            }
            at += total;
        }
    }
    let mut meta = Metadata::default();
    boxes(bytes, &mut meta, 0);
    meta
}

const GIF_XMP_TRAILER_LEN: usize = 258;

fn gif(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let Some(&flags) = bytes.get(10) else { return meta };
    let mut at = 13 + if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    while let Some(&introducer) = bytes.get(at) {
        match introducer {
            0x21 => {
                let label = bytes.get(at + 1).copied();
                if label == Some(0xFF) && bytes.get(at + 3..at + 14) == Some(&b"XMP DataXMP"[..]) {
                    let start = at + 14;
                    let rest = bytes.get(start..).unwrap_or_default();
                    let Some(end) = rest.windows(3).position(|w| w == [0x01, 0xFF, 0xFE]) else {
                        return meta;
                    };
                    meta.xmp = Some(rest[..end].to_vec());
                    at = start + end + GIF_XMP_TRAILER_LEN;
                    continue;
                }
                let is_icc = label == Some(0xFF) && bytes.get(at + 2..at + 14) == Some(&b"\x0bICCRGBG1012"[..]);
                at += if is_icc { 14 } else { 2 };
                let mut profile = Vec::new();
                let mut comment = Vec::new();
                while let Some(&len) = bytes.get(at) {
                    if is_icc {
                        profile.extend_from_slice(bytes.get(at + 1..at + 1 + usize::from(len)).unwrap_or_default());
                    } else if label == Some(0xFE) {
                        comment.extend_from_slice(bytes.get(at + 1..at + 1 + usize::from(len)).unwrap_or_default());
                    }
                    at += 1 + usize::from(len);
                    if len == 0 {
                        break;
                    }
                }
                if label == Some(0xFE) {
                    meta.comments.push(text_of(&comment));
                }
                if !profile.is_empty() {
                    meta.icc = Some(profile);
                }
            }
            0x2C => {
                let Some(&local) = bytes.get(at + 9) else { return meta };
                at += 10 + if local & 0x80 != 0 { 3 << ((local & 7) + 1) } else { 0 } + 1;
                while let Some(&len) = bytes.get(at) {
                    at += 1 + usize::from(len);
                    if len == 0 {
                        break;
                    }
                }
            }
            _ => return meta,
        }
    }
    meta
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end_matches(['\0', ' ']).to_owned()
}

/// The image ID field and the four 80-character comment lines of the extension area (version 2 footer).
fn tga(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    if let Some(id) = bytes.get(18..18 + usize::from(bytes.first().copied().unwrap_or(0))) {
        let id = text_of(id);
        if !id.is_empty() {
            meta.comments.push(id);
        }
    }
    let footer = bytes.len().checked_sub(26).and_then(|at| bytes.get(at..));
    let Some(footer) = footer.filter(|f| f.ends_with(b"TRUEVISION-XFILE.\0")) else {
        return meta;
    };
    let offset = u32::from_le_bytes([footer[0], footer[1], footer[2], footer[3]]) as usize;
    if offset == 0 {
        return meta;
    }
    if let Some(lines) = offset
        .checked_add(43)
        .and_then(|at| bytes.get(at..at.checked_add(4 * 81)?))
    {
        meta.comments.extend(
            lines
                .as_chunks::<81>()
                .0
                .iter()
                .map(|l| text_of(l))
                .filter(|l| !l.is_empty()),
        );
    }
    if let Some(area) = bytes.get(offset..offset.saturating_add(495)) {
        let word = |at: usize| u16::from_le_bytes([area[at], area[at + 1]]);
        let (month, day, year) = (word(367), word(369), word(371));
        if (1..=12).contains(&month) && (1..=31).contains(&day) && year != 0 {
            meta.created = Some(format!(
                "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
                word(373),
                word(375),
                word(377)
            ));
        }
        let name = text_of(&area[426..467]);
        if !name.is_empty() {
            let version = word(467);
            let letter = area[469];
            let suffix = if letter == b' ' || letter == 0 {
                String::new()
            } else {
                char::from(letter).to_string()
            };
            meta.software = Some(if version == 0 {
                name
            } else {
                format!("{name} {}.{:02}{suffix}", version / 100, version % 100)
            });
        }
    }
    meta
}

/// `#` comment lines of the header: before the raster of P1-P6 and PFM files, before `ENDHDR` of PAM.
fn pnm(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let tokens_needed = match bytes.get(..2) {
        Some(b"P1" | b"P4") => 3,
        Some(b"P2" | b"P3" | b"P5" | b"P6" | b"PF" | b"Pf") => 4,
        _ => usize::MAX,
    };
    let (mut at, mut tokens, mut in_token) = (0, 0, false);
    while let Some(&b) = bytes.get(at) {
        if tokens >= tokens_needed && !in_token {
            break;
        }
        match b {
            b'#' => {
                let end = bytes[at..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(bytes.len(), |n| at + n);
                let line = text_of(&bytes[at + 1..end]);
                let line = line.trim_start().to_owned();
                if !line.is_empty() {
                    meta.comments.push(line);
                }
                if in_token {
                    tokens += 1;
                    in_token = false;
                }
                at = end;
                continue;
            }
            _ if b.is_ascii_whitespace() => {
                if in_token {
                    tokens += 1;
                    in_token = false;
                }
                if tokens_needed == usize::MAX && bytes[..at].ends_with(b"ENDHDR") {
                    break;
                }
            }
            _ => in_token = true,
        }
        at += 1;
    }
    meta
}

const BMP_INFO_HEADER: usize = 40;

fn bmp(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let dib = 14;
    if word(dib).is_some_and(|size| size >= BMP_INFO_HEADER) {
        meta.resolution = bytes.get(dib + 24..dib + 32).and_then(resolution::from_bmp);
    }
    if word(dib).is_some_and(|size| size >= 124)
        && bytes.get(dib + 56..dib + 60) == Some(&b"DEBM"[..])
        && let (Some(offset), Some(size)) = (word(dib + 112), word(dib + 116))
    {
        let start = dib.saturating_add(offset);
        meta.icc = bytes.get(start..start.saturating_add(size)).map(<[u8]>::to_vec);
    }
    meta
}

fn jxl(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let mut at = 0;
    while let Some(head) = bytes.get(at..at + 8) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let (header, total) = match size {
            0 => (8, bytes.len() - at),
            1 => {
                let Some(ext) = bytes.get(at + 8..at + 16) else { break };
                let big = u64::from_be_bytes([ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7]]);
                (16, usize::try_from(big).unwrap_or(usize::MAX))
            }
            n => (8, n),
        };
        let Some(body) = bytes.get(at + header..at.saturating_add(total)) else {
            break;
        };
        match &head[4..8] {
            b"Exif" if body.len() > 4 => {
                let offset = u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize;
                meta.exif = body.get(4usize.saturating_add(offset)..).map(<[u8]>::to_vec);
            }
            b"brob" if body.starts_with(b"Exif") && meta.exif.is_none() => {
                meta.exif = crate::meta::jxl_unpacked(body, Kind::Exif);
            }
            b"brob" if body.starts_with(b"xml ") && meta.xmp.is_none() => {
                meta.xmp = crate::meta::jxl_unpacked(body, Kind::Xmp);
            }
            b"xml " => meta.xmp = Some(body.to_vec()),
            _ => {}
        }
        if total < header {
            break;
        }
        at += total;
    }
    #[cfg(feature = "jxl")]
    {
        meta.icc = crate::codecs::jxl_icc(bytes);
        meta.cicp = crate::codecs::jxl_cicp(bytes);
    }
    meta
}

#[cfg(any(feature = "heif", feature = "avif"))]
fn heif_family(bytes: &[u8]) -> Metadata {
    let (exif, icc, xmp) = crate::codecs::heif::raw_metadata(bytes).unwrap_or_default();
    // the items of a track, when the file has none of its own
    let segments = crate::meta::inspect(bytes).map(|r| r.segments).unwrap_or_default();
    let of_track = |kind: Kind| {
        let segment = segments.iter().find(|s| s.kind == kind && !s.payload.is_empty())?;
        bytes.get(segment.payload.clone()).map(<[u8]>::to_vec)
    };
    let (exif, xmp) = (
        exif.or_else(|| of_track(Kind::Exif)),
        xmp.or_else(|| of_track(Kind::Xmp)),
    );
    Metadata {
        exif,
        icc,
        xmp,
        cicp: crate::codecs::heif::raw_cicp(bytes),
        ..Metadata::default()
    }
}

#[cfg(not(any(feature = "heif", feature = "avif")))]
fn heif_family(_bytes: &[u8]) -> Metadata {
    Metadata::default()
}
