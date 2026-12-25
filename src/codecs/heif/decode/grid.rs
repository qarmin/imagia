//! Assembles the picture of a `grid` item from its tiles, which arrive in any order.

use alloc::collections::BTreeMap;

use super::{CodecBackend, Decoder, Planes, fill_rect};
use crate::{
    codecs::heif::{
        container::{GridInfo, Item},
        error::{Error, Result},
        image::YuvImage,
    },
    prelude::*,
};

impl<B: CodecBackend> Decoder<'_, B> {
    /// Returns the grid canvas, the composed alpha canvas when every tile carries its own alpha item, and the number of
    /// leading rows without damage.
    pub(super) fn decode_grid(&self, item: &Item, depth: u8) -> Result<(YuvImage, Option<YuvImage>, u32)> {
        let grid = GridInfo::parse(&self.container.item_data(item)?)?;
        self.check_size(grid.width, grid.height)?;
        let count = grid.rows as usize * grid.columns as usize;
        if count > self.limits.max_grid_tiles {
            return Err(Error::LimitExceeded("grid tiles"));
        }
        let tiles: Vec<u32> = self.container.references_from(item.id, *b"dimg").collect();
        if tiles.len() != count {
            return Err(Error::Invalid("grid tile count differs from rows * columns"));
        }
        let mut canvas: Option<Canvas> = None;
        // The first decodable tile of the raster order sets the cell size, the sample format and the colour, so tiles
        // that overtake it wait; the picture must not depend on which thread finishes first.
        let mut waiting: BTreeMap<usize, Option<Planes>> = BTreeMap::new();
        let mut lead = 0;
        self.for_each_tile(&tiles, depth + 1, |n, tile| {
            if let Some(canvas) = canvas.as_mut() {
                canvas.place(n, tile);
                return Ok(());
            }
            waiting.insert(n, tile);
            while matches!(waiting.get(&lead), Some(None)) {
                lead += 1;
            }
            if let Some(Some(first)) = waiting.get(&lead) {
                let canvas = canvas.insert(Canvas::new(&grid, first)?);
                for (n, tile) in core::mem::take(&mut waiting) {
                    canvas.place(n, tile);
                }
            }
            Ok(())
        })?;
        canvas
            .ok_or(Error::Invalid("no decodable grid tile"))?
            .finish(self.limits.partial)
    }
}

struct Canvas {
    columns: usize,
    rows: usize,
    /// Luma size of the first tile, which every tile has to fill.
    cell: (usize, usize),
    image: YuvImage,
    /// `None` as soon as one tile has no alpha plane that fits.
    alpha: Option<YuvImage>,
    /// Cells without a tile, and why when the tile was decoded.
    empty: Vec<(usize, Option<Error>)>,
    valid_rows: u32,
}

impl Canvas {
    fn new(grid: &GridInfo, first: &Planes) -> Result<Self> {
        let empty_like = |tile: &YuvImage| {
            let mut canvas = YuvImage::new(grid.width, grid.height, tile.bit_depth, tile.chroma)?;
            canvas.color = tile.color;
            Ok::<_, Error>(canvas)
        };
        Ok(Self {
            columns: grid.columns as usize,
            rows: grid.rows as usize,
            cell: (first.yuv.width as usize, first.yuv.height as usize),
            image: empty_like(&first.yuv)?,
            alpha: first.alpha.as_ref().map(empty_like).transpose()?,
            empty: Vec::new(),
            valid_rows: grid.height,
        })
    }

    fn origin(&self, n: usize) -> (usize, usize) {
        (n % self.columns * self.cell.0, n / self.columns * self.cell.1)
    }

    /// Whether `tile` fills the part of cell `n` inside the picture; MIAF wants equal tiles, but a smaller one at the
    /// right or bottom edge loses nothing.
    fn fills_cell(&self, n: usize, tile: &YuvImage) -> bool {
        let (x0, y0) = self.origin(n);
        let width = (self.image.width as usize).saturating_sub(x0).min(self.cell.0);
        let height = (self.image.height as usize).saturating_sub(y0).min(self.cell.1);
        tile.width as usize >= width && tile.height as usize >= height
    }

