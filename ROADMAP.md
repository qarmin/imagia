# Roadmap

Ideas and known gaps, roughly by value. Nothing here is required for the current feature set.

## Single crate (in progress)

Stage 1 is done: one crate with a feature per format, HEIF and AVIF as modules, the JPEG, lossless JPEG and RLE ports, the shared `Image` type, a generated corpus and fuzz targets.

- **Own ports instead of dependencies**, one codec at a time and each with a differential test against the crate it replaces (the old crate stays in `bench/` or as a dev-dependency): PNG, TIFF (the corpus shows the gaps: CMYK, float, 1-bit/CCITT, palette, planar), WebP, JPEG-LS (near-lossless), JPEG 2000, HTJ2K, JPEG XL, then the JPEG fallbacks (arithmetic coding, 12-bit, CMYK, other sampling), which also removes the git dependency on zune. `rawler` and `fast_image_resize` stay dependencies.
- **New formats** (`FORMATS.md`, section "Not yet"): BMP, GIF, ICO, TGA, PNM, QOI, farbfeld, HDR, EXR, DDS, PCX, SGI, PSD, DPX, FITS and the legacy ones.
- **Metadata**: EXIF, ICC and XMP as raw bytes next to the pixels for every format that carries them, then parsed EXIF.
- **SIMD**: one dispatch point exists; add SSE4.1 as the middle level and NEON for aarch64 kernel by kernel (colour conversion, IDCT, upsampling, CDEF, Wiener first).
- **Corpus**: real HEIC and the `avifenc`, `cjxl`, `cwebp`, `opj_compress`, `cjpeg` variants once the encoders are installed (`scripts/make_corpus.py` skips and reports them today); an HEIF/AVIF grid and ICC variants.
- **Dependencies**: the runtime dependencies are all crates.io releases; `zune-jpeg` and `zune-core` are git dev-dependencies (test oracles) and can be dropped from the tests later.

## Decoding features

- HEVC inter prediction (P/B slices): needed for HEIC files that code the primary image with inter frames and for frames after the first one of image sequences. Photos from phones do not use it.
- Full image sequences (`avis`, HEIC `msf1`): only the first frame is decoded today; expose all frames with durations.
- `tmap` gain maps (HDR) and gain maps inside `mini`, thumbnails and auxiliary images (depth) as API, EXIF / XMP / ICC accessors.
- YCgCo-Ro (matrix 17) and ICtCp (matrix 14) conversion; both need a reference decoder or sample files to verify against.
- Other codecs inside HEIF: AVC, VVC, JPEG 2000 payloads (`avc1`, `vvc1`, `j2k1`), `lhv1` layers; `jpeg` items only decode 8-bit YCbCr and grayscale files.
- Output: bilinear chroma upsampling (nearest neighbour today), 16-bit RGBA, optional ICC based colour management.

## Quality

- `clap` crops are applied after the colour conversion; libheif crops the YUV planes, so odd left/top offsets differ slightly at the edges with 4:2:0 chroma (`kimono.crop.avif`, PSNR about 43 dB).
- Grids whose `dimg` list mixes colour and alpha tiles (`color_grid_alpha_grid_tile_shared_in_dimg.avif`, `..._shared_tiles.avif`).
- Alpha item without the primary item's `irot`/`imir` is not treated specially.
- Fuzzing for longer than an hour per target, with a CI job; rav1d is the main `unsafe` surface (about 590 uses).

## Performance

- AV1 decodes single threaded by default (`Av1Backend::threads`); large AVIF files would gain from rav1d's tile/frame threading once it is proven stable for stills.
- HEVC: CABAC renormalises one bit at a time, transforms have no zero-coefficient shortcuts, no SIMD, a single picture (not a grid) decodes on one thread. WPP and tile threading are possible.
- YUV to RGBA is scalar `f32` per pixel (multi-threaded by band); a fixed-point or SIMD path would be faster.
- 8-bit pictures are stored as `u16` samples internally.

## Dependencies and vendored code

- The vendored rav1d still pulls `parking_lot`, `atomig`, `strum`, `zerocopy` 0.7, `bitflags`, `paste`, `static_assertions`, `to_method` and `cfg-if`; `parking_lot` and `atomig` could be replaced by std types. Unused C-API wrappers could be pruned further.
- Track upstream rav1d and heifer-hevc-dec for fixes and re-vendor (`just vendor-rav1d <path>`).
