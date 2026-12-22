//! The formats of this crate: detection from the first bytes, file name extensions and decoding.

use imagia::{CustomInfo, FloatImage, Frame, Image, Result};

#[allow(
    unused_imports,
    reason = "which header checks the formats use depends on the enabled features"
)]
use crate::{Options, detect};

/// A format this crate decodes; only the variants of the enabled features exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Format {
    #[cfg(feature = "ktx")]
    Ktx,
    #[cfg(feature = "vtf")]
    Vtf,
    #[cfg(feature = "astc")]
    Astc,
    #[cfg(feature = "pkm")]
    Pkm,
    #[cfg(feature = "farbfeld")]
    Farbfeld,
    #[cfg(feature = "sun")]
    Sun,
    #[cfg(feature = "fits")]
    Fits,
    #[cfg(feature = "cineon")]
    Cineon,
    #[cfg(feature = "pgx")]
    Pgx,
    #[cfg(feature = "pcx")]
    Dcx,
    #[cfg(feature = "viff")]
    Viff,
    #[cfg(feature = "softimage")]
    Softimage,
    #[cfg(feature = "gimppat")]
    GimpPat,
    #[cfg(feature = "gimpbrush")]
    GimpBrush,
    #[cfg(feature = "nrrd")]
    Nrrd,
    #[cfg(feature = "biorad")]
    Biorad,
    #[cfg(feature = "fli")]
    Fli,
    #[cfg(feature = "msp")]
    Msp,
    #[cfg(feature = "xcursor")]
    Xcursor,
    #[cfg(feature = "utahrle")]
    UtahRle,
    #[cfg(feature = "mat")]
    Mat,
    #[cfg(feature = "ilbm")]
    Ilbm,
    #[cfg(feature = "miff")]
    Miff,
    #[cfg(feature = "xpm")]
    Xpm,
    #[cfg(feature = "xwd")]
    Xwd,
    #[cfg(feature = "xbm")]
    Xbm,
    #[cfg(feature = "wbmp")]
    Wbmp,
    #[cfg(feature = "sgi")]
    Sgi,
    #[cfg(feature = "pcx")]
    Pcx,
    #[cfg(feature = "avs")]
    Avs,
    #[cfg(feature = "otb")]
    Otb,
    #[cfg(feature = "cut")]
    Cut,
    #[cfg(feature = "palm")]
    Palm,
    #[cfg(feature = "hrz")]
    Hrz,
    #[cfg(feature = "mtv")]
    Mtv,
    #[cfg(feature = "sixel")]
    Sixel,
    #[cfg(feature = "tim")]
    Tim,
    #[cfg(feature = "koala")]
    Koala,
    #[cfg(feature = "artstudio")]
    ArtStudio,
    #[cfg(feature = "doodle")]
    Doodle,
    #[cfg(feature = "msx")]
    Msx,
    #[cfg(feature = "gem")]
    Gem,
    #[cfg(feature = "neochrome")]
    Neochrome,
    #[cfg(feature = "degas")]
    Degas,
    #[cfg(feature = "rla")]
    Rla,
    #[cfg(feature = "pix")]
    Pix,
    #[cfg(feature = "macpaint")]
    MacPaint,
    #[cfg(feature = "scr")]
    Scr,
}

