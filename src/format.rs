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
    /// Dr. Halo CUT; no magic number, every row is decoded to check the header.
    Cut,
    /// X11 cursor (magic `Xcur`); the first image chunk.
    Xcursor,
    /// Softimage PIC (magic `53 80 F6 34`); 8-bit RGB with optional alpha.
    Softimage,
    /// Wavefront RLA; no magic number, the 740-byte header and the scanline offsets are checked.
    Rla,
    /// Microsoft Paint MSP (magic `DanM` or `LinS`); 1-bit.
    Msp,
    /// Khronos KTX 1.1 (magic `AB 4B 54 58 20 31 31 BB 0D 0A 1A 0A`); uncompressed 2D textures.
    Ktx,
    /// Valve Texture Format (magic `VTF\0`); uncompressed 8-bit and 565 textures.
    Vtf,
    /// GIMP pattern version 1: the `GPAT` magic sits at offset 20.
    GimpPat,
    /// GIMP brush version 2: the `GIMP` magic sits at offset 20.
    GimpBrush,
    /// PKM container of an ETC1, ETC2 or EAC texture (magic `PKM 10` or `PKM 20`).
    Pkm,
    /// ASTC texture file of ARM's astcenc (magic `13 AB A1 5C`), 2D LDR blocks.
    Astc,
    /// Autodesk Animator FLI/FLC (magic `0xAF11` or `0xAF12` at offset 4); first frame only.
    Fli,
    /// NRRD (magic `NRRD000` and a digit); raw encoding only.
    Nrrd,
    /// Bio-Rad confocal PIC: file id 12345 at offset 54, checked with the header fields.
    Biorad,
    /// Utah Raster Toolkit RLE (magic `52 CC`); 8-bit planes.
    UtahRle,
    /// Alias/Wavefront PIX; no magic number, the run lengths are checked against the header.
    Pix,
    /// IFF ILBM and PBM (Amiga); HAM is refused.
    Ilbm,
    /// MATLAB level 5 MAT file.
    Mat,
    /// DEC Sixel graphics.
    Sixel,
    /// Sony PlayStation TIM texture.
    Tim,
    /// ZX Spectrum screen dump; no magic number, exactly 6912 bytes.
    Scr,
    /// Commodore 64 Koala Painter multicolour bitmap; exactly 10003 bytes starting with the load address 0x6000.
    Koala,
    /// Commodore 64 Art Studio hires bitmap; 9009 (or 9002) bytes starting with the load address 0x2000.
    ArtStudio,
    /// Commodore 64 Doodle hires bitmap; exactly 9218 bytes starting with the load address 0x5C00.
    Doodle,
    /// MSX Screen 2 dump; exactly 14343 bytes starting with the BSAVE header FE 00 00 FF 37 00 00.
    Msx,
    /// MacPaint; no magic number, the header padding and the PackBits rows are checked.
    MacPaint,
    /// GEM raster (`.img`); no magic number, the header is checked.
    Gem,
    /// Atari ST Degas and Degas Elite; no magic number, resolution, palette and size are checked.
    Degas,
    /// Atari ST NEOchrome; no magic number, exactly 32128 bytes with a zero flag word, a resolution word and a palette.
    Neochrome,
}

