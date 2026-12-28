use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use clap::{Args, ValueEnum};
use imagia::{
    ColorType, ColourSpace, Decode, Encode, EncodeFloat, FloatImage, Format, Frame, Image, Metadata, Scale,
    Subsampling, encode_frames,
    ops::{Filter, to_8bit},
};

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

const LOOP_FOREVER: u16 = 0;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ScaleArg {
    #[value(name = "7/8")]
    SevenEighths,
    #[value(name = "3/4")]
    ThreeQuarters,
    #[value(name = "5/8")]
    FiveEighths,
    Half,
    #[value(name = "3/8")]
    ThreeEighths,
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
    /// Copy EXIF, ICC (when it describes the colours of the output) and XMP into the output (dropped by default)
    #[arg(long)]
    pub keep_metadata: bool,
    /// Return what could be decoded from a damaged file
    #[arg(long, conflicts_with = "strict")]
    pub partial: bool,
    /// Refuse files with any anomaly
    #[arg(long)]
    pub strict: bool,
    /// Keep the inks of a CMYK or YCCK JPEG instead of converting to RGB (write them with the jpeg or jpeg-ycck encoder)
    #[arg(long)]
    pub keep_cmyk: bool,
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
    #[cfg(feature = "svg")]
    #[command(flatten)]
    pub svg: crate::svg_args::SvgArgs,
}

impl ConvertArgs {
    fn decoder<'a>(&self, bytes: &'a [u8]) -> Result<Decode<'a>> {
        let scale = match self.scale {
            None => Scale::Full,
            Some(ScaleArg::SevenEighths) => Scale::SevenEighths,
            Some(ScaleArg::ThreeQuarters) => Scale::ThreeQuarters,
            Some(ScaleArg::FiveEighths) => Scale::FiveEighths,
            Some(ScaleArg::Half) => Scale::Half,
            Some(ScaleArg::ThreeEighths) => Scale::ThreeEighths,
            Some(ScaleArg::Quarter) => Scale::Quarter,
            Some(ScaleArg::Eighth) => Scale::Eighth,
        };
        let decoder = Decode::new(bytes)
            .scale(scale)
            .threads(self.threads)
            .partial(self.partial)
            .strict(self.strict)
            .orient(!self.no_orient)
            .raw_preview(self.raw_preview)
            .keep_cmyk(self.keep_cmyk);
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
                .fold(imagia::SvgFonts::empty(), imagia::SvgFonts::with_dir);
            let fonts = self.svg_font_file.iter().fold(fonts, imagia::SvgFonts::with_file);
            decoder.svg_fonts(fonts)
        };
        #[cfg(feature = "svg")]
        let decoder = decoder.svg_dpi(self.svg_dpi);
        #[cfg(feature = "svg")]
        let decoder = decoder.svg_font_size(self.svg_font_size);
        #[cfg(feature = "svg")]
        let decoder = decoder.svg_options(&self.svg.options()?);
        #[cfg(feature = "svg")]
        let decoder = self.svg.svg_time.map_or(decoder.clone(), |t| decoder.svg_time(t));
        Ok(decoder)
    }

    fn transform(&self, image: Image) -> Result<Image> {
        let filter = Filter::from(self.filter);
        Ok(match (self.resize, self.fit) {
            (Some(s), _) => image.resize_threads(s.width, s.height, filter, self.threads)?,
            (None, Some(s)) => image.resize_to_fit_threads(s.width, s.height, filter, self.threads)?,
            (None, None) => image,
        })
    }

    fn metadata_of_output(&self, metadata: Metadata) -> Metadata {
        if self.no_orient {
            metadata
        } else {
            metadata.after_transform()
        }
    }

    fn metadata_to_keep(&self, bytes: &[u8]) -> Result<Option<Metadata>> {
        if !self.keep_metadata {
            return Ok(None);
        }
        let metadata = imagia::metadata(bytes).map_err(CliError::Decode)?;
        Ok(Some(self.metadata_of_output(metadata)))
    }

    /// Every frame, or the one of `--frame` without keeping those before it.
    fn decode_frames(&self, bytes: &[u8]) -> Result<Vec<Frame>> {
        let decoder = self.decoder(bytes)?;
        #[cfg(feature = "svg")]
        if let Some(fps) = self.svg.svg_fps {
            let frames = decoder
                .svg_frames(fps, self.svg.svg_seconds)
                .map_err(CliError::DecodeFrames)?;
            return self.choose_frames(frames.into_iter().map(Ok));
        }
        self.choose_frames(decoder.frame_iter().map_err(CliError::DecodeFrames)?)
    }

    fn choose_frames(&self, frames: impl Iterator<Item = imagia::Result<Frame>>) -> Result<Vec<Frame>> {
        let Some(index) = self.frame else {
            return frames.collect::<imagia::Result<_>>().map_err(CliError::DecodeFrames);
        };
        let mut count = 0;
        for frame in frames {
            let frame = frame.map_err(CliError::DecodeFrames)?;
            if count == index {
                return Ok(vec![frame]);
            }
            count += 1;
        }
        Err(CliError::FrameOutOfRange { index, count })
    }

    fn keeps_float(&self) -> bool {
        self.resize.is_none() && self.fit.is_none() && self.frame.is_none() && !self.all_frames && self.scale.is_none()
    }
}

