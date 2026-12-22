//! Unconverted YCbCr planes of a JPEG, see [`crate::Decode::run_yuv`].

use crate::{Subsampling, prelude::*};

/// One plane inside the buffer of a [`YuvLayout`]: `height` rows of `width` samples, tightly packed (stride equals width).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YuvPlane {
    pub offset: usize,
    pub width: u32,
    pub height: u32,
}

impl YuvPlane {
    /// Bytes of the plane in the buffer.
    pub fn range(&self) -> core::ops::Range<usize> {
        self.offset..self.offset + self.width as usize * self.height as usize
    }
}

/// Where the planes of a decoded picture lie in one buffer: Y, then Cb and Cr (just Y for grayscale), one after the
/// other with no gaps, so a 4:2:0 picture is laid out as I420.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YuvLayout {
    /// Size of the picture (and of the Y plane).
    pub width: u32,
    pub height: u32,
    /// Chroma sampling of the planes; `None` for grayscale.
    pub subsampling: Option<Subsampling>,
    pub planes: Vec<YuvPlane>,
}

impl YuvLayout {
    /// Bytes of all planes together.
    pub fn data_len(&self) -> usize {
        self.planes.last().map_or(0, |p| p.range().end)
    }

    /// The samples of plane `index` (0 Y, 1 Cb, 2 Cr) in `data`.
    pub fn plane<'a>(&self, index: usize, data: &'a [u8]) -> Option<&'a [u8]> {
        data.get(self.planes.get(index)?.range())
    }
}

/// YCbCr planes in the chroma sampling of the file, with the full range BT.601 matrix of JFIF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YuvImage {
    pub layout: YuvLayout,
    pub data: Vec<u8>,
}

impl YuvImage {
    /// The samples of plane `index` (0 Y, 1 Cb, 2 Cr).
    pub fn plane(&self, index: usize) -> Option<&[u8]> {
        self.layout.plane(index, &self.data)
    }
}
