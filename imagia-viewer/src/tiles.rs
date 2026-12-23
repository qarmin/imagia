//! One picture as images the renderer can draw: a texture has a largest size, so a larger picture is cut into tiles.

use std::sync::atomic::{AtomicU64, Ordering};

use imagia::{ColorType, Image};
use zelazo::assets::{Rgba8Image, SharedAssets};

/// Every GPU a desktop has takes textures of this side.
const TILE_SIDE: u32 = 4096;
const RGBA: usize = 4;

static NEXT_NAME: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub source: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The tiles leave the store of the renderer with the last owner of this.
#[derive(Debug)]
pub struct Tiles {
    assets: SharedAssets,
    pub width: u32,
    pub height: u32,
    /// Something behind the picture shows through.
    pub translucent: bool,
    pub parts: Vec<Tile>,
}

impl Tiles {
    /// `None` when the picture has no pixels.
    pub fn new(assets: &SharedAssets, image: Image) -> Option<Self> {
        let (width, height) = (image.width(), image.height());
        if width == 0 || height == 0 {
            return None;
        }
        let mut translucent = false;
        let mut store = |x, y, width, height, data: Vec<u8>| {
            translucent = translucent || data.as_chunks::<RGBA>().0.iter().any(|pixel| pixel[3] != u8::MAX);
            let name = format!("picture-{}", NEXT_NAME.fetch_add(1, Ordering::Relaxed));
            Tile {
                source: assets.replace(&name, Rgba8Image { width, height, data }),
                x,
                y,
                width,
                height,
            }
        };
        let parts = if width <= TILE_SIDE && height <= TILE_SIDE {
            vec![store(0, 0, width, height, image.into_rgba8())]
        } else {
            // Cut from the samples as they are: a large picture turned to RGBA first would be in memory once more.
            let is_cut_as_it_is = image.color() != ColorType::Cmyk && image.as_u8().is_some();
            let image = if is_cut_as_it_is {
                image
            } else {
                Image::from_u8(width, height, ColorType::Rgba, image.into_rgba8()).ok()?
            };
            let mut parts = Vec::new();
            for y in (0..height).step_by(TILE_SIDE as usize) {
                for x in (0..width).step_by(TILE_SIDE as usize) {
                    let (width, height) = ((width - x).min(TILE_SIDE), (height - y).min(TILE_SIDE));
                    parts.push(store(x, y, width, height, cut(&image, x, y, width, height)?));
                }
            }
            parts
        };
        Some(Self {
            assets: assets.clone(),
            width,
            height,
            translucent,
            parts,
        })
    }

    pub fn bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * RGBA as u64
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        for tile in &self.parts {
            self.assets.remove(&tile.source);
        }
    }
}

/// A part of an 8-bit picture as RGBA.
fn cut(image: &Image, x: u32, y: u32, width: u32, height: u32) -> Option<Vec<u8>> {
    let channels = image.color().channels();
    let rows = image.as_u8()?.chunks_exact(image.width() as usize * channels);
    let from = x as usize * channels;
    let to = from + width as usize * channels;
    let mut data = Vec::with_capacity(width as usize * height as usize * RGBA);
    for row in rows.skip(y as usize).take(height as usize) {
        let row = row.get(from..to)?;
        match image.color() {
            ColorType::Gray => data.extend(row.iter().flat_map(|&gray| [gray, gray, gray, u8::MAX])),
            ColorType::GrayAlpha => {
                data.extend(
                    row.as_chunks()
                        .0
                        .iter()
                        .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha]),
                );
            }
            ColorType::Rgb => data.extend(row.as_chunks().0.iter().flat_map(|&[r, g, b]| [r, g, b, u8::MAX])),
            ColorType::Rgba | ColorType::Cmyk => data.extend_from_slice(row),
        }
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_cut_without_losing_a_pixel_and_leaves_the_store_when_dropped() {
        let assets = SharedAssets::new();
        let (width, height) = (TILE_SIDE + 3, TILE_SIDE + 1);
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255])
            .collect();
        let image = Image::from_u8(width, height, ColorType::Rgba, pixels).unwrap();
        let tiles = Tiles::new(&assets, image).unwrap();
        let places: Vec<_> = tiles.parts.iter().map(|t| (t.x, t.y, t.width, t.height)).collect();
        assert_eq!(
            places,
            [
                (0, 0, TILE_SIDE, TILE_SIDE),
                (TILE_SIDE, 0, 3, TILE_SIDE),
                (0, TILE_SIDE, TILE_SIDE, 1),
                (TILE_SIDE, TILE_SIDE, 3, 1),
            ]
        );
        assert!(!tiles.translucent);
        assert_eq!(assets.names().len(), 4);
        drop(tiles);
        assert!(assets.names().is_empty());
    }

    #[test]
    fn a_part_has_the_colours_of_the_whole_in_every_layout() {
        const SIDE: u32 = 5;
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            let samples = (0..SIDE * SIDE * color.channels() as u32).map(|i| i as u8).collect();
            let image = Image::from_u8(SIDE, SIDE, color, samples).unwrap();
            let part = cut(&image, 1, 2, 3, 2).unwrap();
            let whole = image.into_rgba8();
            let row = |y: usize| &whole[(y * SIDE as usize + 1) * RGBA..][..3 * RGBA];
            assert_eq!(part, [row(2), row(3)].concat(), "{color:?}");
        }
    }
}
