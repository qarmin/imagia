//! Raster pictures inside a document (`image`, `feImage`, bitmap glyphs), decoded within one budget.

use alloc::sync::Arc;
use std::collections::HashMap;

use roxmltree::NodeId;

use super::raster::Pixmap;
use crate::{Error, Limits, Result};

const RGBA_BYTES: u64 = 4;

/// The memory that the pictures of one document may take together.
pub(super) struct Budget {
    limit: u64,
    left: u64,
    exhausted: bool,
}

impl Budget {
    pub fn new(limit: u64) -> Self {
        Self {
            limit,
            left: limit,
            exhausted: false,
        }
    }

    /// Takes `bytes` from what is left; `false` when that is not enough.
    pub fn charge(&mut self, bytes: u64) -> bool {
        match self.left.checked_sub(bytes) {
            Some(left) => self.left = left,
            None => self.exhausted = true,
        }
        !self.exhausted
    }

    /// A picture in any raster format of the crate as a premultiplied pixmap.
    pub fn decode(&mut self, bytes: &[u8]) -> Option<Pixmap> {
        if self.exhausted {
            return None;
        }
        let limits = Limits {
            max_pixels: self.left / RGBA_BYTES,
            max_bytes: self.left,
            ..Limits::none()
        };
        let image = match crate::Decode::new(bytes).limits(limits).run() {
            Ok(image) => image,
            Err(Error::LimitExceeded { .. }) => {
                self.exhausted = true;
                return None;
            }
            Err(_) => return None,
        };
        if !self.charge(u64::from(image.width()) * u64::from(image.height()) * RGBA_BYTES) {
            return None;
        }
        let mut pixmap = Pixmap::new(image.width(), image.height())?;
        let rgba = image.into_rgba8();
        for (dst, src) in pixmap
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0)
        {
            let a = u16::from(src[3]);
            let scale = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
            dst.copy_from_slice(&[scale(src[0]), scale(src[1]), scale(src[2]), src[3]]);
        }
        Some(pixmap)
    }

    /// An error once a picture was left out for lack of budget.
    pub fn check(&self) -> Result<()> {
        if self.exhausted {
            return Err(Error::LimitExceeded {
                what: "bytes of the pictures in an svg document",
                value: self.limit.saturating_add(1),
                limit: self.limit,
            });
        }
        Ok(())
    }
}

/// The pictures of the `image` and `feImage` elements: one drawn by several `use` elements is decoded once.
pub(super) struct Pictures {
    pub budget: Budget,
    decoded: HashMap<NodeId, Option<Arc<Pixmap>>>,
}

impl Pictures {
    pub fn new(limit: u64) -> Self {
        Self {
            budget: Budget::new(limit),
            decoded: HashMap::new(),
        }
    }

    pub fn known(&self, element: NodeId) -> Option<Option<Arc<Pixmap>>> {
        self.decoded.get(&element).cloned()
    }

    pub fn decode(&mut self, element: NodeId, bytes: &[u8]) -> Option<Arc<Pixmap>> {
        let pixmap = self.budget.decode(bytes).map(Arc::new);
        self.decoded.insert(element, pixmap.clone());
        pixmap
    }
}