    fn place(&mut self, n: usize, tile: Option<Planes>) {
        let Some(tile) = tile else {
            self.empty.push((n, None));
            return;
        };
        if (tile.yuv.bit_depth, tile.yuv.chroma) != (self.image.bit_depth, self.image.chroma) {
            let reason = Error::Unsupported("grid tiles with different formats");
            self.empty.push((n, Some(reason)));
            return;
        }
        if !self.fills_cell(n, &tile.yuv) {
            let reason = Error::Invalid("grid tile smaller than its cell");
            self.empty.push((n, Some(reason)));
            return;
        }
        let origin = self.origin(n);
        if tile.valid_rows < tile.yuv.height {
            self.valid_rows = self.valid_rows.min(origin.1 as u32 + tile.valid_rows);
        }
        blit(&mut self.image, &tile.yuv, origin, self.cell);
        let fitting = |canvas: &YuvImage| {
            tile.alpha.as_ref().filter(|alpha| {
                (alpha.bit_depth, alpha.chroma) == (canvas.bit_depth, canvas.chroma) && self.fills_cell(n, alpha)
            })
        };
        let alpha = self.alpha.as_ref().and_then(fitting);
        if let (Some(canvas), Some(alpha)) = (self.alpha.as_mut(), alpha) {
            blit(canvas, alpha, origin, self.cell);
        } else {
            self.alpha = None;
        }
    }

    fn finish(mut self, partial: bool) -> Result<(YuvImage, Option<YuvImage>, u32)> {
        self.empty.sort_by_key(|(n, _)| *n);
        let (width, height) = (self.image.width as usize, self.image.height as usize);
        let covered = (
            (self.columns * self.cell.0).min(width),
            (self.rows * self.cell.1).min(height),
        );
        if !partial {
            if let Some(reason) = self.empty.iter_mut().find_map(|(_, reason)| reason.take()) {
                return Err(reason);
            }
            if covered != (width, height) {
                return Err(Error::Invalid("grid tiles do not cover the picture"));
            }
        }
        for n in core::mem::take(&mut self.empty).into_iter().map(|(n, _)| n) {
            self.fill_lost(self.origin(n), self.cell);
        }
        if covered.0 < width {
            self.fill_lost((covered.0, 0), (width - covered.0, height));
        }
        if covered.1 < height {
            self.fill_lost((0, covered.1), (width, height - covered.1));
        }
        Ok((self.image, self.alpha, self.valid_rows))
    }

    /// Mid gray and opaque, over luma samples.
    fn fill_lost(&mut self, (x0, y0): (usize, usize), size: (usize, usize)) {
        self.valid_rows = self.valid_rows.min(y0 as u32);
        let mid = 1u16 << (self.image.bit_depth - 1);
        for plane in 0..3 {
            fill_rect(&mut self.image, plane, x0, y0, size, mid);
        }
        if let Some(alpha) = self.alpha.as_mut() {
            let opaque = (1 << alpha.bit_depth) - 1;
            fill_rect(alpha, 0, x0, y0, size, opaque);
        }
    }
}

/// Copies the first `size` luma samples of `tile` into `dst` at luma position (x0, y0), clipping at the destination
/// edges.
fn blit(dst: &mut YuvImage, tile: &YuvImage, (x0, y0): (usize, usize), size: (usize, usize)) {
    let (sx, sy) = dst.chroma.shifts();
    for p in 0..3 {
        let (dw, dh) = dst.plane_dims(p);
        let (tw, th) = tile.plane_dims(p);
        let (px, py, w, h) = if p == 0 {
            (x0, y0, size.0, size.1)
        } else {
            (x0 >> sx, y0 >> sy, size.0.div_ceil(1 << sx), size.1.div_ceil(1 << sy))
        };
        let (Some(dplane), Some(tplane)) = (dst.planes.get_mut(p), tile.planes.get(p)) else {
            continue;
        };
        let n = tw.min(w).min(dw.saturating_sub(px));
        for row in 0..th.min(h).min(dh.saturating_sub(py)) {
            if let (Some(d), Some(s)) = (
                dplane.get_mut((py + row) * dw + px..(py + row) * dw + px + n),
                tplane.get(row * tw..row * tw + n),
            ) {
                d.copy_from_slice(s);
            }
        }
    }
}