fn float_encoder(encoder: Encoder) -> Option<EncodeFloat> {
    match encoder {
        Encoder::Exr => Some(EncodeFloat::Exr { half: false }),
        Encoder::Hdr => Some(EncodeFloat::Hdr),
        Encoder::Pfm => Some(EncodeFloat::Pfm),
        _ => None,
    }
}

/// The picture of a file whose samples a 16-bit image would clamp or round, with the time its decoding took.
fn float_input(args: &ConvertArgs, bytes: &[u8]) -> Result<Option<(FloatImage, String)>> {
    let always_float = match Format::detect(bytes) {
        Some(Format::Exr | Format::Hdr) => true,
        Some(Format::Pnm) => bytes.starts_with(b"PF") || bytes.starts_with(b"Pf"),
        Some(Format::Tiff | Format::Dds | Format::Psd | Format::Jxl) => false,
        _ => return Ok(None),
    };
    let start = Instant::now();
    match args.decoder(bytes)?.run_float() {
        Ok(image) if always_float || !fits_16_bits(&image) => Ok(Some((image, ms(start)))),
        Err(e) if always_float => Err(CliError::Decode(e)),
        _ => Ok(None),
    }
}

fn fits_16_bits(image: &FloatImage) -> bool {
    const TOLERANCE: f32 = 0.02;
    let max = f32::from(u16::MAX);
    image
        .data()
        .iter()
        .all(|v| (0.0..=1.0).contains(v) && (v * max - (v * max).round()).abs() < TOLERANCE)
}

fn has_frames(format: Format) -> bool {
    matches!(
        format,
        Format::Gif | Format::Png | Format::Webp | Format::Jxl | Format::Avif | Format::Tiff | Format::Ico
    )
}

/// Whether `encoder` stores inks for this picture (the decoded size of such a file says RGB).
fn writes_cmyk(encoder: Encoder, image: &Image) -> bool {
    encoder == Encoder::JpegYcck || (encoder.format() == Format::Jpeg && image.color() == ColorType::Cmyk)
}

/// Whether a profile describes the channels of an encoded file; one that cannot be read is not judged.
fn profile_fits(icc: &[u8], encoded: &[u8], cmyk: bool) -> bool {
    let gray = imagia::info(encoded).is_ok_and(|i| i.channels < ColorType::Rgb.channels());
    match ColourSpace::from_icc(icc) {
        Ok(ColourSpace::Cmyk) => cmyk,
        Ok(ColourSpace::Gray) => gray && !cmyk,
        Ok(_) => !gray && !cmyk,
        Err(_) => true,
    }
}

