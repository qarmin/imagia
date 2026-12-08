# imgalifier compared with image-rs

The `image` column describes `image` 0.25.9 as published (its `Cargo.toml` features and source); the speed numbers are from `benchmark-results/fast.md` (one measured run per file, single thread, one machine), so read them as a rough guide, not as a precise benchmark. Everything not listed as "yes" for `image` is not available there, or only through another crate.

## Goals

| | imgalifier | image-rs |
|---|---|---|
| Aim | many codecs behind one API, own pure-Rust implementations | common formats, a stable ecosystem API (`DynamicImage`, `ImageDecoder`) |
| C/C++ dependencies | none | none by default; decoding AVIF needs `dav1d` (feature `avif-native`) |
| Threads | per call: `Decode::threads(n)`, `Image::encode_threaded(how, n)`, `Batch` | no per-call setting; the default `rayon` feature uses rayon's global pool (AVIF and EXR encoders, some image operations) |
| Features | one per format, `default = []` | one per format group, a default set of 15 formats is on |
| Untrusted input | `Limits` checked from the header before allocation, panics become `Error::Panic` | `Limits` for decoders that support them |
| Interface to `image` | `image` feature: conversions to and from `DynamicImage` | - |

## Formats

| format | imgalifier | image 0.25 |
|---|---|---|
| JPEG | decode (also scaled in the DCT), encode, progressive, 12-bit, arithmetic, CMYK, lossless transforms (`auto_orient_jpeg`) | decode (`zune-jpeg`), encode (baseline) |
| JPEG-LS, lossless JPEG, JPEG 2000, HTJ2K | yes | no |
| JPEG XL | decode, lossless encode, animation | no |
| PNG / APNG | yes | yes (`png`) |
| TIFF / BigTIFF | yes (strips, tiles, LZW, Deflate, JPEG, CCITT, planar, float) | yes (`tiff`) |
| WebP | lossy and lossless decode, lossless encode, lossy encode, animation | decode lossy and lossless, lossless encode (`image-webp`) |
| AVIF | decode (pure Rust `rav1d`), no encoder | encode (`ravif`), decode only with C `dav1d` |
| HEIC / HEIF | decode, uncompressed and JPEG item encode | no |
| Camera RAW | own decoder (`doc/raw_own.md`), DNG encode | no |
| GIF, BMP, ICO, TGA, QOI, PNM, farbfeld, DDS | yes | yes |
| OpenEXR, Radiance HDR | yes, also as float images (`decode_float`) | yes |
| PSD, FITS, DPX, Cineon, MIFF, PCX, SGI, Sun, XBM, XPM, XWD, ICNS and about 40 older formats | yes (see `FORMATS.md`) | no |
| Metadata (EXIF, ICC, XMP, CICP, MakerNote) read and write | yes (`metadata`, `inspect`, `strip_metadata`, `edit_exif`, `embed_metadata`) | reading ICC and EXIF through decoders, no writing API |
| HDR gain maps (Ultra HDR, HEIC/AVIF `tmap`) | decode | no |

## Speed against the crates image-rs is built on

Ratio = time of imgalifier divided by the time of the other implementation, single thread, below 1 imgalifier is faster.

| operation | other | ratio |
|---|---|---|
| decode farbfeld, ICO, PNM, HDR, GIF | `image` | 0.49, 0.56, 0.62, 0.81, 0.93 |
| decode DDS | `image` | 1.03 |
| decode BMP, QOI | `image` | 1.14, 1.42 |
| decode JPEG | `zune-jpeg` | 1.21 |
| decode PNG | `png` | 2.47 |
| decode TIFF | `tiff` | 1.98 |
| decode lossy WebP | `image-webp` | 1.49 |
| encode PNG (default) | `png` | 0.90 |
| encode TIFF Deflate | `tiff` | 5.20 |
| encode lossless WebP | `image-webp` | 68.4 |
| decode JPEG XL | `djxl` (libjxl) | 3.18 |

What this means: our decoders of the common formats (PNG, TIFF, JPEG, WebP) are currently slower than the specialised crates, and the formats only imgalifier offers (JPEG 2000, JPEG XL decoding, HEIC) are slower than their C references (`opj_decompress`, `djxl`). The strengths are the number of formats and the threading (with 4 threads JPEG XL, JPEG 2000 and PNG encoding speed up, see the multi-thread tables). Checks of pixel equality against the references are in the `check` column of the reports.

Regenerate the numbers with `just bench-fast` and `just bench-report`.
