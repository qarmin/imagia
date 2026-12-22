//! Locks and lazily built statics with one API on `std` and on `no_std` (where `spin` provides them). Locks do not
//! poison: a panic while one is held leaves the data as it was, which is what every caller here wants.

#[cfg(feature = "std")]
mod imp {
    use std::sync::PoisonError;
    #[allow(
        unused_imports,
        reason = "only some feature sets use a lazy static or a lazily built table"
    )]
    pub(crate) use std::sync::{LazyLock, OnceLock};

    #[derive(Debug, Default)]
    pub(crate) struct Mutex<T>(std::sync::Mutex<T>);

    impl<T> Mutex<T> {
        pub(crate) const fn new(value: T) -> Self {
            Self(std::sync::Mutex::new(value))
        }

        pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, T> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    #[derive(Debug, Default)]
    pub(crate) struct RwLock<T>(std::sync::RwLock<T>);

    impl<T> RwLock<T> {
        pub(crate) const fn new(value: T) -> Self {
            Self(std::sync::RwLock::new(value))
        }

        pub(crate) fn read(&self) -> std::sync::RwLockReadGuard<'_, T> {
            self.0.read().unwrap_or_else(PoisonError::into_inner)
        }

        pub(crate) fn write(&self) -> std::sync::RwLockWriteGuard<'_, T> {
            self.0.write().unwrap_or_else(PoisonError::into_inner)
        }
    }
}

#[cfg(not(feature = "std"))]
mod imp {
    #[allow(unused_imports, reason = "only some feature sets use a lazy static")]
    pub(crate) use spin::Lazy as LazyLock;
    pub(crate) use spin::{Mutex, RwLock};

    pub(crate) struct OnceLock<T>(spin::Once<T>);

    #[allow(dead_code, reason = "only some feature sets use a lazily built table")]
    impl<T> OnceLock<T> {
        pub(crate) const fn new() -> Self {
            Self(spin::Once::new())
        }

        #[allow(dead_code, reason = "only some feature sets read a cell without filling it")]
        pub(crate) fn get(&self) -> Option<&T> {
            self.0.get()
        }

        pub(crate) fn get_or_init(&self, init: impl FnOnce() -> T) -> &T {
            self.0.call_once(init)
        }
    }
}

pub(crate) use imp::*;

/// A per-thread static with `std`, a single locked static without it (where "thread" has no meaning). Same use as
/// `thread_local!` with a `const` initialiser: `NAME.with(|cell| ...)`.
#[cfg(not(feature = "std"))]
pub(crate) struct Global<T>(Mutex<T>);

#[cfg(not(feature = "std"))]
impl<T> Global<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&*self.0.lock())
    }
}

#[cfg(feature = "std")]
macro_rules! local_static {
    (static $name:ident: $t:ty = $init:expr;) => {
        ::std::thread_local! { static $name: $t = const { $init }; }
    };
}

#[cfg(not(feature = "std"))]
macro_rules! local_static {
    (static $name:ident: $t:ty = $init:expr;) => {
        static $name: $crate::sync::Global<$t> = $crate::sync::Global::new($init);
    };
}

pub(crate) use local_static;
