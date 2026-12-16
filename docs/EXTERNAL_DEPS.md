# External dependencies: problems and pitfalls

## tiny-skia 0.11.4 and 0.12.0 (used by resvg 0.51, the SVG differential reference only)

- Status: to report (not reported). The non-separable blend modes `color` and `saturation` (`clip_color` in `src/pipeline/highp.rs`) test `mx >= 0` where Skia tests `mn >= 0`, so a colour with a negative channel is never scaled back into range and comes out too bright.
- Minimal example: `resvg/tests/tests/painting/mix-blend-mode/color.svg` (yellow gradient over green, about 12 levels too bright per channel).
- Workaround: our own `src/codecs/svg/raster/blend.rs` follows the specification and Skia; the two suite files are listed in `RESVG_CRATE_BUGS` of `verify/tests/all/svg_resvg.rs` and skipped.