/// Detection order: the first match wins, so specific signatures come before the size based ones.
const ORDER: &[Format] = &[
    #[cfg(feature = "ktx")]
    Format::Ktx,
    #[cfg(feature = "vtf")]
    Format::Vtf,
    #[cfg(feature = "astc")]
    Format::Astc,
    #[cfg(feature = "pkm")]
    Format::Pkm,
    #[cfg(feature = "farbfeld")]
    Format::Farbfeld,
    #[cfg(feature = "sun")]
    Format::Sun,
    #[cfg(feature = "fits")]
    Format::Fits,
    #[cfg(feature = "cineon")]
    Format::Cineon,
    #[cfg(feature = "pgx")]
    Format::Pgx,
    #[cfg(feature = "pcx")]
    Format::Dcx,
    #[cfg(feature = "viff")]
    Format::Viff,
    #[cfg(feature = "softimage")]
    Format::Softimage,
    #[cfg(feature = "gimppat")]
    Format::GimpPat,
    #[cfg(feature = "gimpbrush")]
    Format::GimpBrush,
    #[cfg(feature = "nrrd")]
    Format::Nrrd,
    #[cfg(feature = "biorad")]
    Format::Biorad,
    #[cfg(feature = "fli")]
    Format::Fli,
    #[cfg(feature = "msp")]
    Format::Msp,
    #[cfg(feature = "xcursor")]
    Format::Xcursor,
    #[cfg(feature = "utahrle")]
    Format::UtahRle,
    #[cfg(feature = "mat")]
    Format::Mat,
    #[cfg(feature = "ilbm")]
    Format::Ilbm,
    #[cfg(feature = "miff")]
    Format::Miff,
    #[cfg(feature = "xpm")]
    Format::Xpm,
    #[cfg(feature = "xwd")]
    Format::Xwd,
    #[cfg(feature = "xbm")]
    Format::Xbm,
    #[cfg(feature = "wbmp")]
    Format::Wbmp,
    #[cfg(feature = "sgi")]
    Format::Sgi,
    #[cfg(feature = "pcx")]
    Format::Pcx,
    #[cfg(feature = "avs")]
    Format::Avs,
    #[cfg(feature = "otb")]
    Format::Otb,
    #[cfg(feature = "cut")]
    Format::Cut,
    #[cfg(feature = "palm")]
    Format::Palm,
    #[cfg(feature = "hrz")]
    Format::Hrz,
    #[cfg(feature = "mtv")]
    Format::Mtv,
    #[cfg(feature = "sixel")]
    Format::Sixel,
    #[cfg(feature = "tim")]
    Format::Tim,
    #[cfg(feature = "koala")]
    Format::Koala,
    #[cfg(feature = "artstudio")]
    Format::ArtStudio,
    #[cfg(feature = "doodle")]
    Format::Doodle,
    #[cfg(feature = "msx")]
    Format::Msx,
    #[cfg(feature = "gem")]
    Format::Gem,
    #[cfg(feature = "neochrome")]
    Format::Neochrome,
    #[cfg(feature = "degas")]
    Format::Degas,
    #[cfg(feature = "rla")]
    Format::Rla,
    #[cfg(feature = "pix")]
    Format::Pix,
    #[cfg(feature = "macpaint")]
    Format::MacPaint,
    #[cfg(feature = "scr")]
    Format::Scr,
];

impl Format {
    /// Every format of the enabled features.
    pub const ALL: &'static [Self] = ORDER;

