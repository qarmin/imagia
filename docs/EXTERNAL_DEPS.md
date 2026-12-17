# External dependencies: problems and pitfalls

## tiny-skia 0.11.4 and 0.12.0 (used by resvg 0.51, the SVG differential reference only)

- Status: to report (not reported). The non-separable blend modes `color` and `saturation` (`clip_color` in `src/pipeline/highp.rs`) test `mx >= 0` where Skia tests `mn >= 0`, so a colour with a negative channel is never scaled back into range and comes out too bright.
- Minimal example: `resvg/tests/tests/painting/mix-blend-mode/color.svg` (yellow gradient over green, about 12 levels too bright per channel).
- Workaround: our own `src/codecs/svg/raster/blend.rs` follows the specification and Skia; the two suite files are listed in `RESVG_CRATE_BUGS` of `verify/tests/all/svg_resvg.rs` and skipped.

## OpenJPH 0.26.0 (Debian `openjph-tools`, `ojph_expand`)

- Status: pitfall, probably fixed upstream (not confirmed). `ojph_expand` of the packaged 0.26.0 decodes the HT significance propagation pass of `Encode::Htj2kLossyRefined` streams with differences of up to 36 grey levels; OpenJPH master (0.33.0 and later, built by `scripts/build_openjph.sh`) decodes them exactly as our decoder does.
- The scalar decoder sources of 0.26.0 and master differ only in alignment-safe loads (`load_le_ui32`, strict aliasing fixes #300), the SSSE3, AVX2 and WASM decoders changed more (#276 AVX2 block coder optimizations, #281), so the packaged build most likely hits an aliasing or SIMD bug that master has fixed.
- Workaround: `tests/all/htj2k_openjph.rs` compares with the master build only.
