use std::path::PathBuf;

use clap::{Args, ValueEnum};
use imagia::{Decode, Image};

use crate::{
    convert::{FilterArg, Size, parse_size},
    encoder::EncodeArgs,
    error::{CliError, Result},
    fit::fit_and_encode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    x: u32,
    y: u32,
    size: Size,
}

fn parse_crop(s: &str) -> Result<CropRect, String> {
    let (size, offset) = s.split_once('+').ok_or("expected WIDTHxHEIGHT+X+Y")?;
    let (x, y) = offset.split_once('+').ok_or("expected WIDTHxHEIGHT+X+Y")?;
    Ok(CropRect {
        x: x.parse().map_err(|e| format!("{e}"))?,
        y: y.parse().map_err(|e| format!("{e}"))?,
        size: parse_size(size)?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    black: f32,
    white: f32,
    gamma: f32,
}

fn parse_levels(s: &str) -> Result<Levels, String> {
    let parts = s
        .split(',')
        .map(|p| p.parse::<f32>().map_err(|e| format!("{e}")))
        .collect::<Result<Vec<_>, _>>()?;
    match parts[..] {
        [black, white, gamma] => Ok(Levels { black, white, gamma }),
        _ => Err("expected BLACK,WHITE,GAMMA".to_owned()),
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FlipArg {
    Horizontal,
    Vertical,
}

/// Operations run in the order of the fields: crop, rotate, flip, gray, levels, blur, resize.
#[derive(Debug, Clone, Args)]
pub struct ProcessArgs {
    pub input: PathBuf,
    pub output: PathBuf,
    #[command(flatten)]
    pub encode: EncodeArgs,
    /// Cut out WIDTHxHEIGHT+X+Y
    #[arg(long, value_parser = parse_crop)]
    pub crop: Option<CropRect>,
    /// Rotate clockwise by this angle (multiples of 90 are lossless, others fill the corners with black)
    #[arg(long, allow_negative_numbers = true)]
    pub rotate: Option<f32>,
    /// Mirror the picture
    #[arg(long, value_enum)]
    pub flip: Option<FlipArg>,
    /// Convert to 8-bit gray
    #[arg(long)]
    pub gray: bool,
    /// Levels BLACK,WHITE,GAMMA (black and white as fractions 0-1, gamma above 1 brightens)
    #[arg(long, value_parser = parse_levels)]
    pub levels: Option<Levels>,
    /// Gaussian blur with this sigma
    #[arg(long)]
    pub blur: Option<f32>,
    /// Resize to exactly WIDTHxHEIGHT
    #[arg(long, value_parser = parse_size)]
    pub resize: Option<Size>,
    /// Filter of --resize
    #[arg(long, value_enum, default_value = "lanczos3")]
    pub filter: FilterArg,
    /// Do not apply the EXIF orientation
    #[arg(long)]
    pub no_orient: bool,
    /// Threads (0 = library default)
    #[arg(long, default_value_t = 0)]
    pub threads: usize,
}

const RIGHT_ANGLE: f32 = 90.0;
const FULL_TURN: f32 = 360.0;

fn rotate(image: &Image, degrees: f32) -> imagia::Result<Image> {
    let normalized = degrees.rem_euclid(FULL_TURN);
    let fill = vec![0; image.color().channels()];
    if normalized == 0.0 {
        Ok(image.clone())
    } else if normalized == RIGHT_ANGLE {
        Ok(image.rotate90())
    } else if normalized == 2.0 * RIGHT_ANGLE {
        Ok(image.rotate180())
    } else if normalized == 3.0 * RIGHT_ANGLE {
        Ok(image.rotate270())
    } else {
        image.rotate_expand(degrees, &fill)
    }
}

impl ProcessArgs {
    fn apply(&self, mut image: Image) -> imagia::Result<Image> {
        if let Some(c) = self.crop {
            image = image.crop(c.x, c.y, c.size.width, c.size.height)?;
        }
        if let Some(degrees) = self.rotate {
            image = rotate(&image, degrees)?;
        }
        image = match self.flip {
            Some(FlipArg::Horizontal) => image.flip_horizontal(),
            Some(FlipArg::Vertical) => image.flip_vertical(),
            None => image,
        };
        if self.gray {
            image = image.to_gray8();
        }
        if let Some(l) = self.levels {
            image = image.levels(l.black, l.white, l.gamma)?;
        }
        if let Some(sigma) = self.blur {
            image = image.gaussian_blur_threads(sigma, self.threads)?;
        }
        if let Some(s) = self.resize {
            image = image.resize_threads(s.width, s.height, self.filter.into(), self.threads)?;
        }
        Ok(image)
    }
}

pub fn run(args: &ProcessArgs) -> Result<()> {
    let bytes = std::fs::read(&args.input).map_err(|source| CliError::Read {
        path: args.input.clone(),
        source,
    })?;
    let (encoder, how) = args.encode.resolve(&args.output)?;
    let image = Decode::new(&bytes)
        .threads(args.threads)
        .orient(!args.no_orient)
        .run()
        .map_err(CliError::Decode)?;
    let image = args.apply(image)?;
    let fitted = fit_and_encode(&image, encoder, how, args.threads).map_err(|source| CliError::EncodeAs {
        encoder: encoder.name(),
        source,
    })?;
    std::fs::write(&args.output, &fitted.bytes).map_err(|source| CliError::Write {
        path: args.output.clone(),
        source,
    })?;
    eprintln!(
        "{}x{} -> {} {} bytes",
        fitted.image.width(),
        fitted.image.height(),
        encoder.name(),
        fitted.bytes.len()
    );
    Ok(())
}
