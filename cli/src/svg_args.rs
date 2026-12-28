//! The SVG options of the `convert` command that are not about fonts, dpi or size.

use std::path::PathBuf;

use clap::Args;
use imagia::SvgOptions;

use crate::error::{CliError, Result};

const RGB_DIGITS: usize = 6;
const RGBA_DIGITS: usize = 8;
const DEFAULT_SVG_SECONDS: f64 = 10.0;

#[derive(Args, Debug, Clone)]
pub struct SvgArgs {
    /// SVG language for `systemLanguage` (repeatable, default en)
    #[arg(long, value_name = "LANG")]
    pub svg_lang: Vec<String>,
    /// SVG: draw shapes and text without anti-aliasing
    #[arg(long)]
    pub svg_aliased: bool,
    /// SVG: scale bitmap images with the nearest neighbour
    #[arg(long)]
    pub svg_pixelated: bool,
    /// SVG: CSS file applied after the styles of the document
    #[arg(long, value_name = "FILE")]
    pub svg_stylesheet: Option<PathBuf>,
    /// SVG: value of `currentColor` as RRGGBB
    #[arg(long, value_name = "RRGGBB")]
    pub svg_current_color: Option<String>,
    /// SVG: background colour as RRGGBB or RRGGBBAA (default transparent)
    #[arg(long, value_name = "RRGGBB[AA]")]
    pub svg_background: Option<String>,
    /// SVG: size in pixels of a document without size and content, as WxH
    #[arg(long, value_name = "WxH")]
    pub svg_default_size: Option<String>,
    /// SVG: moment in seconds at which SMIL animations are drawn (default: not animated)
    #[arg(long, value_name = "SECONDS")]
    pub svg_time: Option<f64>,
    /// SVG: frames per second when an animated SVG is written as several frames (--all-frames)
    #[arg(long, value_name = "FPS")]
    pub svg_fps: Option<f64>,
    /// SVG: longest animation to render as frames, in seconds
    #[arg(long, value_name = "SECONDS", default_value_t = DEFAULT_SVG_SECONDS)]
    pub svg_seconds: f64,
    /// SVG: most elements of the document
    #[arg(long, value_name = "N")]
    pub svg_max_elements: Option<usize>,
}

fn hex(text: &str, digits: &[usize]) -> Result<Vec<u8>> {
    let bad = || CliError::Imagia(imagia::Error::InvalidArgument(format!("not a hex colour: {text}")));
    let text = text.trim_start_matches('#');
    if !digits.contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or_else(bad)
        })
        .collect()
}

impl SvgArgs {
    pub fn options(&self) -> Result<SvgOptions> {
        let mut options = SvgOptions {
            languages: self.svg_lang.clone(),
            aliased_shapes: self.svg_aliased,
            aliased_text: self.svg_aliased,
            pixelated_images: self.svg_pixelated,
            max_elements: self.svg_max_elements,
            ..SvgOptions::default()
        };
        if let Some(path) = &self.svg_stylesheet {
            options.stylesheet = Some(std::fs::read_to_string(path).map_err(|source| CliError::Read {
                path: path.clone(),
                source,
            })?);
        }
        if let Some(color) = &self.svg_current_color {
            let rgb = hex(color, &[RGB_DIGITS])?;
            options.current_color = Some([rgb[0], rgb[1], rgb[2]]);
        }
        if let Some(color) = &self.svg_background {
            let mut rgba = hex(color, &[RGB_DIGITS, RGBA_DIGITS])?;
            rgba.resize(4, u8::MAX);
            options.background = Some([rgba[0], rgba[1], rgba[2], rgba[3]]);
        }
        if let Some(size) = &self.svg_default_size {
            let parsed = size
                .split_once('x')
                .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .ok_or_else(|| CliError::Imagia(imagia::Error::InvalidArgument(format!("not a size WxH: {size}"))))?;
            options.default_size = Some(parsed);
        }
        Ok(options)
    }
}

impl Default for SvgArgs {
    fn default() -> Self {
        Self {
            svg_lang: Vec::new(),
            svg_aliased: false,
            svg_pixelated: false,
            svg_stylesheet: None,
            svg_current_color: None,
            svg_background: None,
            svg_default_size: None,
            svg_time: None,
            svg_fps: None,
            svg_seconds: DEFAULT_SVG_SECONDS,
            svg_max_elements: None,
        }
    }
}
