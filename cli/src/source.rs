use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use imgalifier::ops::Filter;
use imgalifier::{Decode, Image};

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
                let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
                let image = Decode::new(&bytes)
                    .orient(true)
                    .run()
                    .with_context(|| format!("decoding {}", path.display()))?;
                let label = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                (label, image)
            }
            None => (
                "builtin".to_owned(),
                Decode::new(BUILTIN).run().context("decoding the builtin image")?,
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
        imgalifier::ColorType::Gray => "gray",
        imgalifier::ColorType::GrayAlpha => "graya",
        imgalifier::ColorType::Rgb => "rgb",
        imgalifier::ColorType::Rgba => "rgba",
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
