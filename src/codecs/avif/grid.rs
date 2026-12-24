//! AVIF files whose picture is a `grid` of separately coded cells.

use super::{
    enc::{Options, encode_streams, invalid, write_file},
    mux::Picture,
    planes::{Plane, coded_planes},
};
use crate::{AvifAlpha, ColorType, Encode, Image, Result, Subsampling, threading};

/// Rows and columns are stored in one byte each, as the number minus one.
const MAX_GRID_SIDE: usize = 256;
/// ISO/IEC 23000-22 (MIAF), 7.3.11.4.2.
const MIN_CELL_SIDE: u32 = 64;

/// Encodes `cells` (row by row, `columns` in each row, all of one size) as one AVIF picture of the cells side by side: a contact sheet, or a picture cut into pieces that are encoded in parallel. Every cell is an AV1 still of its own, so a cell with other contents changes only its own bytes.
///
/// `how` is `Encode::Avif` or `Encode::AvifWith`, `threads` the bound for the whole call (0: the number of CPUs). Cells need at least 64x64 pixels, and an even width and height where the chroma is subsampled. Gray cells stay monochrome only when all of them are gray; one transparent cell gives the whole picture an alpha channel. Needs the `avif-encode` feature.
pub fn encode_avif_grid(cells: &[Image], columns: u32, how: Encode, threads: usize) -> Result<Vec<u8>> {
    let options =
        Options::new(how, threads).ok_or_else(|| invalid("an AVIF grid takes Encode::Avif or Encode::AvifWith"))?;
    options.check()?;
    check_layout(cells, columns as usize, options.subsampling)?;
    let (width, height) = (cells[0].width(), cells[0].height());

    let gray = cells
        .iter()
        .all(|cell| matches!(cell.color(), ColorType::Gray | ColorType::GrayAlpha));
    let see_through = cells.iter().any(has_transparency);
    let (outer, inner) = threading::split_budget(threading::resolve(threads), cells.len());
    let cell_options = Options {
        threads: inner,
        ..options
    };
    let streams = threading::map_parallel(cells, outer, |cell| {
        let converted;
        let cell = match cell.color() {
            ColorType::Rgb | ColorType::Rgba => cell,
            ColorType::Gray | ColorType::GrayAlpha if gray => cell,
            ColorType::GrayAlpha => {
                converted = cell.to_color(ColorType::Rgba);
                &converted
            }
            ColorType::Gray | ColorType::Cmyk => {
                converted = cell.to_color(ColorType::Rgb);
                &converted
            }
        };
        let mut planes = coded_planes(cell, options.bits, options.subsampling, options.alpha);
        if see_through && planes.alpha.is_none() {
            planes.alpha = Some(Plane {
                width: width as usize,
                samples: vec![(1 << options.bits) - 1; width as usize * height as usize],
            });
        }
        encode_streams((width as usize, height as usize), planes, &cell_options)
    });

    let (mut color, mut alpha) = (Vec::with_capacity(cells.len()), Vec::new());
    for stream in streams {
        let (cell_color, cell_alpha) = stream?;
        color.push(cell_color);
        alpha.extend(cell_alpha);
    }
    write_file(&Picture {
        cell: (width, height),
        color: &color,
        alpha: &alpha,
        columns,
        bits: options.bits,
        color_channels: if gray { 1 } else { 3 },
        premultiplied: options.alpha == AvifAlpha::Premultiplied,
    })
}

fn check_layout(cells: &[Image], columns: usize, subsampling: Subsampling) -> Result<()> {
    let Some(first) = cells.first() else {
        return Err(invalid("an AVIF grid needs cells"));
    };
    let (width, height) = (first.width(), first.height());
    if columns == 0 || !cells.len().is_multiple_of(columns) {
        return Err(invalid(format!("{} cells do not fill rows of {columns}", cells.len())));
    }
    let rows = cells.len() / columns;
    if columns > MAX_GRID_SIDE || rows > MAX_GRID_SIDE {
        return Err(invalid(format!(
            "an AVIF grid has at most {MAX_GRID_SIDE} rows and columns"
        )));
    }
    if cells
        .iter()
        .any(|cell| (cell.width(), cell.height()) != (width, height))
    {
        return Err(invalid("the cells of an AVIF grid have one size"));
    }
    if width.checked_mul(columns as u32).is_none() || height.checked_mul(rows as u32).is_none() {
        return Err(invalid("the AVIF grid is too large"));
    }
    if cells.len() == 1 {
        return Ok(());
    }
    if width < MIN_CELL_SIDE || height < MIN_CELL_SIDE {
        return Err(invalid(format!(
            "cells of an AVIF grid need at least {MIN_CELL_SIDE}x{MIN_CELL_SIDE} pixels"
        )));
    }
    let even = match subsampling {
        Subsampling::S444 => true,
        Subsampling::S422 => width.is_multiple_of(2),
        Subsampling::S420 => width.is_multiple_of(2) && height.is_multiple_of(2),
    };
    if !even {
        return Err(invalid("cells with subsampled chroma need an even size"));
    }
    Ok(())
}

fn has_transparency(image: &Image) -> bool {
    match image.color() {
        ColorType::GrayAlpha | ColorType::Rgba => image
            .planes()
            .pop()
            .is_some_and(|alpha| alpha.iter().any(|&a| a != image.max_value())),
        ColorType::Gray | ColorType::Rgb | ColorType::Cmyk => false,
    }
}
