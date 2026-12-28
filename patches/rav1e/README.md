# The vendored rav1e

`scripts/vendor_rav1e.sh <rav1e dir> <v_frame dir>` (with `scripts/vendor_rav1e.py`) builds `vendor/rav1e/` from the unpacked crates `rav1e` 0.8.1 and `v_frame` 0.3.9. Nothing in the vendored tree is edited by hand: change the script, the shims, the two templates or the `*.patch` files here and run it again. The script rewrites mechanically (crate paths, cfgs, derives, removed dependency imports), then applies the patches in file name order with `git apply`.

- `mod.rs`: the crate root of the vendored tree (a reduced `lib.rs`), `cpu_features.rs`: the levels `RUST` and `AVX2`.
- `shim/`: replacements of the crates rav1e depends on. `bitstream_io.rs` (big endian bit writer), `par.rs` (rayon: tiles run on scoped std threads, the count comes from `EncoderConfig::threads`, 0 and 1 stay on the calling thread), `scenechange.rs` (av-scenechange: never reports a cut), `grain.rs` (av1-grain: only the table type, the encoder never reads a table), `izip.rs` (itertools).
- Own additions in `shim/`, in place of the assembly: `dispatch.rs` (`avx2_dispatch!` compiles a portable kernel a second time for AVX2), `transform/avx2/` (forward and inverse transforms of 8 rows or columns at a time), `mc_avx2.rs` (interpolation), `dist_avx2.rs` (SAD, SATD, squared errors), `cdef_avx2.rs`. They give the results of the portable code bit by bit, `avx2_tests.rs` compares them on random blocks; new kernels belong into it too.
- The script removes assembly, the C API, the command line tools, tests, `api/channel` and every cargo feature of rav1e (all off); `Serialize`, `Deserialize`, `ArgEnum` and `FromPrimitive` derives and `profiling` attributes are dropped.
- `transform/inverse_1d.rs` is written by the script: the one-dimensional inverse transforms of `inverse.rs` as a macro, expanded for `i32` and for vectors.
- Dependencies kept as crates: `arrayvec`, `aligned-vec`, `num-traits` (all behind `avif-encode`).

| Patch | What |
|---|---|
| `0001-threads-instead-of-rayon.patch` | no thread pool in `Context` and `Config`; `EncoderConfig::threads` is the number of tile jobs run side by side by `par::map_jobs` (tile encoding, motion estimation) |
| `0002-no-scene-detection.patch` | `SceneChangeDetector` of av-scenechange replaced by the shim that never reports a cut |
| `0003-edition-2024-closure-patterns.patch` | `skip_while(|&(&n, _)| ..)` instead of the pattern edition 2024 refuses |
| `0004-std-instead-of-itertools-and-derives.patch` | `join` without itertools, `Display for Tune` (was the `ArgEnum` derive), `write_le` without a little endian bit writer |
| `0005-avx2-kernels.patch` | the calls of the AVX2 kernels at the start of the portable functions, `avx2_dispatch!` around those that need no kernel of their own, the search of the last coefficient as a function |
| `0006-threaded-loop-filters.patch` | after the tiles are coded, `par::map_jobs` also runs CDEF by tiles, deblocking and loop restoration by planes (for pictures of at least 65536 pixels) |
