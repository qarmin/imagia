/// Every format imgalifier knows, whether or not its feature is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Lossy JPEG (baseline, extended, progressive).
    Jpeg,
    /// Lossless JPEG, T.81 process 14 (SOF3).
    JpegLossless,
    JpegLs,
    Png,
    Tiff,
    Webp,
    /// JPEG 2000 codestream or JP2 file.
    Jpeg2000,
    /// High-Throughput JPEG 2000 codestream.
    Htj2k,
    Jxl,
    Avif,
    Heif,
    /// Camera raw (DNG, CR2, NEF, ...). Not detected from the bytes: many are TIFF underneath.
    Raw,
    /// DICOM RLE Lossless (PS3.5 Annex G). Has no signature; the shape comes from the DICOM header.
    Rle,
    Qoi,
    Farbfeld,
    /// PBM, PGM, PPM, PAM and PFM.
    Pnm,
    Bmp,
    /// Has no magic number, see `codecs::tga::looks_like_tga`.
    Tga,
    /// First frame only.
    Gif,
    /// ICO and CUR: the largest image of the directory.
    Ico,
    Pcx,
    Sgi,
    /// Sun raster file.
    Sun,
    Wbmp,
    Xbm,
    /// OpenEXR scanline files, decoded to 16-bit as stored.
    Exr,
    /// Radiance RGBE, decoded to 16-bit as stored.
    Hdr,
    /// X pixmap, version 3.
    Xpm,
    /// X window dump, version 7.
    Xwd,
    /// ImageMagick MIFF, uncompressed DirectClass.
    Miff,
    /// Apple icon, largest PNG icon.
    Icns,
    /// JPEG 2000 conformance format, one gray component.
    Pgx,
    /// FITS primary image.
    Fits,
    Dpx,
    Cineon,
    /// Top mip level; BC1-BC5 and uncompressed.
    Dds,
    /// Photoshop PSD/PSB, merged image only.
    Psd,
    /// ImageMagick's AVS X image; no magic number.
    Avs,
    Mtv,
    Dcx,
    /// Khoros VIFF (`.xv`).
    Viff,
    /// HRZ slow-scan television; no magic number.
    Hrz,
    /// Palm OS bitmap; no magic number, the header is checked for consistency.
    Palm,
    /// Nokia over-the-air bitmap; no magic number.
    Otb,
    /// MATLAB level 5 MAT file.
    Mat,
}