/// The Cargo feature group a format belongs to (`common`, `professional`, `uncommon`, `retro`, camera raw).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatGroup {
    Common,
    Professional,
    Uncommon,
    Retro,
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
            Self::Farbfeld => cfg!(feature = "farbfeld"),
            Self::Pnm => cfg!(feature = "pnm"),
            Self::Bmp => cfg!(feature = "bmp"),
            Self::Tga => cfg!(feature = "tga"),
            Self::Gif => cfg!(feature = "gif"),
            Self::Ico => cfg!(feature = "ico"),
            Self::Pcx | Self::Dcx => cfg!(feature = "pcx"),
            Self::Sgi => cfg!(feature = "sgi"),
            Self::Sun => cfg!(feature = "sun"),
            Self::Wbmp => cfg!(feature = "wbmp"),
            Self::Xbm => cfg!(feature = "xbm"),
            Self::Exr => cfg!(feature = "exr"),
            Self::Hdr => cfg!(feature = "hdr"),
            Self::Xpm => cfg!(feature = "xpm"),
            Self::Xwd => cfg!(feature = "xwd"),
            Self::Miff => cfg!(feature = "miff"),
            Self::Icns => cfg!(feature = "icns"),
            Self::Pgx => cfg!(feature = "pgx"),
            Self::Fits => cfg!(feature = "fits"),
            Self::Dpx => cfg!(feature = "dpx"),
            Self::Cineon => cfg!(feature = "cineon"),
            Self::Dds => cfg!(feature = "dds"),
            Self::Psd => cfg!(feature = "psd"),
            Self::Avs => cfg!(feature = "avs"),
            Self::Mtv => cfg!(feature = "mtv"),
            Self::Viff => cfg!(feature = "viff"),
            Self::Hrz => cfg!(feature = "hrz"),
            Self::Palm => cfg!(feature = "palm"),
            Self::Otb => cfg!(feature = "otb"),
            Self::Cut => cfg!(feature = "cut"),
            Self::Xcursor => cfg!(feature = "xcursor"),
            Self::Softimage => cfg!(feature = "softimage"),
            Self::Rla => cfg!(feature = "rla"),
            Self::Msp => cfg!(feature = "msp"),
            Self::Ktx => cfg!(feature = "ktx"),
            Self::Vtf => cfg!(feature = "vtf"),
            Self::GimpPat => cfg!(feature = "gimppat"),
            Self::GimpBrush => cfg!(feature = "gimpbrush"),
            Self::Pkm => cfg!(feature = "pkm"),
            Self::Astc => cfg!(feature = "astc"),
            Self::Fli => cfg!(feature = "fli"),
            Self::Nrrd => cfg!(feature = "nrrd"),
            Self::Biorad => cfg!(feature = "biorad"),
            Self::UtahRle => cfg!(feature = "utahrle"),
            Self::Pix => cfg!(feature = "pix"),
            Self::Ilbm => cfg!(feature = "ilbm"),
            Self::Mat => cfg!(feature = "mat"),
            Self::Sixel => cfg!(feature = "sixel"),
            Self::Degas => cfg!(feature = "degas"),
            Self::Neochrome => cfg!(feature = "neochrome"),
            Self::Gem => cfg!(feature = "gem"),
            Self::Scr => cfg!(feature = "scr"),
            Self::Tim => cfg!(feature = "tim"),
            Self::Koala => cfg!(feature = "koala"),
            Self::ArtStudio => cfg!(feature = "artstudio"),
            Self::Doodle => cfg!(feature = "doodle"),
            Self::Msx => cfg!(feature = "msx"),
            Self::MacPaint => cfg!(feature = "macpaint"),
        }
    }

    /// The formats this build can decode, in the order of [`Format::ALL`].
    pub fn enabled() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied().filter(|f| f.is_enabled())
    }

    /// The Cargo feature group (`common`, `professional`, `uncommon`, `retro`) that enables the format.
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
            | Self::Svg => FormatGroup::Common,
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
            Self::Farbfeld
            | Self::Pcx
            | Self::Dcx
            | Self::Sgi
            | Self::Sun
            | Self::Wbmp
            | Self::Xbm
            | Self::Xpm
            | Self::Xwd
            | Self::Icns
            | Self::Avs
            | Self::Mtv
            | Self::Viff
            | Self::Rla
            | Self::Softimage
            | Self::UtahRle
            | Self::Pix
            | Self::Ktx
            | Self::Vtf
            | Self::Pkm
            | Self::Astc
            | Self::Palm
            | Self::Otb
            | Self::Cut
            | Self::Xcursor
            | Self::Msp
            | Self::GimpPat
            | Self::GimpBrush
            | Self::Fli => FormatGroup::Uncommon,
            Self::Hrz
            | Self::Ilbm
            | Self::Sixel
            | Self::Degas
            | Self::Neochrome
            | Self::Gem
            | Self::Scr
            | Self::Tim
            | Self::Koala
            | Self::ArtStudio
            | Self::Doodle
            | Self::Msx
            | Self::MacPaint => FormatGroup::Retro,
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
            Self::Viff => "viff",
            Self::Hrz => "hrz",
            Self::Palm => "palm",
            Self::Otb => "otb",
            Self::Cut => "cut",
            Self::Xcursor => "xcursor",
            Self::Softimage => "softimage",
            Self::Rla => "rla",
            Self::Msp => "msp",
            Self::Ktx => "ktx",
            Self::Vtf => "vtf",
            Self::GimpPat => "gimppat",
            Self::GimpBrush => "gimpbrush",
            Self::Pkm => "pkm",
            Self::Astc => "astc",
            Self::Fli => "fli",
            Self::Nrrd => "nrrd",
            Self::Biorad => "biorad",
            Self::UtahRle => "utahrle",
            Self::Pix => "pix",
            Self::Ilbm => "ilbm",
            Self::Mat => "mat",
            Self::Sixel => "sixel",
            Self::Degas => "degas",
            Self::Neochrome => "neochrome",
            Self::Gem => "gem",
            Self::Scr => "scr",
            Self::Tim => "tim",
            Self::Koala => "koala",
            Self::ArtStudio => "artstudio",
            Self::Doodle => "doodle",
            Self::Msx => "msx",
            Self::MacPaint => "macpaint",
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
            Self::Farbfeld => &["ff"],
            Self::Pnm => &["ppm", "pgm", "pbm", "pnm", "pam", "pfm"],
            Self::Bmp => &["bmp", "dib"],
            Self::Tga => &["tga", "icb", "vda", "vst"],
            Self::Gif => &["gif"],
            Self::Ico => &["ico", "cur"],
            Self::Pcx => &["pcx"],
            Self::Dcx => &["dcx"],
            Self::Sgi => &["sgi", "rgb", "rgba", "bw"],
            Self::Sun => &["ras", "sun"],
            Self::Wbmp => &["wbmp"],
            Self::Xbm => &["xbm"],
            Self::Xpm => &["xpm"],
            Self::Xwd => &["xwd"],
            Self::Miff => &["miff"],
            Self::Icns => &["icns"],
            Self::Pgx => &["pgx"],
            Self::Fits => &["fits", "fit", "fts"],
            Self::Dpx => &["dpx"],
            Self::Cineon => &["cin"],
            Self::Dds => &["dds"],
            Self::Psd => &["psd", "psb"],
            Self::Avs => &["avs"],
            Self::Mtv => &["mtv"],
            Self::Viff => &["xv", "viff"],
            Self::Hrz => &["hrz"],
            Self::Palm => &["palm"],
            Self::Otb => &["otb"],
            Self::Cut => &["cut"],
            Self::Xcursor => &["xcursor"],
            Self::Softimage | Self::Biorad => &["pic"],
            Self::Rla => &["rla"],
            Self::Msp => &["msp"],
            Self::Ktx => &["ktx", "ktx2"],
            Self::Vtf => &["vtf"],
            Self::GimpPat => &["pat"],
            Self::GimpBrush => &["gbr"],
            Self::Pkm => &["pkm"],
            Self::Astc => &["astc"],
            Self::Fli => &["fli", "flc"],
            Self::Nrrd => &["nrrd", "nhdr"],
            Self::UtahRle => &["urle"],
            Self::Pix => &["pix", "als"],
            Self::Ilbm => &["iff", "ilbm", "lbm"],
            Self::Mat => &["mat"],
            Self::Sixel => &["six", "sixel"],
            Self::Gem => &["img"],
            Self::Scr => &["scr"],
            Self::Tim => &["tim"],
            Self::Koala => &["koa", "kla"],
            Self::ArtStudio => &["art", "aas"],
            Self::Doodle => &["dd", "jj"],
            Self::Msx => &["sc2"],
            Self::MacPaint => &["mac", "pntg", "macpaint"],
            Self::Degas => &["pi1", "pi2", "pi3", "pc1", "pc2", "pc3"],
            Self::Neochrome => &["neo"],
            Self::Exr => &["exr"],
            Self::Hdr => &["hdr", "rgbe", "xyze"],
        }
    }

    /// The format a file name extension (with or without the dot, any case) stands for; `jpg` gives `Jpeg`, `pic` gives `Softimage`.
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
            Self::Pcx | Self::Dcx => "image/x-pcx",
            Self::Sgi => "image/x-sgi",
            Self::Sun => "image/x-sun-raster",
            Self::Wbmp => "image/vnd.wap.wbmp",
            Self::Xbm => "image/x-xbitmap",
            Self::Xpm => "image/x-xpixmap",
            Self::Xwd => "image/x-xwindowdump",
            Self::Icns => "image/x-icns",
            Self::Fits => "image/fits",
            Self::Dds => "image/vnd.ms-dds",
            Self::Psd => "image/vnd.adobe.photoshop",
            Self::Exr => "image/aces",
            Self::Hdr => "image/vnd.radiance",
            Self::Ilbm => "image/x-ilbm",
            Self::Sixel => "image/x-sixel",
            Self::Degas => "image/x-degas",
            Self::Gem => "image/x-gem",
            Self::MacPaint => "image/x-macpaint",
            Self::Tim => "image/x-tim",
            Self::Rle
            | Self::Farbfeld
            | Self::Miff
            | Self::Pgx
            | Self::Dpx
            | Self::Cineon
            | Self::Avs
            | Self::Mtv
            | Self::Viff
            | Self::Hrz
            | Self::Palm
            | Self::Otb
            | Self::Cut
            | Self::Xcursor
            | Self::Softimage
            | Self::Rla
            | Self::Msp
            | Self::Ktx
            | Self::Vtf
            | Self::GimpPat
            | Self::GimpBrush
            | Self::Pkm
            | Self::Astc
            | Self::Fli
            | Self::Nrrd
            | Self::Biorad
            | Self::Neochrome
            | Self::UtahRle
            | Self::Pix
            | Self::Scr
            | Self::Koala
            | Self::ArtStudio
            | Self::Doodle
            | Self::Msx
            | Self::Mat => "application/octet-stream",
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
        if bytes.len() >= 104 && bytes.starts_with(&[0x53, 0x80, 0xF6, 0x34]) && &bytes[88..92] == b"PICT" {
            return Some(Self::Softimage);
        }
        if bytes.len() >= 64
            && bytes.starts_with(&[0xAB, b'K', b'T', b'X', b' '])
            && matches!(&bytes[5..12], b"11\xBB\r\n\x1A\n" | b"20\xBB\r\n\x1A\n")
        {
            return Some(Self::Ktx);
        }
        if bytes.len() >= 24 && bytes[20..24] == *b"GPAT" && bytes[4..8] == [0, 0, 0, 1] {
            return Some(Self::GimpPat);
        }
        if bytes.len() >= 28 && bytes[20..24] == *b"GIMP" && bytes[4..8] == [0, 0, 0, 2] {
            return Some(Self::GimpBrush);
        }
        if bytes.len() >= 16 && bytes.starts_with(&[0x13, 0xAB, 0xA1, 0x5C]) {
            return Some(Self::Astc);
        }
        if bytes.len() >= 16 && bytes.starts_with(b"PKM ") && matches!(&bytes[4..6], b"10" | b"20") {
            return Some(Self::Pkm);
        }
        if bytes.len() >= 9 && bytes.starts_with(b"NRRD000") && bytes[7].is_ascii_digit() && bytes[8] == b'\n' {
            return Some(Self::Nrrd);
        }
        if crate::codecs::looks_like_biorad(bytes) {
            return Some(Self::Biorad);
        }
        if fli_header(bytes).is_some() {
            return Some(Self::Fli);
        }
        if bytes.len() >= 64 && bytes.starts_with(b"VTF\0") {
            return Some(Self::Vtf);
        }
        if bytes.len() >= 32 && (bytes.starts_with(b"DanM") || bytes.starts_with(b"LinS")) {
            return Some(Self::Msp);
        }
        if bytes.len() >= 16 && bytes.starts_with(b"Xcur") {
            return Some(Self::Xcursor);
        }
        if bytes.len() >= 15 && bytes[0] == 0x52 && bytes[1] == 0xCC {
            return Some(Self::UtahRle);
        }
        if bytes.len() >= 128 && bytes.starts_with(b"MATLAB 5.0 MAT-file") {
            return Some(Self::Mat);
        }
        if bytes.len() >= 12 && bytes.starts_with(b"FORM") && matches!(&bytes[8..12], b"ILBM" | b"PBM ") {
            return Some(Self::Ilbm);
        }
        if bytes.starts_with(b"icns") {
            return Some(Self::Icns);
        }
        if bytes.starts_with(b"id=ImageMagick") {
            return Some(Self::Miff);
        }
        if bytes.starts_with(b"/* XPM */") || bytes.starts_with(b"! XPM2") {
            return Some(Self::Xpm);
        }
        if looks_like_svg(bytes) || crate::codecs::looks_like_svgz(bytes) {
            return Some(Self::Svg);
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
        if crate::codecs::is_dib(bytes) {
            return Some(Self::Bmp);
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
        if cut_header(bytes).is_some() {
            return Some(Self::Cut);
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
        if sixel_introducer(bytes).is_some() {
            return Some(Self::Sixel);
        }
        if looks_like_tim(bytes) {
            return Some(Self::Tim);
        }
        if bytes.len() == 10003 && bytes.starts_with(&[0x00, 0x60]) {
            return Some(Self::Koala);
        }
        if (bytes.len() == 9009 || bytes.len() == 9002) && bytes.starts_with(&[0x00, 0x20]) {
            return Some(Self::ArtStudio);
        }
        if bytes.len() == 9218 && bytes.starts_with(&[0x00, 0x5C]) {
            return Some(Self::Doodle);
        }
        if bytes.len() == 14343 && bytes.starts_with(&[0xFE, 0x00, 0x00, 0xFF, 0x37, 0x00, 0x00]) {
            return Some(Self::Msx);
        }
        if gem_header(bytes) {
            return Some(Self::Gem);
        }
        if neochrome_header(bytes) {
            return Some(Self::Neochrome);
        }
        if degas_header(bytes).is_some() {
            return Some(Self::Degas);
        }
        if rla_header(bytes).is_some() {
            return Some(Self::Rla);
        }
        if pix_header(bytes).is_some() {
            return Some(Self::Pix);
        }
        if crate::codecs::looks_like_macpaint(bytes) {
            return Some(Self::MacPaint);
        }
        if bytes.len() == 6912 {
            return Some(Self::Scr);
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

pub(crate) const RLA_HEADER: usize = 740;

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

/// The active window and channel layout when the data starts with a consistent Wavefront RLA header and offset table.
pub(crate) fn rla_header(b: &[u8]) -> Option<RlaHeader> {
    if b.len() < RLA_HEADER + 4 {
        return None;
    }
    let word = |at: usize| usize::from(u16::from_be_bytes([b[at], b[at + 1]]));
    let signed = |at: usize| i32::from(i16::from_be_bytes([b[at], b[at + 1]]));
    let (width, height) = (signed(10) - signed(8) + 1, signed(14) - signed(12) + 1);
    if !(1..=32767).contains(&width) || !(1..=32767).contains(&height) {
        return None;
    }
    let (width, height) = (width as usize, height as usize);
    let (colors, mattes, auxiliaries) = (word(20), word(22), word(24));
    let storage_ok = |at| matches!(word(at), 0 | 1 | 2 | 4);
    if !matches!(word(26), 0xFFFE | 0xFFFD)
        || !matches!(colors, 1 | 3)
        || mattes > 3
        || auxiliaries > 8
        || !storage_ok(18)
        || (mattes > 0 && !storage_ok(660))
    {
        return None;
    }
    let table = RLA_HEADER + height * 4;
    if b.len() <= table {
        return None;
    }
    let all_inside = b[RLA_HEADER..table].as_chunks::<4>().0.iter().all(|c| {
        usize::try_from(i32::from_be_bytes([c[0], c[1], c[2], c[3]])).is_ok_and(|o| o >= table && o < b.len())
    });
    all_inside.then_some(RlaHeader {
        width,
        height,
        colors,
        mattes,
        bits: word(658),
        matte_bits: word(662),
        storage: word(18),
        matte_storage: word(660),
    })
}

/// Width, height and the offset of the first frame when the data starts like an FLI or FLC animation.
pub(crate) fn fli_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let word = |at: usize| usize::from(u16::from_le_bytes([b[at], b[at + 1]]));
    if b.len() < HEADER_FLI + 16 || !matches!(word(4), 0xAF11 | 0xAF12) || word(12) != 8 {
        return None;
    }
    let (w, h) = (word(8), word(10));
    let offset = if word(4) == 0xAF12 {
        u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize
    } else {
        0
    };
    let frame_at = if offset == 0 { HEADER_FLI } else { offset };
    let magic = b.get(frame_at + 4..frame_at + 6)?;
    let frame_ok = b.len() >= frame_at + 16 && u16::from_le_bytes([magic[0], magic[1]]) == 0xF1FA;
    (w != 0 && h != 0 && frame_ok).then_some((w, h, frame_at))
}

const HEADER_FLI: usize = 128;

/// Width, height and depth in bits when the file is exactly an Alias PIX image.
pub(crate) fn pix_header(b: &[u8]) -> Option<(usize, usize, usize)> {
    let word = |at: usize| usize::from(u16::from_be_bytes([b[at], b[at + 1]]));
    if b.len() < 12 {
        return None;
    }
    let (w, h, depth) = (word(0), word(2), word(8));
    if w == 0 || h == 0 || !matches!(depth, 8 | 24) {
        return None;
    }
    let step = 1 + depth / 8;
    let mut covered = 0usize;
    let mut rest = &b[10..];
    while let Some((run, tail)) = rest.split_at_checked(step) {
        if run[0] == 0 {
            return None;
        }
        covered += usize::from(run[0]);
        if covered > w * h {
            return None;
        }
        rest = tail;
    }
    (rest.is_empty() && covered == w * h).then_some((w, h, depth))
}

/// Offset of the first byte after the `q` of the introducer, if the data starts with one.
pub(crate) fn sixel_introducer(bytes: &[u8]) -> Option<usize> {
    let rest = if bytes.starts_with(&[0x1B, b'P']) {
        &bytes[2..]
    } else {
        bytes.strip_prefix(&[0x90])?
    };
    let skip = bytes.len() - rest.len();
    let end = rest.iter().take(32).position(|b| !(b.is_ascii_digit() || *b == b';'))?;
    (rest[end] == b'q').then_some(skip + end + 1)
}

/// Resolution (0 to 2) and the packed flag when the data looks like a Degas picture.
pub(crate) fn degas_header(b: &[u8]) -> Option<(u16, bool)> {
    if b.len() < 36 {
        return None;
    }
    let word = u16::from_be_bytes([b[0], b[1]]);
    let (resolution, packed) = (word & 0x7FFF, word & 0x8000 != 0);
    let planes = match resolution {
        0 => 4,
        1 => 2,
        2 => 1,
        _ => return None,
    };
    if b[2..34].as_chunks::<2>().0.iter().any(|c| c[0] > 0x0F) {
        return None;
    }
    if packed {
        return (b.len() > 34 + 200 * planes && b.len() < 34 + 32000 + 1024).then_some((resolution, true));
    }
    matches!(b.len(), 32034 | 32066 | 32128).then_some((resolution, false))
}

/// Whether the data looks like a NEOchrome picture: 32128 bytes, zero flag, resolution 0 to 2, ST/STE palette, printable name.
pub(crate) fn neochrome_header(b: &[u8]) -> bool {
    b.len() == 32128
        && b[..2] == [0, 0]
        && b[2] == 0
        && b[3] <= 2
        && b[4..36].as_chunks::<2>().0.iter().all(|c| c[0] <= 0x0F)
        && b[36..48].iter().all(|&v| v == 0 || (0x20..0x7F).contains(&v))
}

/// Whether the data starts with a plausible GEM raster header (version 1, XIMG when longer than eight words).
pub(crate) fn gem_header(b: &[u8]) -> bool {
    if b.len() < 16 {
        return false;
    }
    let word = |i: usize| usize::from(u16::from_be_bytes([b[2 * i], b[2 * i + 1]]));
    let (header_words, planes, pattern, w, h) = (word(1), word(2), word(3), word(6), word(7));
    word(0) == 1
        && (1..=8).contains(&planes)
        && (1..=8).contains(&pattern)
        && w > 0
        && h > 0
        && header_words >= 8
        && header_words * 2 <= b.len()
        && (header_words == 8 || (header_words >= 11 && &b[16..20] == b"XIMG"))
}

/// Whether the data starts like a PlayStation TIM texture (magic 0x10, a flags word with only the known bits).
pub(crate) fn looks_like_tim(b: &[u8]) -> bool {
    b.len() >= 20 && b[..4] == [0x10, 0, 0, 0] && u32::from_le_bytes([b[4], b[5], b[6], b[7]]) & !0x0B == 0
}

/// Width and height when the file is exactly an OTB bitmap.
pub(crate) fn otb_header(b: &[u8]) -> Option<(usize, usize)> {
    let (w, h) = (usize::from(*b.get(1)?), usize::from(*b.get(2)?));
    (b[0] == 0 && b.get(3) == Some(&1) && w > 0 && h > 0 && 4 + w.div_ceil(8) * h == b.len()).then_some((w, h))
}

/// Appends the pixels of one Dr. Halo CUT row (counted runs `0x80 | n, value` and literals `n, bytes...`, ended by 0).
pub(crate) fn cut_row(data: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut at = 0;
    while let Some(&code) = data.get(at) {
        at += 1;
        let count = usize::from(code & 0x7F);
        if code == 0 {
            break;
        }
        if code & 0x80 != 0 {
            let value = *data.get(at)?;
            at += 1;
            out.resize(out.len() + count, value);
        } else {
            out.extend_from_slice(data.get(at..at + count)?);
            at += count;
        }
    }
    Some(())
}

/// Width and height when the file is exactly a Dr. Halo CUT image: `w:u16 h:u16 0:u16`, then `len:u16` and a row each.
pub(crate) fn cut_header(b: &[u8]) -> Option<(usize, usize)> {
    let word = |at: usize| Some(usize::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])));
    let (w, h) = (word(0)?, word(2)?);
    if w == 0 || h == 0 || word(4)? != 0 {
        return None;
    }
    let mut at = 6;
    let mut row = Vec::with_capacity(w);
    for _ in 0..h {
        let len = word(at)?;
        let data = b.get(at + 2..at + 2 + len)?;
        row.clear();
        cut_row(data, &mut row)?;
        if row.len() != w {
            return None;
        }
        at += 2 + len;
    }
    (at == b.len()).then_some((w, h))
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
