use crate::{
    ColourSpace, Decode, Encode, Error, FillMode, Format, Image, Metadata, Result, Scale, Subsampling, TiffCompression,
    Verdict, prelude::*, report::Extent,
};

const REPAIR_JPEG_QUALITY: u8 = 95;

/// A damaged file written back as a valid one by [`Decode::repair`].
#[derive(Debug)]
pub struct Repaired {
    /// The new file; the input bytes unchanged when the file was intact.
    pub bytes: Vec<u8>,
    pub verdict: Verdict,
    /// Rows read from the file when the codec reports them, see [`crate::DecodeReport::extent`].
    pub extent: Option<Extent>,
    /// What wrote the file, `None` when nothing was encoded: the input was intact and is returned as it was, or a JPEG was rewritten from its coefficients.
    pub encoder: Option<Encode>,
    /// Whether the new file has exactly the samples that were recovered (a damaged JPEG is rewritten from its coefficients with `FillMode::Gray`); false when the format has no lossless encoder here (JPEG is written at quality 95, formats without an encoder, and pictures the encoder of the format does not take, become PNG).
    pub lossless: bool,
}

/// The encoder that writes the picture of a file of `format` back in the same format, and whether it keeps the samples.
fn same_format(format: Format, bits: u8) -> (Encode, bool) {
    match format {
        Format::Jpeg if bits > 8 => (
            Encode::Jpeg12 {
                quality: REPAIR_JPEG_QUALITY,
                subsampling: Subsampling::S444,
            },
            false,
        ),
        Format::Jpeg => (
            Encode::Jpeg {
                quality: REPAIR_JPEG_QUALITY,
                subsampling: Subsampling::S444,
            },
            false,
        ),
        Format::JpegLossless => (Encode::JPEG_LOSSLESS_SV1, true),
        Format::JpegLs => (Encode::JpegLs, true),
        Format::Png => (Encode::Png, true),
        Format::Tiff => (
            Encode::TiffWith {
                compression: TiffCompression::Deflate,
            },
            true,
        ),
        Format::Webp => (Encode::Webp, true),
        Format::Jpeg2000 => (Encode::JPEG2000_DEFAULT, true),
        Format::Htj2k => (Encode::HTJ2K_DEFAULT, true),
        Format::Jxl => (Encode::Jxl, true),
        Format::Qoi => (Encode::Qoi, true),
        Format::Pnm => (Encode::Pnm, true),
        Format::Bmp => (Encode::Bmp, true),
        Format::Tga => (Encode::Tga, true),
        Format::Psd => (Encode::Psd, true),
        Format::Dds => (Encode::Dds, true),
        Format::Exr => (Encode::Exr, true),
        Format::Hdr => (Encode::Hdr, true),
        Format::Dpx => (Encode::Dpx, true),
        Format::Heif => (Encode::HeifUncompressed, true),
        Format::Gif
        | Format::Ico
        | Format::Icns
        | Format::Avif
        | Format::Svg
        | Format::Raw
        | Format::Rle
        | Format::Custom => (Encode::Png, false),
    }
}

/// The damaged JPEG rewritten from its coefficients, when that gives a file that decodes strictly.
#[cfg(feature = "jpeg")]
fn repaired_jpeg_coefficients(bytes: &[u8]) -> Option<Vec<u8>> {
    let fixed = crate::codecs::jpeg::transform::repair_jpeg(bytes).ok()?;
    Decode::new(&fixed).strict(true).run().ok()?;
    Some(fixed)
}

#[cfg(not(feature = "jpeg"))]
fn repaired_jpeg_coefficients(_: &[u8]) -> Option<Vec<u8>> {
    None
}

/// The metadata that is still true for `image`, the decoded picture of a file of `format`.
fn metadata_of(bytes: &[u8], format: Format, image: &Image) -> Option<Metadata> {
    let mut metadata = crate::metadata(bytes).ok()?;
    metadata.icc = metadata.icc.filter(|icc| match ColourSpace::from_icc(icc) {
        Ok(ColourSpace::Cmyk) => false,
        Ok(ColourSpace::Gray) => image.color().is_gray(),
        Ok(_) => !image.color().is_gray(),
        Err(_) => true,
    });
    #[cfg(feature = "metadata")]
    if matches!(format, Format::Heif | Format::Avif | Format::Jxl) {
        // these decoders give upright pictures
        metadata = metadata.after_transform();
    }
    #[cfg(not(feature = "metadata"))]
    let _ = format;
    (metadata.exif.is_some() || metadata.xmp.is_some() || metadata.icc.is_some()).then_some(metadata)
}

impl Decode<'_> {
    /// Reads as much of a damaged file as [`Decode::partial`] gets and writes the picture back as a valid file of the same format (a JPEG from its coefficients with `FillMode::Gray`, at quality 95 otherwise; GIF, ICO, ICNS, AVIF, SVG, camera raw and DICOM RLE as PNG; see [`Repaired::lossless`]), with the rows after the recovered extent filled by `fill` and the EXIF, XMP and ICC of the file kept where the new format can hold them and they describe the new picture (not the CMYK profile of a picture written as RGB). [`Decode::orient`], [`Decode::to_srgb`], [`Decode::keep_cmyk`] and [`Decode::scale`] are ignored. An intact file comes back unchanged, a tolerated one (bad checksums, trailing data) is rewritten. A file with no recoverable picture gives the error of the partial decode.
    pub fn repair(self, fill: FillMode) -> Result<Repaired> {
        let (bytes, forced) = self.input();
        let format = forced.or_else(|| Format::detect(bytes)).ok_or(Error::UnknownFormat)?;
        let mut report = self
            .format(format)
            .orient(false)
            .to_srgb(false)
            .keep_cmyk(false)
            .scale(Scale::Full)
            .run_report();
        let (verdict, extent) = (report.verdict, report.extent);
        if verdict == Verdict::Intact {
            return Ok(Repaired {
                bytes: bytes.to_vec(),
                verdict,
                extent,
                encoder: None,
                lossless: true,
            });
        }
        if format == Format::Jpeg
            && fill == FillMode::Gray
            && let Some(bytes) = repaired_jpeg_coefficients(bytes)
        {
            return Ok(Repaired {
                bytes,
                verdict,
                extent,
                encoder: None,
                lossless: true,
            });
        }
        report.fill_unrecovered(fill);
        let image = report
            .image
            .ok_or_else(|| report.partial_error.unwrap_or(Error::UnknownFormat))?;
        let (mut encoder, mut lossless) = same_format(format, image.bits());
        let mut out = match image.encode(encoder) {
            Err(Error::Unsupported { .. }) if encoder != Encode::Png => {
                (encoder, lossless) = (Encode::Png, false);
                image.encode(encoder)?
            }
            other => other?,
        };
        if let Some(metadata) = metadata_of(bytes, format, &image)
            && let Ok(with_metadata) = crate::embed_metadata(&out, &metadata)
        {
            out = with_metadata;
        }
        Ok(Repaired {
            bytes: out,
            verdict,
            extent,
            encoder: Some(encoder),
            lossless,
        })
    }
}
