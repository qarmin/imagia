use crate::{Error, Result};

/// Bounds checked before a decoder allocates, from the dimensions in the header. `Limits::default()` is `Limits::none()`
/// unless the `safe-by-default` feature is on, then it is `Limits::safe()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_side: u32,
    pub max_pixels: u64,
    /// Decoded samples, in bytes.
    pub max_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        if cfg!(feature = "safe-by-default") { Self::safe() } else { Self::none() }
    }
}

impl Limits {
    /// 65535 per side, 2^28 pixels and 1 GiB of samples.
    pub const fn safe() -> Self {
        Self {
            max_side: 65_535,
            max_pixels: 1 << 28,
            max_bytes: 1 << 30,
        }
    }

    pub const fn none() -> Self {
        Self {
            max_side: u32::MAX,
            max_pixels: u64::MAX,
            max_bytes: u64::MAX,
        }
    }

    pub fn check(&self, width: u32, height: u32, channels: usize, bytes_per_sample: usize) -> Result<()> {
        let over = |what, value: u64, limit: u64| {
            if value > limit {
                Err(Error::LimitExceeded { what, value, limit })
            } else {
                Ok(())
            }
        };
        over("width", u64::from(width), u64::from(self.max_side))?;
        over("height", u64::from(height), u64::from(self.max_side))?;
        let pixels = u64::from(width) * u64::from(height);
        over("pixel count", pixels, self.max_pixels)?;
        over(
            "decoded bytes",
            pixels.saturating_mul((channels * bytes_per_sample) as u64),
            self.max_bytes,
        )
    }
}
