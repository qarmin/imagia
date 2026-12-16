macro_rules! formats {
    ($($(#[$meta:meta])* $variant:ident,)*) => {
        /// Every format imagia knows, whether or not its feature is enabled.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Format {
            $($(#[$meta])* $variant,)*
        }

        impl Format {
            /// Every format in declaration order; where two formats share an extension the earlier one wins.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
        }
    };
}

formats! {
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
    /// Scalable Vector Graphics, decoded by rendering to RGBA8 (decode only).
    Svg,
    /// Camera raw (DNG, CR2, NEF, ...). Not detected from the bytes: many are TIFF underneath.
    Raw,
    /// DICOM RLE Lossless (PS3.5 Annex G). Has no signature; the shape comes from the DICOM header.
    Rle,
    Qoi,
    /// PBM, PGM, PPM, PAM and PFM.
    Pnm,
    Bmp,
    /// Has no magic number, see `codecs::tga::looks_like_tga`.
    Tga,
    /// First frame only.
    Gif,
    /// ICO and CUR: the largest image of the directory.
    Ico,
    /// OpenEXR scanline files, decoded to 16-bit as stored.
    Exr,
    /// Radiance RGBE, decoded to 16-bit as stored.
    Hdr,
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
    /// NRRD (magic `NRRD000` and a digit); raw encoding only.
    Nrrd,
    /// Bio-Rad confocal PIC: file id 12345 at offset 54, checked with the header fields.
    Biorad,
    /// MATLAB level 5 MAT file.
    Mat,
}

/// The Cargo feature group a format belongs to (`common`, `professional`, camera raw).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatGroup {
    Common,
    Professional,
    CameraRaw,
}

impl Format {
    /// Whether this build can decode the format (its Cargo feature is enabled).
    pub const fn is_enabled(self) -> bool {
        match self {
            Self::Jpeg => cfg!(feature = "jpeg"),
            Self::JpegLossless => cfg!(feature = "jpeg-lossless"),
            Self::JpegLs => cfg!(feature = "jpeg-ls"),
            Self::Png => cfg!(feature = "png"),
            Self::Tiff => cfg!(feature = "tiff"),
            Self::Webp => cfg!(feature = "webp"),
            Self::Jpeg2000 => cfg!(feature = "jpeg2000"),
            Self::Htj2k => cfg!(feature = "htj2k"),
            Self::Jxl => cfg!(feature = "jxl"),
            Self::Avif => cfg!(feature = "avif"),
            Self::Heif => cfg!(feature = "heif"),
            Self::Svg => cfg!(feature = "svg"),
            Self::Raw => cfg!(feature = "raw"),
            Self::Rle => cfg!(feature = "rle"),
            Self::Qoi => cfg!(feature = "qoi"),
            Self::Pnm => cfg!(feature = "pnm"),
            Self::Bmp => cfg!(feature = "bmp"),
            Self::Tga => cfg!(feature = "tga"),
            Self::Gif => cfg!(feature = "gif"),
            Self::Ico => cfg!(feature = "ico"),
            Self::Exr => cfg!(feature = "exr"),
            Self::Hdr => cfg!(feature = "hdr"),
            Self::Miff => cfg!(feature = "miff"),
            Self::Icns => cfg!(feature = "icns"),
            Self::Pgx => cfg!(feature = "pgx"),
            Self::Fits => cfg!(feature = "fits"),
            Self::Dpx => cfg!(feature = "dpx"),
            Self::Cineon => cfg!(feature = "cineon"),
            Self::Dds => cfg!(feature = "dds"),
            Self::Psd => cfg!(feature = "psd"),
            Self::Nrrd => cfg!(feature = "nrrd"),
            Self::Biorad => cfg!(feature = "biorad"),
            Self::Mat => cfg!(feature = "mat"),
        }
    }

    /// The formats this build can decode, in the order of [`Format::ALL`].
    pub fn enabled() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied().filter(|f| f.is_enabled())
    }

    /// The Cargo feature group (`common`, `professional`) that enables the format.
    pub const fn group(self) -> FormatGroup {
        match self {
            Self::Jpeg
            | Self::Png
            | Self::Gif
            | Self::Webp
            | Self::Tiff
            | Self::Bmp
            | Self::Ico
            | Self::Tga
            | Self::Qoi
            | Self::Pnm
            | Self::Hdr
            | Self::Exr
            | Self::Dds
            | Self::Jxl
            | Self::Avif
            | Self::Heif
            | Self::Svg
            | Self::Icns => FormatGroup::Common,
            Self::JpegLossless
            | Self::JpegLs
            | Self::Jpeg2000
            | Self::Htj2k
            | Self::Rle
            | Self::Fits
            | Self::Dpx
            | Self::Cineon
            | Self::Psd
            | Self::Miff
            | Self::Nrrd
            | Self::Mat
            | Self::Biorad
            | Self::Pgx => FormatGroup::Professional,
            Self::Raw => FormatGroup::CameraRaw,
        }
    }

    /// The Cargo feature that enables the format.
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
            Self::Svg => "svg",
            Self::Raw => "raw",
            Self::Rle => "rle",
            Self::Qoi => "qoi",
            Self::Pnm => "pnm",
            Self::Bmp => "bmp",
            Self::Tga => "tga",
            Self::Gif => "gif",
            Self::Ico => "ico",
            Self::Exr => "exr",
            Self::Hdr => "hdr",
            Self::Miff => "miff",
            Self::Icns => "icns",
            Self::Pgx => "pgx",
            Self::Fits => "fits",
            Self::Dpx => "dpx",
            Self::Cineon => "cineon",
            Self::Dds => "dds",
            Self::Psd => "psd",
            Self::Nrrd => "nrrd",
            Self::Biorad => "biorad",
            Self::Mat => "mat",
        }
    }

    /// Lower-case file name extensions, the usual one first.
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Jpeg => &["jpg", "jpeg", "jpe", "jfif"],
            Self::JpegLossless => &["ljpg", "jpg"],
            Self::JpegLs => &["jls"],
            Self::Png => &["png", "apng"],
            Self::Tiff => &["tif", "tiff"],
            Self::Webp => &["webp"],
            Self::Jpeg2000 => &["jp2", "j2k", "j2c", "jpc", "jpx"],
            Self::Htj2k => &["jph", "jhc"],
            Self::Jxl => &["jxl"],
            Self::Avif => &["avif", "avifs"],
            Self::Heif => &["heic", "heif", "hif"],
            Self::Svg => &["svg", "svgz"],
            Self::Raw => &[
                "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef", "srw", "mrw",
                "erf", "mef", "mos", "3fr", "fff", "iiq", "kdc", "dcr", "rwl",
            ],
            Self::Rle => &["rle"],
            Self::Qoi => &["qoi"],
            Self::Pnm => &["ppm", "pgm", "pbm", "pnm", "pam", "pfm"],
            Self::Bmp => &["bmp", "dib"],
            Self::Tga => &["tga", "icb", "vda", "vst"],
            Self::Gif => &["gif"],
            Self::Ico => &["ico", "cur"],
            Self::Miff => &["miff"],
            Self::Icns => &["icns"],
            Self::Pgx => &["pgx"],
            Self::Fits => &["fits", "fit", "fts"],
            Self::Dpx => &["dpx"],
            Self::Cineon => &["cin"],
            Self::Dds => &["dds"],
            Self::Psd => &["psd", "psb"],
            Self::Biorad => &["pic"],
            Self::Nrrd => &["nrrd", "nhdr"],
            Self::Mat => &["mat"],
            Self::Exr => &["exr"],
            Self::Hdr => &["hdr", "rgbe", "xyze"],
        }
    }

    /// The format a file name extension (with or without the dot, any case) stands for; `jpg` gives `Jpeg`.
    pub fn from_extension(extension: &str) -> Option<Self> {
        let wanted = extension.trim_start_matches('.').to_ascii_lowercase();
        Self::ALL
            .iter()
            .copied()
            .find(|f| f.extensions().contains(&wanted.as_str()))
    }

    /// The registered or conventional media type.
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg | Self::JpegLossless => "image/jpeg",
            Self::JpegLs => "image/jls",
            Self::Png => "image/png",
            Self::Tiff => "image/tiff",
            Self::Webp => "image/webp",
            Self::Jpeg2000 => "image/jp2",
            Self::Htj2k => "image/jph",
            Self::Jxl => "image/jxl",
            Self::Avif => "image/avif",
            Self::Heif => "image/heic",
            Self::Svg => "image/svg+xml",
            Self::Raw => "image/x-adobe-dng",
            Self::Qoi => "image/qoi",
            Self::Pnm => "image/x-portable-anymap",
            Self::Bmp => "image/bmp",
            Self::Tga => "image/x-tga",
            Self::Gif => "image/gif",
            Self::Ico => "image/vnd.microsoft.icon",
            Self::Icns => "image/x-icns",
            Self::Fits => "image/fits",
            Self::Dds => "image/vnd.ms-dds",
            Self::Psd => "image/vnd.adobe.photoshop",
            Self::Exr => "image/aces",
            Self::Hdr => "image/vnd.radiance",
            Self::Rle | Self::Miff | Self::Pgx | Self::Dpx | Self::Cineon | Self::Nrrd | Self::Biorad | Self::Mat => {
                "application/octet-stream"
            }
        }
    }

    /// Recognises a format from the first bytes; `None` for unknown data, raw files and RLE.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"FUJIFILMCCD-RAW")
            || bytes.starts_with(b"\0MRM")
            || bytes.starts_with(b"IIU\0")
            || matches!(bytes.get(..4), Some(b"IIRO" | b"IIRS" | b"MMOR"))
            || bytes.get(4..12) == Some(b"ftypcrx ")
        {
            return Some(Self::Raw);
        }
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
        if is_pnm(bytes) {
            return Some(Self::Pnm);
        }
        if is_bmp(bytes) {
            return Some(Self::Bmp);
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
        if bytes.len() >= 9 && bytes.starts_with(b"NRRD000") && bytes[7].is_ascii_digit() && bytes[8] == b'\n' {
            return Some(Self::Nrrd);
        }
        if crate::codecs::looks_like_biorad(bytes) {
            return Some(Self::Biorad);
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
        if looks_like_svg(bytes) || crate::codecs::looks_like_svgz(bytes) {
            return Some(Self::Svg);
        }
        if looks_like_ico(bytes) {
            return Some(Self::Ico);
        }
        if crate::codecs::is_dib(bytes) {
            return Some(Self::Bmp);
        }
        if crate::codecs::looks_like_tga(bytes) {
            return Some(Self::Tga);
        }
        None
    }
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

/// XML text (after an optional BOM) whose first element is `<svg`, possibly behind a prolog, comments and a DOCTYPE.
pub(crate) fn looks_like_svg(bytes: &[u8]) -> bool {
    const SCAN: usize = 4096;
    let head = &bytes[..bytes.len().min(SCAN)];
    let mut rest = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    loop {
        rest = rest.trim_ascii_start();
        let Some(tag) = rest.strip_prefix(b"<") else {
            return false;
        };
        let name_end = tag
            .iter()
            .position(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
            .unwrap_or(tag.len());
        let name = &tag[..name_end];
        if name == b"svg" || name.ends_with(b":svg") {
            return name_end < tag.len();
        }
        let end: &[u8] = match tag {
            t if t.starts_with(b"?") => b"?>",
            t if t.starts_with(b"!--") => b"-->",
            t if t.starts_with(b"!DOCTYPE") => {
                if t.iter().take_while(|&&c| c != b'>').any(|&c| c == b'[') {
                    b"]>"
                } else {
                    b">"
                }
            }
            _ => return false,
        };
        let Some(at) = rest.windows(end.len()).position(|w| w == end) else {
            return false;
        };
        rest = &rest[at + end.len()..];
    }
}

#[allow(dead_code, reason = "the fields are read only with the rla feature")]
pub(crate) struct RlaHeader {
    pub width: usize,
    pub height: usize,
    pub colors: usize,
    pub mattes: usize,
    pub bits: usize,
    pub matte_bits: usize,
    pub storage: usize,
    pub matte_storage: usize,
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

/// Canon CR2 ("CR" after the header), Phase One IIQ (`IIIICwaR` after the header) and classic TIFFs where a directory of the main chain or one of their `SubIFDs`
/// has `DNGVersion`, Kodak's KDC strip list, CFA or linear raw samples, a maker's raw compression code, or, in a file
/// naming its camera `Make`, 10 to 15-bit samples, or 16-bit ones with one or two per pixel or a single `BitsPerSample`
/// value (NEF, ARW, PEF, ERF, DCR, SRW, MOS... keep only a thumbnail in IFD0).
fn is_camera_raw(bytes: &[u8]) -> bool {
    const DNG_VERSION: u16 = 0xC612;
    const BITS_PER_SAMPLE: u16 = 258;
    const COMPRESSION: u16 = 259;
    /// Leaf, Sony, Epson/Samsung, Samsung, Samsung, Nikon and Kodak codes; Samsung's 32773 is also PackBits.
    const RAW_COMPRESSIONS: [u32; 7] = [99, 32767, 32769, 32770, 32772, 34713, 65000];
    const PHOTOMETRIC: u16 = 262;
    const MAKE: u16 = 271;
    const SAMPLES_PER_PIXEL: u16 = 277;
    const SUB_IFDS: u16 = 330;
    const KODAK_KDC_STRIPS: u16 = 0xFD04;
    const CFA: u32 = 32803;
    const LINEAR_RAW: u32 = 34892;
    if bytes.get(8..10) == Some(b"CR") || bytes.get(8..16) == Some(b"IIIICwaR") {
        return true;
    }
    if bytes.get(2..4).is_some_and(|v| v == [0, 43] || v == [43, 0]) {
        return false;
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
    let mut queue: Vec<usize> = u32_at(4).map(|o| o as usize).into_iter().collect();
    let mut visited = 0;
    let mut make = false;
    while let Some(ifd) = queue.pop() {
        visited += 1;
        if visited > 32 || ifd == 0 {
            continue;
        }
        let Some(count) = u16_at(ifd) else { continue };
        let (mut bits, mut bits_count, mut samples) = (0, 0, 1);
        for k in 0..usize::from(count) {
            let entry = ifd + 2 + 12 * k;
            let (Some(tag), Some(kind), Some(n)) = (u16_at(entry), u16_at(entry + 2), u32_at(entry + 4)) else {
                break;
            };
            let value = if kind == 3 && n <= 2 {
                u16_at(entry + 8).map(u32::from)
            } else {
                u32_at(entry + 8)
            };
            match (tag, value) {
                (DNG_VERSION | KODAK_KDC_STRIPS, _) | (PHOTOMETRIC, Some(CFA | LINEAR_RAW)) => return true,
                (COMPRESSION, Some(c)) if RAW_COMPRESSIONS.contains(&c) => return true,
                (MAKE, _) => make |= n > 1,
                (BITS_PER_SAMPLE, Some(v)) if n == 1 || (n == 2 && kind == 3) => (bits, bits_count) = (v, n),
                (BITS_PER_SAMPLE, Some(at)) => (bits, bits_count) = (u16_at(at as usize).map_or(0, u32::from), n),
                (SAMPLES_PER_PIXEL, Some(v)) => samples = v,
                (SUB_IFDS, Some(at)) if n == 1 => queue.push(at as usize),
                (SUB_IFDS, Some(at)) => {
                    queue
                        .extend((0..n.min(8) as usize).filter_map(|i| u32_at(at as usize + 4 * i).map(|o| o as usize)));
                }
                _ => {}
            }
        }
        if make && (10..=16).contains(&bits) && (samples <= 2 || bits_count == 1 || bits != 16) {
            return true;
        }
        if let Some(next) = u32_at(ifd + 2 + 12 * usize::from(count)) {
            queue.push(next as usize);
        }
    }
    false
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
        assert_eq!(Format::detect(b"\0MRM\0\0\0\x08"), Some(Format::Raw));
        assert_eq!(Format::detect(b"\0\0\0\x18ftypcrx \0\0\0\x01"), Some(Format::Raw));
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

    #[test]
    fn tiffs_with_cfa_sub_directories_are_camera_raw() {
        let tiff = |sub_photometric: u16| {
            let mut out = b"II*\0\x08\0\0\0".to_vec();
            let entry = |tag: u16, kind: u16, value: u32| {
                [tag.to_le_bytes(), kind.to_le_bytes()]
                    .concat()
                    .into_iter()
                    .chain(1_u32.to_le_bytes())
                    .chain(value.to_le_bytes())
                    .collect::<Vec<u8>>()
            };
            out.extend(1_u16.to_le_bytes());
            out.extend(entry(330, 4, 26));
            out.extend(0_u32.to_le_bytes());
            out.extend(1_u16.to_le_bytes());
            out.extend(entry(262, 3, u32::from(sub_photometric)));
            out.extend(0_u32.to_le_bytes());
            out
        };
        assert_eq!(Format::detect(&tiff(32803)), Some(Format::Raw));
        assert_eq!(Format::detect(&tiff(2)), Some(Format::Tiff));
    }
}
