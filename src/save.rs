//! Writing an image to a file chosen by its extension, with a default encoder per format.

use std::path::Path;

use crate::{Encode, Error, Format, Image, Result, Subsampling};

/// JPEG and lossy quality of [`Encode::for_format`], the CLI's default as well.
pub const DEFAULT_QUALITY: u8 = 90;

/// The encoder [`Encode::for_format`] picks, one per format, lossless where the format allows it.
const DEFAULTS: &[Encode] = &[
    Encode::Jpeg {
        quality: DEFAULT_QUALITY,
        subsampling: Subsampling::S420,
    },
    Encode::JpegLossless { predictor: 1 },
    Encode::JpegLs,
    Encode::Png,
    Encode::Tiff,
    Encode::Webp,
    Encode::Jpeg2000 {
        resolutions: 6,
        codeblock: 64,
    },
    Encode::Htj2k {
        decompositions: 5,
        rpcl: true,
    },
    Encode::Jxl,
    Encode::Qoi,
    Encode::Farbfeld,
    Encode::Pnm,
    Encode::Bmp,
    Encode::Tga,
    Encode::GifQuantized { dither: true },
    Encode::Ico,
    Encode::Pcx,
    Encode::Psd,
    Encode::Sgi,
    Encode::Sun,
    Encode::Wbmp,
    Encode::Xbm,
    Encode::Xpm,
    Encode::Xwd,
    Encode::Miff,
    Encode::Icns,
    Encode::Pgx,
    Encode::Hdr,
    Encode::Exr,
    Encode::Fits,
    Encode::Dpx,
    Encode::Cineon,
    Encode::Dds,
    Encode::Avs,
    Encode::Mtv,
    Encode::Viff,
    Encode::Rle,
];

impl Encode {
    /// A reasonable encoder for `format`: JPEG at quality [`DEFAULT_QUALITY`] with 4:2:0, GIF reduced to 256 colours
    /// with dithering, the lossless default of the other formats; `None` for formats without one here (RAW, HEIF,
    /// KTX, the retro and texture formats: pick a variant of [`Encode`] for them).
    pub fn for_format(format: Format) -> Option<Self> {
        DEFAULTS.iter().copied().find(|how| how.format() == format)
    }
}

impl Image {
    /// Encodes with [`Encode::for_format`] of the path's extension and writes the file (replacing it), like
    /// `image::DynamicImage::save`. Fails with [`Error::InvalidArgument`] for a missing or unknown extension and
    /// with [`Error::File`] when the file cannot be written; use [`Image::save_with`] to choose the encoder.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let format = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Format::from_extension)
            .ok_or_else(|| {
                Error::InvalidArgument(format!("no image format for the extension of {}", path.display()))
            })?;
        let how = Encode::for_format(format)
            .ok_or_else(|| Error::InvalidArgument(format!("no default encoder for {format:?}, use save_with")))?;
        self.save_with(path, how)
    }

    /// Encodes with `how` and writes the file (replacing it), whatever its extension.
    pub fn save_with(&self, path: impl AsRef<Path>, how: Encode) -> Result<()> {
        let path = path.as_ref();
        let bytes = self.encode(how)?;
        std::fs::write(path, bytes).map_err(|e| Error::File {
            path: path.display().to_string(),
            message: e.to_string(),
            kind: crate::ErrorKind::Io,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_belongs_to_its_own_format() {
        for (i, how) in DEFAULTS.iter().enumerate() {
            assert_eq!(Encode::for_format(how.format()), Some(*how), "{how:?} is shadowed");
            assert!(
                DEFAULTS[..i].iter().all(|other| other.format() != how.format()),
                "{how:?}"
            );
        }
        assert_eq!(Encode::for_format(Format::Raw), None);
    }
}
