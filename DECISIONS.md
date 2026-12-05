# Architectural decisions

## Dependencies that stay
- `pic-scale`, `fast_image_resize`, `rawler`, `moxcms`, `yuvutils-rs`, `thiserror`, `image` interop: kept as dependencies or adapters; replace one only after a benchmark in `bench/` shows a reason.
- `miniz_oxide` and `brotli-decompressor`: well tested, not worth porting.
- `jxl-oxide` is the JPEG XL decoder until we write one of our own; vendor it with patches only if we change it.
- `dicom` and `dicom_rs` adapters are kept.
- `zune-jpeg` and `zune-core` are git dev-dependencies used only as test oracles; no runtime dependency may come from a git revision.
- Third-party code is vendored with patches only when we change it, as with rav1d (`patches/<name>/` with a README like `patches/rav1d/README.md`).

## Conventions
- Every new codec is behind its own feature (`default = []`), has a corpus folder, a row in `FORMATS.md`, differential tests against the crate or C tool it replaces, fuzz coverage through the `decode` target, and keeps `just check-no-c` green. Ports keep the original licence notice in the file header, in `licenses/` and in `THIRD_PARTY.md`.
- `vendor/rav1d` is not formatted with rustfmt (`#[rustfmt::skip]` on the module, `scripts/vendor_rav1d.sh`); new vendored trees do the same.

## Deliberate limitations
- TIFF float: 32-bit samples are reduced to 16 bit.
- TIFF ReferenceBlackWhite is ignored for Lab and palette images, as libtiff does.

- TIFF: the `tiff` crate (dev-dependency, used as a reference reader in tests) fails with "no lzw end code found" on tiled LZW files, including ones written by libtiff and ImageMagick, so tiled LZW is checked against libtiff only.
