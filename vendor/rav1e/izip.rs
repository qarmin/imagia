//! `izip!` of itertools for two and three iterables.

macro_rules! izip {
  ($a:expr, $b:expr $(,)?) => {
    ::core::iter::IntoIterator::into_iter($a).zip($b)
  };
  ($a:expr, $b:expr, $c:expr $(,)?) => {
    ::core::iter::IntoIterator::into_iter($a).zip($b).zip($c).map(|((a, b), c)| (a, b, c))
  };
}

pub(crate) use izip;
