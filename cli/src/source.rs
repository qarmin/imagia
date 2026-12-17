use std::path::{Path, PathBuf};

use imagia::{Decode, Image, ops::Filter};

use crate::error::{CliError, Result};

/// `corpuss/photo_01.jpg` shrunk to 2048 pixels on the longer side, used when no input file is given.
const BUILTIN: &[u8] = include_bytes!("../assets/bench_source.jpg");

pub struct Source {
    pub label: String,
    pub image: Image,
}

impl Source {
    pub fn load(path: Option<&Path>, longest_side: Option<u32>) -> Result<Self> {
        let (label, image) = match path {
            Some(path) => {
                let bytes = std::fs::read(path).map_err(|source| CliError::Read {
                    path: path.to_path_buf(),
                    source,
                })?;
                let image = Decode::new(&bytes)
                    .orient(true)
                    .run()
                    .map_err(|source| CliError::DecodeFile {
                        path: path.to_path_buf(),
                        source,
                    })?;
                let label = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                (label, image)
            }
            None => (
                "builtin".to_owned(),
                Decode::new(BUILTIN).run().map_err(CliError::DecodeBuiltin)?,
            ),
        };
        let image = match longest_side {
            Some(side) if side > 0 && image.width().max(image.height()) > side => {
                image.resize_to_fit(side, side, Filter::Lanczos3)?
            }
            _ => image,
        };
        Ok(Self { label, image })
    }

    pub fn stem(&self) -> String {
        Path::new(&self.label)
            .file_stem()
            .map_or_else(|| self.label.clone(), |s| s.to_string_lossy().into_owned())
    }

    pub fn describe(&self) -> String {
        describe(&self.image)
    }
}

pub fn describe(image: &Image) -> String {
    format!("{}x{} {}", image.width(), image.height(), color_name(image))
}

pub fn color_name(image: &Image) -> String {
    let color = match image.color() {
        imagia::ColorType::Gray => "gray",
        imagia::ColorType::GrayAlpha => "graya",
        imagia::ColorType::Rgb => "rgb",
        imagia::ColorType::Rgba => "rgba",
        imagia::ColorType::Cmyk => "cmyk",
    };
    format!("{color}{}", image.bits())
}

pub fn output_path(dir: &Path, stem: &str, name: &str, extension: &str) -> PathBuf {
    dir.join(format!("{stem}.{name}.{extension}"))
}

/// FNV-1a over the bytes, enough to tell inputs and outputs of two runs apart.
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}
