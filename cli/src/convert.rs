use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use clap::{Args, ValueEnum};
use imagia::{Decode, Encode, EncodeFloat, Format, Frame, Image, Scale, encode_frames, ops::Filter};

#[cfg(feature = "svg")]
const DEFAULT_SVG_DPI: f64 = 96.0;
#[cfg(feature = "svg")]
const DEFAULT_SVG_FONT_SIZE: f64 = 12.0;

use crate::{
    encoder::{EncodeArgs, Encoder},
    error::{CliError, Result},
    fit::fit_and_encode,
    source::describe,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ScaleArg {
    Half,
    Quarter,
    Eighth,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FilterArg {
    Nearest,
    Box,
    Bilinear,
    CatmullRom,
    Gaussian,
    Lanczos3,
}

impl From<FilterArg> for Filter {
    fn from(f: FilterArg) -> Self {
        match f {
            FilterArg::Nearest => Self::Nearest,
            FilterArg::Box => Self::Box,
            FilterArg::Bilinear => Self::Bilinear,
            FilterArg::CatmullRom => Self::CatmullRom,
            FilterArg::Gaussian => Self::Gaussian,
            FilterArg::Lanczos3 => Self::Lanczos3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

pub fn parse_size(s: &str) -> Result<Size, String> {
    let (w, h) = s.split_once(['x', 'X']).ok_or("expected WIDTHxHEIGHT")?;
    let size = Size {
        width: w.parse().map_err(|e| format!("{e}"))?,
        height: h.parse().map_err(|e| format!("{e}"))?,
    };
    if size.width == 0 || size.height == 0 {
        return Err("sides must be above 0".to_owned());
    }
    Ok(size)
}

#[derive(Debug, Clone, Args)]
pub struct ConvertArgs {
    pub input: PathBuf,
    pub output: PathBuf,
    #[command(flatten)]
    pub encode: EncodeArgs,
    /// Resize to exactly WIDTHxHEIGHT
    #[arg(long, value_parser = parse_size, conflicts_with = "fit")]
    pub resize: Option<Size>,
    /// Shrink to fit inside WIDTHxHEIGHT keeping the aspect ratio (never enlarges)
    #[arg(long, value_parser = parse_size)]
    pub fit: Option<Size>,
    /// Filter of --resize and --fit
    #[arg(long, value_enum, default_value = "lanczos3")]
    pub filter: FilterArg,
    /// Shrink while decoding (JPEG does it in the DCT domain)
    #[arg(long, value_enum)]
    pub scale: Option<ScaleArg>,
    /// Take only this frame (0-based) of an animation or multi-page file
    #[arg(long, conflicts_with = "all_frames")]
    pub frame: Option<usize>,
    /// Convert every frame: into one animated file when the format has frames, else into OUTPUT_000.ext, ...
    #[arg(long)]
    pub all_frames: bool,
    /// Do not apply the EXIF orientation
    #[arg(long)]
    pub no_orient: bool,
    /// Copy EXIF, ICC and XMP into the output (dropped by default)
    #[arg(long)]
    pub keep_metadata: bool,
    /// Return what could be decoded from a damaged file
    #[arg(long, conflicts_with = "strict")]
    pub partial: bool,
    /// Refuse files with any anomaly
    #[arg(long)]
    pub strict: bool,
    /// Decode the embedded preview of camera raw files instead of the sensor data
    #[arg(long)]
    pub raw_preview: bool,
    /// Decoder and encoder threads (0 = library default)
    #[arg(long, default_value_t = 0)]
    pub threads: usize,
    /// Directory of font files for SVG text, used instead of the system fonts (repeatable)
    #[cfg(feature = "svg")]
    #[arg(long, value_name = "DIR")]
    pub svg_font_dir: Vec<PathBuf>,
    /// Font file for SVG text, used instead of the system fonts (repeatable)
    #[cfg(feature = "svg")]
    #[arg(long, value_name = "FILE")]
    pub svg_font_file: Vec<PathBuf>,
    /// SVG resolution for in, cm, mm, pt and pc (default 96)
    #[cfg(feature = "svg")]
    #[arg(long, value_name = "DPI", default_value_t = DEFAULT_SVG_DPI)]
    pub svg_dpi: f64,
    /// SVG default font size in pixels (default 12)
    #[cfg(feature = "svg")]
    #[arg(long, value_name = "PX", default_value_t = DEFAULT_SVG_FONT_SIZE)]
    pub svg_font_size: f64,
}

impl ConvertArgs {
    fn decoder<'a>(&self, bytes: &'a [u8]) -> Decode<'a> {
        let scale = match self.scale {
            None => Scale::Full,
            Some(ScaleArg::Half) => Scale::Half,
            Some(ScaleArg::Quarter) => Scale::Quarter,
            Some(ScaleArg::Eighth) => Scale::Eighth,
        };
        let decoder = Decode::new(bytes)
            .scale(scale)
            .threads(self.threads)
            .partial(self.partial)
            .strict(self.strict)
            .orient(!self.no_orient)
            .raw_preview(self.raw_preview);
        #[cfg(feature = "svg")]
        let decoder = match self.input.parent() {
            Some(dir) => decoder.svg_base_dir(if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                dir
            }),
            None => decoder,
        };
        #[cfg(feature = "svg")]
        let decoder = if self.svg_font_dir.is_empty() && self.svg_font_file.is_empty() {
            decoder
        } else {
            let fonts = self
                .svg_font_dir
                .iter()
                .fold(imagia::SvgFonts::empty(), |f, d| f.with_dir(d));
            let fonts = self.svg_font_file.iter().fold(fonts, |f, p| f.with_file(p));
            decoder.svg_fonts(fonts)
        };
        #[cfg(feature = "svg")]
        let decoder = decoder.svg_dpi(self.svg_dpi);
        #[cfg(feature = "svg")]
        let decoder = decoder.svg_font_size(self.svg_font_size);
        decoder
    }

    fn transform(&self, image: Image) -> Result<Image> {
        let filter = Filter::from(self.filter);
        Ok(match (self.resize, self.fit) {
            (Some(s), _) => image.resize(s.width, s.height, filter)?,
            (None, Some(s)) => image.resize_to_fit(s.width, s.height, filter)?,
            (None, None) => image,
        })
    }

    fn keeps_float(&self) -> bool {
        self.resize.is_none() && self.fit.is_none() && self.frame.is_none() && !self.all_frames && self.scale.is_none()
    }
}

fn float_encoder(encoder: Encoder, how: &Encode) -> Option<EncodeFloat> {
    if let (Encoder::Ktx2 | Encoder::Ktx2Zlib, Encode::Ktx2Mips { zlib }) = (encoder, how) {
        return Some(EncodeFloat::Ktx2Mips {
            half: false,
            zlib: *zlib,
        });
    }
    if matches!((encoder, how), (Encoder::Ktx2Zstd, Encode::Ktx2ZstdMips)) {
        return Some(EncodeFloat::Ktx2ZstdMips { half: false });
    }
    match encoder {
        Encoder::Exr => Some(EncodeFloat::Exr { half: false }),
        Encoder::Hdr => Some(EncodeFloat::Hdr),
        Encoder::Pfm => Some(EncodeFloat::Pfm),
        Encoder::Ktx2 => Some(EncodeFloat::Ktx2 {
            half: false,
            zlib: false,
        }),
        Encoder::Ktx2Zlib => Some(EncodeFloat::Ktx2 {
            half: false,
            zlib: true,
        }),
        Encoder::Ktx2Zstd => Some(EncodeFloat::Ktx2Zstd { half: false }),
        _ => None,
    }
}

fn is_float_input(bytes: &[u8]) -> bool {
    match Format::detect(bytes) {
        Some(Format::Exr | Format::Hdr) => true,
        Some(Format::Pnm) => bytes.starts_with(b"PF") || bytes.starts_with(b"Pf"),
        Some(Format::Ktx) => is_float_ktx(bytes),
        _ => false,
    }
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// KTX 2.0 by `vkFormat` (half, float, packed float, BC6H), KTX 1.1 by `glType` or the BC6H `glInternalFormat`.
fn is_float_ktx(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"\xABKTX 20") {
        return le32(bytes, 12)
            .is_some_and(|v| matches!(v, 76 | 83 | 90 | 97 | 100 | 103 | 106 | 109 | 122 | 123 | 143 | 144));
    }
    le32(bytes, 16).is_some_and(|t| matches!(t, 0x140B | 0x1406))
        || le32(bytes, 28).is_some_and(|f| matches!(f, 0x8E8E | 0x8E8F))
}

fn has_frames(format: Format) -> bool {
    matches!(
        format,
        Format::Gif
            | Format::Png
            | Format::Webp
            | Format::Jxl
            | Format::Tiff
            | Format::Dcx
            | Format::Xcursor
            | Format::Ico
    )
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).map_err(|source| CliError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn numbered(path: &Path, index: usize) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let name = match path.extension() {
        Some(ext) => format!("{stem}_{index:03}.{}", ext.to_string_lossy()),
        None => format!("{stem}_{index:03}"),
    };
    path.with_file_name(name)
}

fn ms(start: Instant) -> String {
    format!("{:.1} ms", start.elapsed().as_secs_f64() * 1000.0)
}

pub fn run(args: &ConvertArgs) -> Result<()> {
    let bytes = std::fs::read(&args.input).map_err(|source| CliError::Read {
        path: args.input.clone(),
        source,
    })?;
    let (encoder, how) = args.encode.resolve(&args.output)?;
    let input_format = Format::detect(&bytes).map_or_else(|| "unknown".to_owned(), |f| format!("{f:?}"));

    if let Some(float_how) = float_encoder(encoder, &how)
        && args.keeps_float()
        && is_float_input(&bytes)
    {
        let start = Instant::now();
        let image = args.decoder(&bytes).run_float().map_err(CliError::Decode)?;
        let decoded = ms(start);
        let start = Instant::now();
        let out = image
            .encode_threaded(float_how, args.threads)
            .map_err(CliError::Encode)?;
        write(&args.output, &out)?;
        eprintln!(
            "{input_format} {}x{} float -> {} {} bytes (decode {decoded}, encode {})",
            image.width(),
            image.height(),
            encoder.name(),
            out.len(),
            ms(start)
        );
        return Ok(());
    }

    if args.all_frames || args.frame.is_some() {
        return convert_frames(args, &bytes, encoder, how);
    }

    let start = Instant::now();
    let (image, metadata) = if args.keep_metadata {
        let (image, metadata) = args.decoder(&bytes).run_with_metadata().map_err(CliError::Decode)?;
        let metadata = if args.no_orient {
            metadata
        } else {
            metadata.after_transform()
        };
        (image, Some(metadata))
    } else {
        (args.decoder(&bytes).run().map_err(CliError::Decode)?, None)
    };
    let decoded = ms(start);
    let source = describe(&image);
    let image = args.transform(image)?;

    let start = Instant::now();
    let fitted = fit_and_encode(&image, encoder, how, args.threads).map_err(|source| CliError::EncodeAs {
        encoder: encoder.name(),
        source,
    })?;
    let out = match metadata {
        Some(metadata) => imagia::embed_metadata(&fitted.bytes, &metadata).map_err(CliError::EmbedMetadata)?,
        None => fitted.bytes,
    };
    write(&args.output, &out)?;
    let note = if fitted.note.is_empty() {
        String::new()
    } else {
        format!(" [{}]", fitted.note)
    };
    eprintln!(
        "{input_format} {source} -> {} {} {} bytes{note} (decode {decoded}, encode {})",
        encoder.name(),
        describe(&fitted.image),
        out.len(),
        ms(start)
    );
    Ok(())
}

fn convert_frames(args: &ConvertArgs, bytes: &[u8], encoder: Encoder, how: Encode) -> Result<()> {
    let frames = args.decoder(bytes).frames().map_err(CliError::DecodeFrames)?;
    let frames: Vec<Frame> = match args.frame {
        Some(index) => {
            let count = frames.len();
            match frames.into_iter().nth(index) {
                Some(frame) => vec![frame],
                None => return Err(CliError::FrameOutOfRange { index, count }),
            }
        }
        None => frames,
    };
    let frames = frames
        .into_iter()
        .map(|f| {
            Ok(Frame {
                image: args.transform(f.image)?,
                delay_ms: f.delay_ms,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    if let [frame] = frames.as_slice() {
        let fitted = fit_and_encode(&frame.image, encoder, how, args.threads)?;
        write(&args.output, &fitted.bytes)?;
        eprintln!("1 frame -> {} {} bytes", encoder.name(), fitted.bytes.len());
    } else if has_frames(how.format()) {
        let out = encode_frames(&frames, how, 0).map_err(CliError::EncodeFrames)?;
        write(&args.output, &out)?;
        eprintln!("{} frames -> {} {} bytes", frames.len(), encoder.name(), out.len());
    } else {
        for (i, frame) in frames.iter().enumerate() {
            let fitted = fit_and_encode(&frame.image, encoder, how, args.threads)?;
            write(&numbered(&args.output, i), &fitted.bytes)?;
        }
        eprintln!(
            "{} frames -> {} files {}",
            frames.len(),
            encoder.name(),
            numbered(&args.output, 0).display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("64x32"), Ok(Size { width: 64, height: 32 }));
        parse_size("0x5").unwrap_err();
        parse_size("64").unwrap_err();
    }

    #[test]
    fn numbered_keeps_extension() {
        assert_eq!(numbered(Path::new("a/out.png"), 7), PathBuf::from("a/out_007.png"));
    }
}
