use core::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[expect(clippy::error_impl_error, reason = "conventional crate-level error name")]
pub enum Error {
    /// The data is not a valid container or bitstream.
    Invalid(&'static str),
    /// Valid input that uses a feature this decoder does not implement.
    Unsupported(&'static str),
    /// A configured resource limit was exceeded.
    LimitExceeded(&'static str),
}

pub type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(m) => write!(f, "invalid data: {m}"),
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::LimitExceeded(m) => write!(f, "limit exceeded: {m}"),
        }
    }
}

impl core::error::Error for Error {}

/// Resource limits applied while parsing and decoding untrusted input.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_items: usize,
    pub max_item_bytes: usize,
    pub max_pixels: u64,
    pub max_grid_tiles: usize,
    /// Worker threads for grid tiles and colour conversion; 0 uses the available parallelism, 1 disables threading.
    pub max_threads: usize,
    /// A grid tile that fails to decode is left mid gray (opaque) instead of failing the picture.
    pub partial: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_items: 4096,
            max_item_bytes: 512 << 20,
            max_pixels: 1 << 28,
            max_grid_tiles: 4096,
            max_threads: 0,
            partial: false,
        }
    }
}

/// Runs decoder code so that a panic in it (a bug triggered by hostile input) becomes an error; without `std` nothing can catch one.
pub(crate) fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    #[cfg(feature = "std")]
    {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(f)).unwrap_or(Err(Error::Invalid(PANICKED)))
    }
    #[cfg(not(feature = "std"))]
    {
        f()
    }
}

#[cfg(feature = "std")]
pub(crate) const PANICKED: &str = "decoder panicked on this input";