fn with_metadata(encoded: Vec<u8>, metadata: Option<&Metadata>, cmyk: bool) -> Result<Vec<u8>> {
    let Some(metadata) = metadata else { return Ok(encoded) };
    let mut metadata = metadata.clone();
    if metadata.icc.take_if(|icc| !profile_fits(icc, &encoded, cmyk)).is_some() {
        eprintln!("ICC profile dropped: it does not describe the colours of the output");
    }
    if Format::detect(&encoded) == Some(Format::Exr) && metadata.icc.take().is_some() {
        eprintln!("ICC profile dropped: OpenEXR files cannot hold one");
    }
    if metadata.exif.is_none() && metadata.icc.is_none() && metadata.xmp.is_none() && metadata.iptc.is_none() {
        return Ok(encoded);
    }
    imagia::embed_metadata(&encoded, &metadata).map_err(CliError::EmbedMetadata)
}

/// Plain CMYK JPEG has no subsampling, so the default one would turn the inks into RGB.
fn keep_inks(how: Encode, image: &Image, args: &EncodeArgs) -> Encode {
    match how {
        Encode::Jpeg { quality, .. } if image.color() == ColorType::Cmyk && args.subsampling.is_none() => {
            Encode::Jpeg {
                quality,
                subsampling: Subsampling::S444,
            }
        }
        other => other,
    }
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

    if let Some(float_how) = float_encoder(encoder)
        && args.keeps_float()
        && let Some((image, decoded)) = float_input(args, &bytes)?
    {
        let start = Instant::now();
        let out = image
            .encode_threaded(float_how, args.threads)
            .map_err(CliError::Encode)?;
        let out = with_metadata(out, args.metadata_to_keep(&bytes)?.as_ref(), false)?;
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
        let (image, metadata) = args.decoder(&bytes)?.run_with_metadata().map_err(CliError::Decode)?;
        (image, Some(args.metadata_of_output(metadata)))
    } else {
        (args.decoder(&bytes)?.run().map_err(CliError::Decode)?, None)
    };
    let decoded = ms(start);
    let source = describe(&image);
    let image = args.transform(image)?;
    let how = keep_inks(how, &image, &args.encode);

    let start = Instant::now();
    let fitted = fit_and_encode(&image, encoder, how, args.threads).map_err(|source| CliError::EncodeAs {
        encoder: encoder.name(),
        source,
    })?;
    let out = with_metadata(fitted.bytes, metadata.as_ref(), writes_cmyk(encoder, &fitted.image))?;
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

fn in_8_bits(frames: &[Frame]) -> Vec<Frame> {
    frames
        .iter()
        .map(|f| Frame {
            image: to_8bit(&f.image),
            delay_ms: f.delay_ms,
        })
        .collect()
}

fn convert_frames(args: &ConvertArgs, bytes: &[u8], encoder: Encoder, how: Encode) -> Result<()> {
    let frames = args
        .decode_frames(bytes)?
        .into_iter()
        .map(|f| {
            Ok(Frame {
                image: args.transform(f.image)?,
                delay_ms: f.delay_ms,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let metadata = args.metadata_to_keep(bytes)?;
    if let [frame] = frames.as_slice() {
        let how = keep_inks(how, &frame.image, &args.encode);
        let fitted = fit_and_encode(&frame.image, encoder, how, args.threads)?;
        let out = with_metadata(fitted.bytes, metadata.as_ref(), writes_cmyk(encoder, &fitted.image))?;
        write(&args.output, &out)?;
        eprintln!("1 frame -> {} {} bytes", encoder.name(), out.len());
    } else if has_frames(how.format()) {
        let loops = imagia::animation_loops(bytes).unwrap_or(LOOP_FOREVER);
        let out = match encode_frames(&frames, how, loops) {
            Err(_) if frames.iter().any(|f| f.image.bits() > 8) => encode_frames(&in_8_bits(&frames), how, loops),
            encoded => encoded,
        };
        let out = out.map_err(CliError::EncodeFrames)?;
        let out = with_metadata(out, metadata.as_ref(), false)?;
        write(&args.output, &out)?;
        eprintln!("{} frames -> {} {} bytes", frames.len(), encoder.name(), out.len());
    } else {
        for (i, frame) in frames.iter().enumerate() {
            let fitted = fit_and_encode(&frame.image, encoder, how, args.threads)?;
            let out = with_metadata(fitted.bytes, metadata.as_ref(), writes_cmyk(encoder, &fitted.image))?;
            write(&numbered(&args.output, i), &out)?;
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
