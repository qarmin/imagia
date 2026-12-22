//! What the standard prelude gives and `no_std` builds lack: every module that allocates does `use crate::prelude::*;`.
//! With the `std` feature the names are the standard ones again, so nothing changes there.

pub(crate) use alloc::{
    borrow::ToOwned,
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

#[cfg(not(feature = "std"))]
pub(crate) use crate::fmath::FloatMath;
