use crate::{Format, Image, Result, codecs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Subsampling {
    S444,
    S422,
    #[default]
    S420,
}

/// Strip compression of the TIFF encoder; LZW and Deflate use the horizontal predictor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TiffCompression {
    None,
    Lzw,
    PackBits,
    #[default]
    Deflate,
}

/// Block compression of a DDS file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFormat {
    /// BC1 / DXT1: RGB, or RGB with one-bit alpha.
    Bc1,
    /// BC3 / DXT5: RGB with an interpolated alpha block.
    Bc3,
    /// BC4: one channel (the first).
    Bc4,
    /// BC5: two channels (the first two).
    Bc5,
}

/// What to encode to; every variant names its format, never the library behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encode {
    Jpeg {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Like `Jpeg` with per-image optimal Huffman tables (two passes, smaller file, same pixels).
    JpegOptimized {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Sequential arithmetic-coded JPEG (SOF9, default conditioning, no restart markers); same pixels as `Jpeg`,
    /// smaller file, but many viewers cannot read it.
    JpegArithmetic {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Progressive arithmetic-coded JPEG (SOF10); the smallest JPEG we write, support in viewers is rare.
    JpegArithmeticProgressive {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Progressive JPEG (spectral selection and successive approximation, libjpeg's default scan script) with per-scan
    /// optimal Huffman tables; the same pixels as `Jpeg`.
    JpegProgressive {
        quality: u8,
        subsampling: Subsampling,
    },
    /// T.81 process 14; predictor 1 is DICOM's SV1 (1.2.840.10008.1.2.4.70), 2-7 need 1.2.840.10008.1.2.4.57.
    JpegLossless {
        predictor: u8,
    },
    JpegLs,
    /// Near-lossless JPEG-LS: every sample differs from the original by at most `near` (1 to 255, below half the range).
    JpegLsNear {
        near: u8,
    },
    Png,
    /// PNG with Adam7 interlacing (no palette reduction).
    PngInterlaced,
    Tiff,
    /// Classic TIFF with the chosen strip compression (`Tiff` is Deflate with the predictor).
    TiffWith {
        compression: TiffCompression,
    },
    /// BigTIFF (64-bit offsets, 4 GiB and more); strips, or square tiles when `tile` is set.
    BigTiff {
        compression: TiffCompression,
        tile: Option<u16>,
    },
    /// TIFF with square tiles of `tile` pixels (a multiple of 16) instead of strips.
    TiffTiled {
        compression: TiffCompression,
        tile: u16,
    },
    /// WebP lossless (VP8L).
    Webp,
    /// WebP lossy (VP8 key frame, alpha as a lossless plane); `quality` is 0 to 100.
    WebpLossy {
        quality: u8,
    },
    Jpeg2000 {
        resolutions: u8,
        codeblock: u8,
    },
    Htj2k {
        decompositions: u8,
        rpcl: bool,
    },
    Jxl,
    Rle,
    Qoi,
    Farbfeld,
    Pnm,
    /// Portable float map (32-bit float, samples divided by the maximum of their bit depth).
    Pfm,
    Bmp,
    Tga,
    Gif,
    Ico,
    Pcx,
    /// Photoshop PSD (merged image, PackBits).
    Psd,
    Sgi,
    Sun,
    Wbmp,
    Xbm,
    Xpm,
    Xwd,
    Miff,
    Icns,
    Pgx,
    Hdr,
    Exr,
    Fits,
    Dpx,
    /// Kodak Cineon (8, 10 or 16-bit gray or RGB, code values as given).
    Cineon,
    Dds,
    /// Uncompressed DDS with a full chain of box-filtered mip levels.
    DdsMips,
    /// DDS with block-compressed pixels (BC1, BC3, BC4 or BC5).
    DdsBlock {
        format: BlockFormat,
    },
    Avs,
    Mtv,
    /// Khoros VIFF, big-endian, byte bands (gray, RGB, RGBA).
    Viff,
    /// HRZ slow-scan television; 256x240 only.
    Hrz,
    /// Palm OS bitmap: 8-bit with a colour table up to 256 colours, else 16-bit 5-6-5 (lossy).
    Palm,
    /// Nokia over-the-air bitmap: 1-bit gray up to 255x255.
    Otb,
    /// MATLAB level 5 array of uint8 or uint16 samples.
    Mat,
    /// Multi-page PCX; `encode` writes one page, `encode_frames` one page per frame.
    Dcx,
}

impl Encode {
    pub const JPEG_DEFAULT: Self = Self::Jpeg {
        quality: 90,
        subsampling: Subsampling::S420,
    };
    pub const JPEG_LOSSLESS_SV1: Self = Self::JpegLossless { predictor: 1 };
    pub const JPEG2000_DEFAULT: Self = Self::Jpeg2000 {
        resolutions: 6,
        codeblock: 64,
    };
    pub const HTJ2K_DEFAULT: Self = Self::Htj2k {
        decompositions: 5,
        rpcl: true,
    };

    pub const fn format(self) -> Format {
        match self {
            Self::Jpeg { .. }
            | Self::JpegOptimized { .. }
            | Self::JpegProgressive { .. }
            | Self::JpegArithmetic { .. }
            | Self::JpegArithmeticProgressive { .. } => Format::Jpeg,
            Self::JpegLossless { .. } => Format::JpegLossless,
            Self::JpegLs | Self::JpegLsNear { .. } => Format::JpegLs,
            Self::Png | Self::PngInterlaced => Format::Png,
            Self::Tiff | Self::TiffWith { .. } | Self::TiffTiled { .. } | Self::BigTiff { .. } => Format::Tiff,
            Self::Webp | Self::WebpLossy { .. } => Format::Webp,
            Self::Jpeg2000 { .. } => Format::Jpeg2000,
            Self::Htj2k { .. } => Format::Htj2k,
            Self::Jxl => Format::Jxl,
            Self::Rle => Format::Rle,
            Self::Qoi => Format::Qoi,
            Self::Farbfeld => Format::Farbfeld,
            Self::Pnm | Self::Pfm => Format::Pnm,
            Self::Bmp => Format::Bmp,
            Self::Tga => Format::Tga,
            Self::Gif => Format::Gif,
            Self::Ico => Format::Ico,
            Self::Pcx => Format::Pcx,
            Self::Psd => Format::Psd,
            Self::Sgi => Format::Sgi,
            Self::Sun => Format::Sun,
            Self::Wbmp => Format::Wbmp,
            Self::Xbm => Format::Xbm,
            Self::Xpm => Format::Xpm,
            Self::Xwd => Format::Xwd,
            Self::Miff => Format::Miff,
            Self::Icns => Format::Icns,
            Self::Pgx => Format::Pgx,
            Self::Hdr => Format::Hdr,
            Self::Exr => Format::Exr,
            Self::Fits => Format::Fits,
            Self::Dpx => Format::Dpx,
            Self::Cineon => Format::Cineon,
            Self::Dds | Self::DdsMips | Self::DdsBlock { .. } => Format::Dds,
            Self::Avs => Format::Avs,
            Self::Mtv => Format::Mtv,
            Self::Viff => Format::Viff,
            Self::Hrz => Format::Hrz,
            Self::Palm => Format::Palm,
            Self::Otb => Format::Otb,
            Self::Mat => Format::Mat,
            Self::Dcx => Format::Dcx,
        }
    }
}

impl Image {
    pub fn encode(&self, how: Encode) -> Result<Vec<u8>> {
        codecs::encode(self, how)
    }

    pub fn to_jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        self.encode(Encode::Jpeg {
            quality,
            subsampling: Subsampling::S420,
        })
    }

    pub fn to_png(&self) -> Result<Vec<u8>> {
        self.encode(Encode::Png)
    }
}
