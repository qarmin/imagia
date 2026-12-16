use crate::{Format, Image, Result, codecs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Subsampling {
    S444,
    S422,
    #[default]
    S420,
}

/// Strip compression of the TIFF encoder; LZW, Deflate and Zstd use the horizontal predictor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TiffCompression {
    None,
    Lzw,
    PackBits,
    #[default]
    Deflate,
    /// Zstandard (compression 50000), predictor 2 like Deflate.
    Zstd,
    /// CCITT Group 4 for 1-bit gray images (strips only, photometric WhiteIsZero).
    CcittG4,
}

/// Row filter of the PNG encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PngFilter {
    /// The filter with the smallest sum of absolute residuals, chosen per row.
    #[default]
    Adaptive,
    None,
    Sub,
    Up,
    Average,
    Paeth,
}

/// How a palette is chosen for lossy palette encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quantizer {
    /// Median cut over the distinct colours: fast and exact for images with few colours.
    #[default]
    MedianCut,
    /// NeuQuant neural network trained on every `sample_factor`-th pixel (1 to 30; 1 is the best and slowest): smoother palettes for photos.
    NeuQuant { sample_factor: u8 },
}

/// Block compression of a DDS file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFormat {
    /// BC1 / DXT1: RGB, or RGB with one-bit alpha.
    Bc1,
    /// BC2 / DXT3: RGB with 4-bit explicit alpha.
    Bc2,
    /// BC3 / DXT5: RGB with an interpolated alpha block.
    Bc3,
    /// BC4: one channel (the first).
    Bc4,
    /// BC5: two channels (the first two).
    Bc5,
    /// BC7 (DX10 header), written in mode 6 only: one subset, RGBA endpoints of 7 bits plus a shared p-bit, 4-bit indices.
    Bc7,
}

