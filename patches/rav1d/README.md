# Patches on top of the vendored rav1d

`scripts/vendor_rav1d.sh` re-vendors `vendor/rav1d` from an upstream checkout and then applies every `*.patch` in this directory with `git apply`, in file name order. Keep each change here as its own patch so it can be sent upstream (https://github.com/memorysafety/rav1d) separately.

Besides these patches the script itself rewrites the vendored tree (crate-root paths, removal of the C ABI exports, removal of the libc / assert_matches / av-data dependencies, the `Picture` helpers in `rust_api.rs`); those edits are mechanical and listed in the script.

| Patch | What | Upstream candidate |
|---|---|---|
| `0001-cdef-const-generic-block-sizes-and-avx2-hook.patch` | `cdef_filter_block_rust` is split into a dispatcher and an always-inlined `cdef_filter_block_sized::<W, H>` so the loops see constant bounds; on x86-64 with AVX2 the filter rows are handed to a kernel. The kernel itself lives outside the vendored tree in `src/simd/cdef_avx2.rs` (bit-exact with the scalar loops, covered by unit tests and the `cdef_avx2` fuzz target). | The const-generic part is self-contained; the kernel would need to move into rav1d's own SIMD structure (rav1d normally uses the dav1d assembly instead). |
| `0002-itx-size-the-scratch-buffer-to-the-transform.patch` | `inv_txfm_add` zeroed a 64x64 `i32` scratch buffer (16 KB) on every call, including 4x4 blocks; the buffer is now sized by `w * h` (256 / 1024 / 4096 entries). Output is bit-identical; about 3% on whole-file decodes. | Yes, self-contained. |
| `0003-looprestoration-avx2-wiener-and-selfguided.patch` | `wiener_rust` hands its two passes to AVX2 kernels in `src/simd/wiener_avx2.rs` (bit-exact, unit tests and the `wiener_avx2` fuzz target); `selfguided_filter` is compiled a second time with AVX2 enabled (`#[target_feature]` around an always-inlined body) so the integer loops vectorise to 256 bits. Output is bit-identical; together about 2-3% on whole-file decodes. | The `target_feature` wrapper is self-contained; the kernels are specific to this tree. |
| `0005-zerocopy-0.8.patch` | Migrates from zerocopy 0.7 to 0.8: `AsBytes` is `IntoBytes`, `FromZeroes` is `FromZeros` (`derive(FromBytes)` implies it), the `*_from*` constructors became the `*_from_bytes` / `*_from_prefix` family returning `Result`, and the types need the `Immutable` and `KnownLayout` derives (also required of `BitDepth::Pixel` and `Coef`). Output is unchanged. | Yes, upstream still pins 0.7.32. |

Measured on this tree (one thread, whole-file decode): the 2344 decodable files of the sample set go from 24.2 s to 20.4 s with the CDEF patch alone (one thread, 15 s with all three patches and the later CDEF rework); outputs are bit-identical.