    /// Recognises a format from the first bytes; the formats without a signature are matched by size and layout, so call this only for data that imagia itself does not know.
    #[must_use]
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        Self::ALL.iter().copied().find(|format| format.matches(bytes))
    }

    #[allow(unused_variables, reason = "a build without any format has nothing to match")]
    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => {
                bytes.len() >= 64
                    && bytes.starts_with(&[0xAB, b'K', b'T', b'X', b' '])
                    && matches!(&bytes[5..12], b"11\xBB\r\n\x1A\n" | b"20\xBB\r\n\x1A\n")
            }
            #[cfg(feature = "vtf")]
            Self::Vtf => bytes.len() >= 64 && bytes.starts_with(b"VTF\0"),
            #[cfg(feature = "astc")]
            Self::Astc => bytes.len() >= 16 && bytes.starts_with(&[0x13, 0xAB, 0xA1, 0x5C]),
            #[cfg(feature = "pkm")]
            Self::Pkm => bytes.len() >= 16 && bytes.starts_with(b"PKM ") && matches!(&bytes[4..6], b"10" | b"20"),
            #[cfg(feature = "farbfeld")]
            Self::Farbfeld => bytes.starts_with(b"farbfeld"),
            #[cfg(feature = "sun")]
            Self::Sun => bytes.starts_with(&[0x59, 0xA6, 0x6A, 0x95]),
            #[cfg(feature = "fits")]
            Self::Fits => bytes.starts_with(b"SIMPLE  ="),
            #[cfg(feature = "cineon")]
            Self::Cineon => {
                bytes.starts_with(&[0x80, 0x2A, 0x5F, 0xD7]) || bytes.starts_with(&[0xD7, 0x5F, 0x2A, 0x80])
            }
            #[cfg(feature = "pgx")]
            Self::Pgx => bytes.starts_with(b"PG ML ") || bytes.starts_with(b"PG LM "),
            #[cfg(feature = "pcx")]
            Self::Dcx => bytes.starts_with(&[0xB1, 0x68, 0xDE, 0x3A]),
            #[cfg(feature = "viff")]
            Self::Viff => crate::formats::viff::is_viff(bytes),
            #[cfg(feature = "softimage")]
            Self::Softimage => crate::formats::softimage::is_softimage(bytes),
            #[cfg(feature = "gimppat")]
            Self::GimpPat => bytes.len() >= 24 && bytes[20..24] == *b"GPAT" && bytes[4..8] == [0, 0, 0, 1],
            #[cfg(feature = "gimpbrush")]
            Self::GimpBrush => bytes.len() >= 28 && bytes[20..24] == *b"GIMP" && bytes[4..8] == [0, 0, 0, 2],
            #[cfg(feature = "nrrd")]
            Self::Nrrd => {
                bytes.len() >= 9 && bytes.starts_with(b"NRRD000") && bytes[7].is_ascii_digit() && bytes[8] == b'\n'
            }
            #[cfg(feature = "biorad")]
            Self::Biorad => crate::formats::biorad::looks_like_biorad(bytes),
            #[cfg(feature = "fli")]
            Self::Fli => detect::fli_header(bytes).is_some(),
            #[cfg(feature = "msp")]
            Self::Msp => bytes.len() >= 32 && (bytes.starts_with(b"DanM") || bytes.starts_with(b"LinS")),
            #[cfg(feature = "xcursor")]
            Self::Xcursor => bytes.len() >= 16 && bytes.starts_with(b"Xcur"),
            #[cfg(feature = "utahrle")]
            Self::UtahRle => crate::formats::utahrle::is_utah_rle(bytes),
            #[cfg(feature = "mat")]
            Self::Mat => crate::formats::mat::is_mat(bytes),
            #[cfg(feature = "ilbm")]
            Self::Ilbm => bytes.len() >= 12 && bytes.starts_with(b"FORM") && matches!(&bytes[8..12], b"ILBM" | b"PBM "),
            #[cfg(feature = "miff")]
            Self::Miff => bytes.starts_with(b"id=ImageMagick"),
            #[cfg(feature = "xpm")]
            Self::Xpm => bytes.starts_with(b"/* XPM */") || bytes.starts_with(b"! XPM2"),
            #[cfg(feature = "xwd")]
            Self::Xwd => detect::looks_like_xwd(bytes),
            #[cfg(feature = "xbm")]
            Self::Xbm => detect::looks_like_xbm(bytes),
            #[cfg(feature = "wbmp")]
            Self::Wbmp => detect::looks_like_wbmp(bytes),
            #[cfg(feature = "sgi")]
            Self::Sgi => detect::looks_like_sgi(bytes),
            #[cfg(feature = "pcx")]
            Self::Pcx => detect::looks_like_pcx(bytes),
            #[cfg(feature = "avs")]
            Self::Avs => detect::avs_header(bytes).is_some(),
            #[cfg(feature = "otb")]
            Self::Otb => detect::otb_header(bytes).is_some(),
            #[cfg(feature = "cut")]
            Self::Cut => detect::cut_header(bytes).is_some(),
            #[cfg(feature = "palm")]
            Self::Palm => detect::is_palm(bytes),
            #[cfg(feature = "hrz")]
            Self::Hrz => bytes.len() == 256 * 240 * 3,
            #[cfg(feature = "mtv")]
            Self::Mtv => detect::mtv_header(bytes).is_some(),
            #[cfg(feature = "sixel")]
            Self::Sixel => detect::sixel_introducer(bytes).is_some(),
            #[cfg(feature = "tim")]
            Self::Tim => detect::looks_like_tim(bytes),
            #[cfg(feature = "koala")]
            Self::Koala => bytes.len() == 10003 && bytes.starts_with(&[0x00, 0x60]),
            #[cfg(feature = "artstudio")]
            Self::ArtStudio => (bytes.len() == 9009 || bytes.len() == 9002) && bytes.starts_with(&[0x00, 0x20]),
            #[cfg(feature = "doodle")]
            Self::Doodle => bytes.len() == 9218 && bytes.starts_with(&[0x00, 0x5C]),
            #[cfg(feature = "msx")]
            Self::Msx => bytes.len() == 14343 && bytes.starts_with(&[0xFE, 0x00, 0x00, 0xFF, 0x37, 0x00, 0x00]),
            #[cfg(feature = "gem")]
            Self::Gem => detect::gem_header(bytes),
            #[cfg(feature = "neochrome")]
            Self::Neochrome => detect::neochrome_header(bytes),
            #[cfg(feature = "degas")]
            Self::Degas => detect::degas_header(bytes).is_some(),
            #[cfg(feature = "rla")]
            Self::Rla => detect::rla_header(bytes).is_some(),
            #[cfg(feature = "pix")]
            Self::Pix => detect::pix_header(bytes).is_some(),
            #[cfg(feature = "macpaint")]
            Self::MacPaint => crate::formats::macpaint::looks_like_macpaint(bytes),
            #[cfg(feature = "scr")]
            Self::Scr => bytes.len() == 6912,
        }
    }

    /// Lower-case file name extensions, the usual one first.
    #[must_use]
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => &["ktx", "ktx2"],
            #[cfg(feature = "vtf")]
            Self::Vtf => &["vtf"],
            #[cfg(feature = "astc")]
            Self::Astc => &["astc"],
            #[cfg(feature = "pkm")]
            Self::Pkm => &["pkm"],
            #[cfg(feature = "farbfeld")]
            Self::Farbfeld => &["ff"],
            #[cfg(feature = "sun")]
            Self::Sun => &["ras", "sun"],
            #[cfg(feature = "fits")]
            Self::Fits => &["fits", "fit", "fts"],
            #[cfg(feature = "cineon")]
            Self::Cineon => &["cin"],
            #[cfg(feature = "pgx")]
            Self::Pgx => &["pgx"],
            #[cfg(feature = "pcx")]
            Self::Dcx => &["dcx"],
            #[cfg(feature = "viff")]
            Self::Viff => &["xv", "viff"],
            #[cfg(feature = "softimage")]
            Self::Softimage => &["pic"],
            #[cfg(feature = "gimppat")]
            Self::GimpPat => &["pat"],
            #[cfg(feature = "gimpbrush")]
            Self::GimpBrush => &["gbr"],
            #[cfg(feature = "nrrd")]
            Self::Nrrd => &["nrrd", "nhdr"],
            #[cfg(feature = "biorad")]
            Self::Biorad => &["pic"],
            #[cfg(feature = "fli")]
            Self::Fli => &["fli", "flc"],
            #[cfg(feature = "msp")]
            Self::Msp => &["msp"],
            #[cfg(feature = "xcursor")]
            Self::Xcursor => &["xcursor"],
            #[cfg(feature = "utahrle")]
            Self::UtahRle => &["urle"],
            #[cfg(feature = "mat")]
            Self::Mat => &["mat"],
            #[cfg(feature = "ilbm")]
            Self::Ilbm => &["iff", "ilbm", "lbm"],
            #[cfg(feature = "miff")]
            Self::Miff => &["miff"],
            #[cfg(feature = "xpm")]
            Self::Xpm => &["xpm"],
            #[cfg(feature = "xwd")]
            Self::Xwd => &["xwd"],
            #[cfg(feature = "xbm")]
            Self::Xbm => &["xbm"],
            #[cfg(feature = "wbmp")]
            Self::Wbmp => &["wbmp"],
            #[cfg(feature = "sgi")]
            Self::Sgi => &["sgi", "rgb", "rgba", "bw"],
            #[cfg(feature = "pcx")]
            Self::Pcx => &["pcx"],
            #[cfg(feature = "avs")]
            Self::Avs => &["avs"],
            #[cfg(feature = "otb")]
            Self::Otb => &["otb"],
            #[cfg(feature = "cut")]
            Self::Cut => &["cut"],
            #[cfg(feature = "palm")]
            Self::Palm => &["palm"],
            #[cfg(feature = "hrz")]
            Self::Hrz => &["hrz"],
            #[cfg(feature = "mtv")]
            Self::Mtv => &["mtv"],
            #[cfg(feature = "sixel")]
            Self::Sixel => &["six", "sixel"],
            #[cfg(feature = "tim")]
            Self::Tim => &["tim"],
            #[cfg(feature = "koala")]
            Self::Koala => &["koa", "kla"],
            #[cfg(feature = "artstudio")]
            Self::ArtStudio => &["art", "aas"],
            #[cfg(feature = "doodle")]
            Self::Doodle => &["dd", "jj"],
            #[cfg(feature = "msx")]
            Self::Msx => &["sc2"],
            #[cfg(feature = "gem")]
            Self::Gem => &["img"],
            #[cfg(feature = "neochrome")]
            Self::Neochrome => &["neo"],
            #[cfg(feature = "degas")]
            Self::Degas => &["pi1", "pi2", "pi3", "pc1", "pc2", "pc3"],
            #[cfg(feature = "rla")]
            Self::Rla => &["rla"],
            #[cfg(feature = "pix")]
            Self::Pix => &["pix", "als"],
            #[cfg(feature = "macpaint")]
            Self::MacPaint => &["mac", "pntg", "macpaint"],
            #[cfg(feature = "scr")]
            Self::Scr => &["scr"],
        }
    }

    /// The format of a file name extension, case insensitive.
    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        let wanted = extension.trim_start_matches('.').to_ascii_lowercase();
        Self::ALL
            .iter()
            .copied()
            .find(|f| f.extensions().contains(&wanted.as_str()))
    }

    /// Decodes `bytes` as this format (the first frame of an animation or the first page of a multi page file).
    #[allow(unused_variables, reason = "a build without any format has nothing to read")]
    pub fn decode(self, bytes: &[u8], options: &Options) -> Result<Image> {
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => crate::formats::ktx::decode(bytes, options),
            #[cfg(feature = "vtf")]
            Self::Vtf => crate::formats::vtf::decode(bytes, options),
            #[cfg(feature = "astc")]
            Self::Astc => crate::formats::astc::decode(bytes, options),
            #[cfg(feature = "pkm")]
            Self::Pkm => crate::formats::pkm::decode(bytes, options),
            #[cfg(feature = "farbfeld")]
            Self::Farbfeld => crate::formats::farbfeld::decode(bytes, options),
            #[cfg(feature = "sun")]
            Self::Sun => crate::formats::sun::decode(bytes, options),
            #[cfg(feature = "fits")]
            Self::Fits => crate::formats::fits::decode(bytes, options),
            #[cfg(feature = "cineon")]
            Self::Cineon => crate::formats::cineon::decode(bytes, options),
            #[cfg(feature = "pgx")]
            Self::Pgx => crate::formats::pgx::decode(bytes, options),
            #[cfg(feature = "pcx")]
            Self::Dcx => crate::formats::pcx::decode_dcx(bytes, options),
            #[cfg(feature = "viff")]
            Self::Viff => crate::formats::viff::decode(bytes, options),
            #[cfg(feature = "softimage")]
            Self::Softimage => crate::formats::softimage::decode(bytes, options),
            #[cfg(feature = "gimppat")]
            Self::GimpPat => crate::formats::gimppat::decode(bytes, options),
            #[cfg(feature = "gimpbrush")]
            Self::GimpBrush => crate::formats::gimpbrush::decode(bytes, options),
            #[cfg(feature = "nrrd")]
            Self::Nrrd => crate::formats::nrrd::decode(bytes, options),
            #[cfg(feature = "biorad")]
            Self::Biorad => crate::formats::biorad::decode(bytes, options),
            #[cfg(feature = "fli")]
            Self::Fli => crate::formats::fli::decode(bytes, options),
            #[cfg(feature = "msp")]
            Self::Msp => crate::formats::msp::decode(bytes, options),
            #[cfg(feature = "xcursor")]
            Self::Xcursor => crate::formats::xcursor::decode(bytes, options),
            #[cfg(feature = "utahrle")]
            Self::UtahRle => crate::formats::utahrle::decode(bytes, options),
            #[cfg(feature = "mat")]
            Self::Mat => crate::formats::mat::decode(bytes, options),
            #[cfg(feature = "ilbm")]
            Self::Ilbm => crate::formats::ilbm::decode(bytes, options),
            #[cfg(feature = "miff")]
            Self::Miff => crate::formats::miff::decode(bytes, options),
            #[cfg(feature = "xpm")]
            Self::Xpm => crate::formats::xpm::decode(bytes, options),
            #[cfg(feature = "xwd")]
            Self::Xwd => crate::formats::xwd::decode(bytes, options),
            #[cfg(feature = "xbm")]
            Self::Xbm => crate::formats::xbm::decode(bytes, options),
            #[cfg(feature = "wbmp")]
            Self::Wbmp => crate::formats::wbmp::decode(bytes, options),
            #[cfg(feature = "sgi")]
            Self::Sgi => crate::formats::sgi::decode(bytes, options),
            #[cfg(feature = "pcx")]
            Self::Pcx => crate::formats::pcx::decode(bytes, options),
            #[cfg(feature = "avs")]
            Self::Avs => crate::formats::avs::decode(bytes, options),
            #[cfg(feature = "otb")]
            Self::Otb => crate::formats::otb::decode(bytes, options),
            #[cfg(feature = "cut")]
            Self::Cut => crate::formats::cut::decode(bytes, options),
            #[cfg(feature = "palm")]
            Self::Palm => crate::formats::palm::decode(bytes, options),
            #[cfg(feature = "hrz")]
            Self::Hrz => crate::formats::hrz::decode(bytes, options),
            #[cfg(feature = "mtv")]
            Self::Mtv => crate::formats::mtv::decode(bytes, options),
            #[cfg(feature = "sixel")]
            Self::Sixel => crate::formats::sixel::decode(bytes, options),
            #[cfg(feature = "tim")]
            Self::Tim => crate::formats::tim::decode(bytes, options),
            #[cfg(feature = "koala")]
            Self::Koala => crate::formats::koala::decode(bytes, options),
            #[cfg(feature = "artstudio")]
            Self::ArtStudio => crate::formats::artstudio::decode(bytes, options),
            #[cfg(feature = "doodle")]
            Self::Doodle => crate::formats::doodle::decode(bytes, options),
            #[cfg(feature = "msx")]
            Self::Msx => crate::formats::msx::decode(bytes, options),
            #[cfg(feature = "gem")]
            Self::Gem => crate::formats::gem::decode(bytes, options),
            #[cfg(feature = "neochrome")]
            Self::Neochrome => crate::formats::neochrome::decode(bytes, options),
            #[cfg(feature = "degas")]
            Self::Degas => crate::formats::degas::decode(bytes, options),
            #[cfg(feature = "rla")]
            Self::Rla => crate::formats::rla::decode(bytes, options),
            #[cfg(feature = "pix")]
            Self::Pix => crate::formats::pix::decode(bytes, options),
            #[cfg(feature = "macpaint")]
            Self::MacPaint => crate::formats::macpaint::decode(bytes, options),
            #[cfg(feature = "scr")]
            Self::Scr => crate::formats::scr::decode(bytes, options),
        }
    }

    /// Encodes `image` in this format (the first image of a multi page one); formats limited to some colour types or sizes return `Error::Unsupported` for the others.
    #[allow(unused_variables, reason = "a build without any format has nothing to write")]
    pub fn encode(self, image: &Image) -> Result<Vec<u8>> {
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => crate::formats::ktx::encode(image),
            #[cfg(feature = "vtf")]
            Self::Vtf => crate::formats::vtf::encode(image),
            #[cfg(feature = "astc")]
            Self::Astc => crate::formats::astc::encode(image, 4, 4, 0),
            #[cfg(feature = "pkm")]
            Self::Pkm => crate::formats::pkm::encode(image),
            #[cfg(feature = "farbfeld")]
            Self::Farbfeld => crate::formats::farbfeld::encode(image),
            #[cfg(feature = "sun")]
            Self::Sun => crate::formats::sun::encode(image),
            #[cfg(feature = "fits")]
            Self::Fits => crate::formats::fits::encode(image),
            #[cfg(feature = "cineon")]
            Self::Cineon => crate::formats::cineon::encode(image),
            #[cfg(feature = "pgx")]
            Self::Pgx => crate::formats::pgx::encode(image),
            #[cfg(feature = "pcx")]
            Self::Dcx => crate::formats::pcx::encode_dcx(&[image]),
            #[cfg(feature = "viff")]
            Self::Viff => crate::formats::viff::encode(image),
            #[cfg(feature = "softimage")]
            Self::Softimage => crate::formats::softimage::encode(image),
            #[cfg(feature = "gimppat")]
            Self::GimpPat => crate::formats::gimppat::encode(image),
            #[cfg(feature = "gimpbrush")]
            Self::GimpBrush => crate::formats::gimpbrush::encode(image),
            #[cfg(feature = "nrrd")]
            Self::Nrrd => crate::formats::nrrd::encode(image),
            #[cfg(feature = "biorad")]
            Self::Biorad => crate::formats::biorad::encode(image),
            #[cfg(feature = "fli")]
            Self::Fli => crate::formats::fli::encode(image),
            #[cfg(feature = "msp")]
            Self::Msp => crate::formats::msp::encode(image),
            #[cfg(feature = "xcursor")]
            Self::Xcursor => crate::formats::xcursor::encode(image),
            #[cfg(feature = "utahrle")]
            Self::UtahRle => crate::formats::utahrle::encode(image),
            #[cfg(feature = "mat")]
            Self::Mat => crate::formats::mat::encode(image),
            #[cfg(feature = "ilbm")]
            Self::Ilbm => crate::formats::ilbm::encode(image),
            #[cfg(feature = "miff")]
            Self::Miff => crate::formats::miff::encode(image),
            #[cfg(feature = "xpm")]
            Self::Xpm => crate::formats::xpm::encode(image),
            #[cfg(feature = "xwd")]
            Self::Xwd => crate::formats::xwd::encode(image),
            #[cfg(feature = "xbm")]
            Self::Xbm => crate::formats::xbm::encode(image),
            #[cfg(feature = "wbmp")]
            Self::Wbmp => crate::formats::wbmp::encode(image),
            #[cfg(feature = "sgi")]
            Self::Sgi => crate::formats::sgi::encode(image),
            #[cfg(feature = "pcx")]
            Self::Pcx => crate::formats::pcx::encode(image),
            #[cfg(feature = "avs")]
            Self::Avs => crate::formats::avs::encode(image),
            #[cfg(feature = "otb")]
            Self::Otb => crate::formats::otb::encode(image),
            #[cfg(feature = "cut")]
            Self::Cut => crate::formats::cut::encode(image),
            #[cfg(feature = "palm")]
            Self::Palm => crate::formats::palm::encode(image),
            #[cfg(feature = "hrz")]
            Self::Hrz => crate::formats::hrz::encode(image),
            #[cfg(feature = "mtv")]
            Self::Mtv => crate::formats::mtv::encode(image),
            #[cfg(feature = "sixel")]
            Self::Sixel => crate::formats::sixel::encode(image),
            #[cfg(feature = "tim")]
            Self::Tim => crate::formats::tim::encode(image),
            #[cfg(feature = "koala")]
            Self::Koala => crate::formats::koala::encode(image),
            #[cfg(feature = "artstudio")]
            Self::ArtStudio => crate::formats::artstudio::encode(image),
            #[cfg(feature = "doodle")]
            Self::Doodle => crate::formats::doodle::encode(image),
            #[cfg(feature = "msx")]
            Self::Msx => crate::formats::msx::encode(image),
            #[cfg(feature = "gem")]
            Self::Gem => crate::formats::gem::encode(image),
            #[cfg(feature = "neochrome")]
            Self::Neochrome => crate::formats::neochrome::encode(image),
            #[cfg(feature = "degas")]
            Self::Degas => crate::formats::degas::encode(image, false),
            #[cfg(feature = "rla")]
            Self::Rla => crate::formats::rla::encode(image),
            #[cfg(feature = "pix")]
            Self::Pix => crate::formats::pix::encode(image),
            #[cfg(feature = "macpaint")]
            Self::MacPaint => crate::formats::macpaint::encode(image),
            #[cfg(feature = "scr")]
            Self::Scr => crate::formats::scr::encode(image),
        }
    }
}