impl Format {
    pub const fn feature(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::JpegLossless => "jpeg-lossless",
            Self::JpegLs => "jpeg-ls",
            Self::Png => "png",
            Self::Tiff => "tiff",
            Self::Webp => "webp",
            Self::Jpeg2000 => "jpeg2000",
            Self::Htj2k => "htj2k",
            Self::Jxl => "jxl",
            Self::Avif => "avif",
            Self::Heif => "heif",
            Self::Raw => "raw",
            Self::Rle => "rle",
            Self::Qoi => "qoi",
            Self::Farbfeld => "farbfeld",
            Self::Pnm => "pnm",
            Self::Bmp => "bmp",
            Self::Tga => "tga",
            Self::Gif => "gif",
            Self::Ico => "ico",
            Self::Pcx | Self::Dcx => "pcx",
            Self::Sgi => "sgi",
            Self::Sun => "sun",
            Self::Wbmp => "wbmp",
            Self::Xbm => "xbm",
            Self::Exr => "exr",
            Self::Hdr => "hdr",
            Self::Xpm => "xpm",
            Self::Xwd => "xwd",
            Self::Miff => "miff",
            Self::Icns => "icns",
            Self::Pgx => "pgx",
            Self::Fits => "fits",
            Self::Dpx => "dpx",
            Self::Cineon => "cineon",
            Self::Dds => "dds",
            Self::Psd => "psd",
            Self::Avs => "avs",
            Self::Mtv => "mtv",
            Self::Viff => "xv",
            Self::Hrz => "hrz",
            Self::Palm => "palm",
            Self::Otb => "otb",
            Self::Mat => "mat",
        }
    }

    /// Recognises a format from the first bytes; `None` for unknown data, raw files and RLE.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0xFF, 0xD8]) {
            return Some(jpeg_family(bytes));
        }
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Self::Png);
        }
        if bytes.starts_with(b"II*\0")
            || bytes.starts_with(b"MM\0*")
            || bytes.starts_with(b"II+\0")
            || bytes.starts_with(b"MM\0+")
        {
            return Some(if is_camera_raw(bytes) { Self::Raw } else { Self::Tiff });
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        if bytes.starts_with(&[0xFF, 0x4F, 0xFF, 0x51]) {
            return Some(if is_high_throughput(bytes) {
                Self::Htj2k
            } else {
                Self::Jpeg2000
            });
        }
        if bytes.starts_with(b"\0\0\0\x0CjP  \r\n\x87\n") {
            return Some(Self::Jpeg2000);
        }
        if bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(b"\0\0\0\x0CJXL \r\n\x87\n") {
            return Some(Self::Jxl);
        }
        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
            return iso_brand(bytes);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.starts_with(b"qoif") {
            return Some(Self::Qoi);
        }
        if bytes.starts_with(b"farbfeld") {
            return Some(Self::Farbfeld);
        }
        if is_pnm(bytes) {
            return Some(Self::Pnm);
        }
        if is_bmp(bytes) {
            return Some(Self::Bmp);
        }
        if bytes.starts_with(&[0x59, 0xA6, 0x6A, 0x95]) {
            return Some(Self::Sun);
        }
        if bytes.starts_with(b"SIMPLE  =") {
            return Some(Self::Fits);
        }
        if bytes.starts_with(b"8BPS") {
            return Some(Self::Psd);
        }
        if bytes.starts_with(b"DDS ") {
            return Some(Self::Dds);
        }
        if bytes.starts_with(b"SDPX") || bytes.starts_with(b"XPDS") {
            return Some(Self::Dpx);
        }
        if bytes.starts_with(&[0x80, 0x2A, 0x5F, 0xD7]) || bytes.starts_with(&[0xD7, 0x5F, 0x2A, 0x80]) {
            return Some(Self::Cineon);
        }
        if bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
            return Some(Self::Exr);
        }
        if bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE") {
            return Some(Self::Hdr);
        }
        if bytes.starts_with(b"PG ML ") || bytes.starts_with(b"PG LM ") {
            return Some(Self::Pgx);
        }
        if bytes.starts_with(&[0xB1, 0x68, 0xDE, 0x3A]) {
            return Some(Self::Dcx);
        }
        if bytes.len() >= 1024 && bytes[0] == 0xAB && bytes[1] == 1 && matches!(bytes[4], 2 | 8) {
            return Some(Self::Viff);
        }
        if bytes.len() >= 128 && bytes.starts_with(b"MATLAB 5.0 MAT-file") {
            return Some(Self::Mat);
        }
        if bytes.starts_with(b"icns") {
            return Some(Self::Icns);
        }
        if bytes.starts_with(b"id=ImageMagick") {
            return Some(Self::Miff);
        }
        if bytes.starts_with(b"/* XPM */") {
            return Some(Self::Xpm);
        }
        if looks_like_xwd(bytes) {
            return Some(Self::Xwd);
        }
        if looks_like_xbm(bytes) {
            return Some(Self::Xbm);
        }
        if looks_like_wbmp(bytes) {
            return Some(Self::Wbmp);
        }
        if looks_like_sgi(bytes) {
            return Some(Self::Sgi);
        }
        if looks_like_ico(bytes) {
            return Some(Self::Ico);
        }
        if looks_like_pcx(bytes) {
            return Some(Self::Pcx);
        }
        if crate::codecs::looks_like_tga(bytes) {
            return Some(Self::Tga);
        }
        if avs_header(bytes).is_some() {
            return Some(Self::Avs);
        }
        if otb_header(bytes).is_some() {
            return Some(Self::Otb);
        }
        if is_palm(bytes) {
            return Some(Self::Palm);
        }
        if bytes.len() == 256 * 240 * 3 {
            return Some(Self::Hrz);
        }
        if mtv_header(bytes).is_some() {
            return Some(Self::Mtv);
        }
        None
    }
}

pub(crate) fn looks_like_sgi(bytes: &[u8]) -> bool {
    bytes.len() >= 512 && bytes[..2] == [0x01, 0xDA] && bytes[2] <= 1 && matches!(bytes[3], 1 | 2)
}

