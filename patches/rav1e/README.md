# The vendored rav1e

`scripts/vendor_rav1e.sh <rav1e dir> <v_frame dir>` (with `scripts/vendor_rav1e.py`) builds `vendor/rav1e/` from the unpacked crates `rav1e` 0.8.1 and `v_frame` 0.3.9. Nothing in the vendored tree is edited by hand: change the script, the shims or the two templates here and run it again.

- `mod.rs`: the crate root of the vendored tree (a reduced `lib.rs`), `cpu_features.rs`: the portable level only.
- `shim/`: replacements of the crates rav1e depends on. `bitstream_io.rs` (big endian bit writer), `par.rs` (rayon: tiles run on scoped std threads, the count comes from `EncoderConfig::threads`, 0 and 1 stay on the calling thread), `scenechange.rs` (av-scenechange: a still picture has one key frame), `grain.rs` (av1-grain: only the table type, the encoder never reads a table), `izip.rs` (itertools).
- The script removes assembly, the C API, the command line tools, tests, `api/channel` and every cargo feature of rav1e (all off); `Serialize`, `Deserialize`, `ArgEnum` and `FromPrimitive` derives and `profiling` attributes are dropped.
- Dependencies kept as crates: `arrayvec`, `aligned-vec`, `num-traits` (all behind `avif-encode`).
