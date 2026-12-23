//! One picture as images the renderer can draw: a texture has a largest size, so a larger picture is cut into tiles.

use std::sync::atomic::{AtomicU64, Ordering};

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
    /// `None` when `pixels` are not `width * height` RGBA pixels or there are none.
    pub fn new(assets: &SharedAssets, width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let whole = Rgba8Image {
            width,
            height,
            data: pixels,
        };
        if !whole.is_consistent() {
            return None;
        }
        let translucent = whole.data.as_chunks::<RGBA>().0.iter().any(|pixel| pixel[3] != u8::MAX);
        let store = |x, y, image: Rgba8Image| {
            let name = format!("picture-{}", NEXT_NAME.fetch_add(1, Ordering::Relaxed));
            let (width, height) = (image.width, image.height);
            Tile {
                source: assets.replace(&name, image),
                x,
                y,
                width,
                height,
            }
        };
        let parts = if width <= TILE_SIDE && height <= TILE_SIDE {
            vec![store(0, 0, whole)]
        } else {
            let mut parts = Vec::new();
            for y in (0..height).step_by(TILE_SIDE as usize) {
                for x in (0..width).step_by(TILE_SIDE as usize) {
                    parts.push(store(x, y, cut(&whole, x, y)));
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

fn cut(whole: &Rgba8Image, x: u32, y: u32) -> Rgba8Image {
    let (width, height) = ((whole.width - x).min(TILE_SIDE), (whole.height - y).min(TILE_SIDE));
    let (skip, take) = (x as usize * RGBA, width as usize * RGBA);
    let rows = whole.data.chunks_exact(whole.width as usize * RGBA);
    let rows = rows.skip(y as usize).take(height as usize);
    Rgba8Image {
        width,
        height,
        data: rows.flat_map(|row| row.iter().skip(skip).take(take)).copied().collect(),
    }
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
        let tiles = Tiles::new(&assets, width, height, pixels).unwrap();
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
    fn pixels_of_another_size_are_refused() {
        let assets = SharedAssets::new();
        assert!(Tiles::new(&assets, 0, 4, Vec::new()).is_none());
        assert!(Tiles::new(&assets, 2, 2, vec![0; 15]).is_none());
        assert!(Tiles::new(&assets, 1, 1, vec![0; 4]).unwrap().translucent);
    }
}