impl Format {
    /// The lower-case name of the format, as imagia reports it for `Format::Custom` files.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => "ktx",
            #[cfg(feature = "vtf")]
            Self::Vtf => "vtf",
            #[cfg(feature = "astc")]
            Self::Astc => "astc",
            #[cfg(feature = "pkm")]
            Self::Pkm => "pkm",
            #[cfg(feature = "farbfeld")]
            Self::Farbfeld => "farbfeld",
            #[cfg(feature = "sun")]
            Self::Sun => "sun",
            #[cfg(feature = "fits")]
            Self::Fits => "fits",
            #[cfg(feature = "cineon")]
            Self::Cineon => "cineon",
            #[cfg(feature = "pgx")]
            Self::Pgx => "pgx",
            #[cfg(feature = "pcx")]
            Self::Dcx => "dcx",
            #[cfg(feature = "viff")]
            Self::Viff => "viff",
            #[cfg(feature = "softimage")]
            Self::Softimage => "softimage",
            #[cfg(feature = "gimppat")]
            Self::GimpPat => "gimppat",
            #[cfg(feature = "gimpbrush")]
            Self::GimpBrush => "gimpbrush",
            #[cfg(feature = "nrrd")]
            Self::Nrrd => "nrrd",
            #[cfg(feature = "biorad")]
            Self::Biorad => "biorad",
            #[cfg(feature = "fli")]
            Self::Fli => "fli",
            #[cfg(feature = "msp")]
            Self::Msp => "msp",
            #[cfg(feature = "xcursor")]
            Self::Xcursor => "xcursor",
            #[cfg(feature = "utahrle")]
            Self::UtahRle => "utahrle",
            #[cfg(feature = "mat")]
            Self::Mat => "mat",
            #[cfg(feature = "ilbm")]
            Self::Ilbm => "ilbm",
            #[cfg(feature = "miff")]
            Self::Miff => "miff",
            #[cfg(feature = "xpm")]
            Self::Xpm => "xpm",
            #[cfg(feature = "xwd")]
            Self::Xwd => "xwd",
            #[cfg(feature = "xbm")]
            Self::Xbm => "xbm",
            #[cfg(feature = "wbmp")]
            Self::Wbmp => "wbmp",
            #[cfg(feature = "sgi")]
            Self::Sgi => "sgi",
            #[cfg(feature = "pcx")]
            Self::Pcx => "pcx",
            #[cfg(feature = "avs")]
            Self::Avs => "avs",
            #[cfg(feature = "otb")]
            Self::Otb => "otb",
            #[cfg(feature = "cut")]
            Self::Cut => "cut",
            #[cfg(feature = "palm")]
            Self::Palm => "palm",
            #[cfg(feature = "hrz")]
            Self::Hrz => "hrz",
            #[cfg(feature = "mtv")]
            Self::Mtv => "mtv",
            #[cfg(feature = "sixel")]
            Self::Sixel => "sixel",
            #[cfg(feature = "tim")]
            Self::Tim => "tim",
            #[cfg(feature = "koala")]
            Self::Koala => "koala",
            #[cfg(feature = "artstudio")]
            Self::ArtStudio => "artstudio",
            #[cfg(feature = "doodle")]
            Self::Doodle => "doodle",
            #[cfg(feature = "msx")]
            Self::Msx => "msx",
            #[cfg(feature = "gem")]
            Self::Gem => "gem",
            #[cfg(feature = "neochrome")]
            Self::Neochrome => "neochrome",
            #[cfg(feature = "degas")]
            Self::Degas => "degas",
            #[cfg(feature = "rla")]
            Self::Rla => "rla",
            #[cfg(feature = "pix")]
            Self::Pix => "pix",
            #[cfg(feature = "macpaint")]
            Self::MacPaint => "macpaint",
            #[cfg(feature = "scr")]
            Self::Scr => "scr",
        }
    }

    /// Size and layout of the picture from the header, without decoding pixels; `None` for the formats that have to be decoded to tell.
    #[allow(
        unused_variables,
        reason = "a build without a format with a cheap header has nothing to read"
    )]
    pub fn info(self, bytes: &[u8], options: &Options) -> Option<Result<CustomInfo>> {
        match self {
            #[cfg(feature = "pcx")]
            Self::Pcx => Some(crate::formats::pcx::info(bytes, options)),
            #[cfg(feature = "sgi")]
            Self::Sgi => Some(crate::formats::sgi::info(bytes, options)),
            #[cfg(feature = "astc")]
            Self::Astc => Some(crate::formats::astc::info(bytes, options)),
            #[cfg(feature = "vtf")]
            Self::Vtf => Some(crate::formats::vtf::info(bytes, options)),
            #[cfg(feature = "ktx")]
            Self::Ktx => Some(crate::formats::ktx::info(bytes, options)),
            #[allow(
                unreachable_patterns,
                reason = "every format has an arm in a build with all features"
            )]
            _ => None,
        }
    }

    /// Every page, frame or mip level of a file that has several (KTX, DCX, Xcursor); `None` for the formats with one picture.
    #[allow(unused_variables, reason = "a build without a multi page format has nothing to read")]
    pub fn decode_frames(self, bytes: &[u8], options: &Options) -> Option<Result<Vec<Frame>>> {
        let still = |image| Frame { image, delay_ms: 0 };
        match self {
            #[cfg(feature = "ktx")]
            Self::Ktx => Some(
                crate::formats::ktx::decode_pages(bytes, options).map(|pages| pages.into_iter().map(still).collect()),
            ),
            #[cfg(feature = "pcx")]
            Self::Dcx => Some(
                crate::formats::pcx::decode_dcx_pages(bytes, options)
                    .map(|pages| pages.into_iter().map(still).collect()),
            ),
            #[cfg(feature = "xcursor")]
            Self::Xcursor => Some(crate::formats::xcursor::decode_frames(bytes, options)),
            #[allow(
                unreachable_patterns,
                reason = "every format has an arm in a build with all features"
            )]
            _ => None,
        }
    }

    /// The samples of a format with floating point data unclamped; `None` for the others.
    #[allow(unused_variables, reason = "a build without a float format has nothing to read")]
    pub fn decode_float(self, bytes: &[u8], options: &Options) -> Option<Result<FloatImage>> {
        match self {
            #[cfg(feature = "fits")]
            Self::Fits => Some(crate::formats::fits::decode_float(bytes, options)),
            #[cfg(feature = "nrrd")]
            Self::Nrrd => Some(crate::formats::nrrd::decode_float(bytes, options)),
            #[cfg(feature = "rla")]
            Self::Rla => Some(crate::formats::rla::decode_float(bytes, options)),
            #[cfg(feature = "ktx")]
            Self::Ktx => Some(crate::formats::ktx::decode_float(bytes, options)),
            #[cfg(feature = "astc")]
            Self::Astc => Some(crate::formats::astc::decode_float(bytes, options)),
            #[allow(
                unreachable_patterns,
                reason = "every format has an arm in a build with all features"
            )]
            _ => None,
        }
    }
}