pub(crate) fn looks_like_pcx(bytes: &[u8]) -> bool {
    bytes.len() > 128
        && bytes[0] == 0x0A
        && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
        && bytes[2] == 1
        && matches!(bytes[3], 1 | 2 | 4 | 8)
}

pub(crate) fn looks_like_ico(bytes: &[u8]) -> bool {
    bytes.len() >= 22
        && bytes[0] == 0
        && bytes[1] == 0
        && matches!(bytes[2], 1 | 2)
        && bytes[3] == 0
        && u16::from_le_bytes([bytes[4], bytes[5]]) > 0
        && bytes[9] == 0
        && bytes.get(18..22).is_some_and(|o| {
            u32::from_le_bytes([o[0], o[1], o[2], o[3]]) as usize
                >= 6 + 16 * usize::from(u16::from_le_bytes([bytes[4], bytes[5]]))
        })
}

fn multibyte(b: &[u8], at: &mut usize) -> Option<usize> {
    let mut v = 0usize;
    for _ in 0..4 {
        let byte = *b.get(*at)?;
        *at += 1;
        v = (v << 7) | usize::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

pub(crate) fn wbmp_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    if b.len() < 4 || b[0] != 0 || b[1] != 0 {
        return None;
    }
    let mut at = 2;
    let (w, h) = (multibyte(b, &mut at)?, multibyte(b, &mut at)?);
    (w > 0 && h > 0).then_some((w, h, at))
}

pub(crate) fn looks_like_wbmp(bytes: &[u8]) -> bool {
    wbmp_header(bytes)
        .is_some_and(|(w, h, at)| w.div_ceil(8).checked_mul(h).and_then(|n| n.checked_add(at)) == Some(bytes.len()))
}

pub(crate) fn looks_like_xwd(bytes: &[u8]) -> bool {
    bytes.len() >= 100
        && bytes[4..8] == [0, 0, 0, 7]
        && u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) >= 100
}

pub(crate) fn looks_like_xbm(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    head.starts_with(b"#define ") && head.windows(7).any(|w| w == b"_width ")
}

pub(crate) fn avs_header(b: &[u8]) -> Option<(usize, usize)> {
    let h = b.get(..8)?;
    let w = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
    let ht = u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize;
    (w > 0 && ht > 0 && w.checked_mul(ht)?.checked_mul(4)?.checked_add(8)? == b.len()).then_some((w, ht))
}

/// Width, height and the offset of the pixels when the file is exactly an MTV image.
pub(crate) fn mtv_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let line_end = b.iter().take(24).position(|&c| c == b'\n')?;
    let text = std::str::from_utf8(&b[..line_end]).ok()?;
    let (w, h) = text.split_once(' ')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(w) || !digits(h) {
        return None;
    }
    let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0 && w.checked_mul(h)?.checked_mul(3)?.checked_add(line_end + 1)? == b.len()).then_some((
        w,
        h,
        line_end + 1,
    ))
}

/// The header is only checked loosely, so detection also requires a plausible pixel size, version and compression.
pub(crate) fn is_palm(bytes: &[u8]) -> bool {
    bytes.len() >= 16
        && matches!(bytes[8], 1 | 2 | 4 | 8 | 16)
        && bytes[9] <= 2
        && matches!(bytes[13], 0 | 1 | 2 | 0xff)
        && bytes[14..16] == [0, 0]
        && u16::from_be_bytes([bytes[0], bytes[1]]) > 0
        && u16::from_be_bytes([bytes[2], bytes[3]]) > 0
        && {
            let (w, bpp) = (
                usize::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                usize::from(bytes[8]),
            );
            usize::from(u16::from_be_bytes([bytes[4], bytes[5]])) == (w * bpp).div_ceil(16) * 2
        }
}

/// Width and height when the file is exactly an OTB bitmap.
pub(crate) fn otb_header(b: &[u8]) -> Option<(usize, usize)> {
    let (w, h) = (usize::from(*b.get(1)?), usize::from(*b.get(2)?));
    (b[0] == 0 && b.get(3) == Some(&1) && w > 0 && h > 0 && 4 + w.div_ceil(8) * h == b.len()).then_some((w, h))
}

fn is_pnm(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [b'P', b'1'..=b'7' | b'F' | b'f', b' ' | b'\t' | b'\r' | b'\n' | b'#', ..]
    )
}

