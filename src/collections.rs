//! Hash maps and sets: the standard ones with `std`, `hashbrown`'s (same API, same default hasher quality) without.

#[cfg(feature = "std")]
#[allow(unused_imports, reason = "only some feature sets use a set")]
pub(crate) use std::collections::{HashMap, HashSet};

#[cfg(not(feature = "std"))]
#[allow(unused_imports, reason = "only some feature sets use a set")]
pub(crate) use hashbrown::{HashMap, HashSet};