/// What `Image::encode_with` adds to the encoded file.
#[derive(Debug, Clone, Default)]
pub struct EncodeOptions {
    pub metadata: Option<crate::Metadata>,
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
    /// Sequential Huffman JPEG with a restart marker (DRI) every `interval` MCUs, optionally with per-image tables;
    /// the same pixels as `Jpeg`.
    JpegRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
        optimize: bool,
    },
    /// Progressive Huffman JPEG with a restart marker (DRI) every `interval` MCUs of the DC scans and every `interval`
    /// blocks of the AC scans; the same pixels as `JpegProgressive`.
    JpegProgressiveRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
    },
    /// Arithmetic-coded JPEG (SOF9, or SOF10 with `progressive`) with a restart marker (DRI) every `interval` MCUs;
    /// the same pixels as `JpegArithmetic` / `JpegArithmeticProgressive`.
    JpegArithmeticRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
        progressive: bool,
    },
    /// Sequential (SOF9) or, with `progressive`, SOF10 arithmetic JPEG with non-default DAC conditioning: DC thresholds 2^`dc_l` and
    /// 2^`dc_u` (0 <= l <= u <= 15) and the AC band split `ac_kx` (1 to 63) for the luma tables, and the same triple
    /// in `chroma` for the chroma tables (`None` = as luma); same pixels as `JpegArithmetic`.
    JpegArithmeticConditioned {
        quality: u8,
        subsampling: Subsampling,
        dc_l: u8,
        dc_u: u8,
        ac_kx: u8,
        chroma: Option<(u8, u8, u8)>,
        progressive: bool,
    },
    /// 12-bit extended sequential JPEG (SOF1) with optimal Huffman tables; samples of any depth are scaled to 12 bits.
    Jpeg12 {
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
    /// JPEG-LS with one scan per component (interleave mode none); `near` 0 is lossless.
    /// JPEG-LS with the three components of an RGB image interleaved sample by sample (interleave mode 2).
    JpegLsSample {
        near: u8,
    },
    JpegLsSeparate {
        near: u8,
    },
    JpegLsNear {
        near: u8,
    },
    /// JPEG-LS with a restart marker after every `rows` rows (`near` 0 is lossless).
    JpegLsRestart {
        near: u8,
        rows: u16,
    },
    /// Lossless JPEG-LS (`near` must be 0) of an RGB image with the HP1, HP2 or HP3 colour transform (`transform` 1 to
    /// 3), the CharLS extension outside T.87; CharLS reads it for 8 and 16 bits.
    JpegLsHp {
        near: u8,
        transform: u8,
    },
    /// PNG with level 1 compression for photo-like data (when a sample shows it is about as small) and level 4 otherwise.
    Png,
    /// PNG with the deflate level (0 to 10; 1 is fdeflate, several times faster than the others and about as small on photos) and a row filter strategy; palette reduction as in `Png`.
    PngWith {
        level: u8,
        filter: PngFilter,
    },
    /// Lossy PNG: an 8-bit image is reduced to at most `colors` (2 to 256) colours by median cut, with Floyd-Steinberg dithering when `dither`, and written as a palette PNG; alpha is kept, so partial transparency can still add palette entries.
    PngQuantized {
        colors: u16,
        dither: bool,
    },
    /// Lossy PNG with an error bound like pngquant's quality target: the palette gets the fewest colours (2 to `max_colors`, at most 256) whose root mean square error per sample, measured without dithering, stays within `max_error` (0 to 255); when even `max_colors` miss the bound, `max_colors` are used. Dithering and alpha as in `PngQuantized`.
    PngQuantizedTo {
        max_colors: u16,
        max_error: u8,
        dither: bool,
    },
    /// Like `PngQuantized`, with the palette chosen by `quantizer`.
    PngQuantizedWith {
        colors: u16,
        dither: bool,
        quantizer: Quantizer,
    },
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
    /// WebP lossless in a fast mode: subtract green and a predictor from four modes, one prefix code, no LZ77, colour cache or cross colour transform; about 10 times faster than `Webp` and a few percent larger.
    WebpFast,
    /// WebP lossy (VP8 key frame, alpha as a lossless plane); `quality` is 0 to 100.
    WebpLossy {
        quality: u8,
    },
    Jpeg2000 {
        resolutions: u8,
        codeblock: u8,
    },
    /// Lossless JPEG 2000 with code-block style bits of the COD marker (T.800 table A.19): 0x01 selective arithmetic
    /// bypass, 0x02 reset context probabilities, 0x04 terminate on each pass, 0x08 vertically causal contexts, 0x20
    /// segmentation symbols (0x10 predictable termination and 0x40 HT are refused), and square tiles of `tile` samples
    /// (0: one tile; any size for an image of at most 32768 pixels), and `layers` quality layers (0 and 1: one; the coding passes are spread over the layers by bit plane; refused with the bypass style), and the packet progression `order` (0 LRCP, 1 RLCP, 2 RPCL, 3 PCRL, 4 CPRL).
    Jpeg2000With {
        resolutions: u8,
        codeblock: u8,
        style: u8,
        tile: u32,
        layers: u8,
        order: u8,
    },
    /// Lossless JPEG 2000 with every tile split into `parts` tile-parts (1 to 255, the packets divided evenly in progression order), with `tile`, `layers` and `order` as in [`Self::Jpeg2000With`].
    Jpeg2000TileParts {
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        layers: u8,
        order: u8,
        parts: u8,
    },
    /// JPEG 2000 with the irreversible 9/7 wavelet, the colour transform for three or more channels and one quality layer; `quality` is 0 to 100.
    Jpeg2000Lossy {
        quality: u8,
        resolutions: u8,
        codeblock: u8,
    },
    /// [`Self::Jpeg2000Lossy`] in square tiles of `tile` samples (any size, 0 for one tile, at most 32768 pixels of image), every tile split into `parts` tile-parts (1 to 255).
    Jpeg2000LossyTiled {
        quality: u8,
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        parts: u8,
    },
    Htj2k {
        decompositions: u8,
        rpcl: bool,
    },
    /// HTJ2K in square tiles of `tile` samples (any size, 0 for one tile, at most 32768 pixels of image), every tile split into `parts` tile-parts (1 to 255), lossless when `quality` is `None`, otherwise as `Htj2kLossy`.
    Htj2kTiled {
        decompositions: u8,
        rpcl: bool,
        quality: Option<u8>,
        tile: u32,
        parts: u8,
    },
    /// HTJ2K with the irreversible 9/7 wavelet and the colour transform for three or more channels; `quality` is 0 to
    /// 100 with the step sizes of `Jpeg2000Lossy`.
    Htj2kLossy {
        quality: u8,
        decompositions: u8,
    },
    /// [`Encode::Htj2kLossy`] with the cleanup pass one bit plane higher plus one significance propagation and one magnitude refinement pass per block: smaller files, magnitudes of 1 without a significant neighbour become 0.
    Htj2kLossyRefined {
        quality: u8,
        decompositions: u8,
    },
    Jxl,
    /// JPEG XL VarDCT (XYB colour, 8x8 transforms, one global quantiser), RGB only; `quality` is 0 to 100 as in cjxl.
    JxlLossy {
        quality: u8,
    },
    /// JPEG XL whose header names the colour primaries and transfer function by CICP code (primaries 1, 9, 11, 12; transfer 1, 8, 13, 16, 17, 18, the codes JPEG XL has; other codes fall back to sRGB); the samples are stored unchanged.
    JxlCicp {
        primaries: u8,
        transfer: u8,
    },
    Rle,
    Qoi,
    Farbfeld,
    Pnm,
    /// Plain-text P1, P2 or P3 (gray and RGB; alpha is dropped).
    PnmAscii,
    /// Portable float map (32-bit float, samples divided by the maximum of their bit depth).
    Pfm,
    Bmp,
    /// 8-bit gray BMP with BI_RLE8 compression.
    BmpRle,
    /// TGA with a colour map (type 1, or 9 with run-length packets) for gray and RGB images with at most 256 colours.
    TgaPalette {
        rle: bool,
    },
    /// PCX with a 256-entry VGA palette for gray and RGB images with at most 256 colours.
    PcxPalette,
    /// BMP with a colour table: 1, 4 or 8 bits per pixel for gray and RGB images with at most 256 colours.
    BmpPalette,
    Tga,
    /// TGA with run-length packets per row (types 10 and 11).
    TgaRle,
    /// GIF with at most 256 colours; alpha below 128 is transparent, the rest opaque (no partial transparency).
    Gif,
    /// GIF of any image: over 256 colours are reduced by median cut, with Floyd-Steinberg dithering when `dither`; alpha below 128 is transparent.
    GifQuantized {
        dither: bool,
    },
    /// Like `GifQuantized`, with the palette chosen by `quantizer`.
    GifQuantizedWith {
        dither: bool,
        quantizer: Quantizer,
    },
    Ico,
    /// ICO whose single image is a PNG file (needs the `png` feature too), sides up to 256.
    IcoPng,
    /// Windows cursor (DIB payload) with the hotspot at pixel (`x`, `y`).
    Cur {
        x: u16,
        y: u16,
    },
    Pcx,
    /// Photoshop PSD (merged image, PackBits).
    Psd,
    Sgi,
    Sun,
    /// Sun raster with byte-encoded RLE (type 2); gray and RGB 8-bit, 1-bit gray.
    SunRle,
    Wbmp,
    Xbm,
    Xpm,
    Xwd,
    Miff,
    /// MIFF with run-length packets (`compression=RLE`).
    MiffRle,
    /// MIFF with `compression=Zip`: one length-prefixed piece of a zlib stream per row, as ImageMagick writes it.
    MiffZip,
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
    /// DDS with block-compressed pixels (BC1 to BC5 or BC7 mode 6).
    DdsBlock {
        format: BlockFormat,
    },
    Avs,
    Mtv,
    /// Khoros VIFF, big-endian, byte bands (gray, RGB, RGBA).
    Viff,
    /// HRZ slow-scan television; 256x240 only.
    Hrz,
    /// HEIF with the raw samples as an uncompressed `unci` item (lossless, 8 or 16 bits, no HEVC encoder needed).
    HeifUncompressed,
    /// AVIF: AV1 (vendored rav1e) in 4:4:4 or monochrome at full range, an alpha channel as a second monochrome AV1 item. `quality` and `alpha_quality` are 1 to 100, `speed` 1 (slowest, smallest) to 10, `bits` 8 or 10 (the coded depth; 16-bit sources are scaled); needs the `avif-encode` feature.
    Avif {
        quality: u8,
        speed: u8,
        alpha_quality: u8,
        bits: u8,
    },
    /// DNG with the picture as a 16-bit RGGB mosaic (loses half of the colour samples); needs the `raw` feature.
    Dng,
    /// HEIF with the picture stored as a baseline JPEG item (no HEVC encoder); needs the `heif` feature.
    HeifJpeg {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Palm OS bitmap: 8-bit with a colour table up to 256 colours, else 16-bit 5-6-5 (lossy).
    Palm,
    /// Nokia over-the-air bitmap: 1-bit gray up to 255x255.
    Otb,
    /// Dr. Halo CUT: 8-bit gray indices, run-length coded rows, up to 65535x65535.
    Cut,
    /// X11 cursor (Xcursor): one 8-bit RGBA or RGB image with premultiplied alpha, hotspot at 0,0, up to 32767x32767.
    Xcursor,
    /// Softimage PIC: 8-bit RGB or RGBA, mixed RLE, up to 65535x65535.
    Softimage,
    /// Wavefront RLA: gray or RGB with optional matte, 8-bit byte or deeper word channels, run-length coded planes, width up
    /// to 16000 and height up to 32767.
    Rla,
    /// Microsoft Paint MSP version 2: 1-bit gray with run-length coded rows, up to 65535x65535.
    Msp,
    /// Khronos KTX 1.1: 8 or 16-bit gray, gray-alpha, RGB or RGBA, one uncompressed mip level.
    Ktx,
    /// Khronos KTX 2.0: 8 or 16-bit gray, RGB or RGBA (UNORM, with a data format descriptor), one level, stored.
    Ktx2,
    /// KTX 2.0 as `Ktx2` with the level zlib compressed (supercompression scheme 3).
    Ktx2Zlib,
    /// KTX 2.0 as `Ktx2` with the level Zstandard compressed (supercompression scheme 2).
    Ktx2Zstd,
    /// KTX 2.0 as `Ktx2`/`Ktx2Zlib` (`zlib`) with a box-filtered mip chain down to 1x1; decoders read the first level.
    Ktx2Mips {
        zlib: bool,
    },
    /// `Ktx2Zstd` with a box-filtered mip chain down to 1x1.
    Ktx2ZstdMips,
    /// KTX 2.0 with BC1 to BC5 or BC7 blocks (as `DdsBlock`, 8-bit input), stored or zlib compressed, with a box-filtered mip chain down to 1x1 when `mips` is set.
    Ktx2Block {
        format: BlockFormat,
        zlib: bool,
        mips: bool,
        /// Tag the blocks as the sRGB vkFormat (sRGB transfer function in the descriptor); refused for BC4 and BC5, which have none.
        srgb: bool,
    },
    /// `Ktx2Block` with the levels Zstandard compressed (supercompression scheme 2).
    Ktx2BlockZstd {
        format: BlockFormat,
        mips: bool,
        srgb: bool,
    },
    /// KTX 2.0 with lossy ETC1 or ETC2 (T, H, planar) colour blocks (`ETC2_R8G8B8_UNORM_BLOCK`; 8-bit RGB, alpha dropped), or with `alpha` `ETC2_R8G8B8A8_UNORM_BLOCK` (an EAC alpha block per ETC1 colour block), stored or zlib compressed, with a box-filtered mip chain when `mips` is set.
    Ktx2Etc1 {
        zlib: bool,
        mips: bool,
        /// Store alpha as EAC blocks (`ETC2_R8G8B8A8`).
        alpha: bool,
        /// Tag the blocks as `ETC2_R8G8B8_SRGB_BLOCK` (sRGB transfer function in the descriptor).
        srgb: bool,
    },
    /// KTX 2.0 with lossy ETC2 punch-through alpha blocks (`ETC2_R8G8B8A1_UNORM_BLOCK`, or `_SRGB_BLOCK` with `srgb`; 8-bit RGBA, alpha below 128 is transparent), stored or zlib compressed, with a box-filtered mip chain when `mips` is set.
    Ktx2Etc2A1 {
        zlib: bool,
        mips: bool,
        srgb: bool,
    },
    /// KTX 2.0 with lossy unsigned EAC blocks, one channel (`ETC2_EAC_R11_UNORM_BLOCK`, from the first channel) or with `two_channels` two (`ETC2_EAC_RG11_UNORM_BLOCK`, from red and green); 8-bit input widened to 11 bits, stored or zlib compressed, with a box-filtered mip chain when `mips` is set.
    Ktx2Eac {
        two_channels: bool,
        /// Signed blocks (`ETC2_EAC_R11_SNORM_BLOCK`/`RG11_SNORM`): 0..=255 spreads over -1023..=1023.
        signed: bool,
        zlib: bool,
        mips: bool,
    },
    /// KTX 2.0 with lossy ASTC LDR blocks (`ASTC_*_UNORM_BLOCK`, footprint as in [`Encode::Astc`]; 8-bit input), stored or zlib compressed, with a box-filtered mip chain when `mips` is set.
    Ktx2Astc {
        block_width: u8,
        block_height: u8,
        /// Tag the blocks as `ASTC_*_SRGB_BLOCK` (sRGB transfer function in the descriptor); the blocks are the same.
        srgb: bool,
        zlib: bool,
        mips: bool,
    },
    /// ASTC LDR (`.astc` file) with the 2D block footprint `block_width` x `block_height` (4x4, 5x4, 5x5, 6x5, 6x6, 8x5, 8x6, 8x8, 10x5, 10x6, 10x8, 10x10, 12x10 or 12x12).
    Astc {
        block_width: u8,
        block_height: u8,
    },
    /// Valve VTF 7.2: 8-bit gray, gray-alpha, RGB or RGBA, one uncompressed mip level, no thumbnail.
    Vtf,
    /// GIMP pattern (`.pat`) version 1: 8-bit gray, gray-alpha, RGB or RGBA.
    GimpPat,
    /// GIMP brush (`.gbr`) version 2: 8-bit gray or RGBA.
    GimpBrush,
    /// PKM container of an ETC1 texture: 8-bit RGB, lossy, 4x4 blocks of individual mode.
    Pkm,
    /// Autodesk Animator FLC: one frame, at most 256 colours, COLOR_256 and BYTE_RUN chunks.
    Fli,
    /// NRRD with raw encoding: 8 or 16 bit, 2D gray or 3D with the channels on the first axis, `kinds` naming them.
    Nrrd,
    /// Bio-Rad confocal PIC: 8 or 16-bit gray, first image of a stack.
    Biorad,
    /// Utah Raster Toolkit RLE: 8-bit gray, RGB with optional alpha, no background or colour map.
    UtahRle,
    /// Alias/Wavefront PIX: 8-bit gray or 24-bit RGB, run-length coded per row, up to 65535x65535.
    Pix,
    /// IFF ILBM: 8 planes with a gray map for gray, 24 planes for RGB, 32 for RGBA, ByteRun1.
    Ilbm,
    /// DEC Sixel: the exact palette up to 256 colours, else a 6x6x6 colour cube; alpha 0 stays undrawn.
    Sixel,
    /// Sony PlayStation TIM: 24-bit, or a 4/8-bit CLUT texture when every colour has a 5-bit level; width padded to whole words.
    Tim,
    /// ZX Spectrum screen dump: 256x192, at most two colours of one brightness per 8x8 cell.
    Scr,
    /// Commodore 64 Koala multicolour bitmap: 320x200 of pixel pairs, background plus three colours per 4x8 cell.
    Koala,
    /// Commodore 64 Art Studio hires bitmap: 320x200, two colours per 8x8 cell.
    ArtStudio,
    /// Commodore 64 Doodle hires bitmap: 320x200, two colours per 8x8 cell.
    Doodle,
    /// MSX Screen 2 dump (`.sc2`): 256x192, two colours per pixel row of each 8x8 cell.
    Msx,
    /// MacPaint: exactly 576x720, 1-bit gray.
    MacPaint,
    /// GEM raster: 1-bit gray as a monochrome image, other images with at most 256 colours as XIMG with a palette.
    Gem,
    /// Atari ST Degas (PI1-PI3), uncompressed: images of exactly 320x200 (16 colours), 640x200 (4) or 640x400 (2).
    Degas,
    /// Degas Elite packed (PC1-PC3), same sizes and colour limits.
    DegasPacked,
    /// Atari ST NEOchrome (`.neo`): images of exactly 320x200 (16 colours), 640x200 (4) or 640x400 (2).
    Neochrome,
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
            | Self::JpegRestart { .. }
            | Self::JpegProgressiveRestart { .. }
            | Self::JpegArithmeticRestart { .. }
            | Self::JpegArithmeticConditioned { .. }
            | Self::Jpeg12 { .. }
            | Self::JpegProgressive { .. }
            | Self::JpegArithmetic { .. }
            | Self::JpegArithmeticProgressive { .. } => Format::Jpeg,
            Self::JpegLossless { .. } => Format::JpegLossless,
            Self::JpegLs
            | Self::JpegLsNear { .. }
            | Self::JpegLsSeparate { .. }
            | Self::JpegLsSample { .. }
            | Self::JpegLsRestart { .. }
            | Self::JpegLsHp { .. } => Format::JpegLs,
            Self::Png
            | Self::PngInterlaced
            | Self::PngWith { .. }
            | Self::PngQuantized { .. }
            | Self::PngQuantizedTo { .. }
            | Self::PngQuantizedWith { .. } => Format::Png,
            Self::Tiff | Self::TiffWith { .. } | Self::TiffTiled { .. } | Self::BigTiff { .. } => Format::Tiff,
            Self::Webp | Self::WebpFast | Self::WebpLossy { .. } => Format::Webp,
            Self::Jpeg2000 { .. }
            | Self::Jpeg2000With { .. }
            | Self::Jpeg2000Lossy { .. }
            | Self::Jpeg2000LossyTiled { .. }
            | Self::Jpeg2000TileParts { .. } => Format::Jpeg2000,
            Self::Htj2k { .. } | Self::Htj2kLossy { .. } | Self::Htj2kLossyRefined { .. } | Self::Htj2kTiled { .. } => {
                Format::Htj2k
            }
            Self::Jxl | Self::JxlCicp { .. } | Self::JxlLossy { .. } => Format::Jxl,
            Self::Rle => Format::Rle,
            Self::Qoi => Format::Qoi,
            Self::Farbfeld => Format::Farbfeld,
            Self::Pnm | Self::PnmAscii | Self::Pfm => Format::Pnm,
            Self::Bmp | Self::BmpRle | Self::BmpPalette => Format::Bmp,
            Self::Tga | Self::TgaRle | Self::TgaPalette { .. } => Format::Tga,
            Self::Gif | Self::GifQuantized { .. } | Self::GifQuantizedWith { .. } => Format::Gif,
            Self::Ico | Self::IcoPng | Self::Cur { .. } => Format::Ico,
            Self::Pcx | Self::PcxPalette => Format::Pcx,
            Self::Psd => Format::Psd,
            Self::Sgi => Format::Sgi,
            Self::Sun | Self::SunRle => Format::Sun,
            Self::Wbmp => Format::Wbmp,
            Self::Xbm => Format::Xbm,
            Self::Xpm => Format::Xpm,
            Self::Xwd => Format::Xwd,
            Self::Miff | Self::MiffRle | Self::MiffZip => Format::Miff,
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
            Self::Avif { .. } => Format::Avif,
            Self::Dng => Format::Raw,
            Self::HeifJpeg { .. } | Self::HeifUncompressed => Format::Heif,
            Self::Palm => Format::Palm,
            Self::Otb => Format::Otb,
            Self::Cut => Format::Cut,
            Self::Xcursor => Format::Xcursor,
            Self::Softimage => Format::Softimage,
            Self::Rla => Format::Rla,
            Self::Msp => Format::Msp,
            Self::Ktx
            | Self::Ktx2
            | Self::Ktx2Zlib
            | Self::Ktx2Zstd
            | Self::Ktx2Mips { .. }
            | Self::Ktx2ZstdMips
            | Self::Ktx2Block { .. }
            | Self::Ktx2BlockZstd { .. }
            | Self::Ktx2Etc1 { .. }
            | Self::Ktx2Etc2A1 { .. }
            | Self::Ktx2Eac { .. }
            | Self::Ktx2Astc { .. } => Format::Ktx,
            Self::Astc { .. } => Format::Astc,
            Self::Vtf => Format::Vtf,
            Self::GimpPat => Format::GimpPat,
            Self::GimpBrush => Format::GimpBrush,
            Self::Pkm => Format::Pkm,
            Self::Fli => Format::Fli,
            Self::Nrrd => Format::Nrrd,
            Self::Biorad => Format::Biorad,
            Self::UtahRle => Format::UtahRle,
            Self::Pix => Format::Pix,
            Self::Ilbm => Format::Ilbm,
            Self::Mat => Format::Mat,
            Self::Sixel => Format::Sixel,
            Self::Gem => Format::Gem,
            Self::Scr => Format::Scr,
            Self::Tim => Format::Tim,
            Self::Koala => Format::Koala,
            Self::ArtStudio => Format::ArtStudio,
            Self::Doodle => Format::Doodle,
            Self::Msx => Format::Msx,
            Self::MacPaint => Format::MacPaint,
            Self::Degas | Self::DegasPacked => Format::Degas,
            Self::Neochrome => Format::Neochrome,
            Self::Dcx => Format::Dcx,
        }
    }
}

impl Image {
    pub fn encode(&self, how: Encode) -> Result<Vec<u8>> {
        codecs::encode(self, how, 0)
    }

    /// Like `encode` with an upper bound on the threads one picture may use (PNG filtering and deflate, TIFF strips and tiles, JPEG with restart markers, WebP lossless, JPEG XL groups, DDS blocks); 0 picks the number of CPUs, 1 never spawns a thread.
    pub fn encode_threaded(&self, how: Encode, threads: usize) -> Result<Vec<u8>> {
        codecs::encode(self, how, threads)
    }

    /// `encode` followed by `embed_metadata` for the metadata of `options`: the formats that carry EXIF, ICC and XMP
    /// (JPEG, PNG, WebP, TIFF, JPEG XL, HEIF and AVIF) get them written into the output.
    pub fn encode_with(&self, how: Encode, options: &EncodeOptions) -> Result<Vec<u8>> {
        let bytes = self.encode(how)?;
        match &options.metadata {
            Some(metadata) => crate::embed_metadata(&bytes, metadata),
            None => Ok(bytes),
        }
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
