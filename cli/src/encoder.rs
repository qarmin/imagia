use std::{cell::Cell, path::Path};

use clap::{Args, ValueEnum};
use imagia::{
    AvifAlpha, BlockFormat, Encode, Format, PngFilter, Quantizer, Subsampling, TiffCompression, TilePartSplit,
};

use crate::error::{CliError, Result};

/// Every encoder of the library; within a format the first one is the default for its file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ValueEnum)]
pub enum Encoder {
    Jpeg,
    JpegOptimized,
    JpegTrellis,
    JpegYcck,
    JpegProgressive,
    JpegProgressiveTrellis,
    JpegRestart,
    JpegProgressiveRestart,
    JpegArithmetic,
    JpegArithmeticProgressive,
    JpegArithmeticRestart,
    JpegArithmeticConditioned,
    Jpeg12,
    JpegLossless,
    JpegLs,
    JpegLsNear,
    JpegLsSample,
    JpegLsSeparate,
    JpegLsRestart,
    JpegLsHp,
    Png,
    PngWith,
    PngQuantized,
    PngInterlaced,
    Tiff,
    TiffWith,
    TiffTiled,
    BigTiff,
    Webp,
    WebpFast,
    WebpLossy,
    Jpeg2000,
    Jpeg2000Lossy,
    Htj2k,
    Htj2kLossy,
    Jxl,
    JxlLosslessWp,
    JxlLossy,
    JxlCicp,
    HeifJpeg,
    Avif,
    HeifUncompressed,
    Dng,
    Rle,
    Qoi,
    Pnm,
    PnmAscii,
    Pfm,
    Bmp,
    BmpRle,
    BmpPalette,
    Tga,
    TgaRle,
    TgaPalette,
    Gif,
    GifQuantized,
    Ico,
    IcoPng,
    Cur,
    Psd,
    Icns,
    Hdr,
    Exr,
    Dpx,
    Dds,
    DdsMips,
    DdsBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TileSplitArg {
    Resolution,
    Layer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SubsamplingArg {
    #[value(name = "444")]
    S444,
    #[value(name = "422")]
    S422,
    #[value(name = "420")]
    S420,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AlphaModeArg {
    Straight,
    Cleaned,
    Premultiplied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PngFilterArg {
    Adaptive,
    None,
    Sub,
    Up,
    Average,
    Paeth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TiffCompressionArg {
    None,
    Lzw,
    PackBits,
    Deflate,
    Zstd,
    CcittG4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BlockFormatArg {
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotspot {
    pub x: u16,
    pub y: u16,
}

fn parse_hotspot(s: &str) -> Result<Hotspot, String> {
    let (x, y) = s.split_once(',').ok_or("expected X,Y")?;
    Ok(Hotspot {
        x: x.trim().parse().map_err(|e| format!("{e}"))?,
        y: y.trim().parse().map_err(|e| format!("{e}"))?,
    })
}

/// Encoder choice and its parameters; a parameter the chosen encoder does not use is an error.
#[derive(Debug, Clone, Default, Args)]
pub struct EncodeArgs {
    /// Encoder; by default the first encoder of the output file's format
    #[arg(short, long, value_enum)]
    pub encoder: Option<Encoder>,
    /// Quality 1-100 of lossy encoders [default: 90]
    #[arg(long)]
    pub quality: Option<u8>,
    /// Chroma subsampling of JPEG and AVIF [default: 420, avif 444]
    #[arg(long, value_enum)]
    pub subsampling: Option<SubsamplingArg>,
    /// Restart interval in MCUs [default: 8]
    #[arg(long)]
    pub restart_interval: Option<u16>,
    /// Optimised Huffman tables (jpeg-restart) [default: false]
    #[arg(long)]
    pub optimize: Option<bool>,
    /// Progressive scans (jpeg-arithmetic-restart, jpeg-arithmetic-conditioned) [default: false]
    #[arg(long)]
    pub progressive: Option<bool>,
    /// Arithmetic DC conditioning lower bound [default: 0]
    #[arg(long)]
    pub dc_l: Option<u8>,
    /// Arithmetic DC conditioning upper bound [default: 1]
    #[arg(long)]
    pub dc_u: Option<u8>,
    /// Arithmetic AC conditioning [default: 5]
    #[arg(long)]
    pub ac_kx: Option<u8>,
    /// Arithmetic DC lower bound of the chroma tables [default: --dc-l]
    #[arg(long)]
    pub chroma_dc_l: Option<u8>,
    /// Arithmetic DC upper bound of the chroma tables [default: --dc-u]
    #[arg(long)]
    pub chroma_dc_u: Option<u8>,
    /// Arithmetic AC conditioning of the chroma tables [default: --ac-kx]
    #[arg(long)]
    pub chroma_ac_kx: Option<u8>,
    /// Lossless JPEG predictor 1-7 [default: 1]
    #[arg(long)]
    pub predictor: Option<u8>,
    /// JPEG-LS NEAR (0 = lossless) [default: 2]
    #[arg(long)]
    pub near: Option<u8>,
    /// JPEG-LS rows per restart interval [default: 16]
    #[arg(long)]
    pub restart_rows: Option<u16>,
    /// JPEG-LS HP colour transform 1-3 [default: 1]
    #[arg(long)]
    pub color_transform: Option<u8>,
    /// PNG deflate level 0-10 [default: 6]
    #[arg(long)]
    pub level: Option<u8>,
    /// PNG row filter [default: adaptive]
    #[arg(long, value_enum)]
    pub png_filter: Option<PngFilterArg>,
    /// TIFF compression [default: deflate]
    #[arg(long, value_enum)]
    pub compression: Option<TiffCompressionArg>,
    /// TIFF tile side [default: 256; big-tiff: strips]
    #[arg(long)]
    pub tile: Option<u16>,
    /// JPEG 2000 resolution levels [default: 6]
    #[arg(long)]
    pub resolutions: Option<u8>,
    /// JPEG 2000 code-block side [default: 64]
    #[arg(long)]
    pub codeblock: Option<u8>,
    /// HTJ2K decomposition levels [default: 5]
    #[arg(long)]
    pub decompositions: Option<u8>,
    /// HTJ2K RPCL progression [default: true]
    #[arg(long)]
    pub rpcl: Option<bool>,
    /// JPEG XL CICP colour primaries [default: 1]
    #[arg(long)]
    pub primaries: Option<u8>,
    /// JPEG XL CICP transfer function [default: 13]
    #[arg(long)]
    pub transfer: Option<u8>,
    /// Run-length packets of tga-palette [default: true]
    #[arg(long)]
    pub rle: Option<bool>,
    /// Palette size 2-256 of png-quantized [default: 256]
    #[arg(long)]
    pub colors: Option<u16>,
    /// RMS error bound 0-255 per sample of png-quantized: uses the fewest colours (up to --colors) within it [default: off]
    #[arg(long)]
    pub max_error: Option<u8>,
    /// Train NeuQuant on every Nth pixel (1-30, 1 is best and slowest) instead of median cut for png-quantized and gif-quantized; not with --max-error
    #[arg(long)]
    pub neuquant: Option<u8>,
    /// Floyd-Steinberg dithering of gif-quantized and png-quantized [default: true]
    #[arg(long)]
    pub dither: Option<bool>,
    /// Cursor hotspot X,Y [default: 0,0]
    #[arg(long, value_parser = parse_hotspot)]
    pub hotspot: Option<Hotspot>,
    /// DDS block compression [default: bc1]
    #[arg(long, value_enum)]
    pub block: Option<BlockFormatArg>,
    /// JPEG 2000 code-block style bits: 1 bypass, 2 reset, 4 terminate each pass, 8 causal, 32 segmentation symbols [default: 0]
    #[arg(long)]
    pub style: Option<u8>,
    /// JPEG 2000 quality layers [default: 1]
    #[arg(long)]
    pub layers: Option<u8>,
    /// JPEG 2000 progression order 0-4: LRCP, RLCP, RPCL, PCRL, CPRL [default: 0]
    #[arg(long)]
    pub progression: Option<u8>,
    /// JPEG 2000 tile-parts per tile, 1-255 [default: 1]
    #[arg(long)]
    pub tile_parts: Option<u8>,
    /// JPEG 2000 lossless: start a tile-part at every change of resolution or layer instead of splitting evenly
    #[arg(long, value_enum)]
    pub tile_split: Option<TileSplitArg>,
    /// JPEG 2000 precinct size exponent 1-15 (precincts of 2^N samples)
    #[arg(long)]
    pub precinct: Option<u8>,
    /// JPEG 2000 quality layers (2 or more) chosen by rate-distortion slope instead of by bit plane [default: false]
    #[arg(long)]
    pub rd_layers: Option<bool>,
    /// Lossy HTJ2K with significance propagation and magnitude refinement passes (smaller files, tiny samples may be lost); with `--layers 2` they go to a second layer [default: false]
    #[arg(long)]
    pub ht_refine: Option<bool>,
    /// Lossy JPEG 2000 and HTJ2K: highest quality whose file is at most this many bytes (not with --quality)
    #[arg(long)]
    pub max_bytes: Option<u64>,
    /// AVIF: 1 (slowest, smallest) to 10 [default: 6]
    #[arg(long)]
    pub speed: Option<u8>,
    /// AVIF: coded bits per sample, 8, 10 or 12 [default: 8]
    #[arg(long)]
    pub depth: Option<u8>,
    /// AVIF: quality of the alpha channel [default: that of --quality]
    #[arg(long)]
    pub alpha_quality: Option<u8>,
    /// AVIF: colour of transparent pixels as it is, smoothed where nothing is visible, or multiplied by alpha [default: straight]
    #[arg(long, value_enum)]
    pub alpha_mode: Option<AlphaModeArg>,
}

const DEFAULT_QUALITY: u8 = 90;
const AVIF_SPEED: u8 = 6;
const AVIF_BITS: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Param {
    Quality,
    Subsampling,
    RestartInterval,
    Optimize,
    Progressive,
    DcL,
    DcU,
    AcKx,
    ChromaDcL,
    ChromaDcU,
    ChromaAcKx,
    Predictor,
    Near,
    RestartRows,
    ColorTransform,
    Level,
    PngFilter,
    Compression,
    Tile,
    Resolutions,
    Codeblock,
    Decompositions,
    Rpcl,
    Primaries,
    Transfer,
    Rle,
    Colors,
    MaxError,
    NeuQuant,
    Dither,
    Hotspot,
    Block,
    Style,
    Layers,
    Progression,
    TileParts,
    TileSplit,
    Precinct,
    RdLayers,
    MaxBytes,
    HtRefine,
    Speed,
    Depth,
    AlphaQuality,
    AlphaMode,
}

impl Param {
    const ALL: [Self; 45] = [
        Self::Quality,
        Self::Subsampling,
        Self::RestartInterval,
        Self::Optimize,
        Self::Progressive,
        Self::DcL,
        Self::DcU,
        Self::AcKx,
        Self::ChromaDcL,
        Self::ChromaDcU,
        Self::ChromaAcKx,
        Self::Predictor,
        Self::Near,
        Self::RestartRows,
        Self::ColorTransform,
        Self::Level,
        Self::PngFilter,
        Self::Compression,
        Self::Tile,
        Self::Resolutions,
        Self::Codeblock,
        Self::Decompositions,
        Self::Rpcl,
        Self::Primaries,
        Self::Transfer,
        Self::Rle,
        Self::Colors,
        Self::MaxError,
        Self::NeuQuant,
        Self::Dither,
        Self::Hotspot,
        Self::Block,
        Self::Style,
        Self::Layers,
        Self::Progression,
        Self::TileParts,
        Self::TileSplit,
        Self::Precinct,
        Self::RdLayers,
        Self::MaxBytes,
        Self::HtRefine,
        Self::Speed,
        Self::Depth,
        Self::AlphaQuality,
        Self::AlphaMode,
    ];

    const fn flag(self) -> &'static str {
        match self {
            Self::Quality => "--quality",
            Self::Subsampling => "--subsampling",
            Self::RestartInterval => "--restart-interval",
            Self::Optimize => "--optimize",
            Self::Progressive => "--progressive",
            Self::DcL => "--dc-l",
            Self::DcU => "--dc-u",
            Self::AcKx => "--ac-kx",
            Self::ChromaDcL => "--chroma-dc-l",
            Self::ChromaDcU => "--chroma-dc-u",
            Self::ChromaAcKx => "--chroma-ac-kx",
            Self::Predictor => "--predictor",
            Self::Near => "--near",
            Self::RestartRows => "--restart-rows",
            Self::ColorTransform => "--color-transform",
            Self::Level => "--level",
            Self::PngFilter => "--png-filter",
            Self::Compression => "--compression",
            Self::Tile => "--tile",
            Self::Resolutions => "--resolutions",
            Self::Codeblock => "--codeblock",
            Self::Decompositions => "--decompositions",
            Self::Rpcl => "--rpcl",
            Self::Primaries => "--primaries",
            Self::Transfer => "--transfer",
            Self::Rle => "--rle",
            Self::Colors => "--colors",
            Self::MaxError => "--max-error",
            Self::NeuQuant => "--neuquant",
            Self::Dither => "--dither",
            Self::Hotspot => "--hotspot",
            Self::Block => "--block",
            Self::Style => "--style",
            Self::Layers => "--layers",
            Self::Progression => "--progression",
            Self::TileParts => "--tile-parts",
            Self::TileSplit => "--tile-split",
            Self::Precinct => "--precinct",
            Self::RdLayers => "--rd-layers",
            Self::MaxBytes => "--max-bytes",
            Self::HtRefine => "--ht-refine",
            Self::Speed => "--speed",
            Self::Depth => "--depth",
            Self::AlphaQuality => "--alpha-quality",
            Self::AlphaMode => "--alpha-mode",
        }
    }

    const fn bit(self) -> u64 {
        1 << self as u64
    }
}

impl EncodeArgs {
    const fn given(&self, param: Param) -> bool {
        match param {
            Param::Quality => self.quality.is_some(),
            Param::Subsampling => self.subsampling.is_some(),
            Param::RestartInterval => self.restart_interval.is_some(),
            Param::Optimize => self.optimize.is_some(),
            Param::Progressive => self.progressive.is_some(),
            Param::DcL => self.dc_l.is_some(),
            Param::DcU => self.dc_u.is_some(),
            Param::AcKx => self.ac_kx.is_some(),
            Param::ChromaDcL => self.chroma_dc_l.is_some(),
            Param::ChromaDcU => self.chroma_dc_u.is_some(),
            Param::ChromaAcKx => self.chroma_ac_kx.is_some(),
            Param::Predictor => self.predictor.is_some(),
            Param::Near => self.near.is_some(),
            Param::RestartRows => self.restart_rows.is_some(),
            Param::ColorTransform => self.color_transform.is_some(),
            Param::Level => self.level.is_some(),
            Param::PngFilter => self.png_filter.is_some(),
            Param::Compression => self.compression.is_some(),
            Param::Tile => self.tile.is_some(),
            Param::Resolutions => self.resolutions.is_some(),
            Param::Codeblock => self.codeblock.is_some(),
            Param::Decompositions => self.decompositions.is_some(),
            Param::Rpcl => self.rpcl.is_some(),
            Param::Primaries => self.primaries.is_some(),
            Param::Transfer => self.transfer.is_some(),
            Param::Rle => self.rle.is_some(),
            Param::Colors => self.colors.is_some(),
            Param::MaxError => self.max_error.is_some(),
            Param::NeuQuant => self.neuquant.is_some(),
            Param::Dither => self.dither.is_some(),
            Param::Hotspot => self.hotspot.is_some(),
            Param::Block => self.block.is_some(),
            Param::Style => self.style.is_some(),
            Param::Layers => self.layers.is_some(),
            Param::Progression => self.progression.is_some(),
            Param::TileParts => self.tile_parts.is_some(),
            Param::TileSplit => self.tile_split.is_some(),
            Param::Precinct => self.precinct.is_some(),
            Param::RdLayers => self.rd_layers.is_some(),
            Param::MaxBytes => self.max_bytes.is_some(),
            Param::HtRefine => self.ht_refine.is_some(),
            Param::Speed => self.speed.is_some(),
            Param::Depth => self.depth.is_some(),
            Param::AlphaQuality => self.alpha_quality.is_some(),
            Param::AlphaMode => self.alpha_mode.is_some(),
        }
    }

    /// The encoder for `output` (from `--encoder` or the extension) with its parameters.
    pub fn resolve(&self, output: &Path) -> Result<(Encoder, Encode)> {
        let encoder = match self.encoder {
            Some(e) => e,
            None => Encoder::for_path(output)?,
        };
        Ok((encoder, self.build(encoder)?))
    }

    /// `encoder` with these parameters; fails when a given parameter is not one `encoder` takes.
    pub fn build(&self, encoder: Encoder) -> Result<Encode> {
        let reader = Reader {
            args: self,
            used: Cell::new(0),
        };
        let how = reader.build(encoder);
        let unused: Vec<&str> = Param::ALL
            .into_iter()
            .filter(|&p| self.given(p) && reader.used.get() & p.bit() == 0)
            .map(Param::flag)
            .collect();
        if !unused.is_empty() {
            return Err(CliError::UnusedParams {
                encoder: encoder.name(),
                params: unused.join(", "),
            });
        }
        Ok(how)
    }
}

struct Reader<'a> {
    args: &'a EncodeArgs,
    used: Cell<u64>,
}

impl Reader<'_> {
    fn take<T>(&self, param: Param, value: Option<T>, default: T) -> T {
        self.used.set(self.used.get() | param.bit());
        value.unwrap_or(default)
    }

    fn quality(&self) -> u8 {
        self.take(Param::Quality, self.args.quality, DEFAULT_QUALITY)
    }

    /// The quality of an encoder that looks for it itself when `--max-bytes` is given.
    fn quality_or_size(&self) -> u8 {
        if self.args.max_bytes.is_some() {
            DEFAULT_QUALITY
        } else {
            self.quality()
        }
    }

    fn subsampling(&self) -> Subsampling {
        self.subsampling_or(SubsamplingArg::S420)
    }

    fn subsampling_or(&self, default: SubsamplingArg) -> Subsampling {
        match self.take(Param::Subsampling, self.args.subsampling, default) {
            SubsamplingArg::S444 => Subsampling::S444,
            SubsamplingArg::S422 => Subsampling::S422,
            SubsamplingArg::S420 => Subsampling::S420,
        }
    }

    fn interval(&self) -> u16 {
        self.take(Param::RestartInterval, self.args.restart_interval, 8)
    }

    fn near(&self, default: u8) -> u8 {
        self.take(Param::Near, self.args.near, default)
    }

    fn compression(&self) -> TiffCompression {
        match self.take(Param::Compression, self.args.compression, TiffCompressionArg::Deflate) {
            TiffCompressionArg::None => TiffCompression::None,
            TiffCompressionArg::Lzw => TiffCompression::Lzw,
            TiffCompressionArg::PackBits => TiffCompression::PackBits,
            TiffCompressionArg::Deflate => TiffCompression::Deflate,
            TiffCompressionArg::Zstd => TiffCompression::Zstd,
            TiffCompressionArg::CcittG4 => TiffCompression::CcittG4,
        }
    }

    fn png_filter(&self) -> PngFilter {
        match self.take(Param::PngFilter, self.args.png_filter, PngFilterArg::Adaptive) {
            PngFilterArg::Adaptive => PngFilter::Adaptive,
            PngFilterArg::None => PngFilter::None,
            PngFilterArg::Sub => PngFilter::Sub,
            PngFilterArg::Up => PngFilter::Up,
            PngFilterArg::Average => PngFilter::Average,
            PngFilterArg::Paeth => PngFilter::Paeth,
        }
    }

    fn block(&self) -> BlockFormat {
        match self.take(Param::Block, self.args.block, BlockFormatArg::Bc1) {
            BlockFormatArg::Bc1 => BlockFormat::Bc1,
            BlockFormatArg::Bc2 => BlockFormat::Bc2,
            BlockFormatArg::Bc3 => BlockFormat::Bc3,
            BlockFormatArg::Bc4 => BlockFormat::Bc4,
            BlockFormatArg::Bc5 => BlockFormat::Bc5,
            BlockFormatArg::Bc7 => BlockFormat::Bc7,
        }
    }

    /// Lossless (`quality` is `None`) or lossy JPEG 2000 with whichever of its optional parameters were given.
    fn jpeg2000(&self, quality: Option<u8>) -> Encode {
        let a = self.args;
        let (resolutions, codeblock) = (
            self.take(Param::Resolutions, a.resolutions, 6),
            self.take(Param::Codeblock, a.codeblock, 64),
        );
        if let (Some(max_bytes), Some(_)) = (a.max_bytes, quality) {
            return Encode::Jpeg2000Size {
                max_bytes: self.take(Param::MaxBytes, Some(max_bytes), max_bytes),
                resolutions,
                codeblock,
            };
        }
        let tile = u32::from(self.take(Param::Tile, a.tile, 0));
        let ordered = a.layers.is_some() || a.progression.is_some();
        if a.rd_layers == Some(true) {
            self.take(Param::RdLayers, a.rd_layers, true);
            return Encode::Jpeg2000Layered {
                resolutions,
                codeblock,
                tile,
                layers: self.take(Param::Layers, a.layers, 3),
                order: self.take(Param::Progression, a.progression, 0),
                quality,
            };
        }
        self.take(Param::RdLayers, a.rd_layers, false);
        let parts = a.tile_parts.is_some();
        if quality.is_some() {
            if a.precinct.is_some() || ordered {
                return Encode::Jpeg2000Precincts {
                    resolutions,
                    codeblock,
                    precinct: self.take(Param::Precinct, a.precinct, 15),
                    tile,
                    layers: self.take(Param::Layers, a.layers, 1),
                    order: self.take(Param::Progression, a.progression, 0),
                    quality,
                };
            }
            let parts = self.take(Param::TileParts, a.tile_parts, 1);
            return if tile == 0 && parts <= 1 {
                Encode::Jpeg2000Lossy {
                    quality: quality.unwrap_or_default(),
                    resolutions,
                    codeblock,
                }
            } else {
                Encode::Jpeg2000LossyTiled {
                    quality: quality.unwrap_or_default(),
                    resolutions,
                    codeblock,
                    tile,
                    parts,
                }
            };
        }
        let layers = self.take(Param::Layers, a.layers, 1);
        let order = self.take(Param::Progression, a.progression, 0);
        if let Some(split) = a.tile_split {
            return Encode::Jpeg2000TilePartsAt {
                resolutions,
                codeblock,
                tile,
                layers,
                order,
                split: match self.take(Param::TileSplit, Some(split), split) {
                    TileSplitArg::Resolution => TilePartSplit::Resolution,
                    TileSplitArg::Layer => TilePartSplit::Layer,
                },
            };
        }
        if let Some(precinct) = a.precinct {
            return Encode::Jpeg2000Precincts {
                resolutions,
                codeblock,
                precinct: self.take(Param::Precinct, Some(precinct), precinct),
                tile,
                layers,
                order,
                quality: None,
            };
        }
        if parts {
            Encode::Jpeg2000TileParts {
                resolutions,
                codeblock,
                tile,
                layers,
                order,
                parts: self.take(Param::TileParts, a.tile_parts, 1),
            }
        } else if a.style.is_some() || a.layers.is_some() || tile != 0 || a.progression.is_some() {
            Encode::Jpeg2000With {
                resolutions,
                codeblock,
                style: self.take(Param::Style, a.style, 0),
                tile,
                layers,
                order,
            }
        } else {
            Encode::Jpeg2000 { resolutions, codeblock }
        }
    }

    fn build(&self, encoder: Encoder) -> Encode {
        let a = self.args;
        match encoder {
            Encoder::Jpeg => Encode::Jpeg {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegOptimized => Encode::JpegOptimized {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegTrellis => Encode::JpegTrellis {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegYcck => Encode::JpegYcck {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegProgressive => Encode::JpegProgressive {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegProgressiveTrellis => Encode::JpegProgressiveTrellis {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegRestart => Encode::JpegRestart {
                quality: self.quality(),
                subsampling: self.subsampling(),
                interval: self.interval(),
                optimize: self.take(Param::Optimize, a.optimize, false),
            },
            Encoder::JpegProgressiveRestart => Encode::JpegProgressiveRestart {
                quality: self.quality(),
                subsampling: self.subsampling(),
                interval: self.interval(),
            },
            Encoder::JpegArithmetic => Encode::JpegArithmetic {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegArithmeticProgressive => Encode::JpegArithmeticProgressive {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegArithmeticRestart => Encode::JpegArithmeticRestart {
                quality: self.quality(),
                subsampling: self.subsampling(),
                interval: self.interval(),
                progressive: self.take(Param::Progressive, a.progressive, false),
            },
            Encoder::JpegArithmeticConditioned => {
                let (dc_l, dc_u, ac_kx) = (
                    self.take(Param::DcL, a.dc_l, 0),
                    self.take(Param::DcU, a.dc_u, 1),
                    self.take(Param::AcKx, a.ac_kx, 5),
                );
                let chroma = (a.chroma_dc_l, a.chroma_dc_u, a.chroma_ac_kx);
                let chroma = if chroma == (None, None, None) {
                    None
                } else {
                    Some((
                        self.take(Param::ChromaDcL, chroma.0, dc_l),
                        self.take(Param::ChromaDcU, chroma.1, dc_u),
                        self.take(Param::ChromaAcKx, chroma.2, ac_kx),
                    ))
                };
                Encode::JpegArithmeticConditioned {
                    quality: self.quality(),
                    subsampling: self.subsampling(),
                    dc_l,
                    dc_u,
                    ac_kx,
                    chroma,
                    progressive: self.take(Param::Progressive, a.progressive, false),
                }
            }
            Encoder::Jpeg12 => Encode::Jpeg12 {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::JpegLossless => Encode::JpegLossless {
                predictor: self.take(Param::Predictor, a.predictor, 1),
            },
            Encoder::JpegLs => Encode::JpegLs,
            Encoder::JpegLsNear => Encode::JpegLsNear { near: self.near(2) },
            Encoder::JpegLsSample => Encode::JpegLsSample { near: self.near(0) },
            Encoder::JpegLsSeparate => Encode::JpegLsSeparate { near: self.near(0) },
            Encoder::JpegLsRestart => Encode::JpegLsRestart {
                near: self.near(0),
                rows: self.take(Param::RestartRows, a.restart_rows, 16),
            },
            Encoder::JpegLsHp => Encode::JpegLsHp {
                near: self.near(0),
                transform: self.take(Param::ColorTransform, a.color_transform, 1),
            },
            Encoder::Png => Encode::Png,
            Encoder::PngWith => Encode::PngWith {
                level: self.take(Param::Level, a.level, 6),
                filter: self.png_filter(),
            },
            Encoder::PngQuantized => {
                let colors = self.take(Param::Colors, a.colors, 256);
                let dither = self.take(Param::Dither, a.dither, true);
                if let Some(sample_factor) = self.take(Param::NeuQuant, a.neuquant.map(Some), None) {
                    return Encode::PngQuantizedWith {
                        colors,
                        dither,
                        quantizer: Quantizer::NeuQuant { sample_factor },
                    };
                }
                match self.take(Param::MaxError, a.max_error.map(Some), None) {
                    Some(max_error) => Encode::PngQuantizedTo {
                        max_colors: colors,
                        max_error,
                        dither,
                    },
                    None => Encode::PngQuantized { colors, dither },
                }
            }
            Encoder::PngInterlaced => Encode::PngInterlaced,
            Encoder::Tiff => Encode::Tiff,
            Encoder::TiffWith => Encode::TiffWith {
                compression: self.compression(),
            },
            Encoder::TiffTiled => Encode::TiffTiled {
                compression: self.compression(),
                tile: self.take(Param::Tile, a.tile, 256),
            },
            Encoder::BigTiff => Encode::BigTiff {
                compression: self.compression(),
                tile: self.take(Param::Tile, a.tile.map(Some), None),
            },
            Encoder::Webp => Encode::Webp,
            Encoder::WebpFast => Encode::WebpFast,
            Encoder::WebpLossy => Encode::WebpLossy {
                quality: self.quality(),
            },
            Encoder::Jpeg2000 => self.jpeg2000(None),
            Encoder::Jpeg2000Lossy => self.jpeg2000(Some(self.quality_or_size())),
            Encoder::Htj2k | Encoder::Htj2kLossy => {
                let lossy = matches!(encoder, Encoder::Htj2kLossy);
                let decompositions = self.take(Param::Decompositions, a.decompositions, 5);
                let quality = lossy.then(|| self.quality_or_size());
                let rpcl = if lossy {
                    false
                } else {
                    self.take(Param::Rpcl, a.rpcl, true)
                };
                if let (Some(max_bytes), true) = (a.max_bytes, lossy) {
                    return Encode::Htj2kSize {
                        max_bytes: self.take(Param::MaxBytes, Some(max_bytes), max_bytes),
                        decompositions,
                    };
                }
                if let (Some(quality), true) = (quality, self.take(Param::HtRefine, a.ht_refine, false)) {
                    // one or two layers; any other count stays unused and is reported
                    let layers = a.layers.filter(|l| (1..=2).contains(l));
                    if layers.is_some() {
                        self.take(Param::Layers, layers, 1);
                    }
                    return if layers == Some(2) {
                        Encode::Htj2kLossyRefinedLayers {
                            quality,
                            decompositions,
                        }
                    } else {
                        Encode::Htj2kLossyRefined {
                            quality,
                            decompositions,
                        }
                    };
                }
                if let Some(precinct) = a.precinct {
                    return Encode::Htj2kPrecincts {
                        decompositions,
                        precinct: self.take(Param::Precinct, Some(precinct), precinct),
                        tile: u32::from(self.take(Param::Tile, a.tile, 0)),
                        order: self.take(Param::Progression, a.progression, if rpcl { 2 } else { 0 }),
                        quality,
                    };
                }
                let parts = self.take(Param::TileParts, a.tile_parts, 1);
                match (self.take(Param::Tile, a.tile, 0), quality) {
                    (0, None) if parts <= 1 => Encode::Htj2k { decompositions, rpcl },
                    (0, Some(quality)) if parts <= 1 => Encode::Htj2kLossy {
                        quality,
                        decompositions,
                    },
                    (tile, quality) => Encode::Htj2kTiled {
                        decompositions,
                        rpcl,
                        quality,
                        tile: u32::from(tile),
                        parts,
                    },
                }
            }
            Encoder::Jxl => Encode::Jxl,
            Encoder::JxlLosslessWp => Encode::JxlLosslessWp,
            Encoder::JxlLossy => Encode::JxlLossy {
                quality: self.quality(),
            },
            Encoder::JxlCicp => Encode::JxlCicp {
                primaries: self.take(Param::Primaries, a.primaries, 1),
                transfer: self.take(Param::Transfer, a.transfer, 13),
            },
            Encoder::Avif => Encode::AvifWith {
                quality: self.quality(),
                speed: self.take(Param::Speed, a.speed, AVIF_SPEED),
                alpha_quality: self.take(Param::AlphaQuality, a.alpha_quality, self.quality()),
                bits: self.take(Param::Depth, a.depth, AVIF_BITS),
                subsampling: self.subsampling_or(SubsamplingArg::S444),
                alpha: match self.take(Param::AlphaMode, a.alpha_mode, AlphaModeArg::Straight) {
                    AlphaModeArg::Straight => AvifAlpha::Straight,
                    AlphaModeArg::Cleaned => AvifAlpha::Cleaned,
                    AlphaModeArg::Premultiplied => AvifAlpha::Premultiplied,
                },
            },
            Encoder::HeifJpeg => Encode::HeifJpeg {
                quality: self.quality(),
                subsampling: self.subsampling(),
            },
            Encoder::HeifUncompressed => Encode::HeifUncompressed,
            Encoder::Dng => Encode::Dng,
            Encoder::Rle => Encode::Rle,
            Encoder::Qoi => Encode::Qoi,
            Encoder::Pnm => Encode::Pnm,
            Encoder::PnmAscii => Encode::PnmAscii,
            Encoder::Pfm => Encode::Pfm,
            Encoder::Bmp => Encode::Bmp,
            Encoder::BmpRle => Encode::BmpRle,
            Encoder::BmpPalette => Encode::BmpPalette,
            Encoder::Tga => Encode::Tga,
            Encoder::TgaRle => Encode::TgaRle,
            Encoder::TgaPalette => Encode::TgaPalette {
                rle: self.take(Param::Rle, a.rle, true),
            },
            Encoder::Gif => Encode::Gif,
            Encoder::GifQuantized => {
                let dither = self.take(Param::Dither, a.dither, true);
                match self.take(Param::NeuQuant, a.neuquant.map(Some), None) {
                    Some(sample_factor) => Encode::GifQuantizedWith {
                        dither,
                        quantizer: Quantizer::NeuQuant { sample_factor },
                    },
                    None => Encode::GifQuantized { dither },
                }
            }
            Encoder::Ico => Encode::Ico,
            Encoder::IcoPng => Encode::IcoPng,
            Encoder::Cur => {
                let Hotspot { x, y } = self.take(Param::Hotspot, a.hotspot, Hotspot { x: 0, y: 0 });
                Encode::Cur { x, y }
            }
            Encoder::Psd => Encode::Psd,
            Encoder::Icns => Encode::Icns,
            Encoder::Hdr => Encode::Hdr,
            Encoder::Exr => Encode::Exr,
            Encoder::Dpx => Encode::Dpx,
            Encoder::Dds => Encode::Dds,
            Encoder::DdsMips => Encode::DdsMips,
            Encoder::DdsBlock => Encode::DdsBlock { format: self.block() },
        }
    }
}

impl Encoder {
    pub fn name(self) -> String {
        self.to_possible_value()
            .map_or_else(String::new, |v| v.get_name().to_owned())
    }

    pub fn all() -> &'static [Self] {
        Self::value_variants()
    }

    pub fn default_encode(self) -> Encode {
        EncodeArgs::default().build(self).unwrap_or(Encode::Png)
    }

    pub fn format(self) -> Format {
        match self {
            Self::Dng => Format::Raw,
            _ => self.default_encode().format(),
        }
    }

    /// Encoders whose format is compiled into this binary.
    pub fn enabled() -> impl Iterator<Item = Self> {
        Self::all().iter().copied().filter(|e| e.format().is_enabled())
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pfm => "pfm",
            Self::Cur => "cur",
            Self::Dng => "dng",
            Self::HeifJpeg | Self::HeifUncompressed => "heif",
            Self::Pnm | Self::PnmAscii => "pnm",
            _ => self.format().extensions().first().copied().unwrap_or("bin"),
        }
    }

    pub fn for_path(path: &Path) -> Result<Self> {
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase) else {
            return Err(CliError::NoExtension {
                path: path.to_path_buf(),
            });
        };
        match ext.as_str() {
            "pfm" => return Ok(Self::Pfm),
            "cur" => return Ok(Self::Cur),
            "dng" => return Ok(Self::Dng),
            _ => {}
        }
        let Some(format) = Format::from_extension(&ext) else {
            return Err(CliError::UnknownExtension { ext });
        };
        match Self::all().iter().find(|e| e.format() == format) {
            Some(&e) => Ok(e),
            None => Err(CliError::NoEncoderForFormat {
                format: format!("{format:?}"),
                ext,
            }),
        }
    }

    /// Whether a decode of the output must give back the encoded samples exactly.
    pub fn is_lossless(self) -> bool {
        !matches!(
            self,
            Self::Jpeg
                | Self::JpegOptimized
                | Self::JpegTrellis
                | Self::JpegProgressiveTrellis
                | Self::JpegYcck
                | Self::JpegProgressive
                | Self::JpegRestart
                | Self::JpegProgressiveRestart
                | Self::JpegArithmetic
                | Self::JpegArithmeticProgressive
                | Self::JpegArithmeticRestart
                | Self::JpegArithmeticConditioned
                | Self::Jpeg12
                | Self::JpegLsNear
                | Self::WebpLossy
                | Self::Jpeg2000Lossy
                | Self::Htj2kLossy
                | Self::JxlLossy
                | Self::HeifJpeg
                | Self::Avif
                | Self::Dng
                | Self::Pfm
                | Self::Hdr
                | Self::Exr
                | Self::DdsBlock
                | Self::GifQuantized
                | Self::PngQuantized
                | Self::PnmAscii
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exhaustive over `Encode`, so a new library encoder fails to compile here until `Encoder` has it.
    fn from_encode(how: Encode) -> Encoder {
        match how {
            Encode::Jpeg { .. } => Encoder::Jpeg,
            Encode::JpegOptimized { .. } => Encoder::JpegOptimized,
            Encode::JpegTrellis { .. } => Encoder::JpegTrellis,
            Encode::JpegProgressiveTrellis { .. } => Encoder::JpegProgressiveTrellis,
            Encode::JpegYcck { .. } => Encoder::JpegYcck,
            Encode::JpegRestart { .. } => Encoder::JpegRestart,
            Encode::JpegProgressiveRestart { .. } => Encoder::JpegProgressiveRestart,
            Encode::JpegArithmeticRestart { .. } => Encoder::JpegArithmeticRestart,
            Encode::JpegArithmeticConditioned { .. } => Encoder::JpegArithmeticConditioned,
            Encode::Jpeg12 { .. } => Encoder::Jpeg12,
            Encode::JpegArithmetic { .. } => Encoder::JpegArithmetic,
            Encode::JpegArithmeticProgressive { .. } => Encoder::JpegArithmeticProgressive,
            Encode::JpegProgressive { .. } => Encoder::JpegProgressive,
            Encode::JpegLossless { .. } => Encoder::JpegLossless,
            Encode::JpegLs => Encoder::JpegLs,
            Encode::JpegLsSample { .. } => Encoder::JpegLsSample,
            Encode::JpegLsSeparate { .. } => Encoder::JpegLsSeparate,
            Encode::JpegLsNear { .. } => Encoder::JpegLsNear,
            Encode::JpegLsRestart { .. } => Encoder::JpegLsRestart,
            Encode::JpegLsHp { .. } => Encoder::JpegLsHp,
            Encode::Png => Encoder::Png,
            Encode::PngWith { .. } => Encoder::PngWith,
            Encode::PngQuantized { .. } | Encode::PngQuantizedTo { .. } | Encode::PngQuantizedWith { .. } => {
                Encoder::PngQuantized
            }
            Encode::PngInterlaced => Encoder::PngInterlaced,
            Encode::Tiff => Encoder::Tiff,
            Encode::TiffWith { .. } => Encoder::TiffWith,
            Encode::BigTiff { .. } => Encoder::BigTiff,
            Encode::TiffTiled { .. } => Encoder::TiffTiled,
            Encode::Webp => Encoder::Webp,
            Encode::WebpFast => Encoder::WebpFast,
            Encode::WebpLossy { .. } => Encoder::WebpLossy,
            Encode::Jpeg2000 { .. }
            | Encode::Jpeg2000With { .. }
            | Encode::Jpeg2000TileParts { .. }
            | Encode::Jpeg2000TilePartsAt { .. }
            | Encode::Jpeg2000Precincts { quality: None, .. }
            | Encode::Jpeg2000Layered { quality: None, .. } => Encoder::Jpeg2000,
            Encode::Jpeg2000Lossy { .. }
            | Encode::Jpeg2000LossyTiled { .. }
            | Encode::Jpeg2000Size { .. }
            | Encode::Jpeg2000Precincts { quality: Some(_), .. }
            | Encode::Jpeg2000Layered { quality: Some(_), .. } => Encoder::Jpeg2000Lossy,
            Encode::Htj2k { .. }
            | Encode::Htj2kTiled { quality: None, .. }
            | Encode::Htj2kPrecincts { quality: None, .. } => Encoder::Htj2k,
            Encode::Htj2kLossy { .. }
            | Encode::Htj2kLossyRefined { .. }
            | Encode::Htj2kLossyRefinedLayers { .. }
            | Encode::Htj2kSize { .. }
            | Encode::Htj2kPrecincts { quality: Some(_), .. }
            | Encode::Htj2kTiled { quality: Some(_), .. } => Encoder::Htj2kLossy,
            Encode::Jxl => Encoder::Jxl,
            Encode::JxlLosslessWp => Encoder::JxlLosslessWp,
            Encode::JxlLossy { .. } => Encoder::JxlLossy,
            Encode::JxlCicp { .. } => Encoder::JxlCicp,
            Encode::Rle => Encoder::Rle,
            Encode::Qoi => Encoder::Qoi,
            Encode::Pnm => Encoder::Pnm,
            Encode::PnmAscii => Encoder::PnmAscii,
            Encode::Pfm => Encoder::Pfm,
            Encode::Bmp => Encoder::Bmp,
            Encode::BmpRle => Encoder::BmpRle,
            Encode::TgaPalette { .. } => Encoder::TgaPalette,
            Encode::BmpPalette => Encoder::BmpPalette,
            Encode::Tga => Encoder::Tga,
            Encode::TgaRle => Encoder::TgaRle,
            Encode::Gif => Encoder::Gif,
            Encode::GifQuantized { .. } | Encode::GifQuantizedWith { .. } => Encoder::GifQuantized,
            Encode::Ico => Encoder::Ico,
            Encode::IcoPng => Encoder::IcoPng,
            Encode::Cur { .. } => Encoder::Cur,
            Encode::Psd => Encoder::Psd,
            Encode::Icns => Encoder::Icns,
            Encode::Hdr => Encoder::Hdr,
            Encode::Exr => Encoder::Exr,
            Encode::Dpx => Encoder::Dpx,
            Encode::Dds => Encoder::Dds,
            Encode::DdsMips => Encoder::DdsMips,
            Encode::DdsBlock { .. } => Encoder::DdsBlock,
            Encode::HeifUncompressed => Encoder::HeifUncompressed,
            Encode::Dng => Encoder::Dng,
            Encode::HeifJpeg { .. } => Encoder::HeifJpeg,
            Encode::Avif { .. } | Encode::AvifWith { .. } => Encoder::Avif,
        }
    }

    #[test]
    fn every_library_encoder_has_exactly_one_name() {
        for &e in Encoder::all() {
            assert_eq!(from_encode(e.default_encode()), e);
        }
    }

    #[test]
    fn every_encoder_builds_with_defaults() {
        for &e in Encoder::all() {
            EncodeArgs::default().build(e).unwrap();
        }
    }

    #[test]
    fn jpeg2000_options_pick_the_matching_encode() {
        let build = |args: EncodeArgs, encoder| args.build(encoder).unwrap();
        let rd = EncodeArgs {
            rd_layers: Some(true),
            ..EncodeArgs::default()
        };
        assert!(matches!(
            build(rd, Encoder::Jpeg2000),
            Encode::Jpeg2000Layered {
                quality: None,
                layers: 3,
                ..
            }
        ));
        let split = EncodeArgs {
            tile_split: Some(TileSplitArg::Layer),
            layers: Some(2),
            ..EncodeArgs::default()
        };
        assert!(matches!(
            build(split, Encoder::Jpeg2000),
            Encode::Jpeg2000TilePartsAt {
                split: TilePartSplit::Layer,
                layers: 2,
                ..
            }
        ));
        let precinct = EncodeArgs {
            precinct: Some(6),
            quality: Some(70),
            ..EncodeArgs::default()
        };
        assert!(matches!(
            build(precinct.clone(), Encoder::Jpeg2000Lossy),
            Encode::Jpeg2000Precincts {
                precinct: 6,
                quality: Some(70),
                ..
            }
        ));
        assert!(matches!(
            build(
                EncodeArgs {
                    precinct: Some(6),
                    ..EncodeArgs::default()
                },
                Encoder::Htj2k
            ),
            Encode::Htj2kPrecincts {
                precinct: 6,
                order: 2,
                quality: None,
                ..
            }
        ));
        assert!(matches!(
            build(precinct, Encoder::Htj2kLossy),
            Encode::Htj2kPrecincts {
                precinct: 6,
                quality: Some(70),
                ..
            }
        ));
        let size = EncodeArgs {
            max_bytes: Some(5000),
            ..EncodeArgs::default()
        };
        assert!(matches!(
            build(size.clone(), Encoder::Jpeg2000Lossy),
            Encode::Jpeg2000Size { max_bytes: 5000, .. }
        ));
        assert!(matches!(
            build(size, Encoder::Htj2kLossy),
            Encode::Htj2kSize { max_bytes: 5000, .. }
        ));
        let lossless_size = EncodeArgs {
            max_bytes: Some(5000),
            ..EncodeArgs::default()
        };
        lossless_size.build(Encoder::Jpeg2000).unwrap_err();
    }

    #[test]
    fn options_that_would_be_ignored_are_refused() {
        let refused = |args: EncodeArgs, encoder: Encoder| args.build(encoder).unwrap_err().to_string();
        for encoder in [Encoder::Jpeg2000Lossy, Encoder::Htj2kLossy] {
            let sized = EncodeArgs {
                quality: Some(50),
                max_bytes: Some(5000),
                ..EncodeArgs::default()
            };
            assert!(refused(sized, encoder).contains("--quality"));
        }
        let layers = EncodeArgs {
            ht_refine: Some(true),
            layers: Some(3),
            ..EncodeArgs::default()
        };
        assert!(refused(layers, Encoder::Htj2kLossy).contains("--layers"));
    }

    #[test]
    fn unused_parameter_is_an_error() {
        let args = EncodeArgs {
            quality: Some(80),
            ..EncodeArgs::default()
        };
        let err = args.build(Encoder::Png).unwrap_err().to_string();
        assert!(err.contains("--quality"), "{err}");
        args.build(Encoder::Jpeg).unwrap();
    }

    #[test]
    fn extension_picks_first_encoder_of_format() {
        assert_eq!(Encoder::for_path(Path::new("a.JPG")).unwrap(), Encoder::Jpeg);
        assert_eq!(Encoder::for_path(Path::new("a.png")).unwrap(), Encoder::Png);
        assert_eq!(Encoder::for_path(Path::new("a.pfm")).unwrap(), Encoder::Pfm);
        assert_eq!(Encoder::for_path(Path::new("a.heic")).unwrap(), Encoder::HeifJpeg);
        Encoder::for_path(Path::new("a")).unwrap_err();
    }

    #[test]
    fn names_are_unique_and_non_empty() {
        let mut names: Vec<String> = Encoder::all().iter().map(|e| e.name()).collect();
        assert!(names.iter().all(|n| !n.is_empty()));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Encoder::all().len());
    }
}
