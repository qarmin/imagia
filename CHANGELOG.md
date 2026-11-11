# Changelog

## Unreleased

- `mini` box (brand `mif3`, AVIF and HEIC) is expanded into items and properties: codec configuration, alpha, ICC, `clli` and orientation are supported, gain maps, Exif and XMP are skipped.
- `jpeg` items inside HEIF are decoded with zune-jpeg (feature `jpeg`, on by default).
- `icef` compressed unit lists of `unci` items are parsed, an empty `icbr`/`icef` list means the whole item is one compressed unit.
- `clap` rounding follows libheif: the left edge is truncated, the top edge is rounded half up.
- Fix: GBR (matrix 0) pictures, as produced by uncompressed HEIF RGB, came out one level too dark in red and blue at 8 bit; planes are now scaled like luma instead of re-centred.
- LICENSE now lists every vendored file, test fixture and dependency licence; `scripts/dependency_licenses.py` regenerates the dependency tables. The two fuzz fixtures of `imgalifier-avif` are excluded from the published crate.
- Tests: `mini` (all optional fields, orientation, errors, truncation), JPEG items, compressed `unci` (deflate, zlib, brotli, `icef`, `icbr`), `clap` rounding and every rotation/mirror, YUV conversion edge cases, truncated files.
- Tests with real encoded data: AVIF (libaom) and HEVC (libx265) fixtures cover chroma formats, 8/10/12 bit, limited and full range, BT.601/709, GBR, monochrome, alpha, odd sizes, grids, rotation, mirror, clean aperture, the `mini` box around real HEVC, thread-count independence, and truncated/bit-flipped inputs; the `image` hooks of `imgalifier-avif` are tested on the bundled fixtures.
- Benchmarks (`cargo bench`, no extra dependencies): `imgalifier-heif` (YUV conversion, transforms, HEVC grids) and `imgalifier-avif` (fixtures, AV1 grids), optional real files via `IMGALIFIER_BENCH_DIR`; `just bench`, `scripts/bench_compare.py`.
- A truncated trailing box (usually `mdat`) after a complete `meta` no longer fails the whole file.

## 2026-11-03

- Initial commit