fn is_bmp(bytes: &[u8]) -> bool {
    bytes.starts_with(b"BM")
        && bytes.get(14..18).is_some_and(|h| {
            matches!(
                u32::from_le_bytes([h[0], h[1], h[2], h[3]]),
                12 | 40 | 52 | 56 | 64 | 108 | 124
            )
        })
}

/// DNG (DNGVersion tag 0xC612 in IFD0) and Canon CR2 ("CR" after the TIFF header) are TIFF containers.
fn is_camera_raw(bytes: &[u8]) -> bool {
    if bytes.get(8..10) == Some(b"CR") {
        return true;
    }
    let le = bytes.starts_with(b"II");
    let u16_at = |at: usize| {
        bytes.get(at..at + 2).map(|b| {
            if le {
                u16::from_le_bytes([b[0], b[1]])
            } else {
                u16::from_be_bytes([b[0], b[1]])
            }
        })
    };
    let u32_at = |at: usize| {
        bytes.get(at..at + 4).map(|b| {
            if le {
                u32::from_le_bytes([b[0], b[1], b[2], b[3]])
            } else {
                u32::from_be_bytes([b[0], b[1], b[2], b[3]])
            }
        })
    };
    let Some(ifd) = u32_at(4).map(|o| o as usize) else {
        return false;
    };
    let Some(count) = u16_at(ifd) else {
        return false;
    };
    (0..usize::from(count)).any(|k| u16_at(ifd + 2 + 12 * k) == Some(0xC612))
}

/// First SOFn decides: SOF3 lossless, SOF55 (0xF7) JPEG-LS, anything else lossy JPEG.
fn jpeg_family(bytes: &[u8]) -> Format {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            break;
        }
        let marker = bytes[at + 1];
        match marker {
            0xC3 | 0xC7 | 0xCB | 0xCF => return Format::JpegLossless,
            0xF7 => return Format::JpegLs,
            0xC0..=0xCF if marker != 0xC4 && marker != 0xC8 && marker != 0xCC => {
                return Format::Jpeg;
            }
            0xFF => {
                at += 1;
                continue;
            }
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        at += 2 + len;
    }
    Format::Jpeg
}

/// CAP marker (0xFF50) in the main header with Pcap bit 15 set means Part 15 (HT) code blocks.
fn is_high_throughput(bytes: &[u8]) -> bool {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        let marker = [bytes[at], bytes[at + 1]];
        if marker == [0xFF, 0x90] {
            return false;
        }
        if marker == [0xFF, 0x50] {
            // Pcap bit n (1 = most significant) announces Part n; Part 15 is HTJ2K.
            return bytes
                .get(at + 4..at + 8)
                .is_some_and(|p| u32::from_be_bytes([p[0], p[1], p[2], p[3]]) & (1 << (32 - 15)) != 0);
        }
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        at += 2 + len;
    }
    false
}

fn iso_brand(bytes: &[u8]) -> Option<Format> {
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = size.min(bytes.len());
    let brands = bytes.get(8..end)?;
    let brands: Vec<&[u8; 4]> = brands
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|(_, b)| b)
        .collect();
    if brands.iter().any(|b| matches!(*b, b"avif" | b"avis")) {
        return Some(Format::Avif);
    }
    if brands.iter().any(|b| {
        matches!(
            *b,
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
        )
    }) {
        return Some(Format::Heif);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_signatures() {
        assert_eq!(Format::detect(b"\x89PNG\r\n\x1a\n...."), Some(Format::Png));
        assert_eq!(
            Format::detect(&[0xFF, 0xD8, 0xFF, 0xC3, 0, 11]),
            Some(Format::JpegLossless)
        );
        assert_eq!(Format::detect(&[0xFF, 0xD8, 0xFF, 0xF7, 0, 11]), Some(Format::JpegLs));
        assert_eq!(
            Format::detect(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 2, 0xFF, 0xC0, 0, 11]),
            Some(Format::Jpeg)
        );
        assert_eq!(
            Format::detect(b"\0\0\0\x18ftypavif\0\0\0\0mif1avif"),
            Some(Format::Avif)
        );
        assert_eq!(
            Format::detect(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"),
            Some(Format::Heif)
        );
        assert_eq!(Format::detect(b"nothing"), None);
    }
}
