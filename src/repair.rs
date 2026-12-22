use crate::{
    Decode, Encode, Error, FillMode, Format, Result, Subsampling, TiffCompression, Verdict, prelude::*, report::Extent,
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
    /// Whether the new file has exactly the samples that were recovered (a damaged JPEG is rewritten from its coefficients with `FillMode::Gray`); false when the format has no lossless encoder here (JPEG is written at quality 95, formats without an encoder become PNG).
    pub lossless: bool,
}

/// The encoder that writes the picture of a file of `format` back in the same format, and whether it keeps the samples.
fn same_format(format: Format) -> (Encode, bool) {
    match format {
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

impl Decode<'_> {
    /// Reads as much of a damaged file as [`Decode::partial`] gets and writes the picture back as a valid file of the same format (a JPEG from its coefficients with `FillMode::Gray`, at quality 95 otherwise; GIF, ICO, ICNS, AVIF, SVG, camera raw and DICOM RLE as PNG; see [`Repaired::lossless`]), with the rows after the recovered extent filled by `fill` and the EXIF, XMP and ICC of the file kept where the new format can hold them. An intact file comes back unchanged, a tolerated one (bad checksums, trailing data) is rewritten. A file with no recoverable picture gives the error of the partial decode.
    pub fn repair(self, fill: FillMode) -> Result<Repaired> {
        let (bytes, forced) = self.input();
        let format = forced.or_else(|| Format::detect(bytes)).ok_or(Error::UnknownFormat)?;
        let mut report = self.format(format).run_report();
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
        let (encoder, lossless) = same_format(format);
        let mut out = image.encode(encoder)?;
        if let Ok(meta) = crate::metadata(bytes)
            && (meta.exif.is_some() || meta.xmp.is_some() || meta.icc.is_some())
            && let Ok(with_meta) = crate::embed_metadata(&out, &meta)
        {
            out = with_meta;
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
