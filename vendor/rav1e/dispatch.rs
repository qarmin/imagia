// Portable kernels compiled a second time for AVX2, chosen by the `CpuFeatureLevel` of the caller.

/// Compiles the body of a function for the baseline and for AVX2, `$cpu` is the `CpuFeatureLevel` that decides.
macro_rules! avx2_dispatch {
  (
    $cpu:expr;
    $(#[$meta:meta])*
    $vis:vis fn $name:ident<const $c:ident: $ct:ty>($($signature:tt)*) $($rest:tt)*
  ) => {
    avx2_dispatch! {
      @expand ($cpu) [const $c: $ct] [$c]
      $(#[$meta])* $vis fn $name($($signature)*) $($rest)*
    }
  };
  (
    $cpu:expr;
    $(#[$meta:meta])*
    $vis:vis fn $name:ident<$($t:ident: $bound:ident),*>($($signature:tt)*) $($rest:tt)*
  ) => {
    avx2_dispatch! {
      @expand ($cpu) [$($t: $bound),*] [$($t),*]
      $(#[$meta])* $vis fn $name($($signature)*) $($rest)*
    }
  };
  (
    @expand ($cpu:expr) [$($generics:tt)*] [$($names:tt)*]
    $(#[$meta:meta])*
    $vis:vis fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? $body:block
  ) => {
    $(#[$meta])*
    $vis fn $name<$($generics)*>($($arg: $ty),*) $(-> $ret)? {
      #[inline(always)]
      fn portable<$($generics)*>($($arg: $ty),*) $(-> $ret)? $body

      #[cfg(target_arch = "x86_64")]
      {
        #[target_feature(enable = "avx2")]
        fn avx2<$($generics)*>($($arg: $ty),*) $(-> $ret)? {
          portable::<$($names)*>($($arg),*)
        }
        if $cpu.has_avx2() {
          // SAFETY: this level is only chosen when the CPU has AVX2.
          return unsafe { avx2::<$($names)*>($($arg),*) };
        }
      }
      portable::<$($names)*>($($arg),*)
    }
  };
}
