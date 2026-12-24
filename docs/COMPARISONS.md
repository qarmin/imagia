# imagia compared with image-rs

The `image` column describes `image` 0.25.9 as published (its `Cargo.toml` features and source); the speed numbers are from `benchmark-results/fast.md` (one measured run per file, single thread, one machine), so read them as a rough guide, not as a precise benchmark. Everything not listed as "yes" for `image` is not available there, or only through another crate.

## Goals

| | imagia | image-rs |
|---|---|---|
| Aim | many codecs behind one API, own pure-Rust implementations | common formats, a stable ecosystem API (`DynamicImage`, `ImageDecoder`) |
| C/C++ dependencies | none | none by default; decoding AVIF needs `dav1d` (feature `avif-native`) |
| Threads | per call: `Decode::threads(n)`, `Image::encode_threaded(how, n)`, `Batch` | no per-call setting; the default `rayon` feature uses rayon's global pool (AVIF and EXR encoders, some image operations) |
| Features | one per format, `default = []` | one per format group, a default set of 15 formats is on |
| Untrusted input | `Limits` checked from the header before allocation, panics become `Error::Panic` | `Limits` for decoders that support them |
| Interface to `image` | no feature; copy-paste conversion code in `README.md` | - |

## Formats

| format | imagia | image 0.25 |
|---|---|---|
| JPEG | decode (also scaled in the DCT, into a reused buffer, or as YCbCr planes in the file's sampling), encode, progressive, 12-bit, arithmetic, CMYK, lossless transforms (`auto_orient_jpeg`) | decode (`zune-jpeg`), encode (baseline) |
| JPEG-LS, lossless JPEG, JPEG 2000, HTJ2K | yes | no |
| JPEG XL | decode, lossless encode, animation | no |
| PNG / APNG | yes | yes (`png`) |
| TIFF / BigTIFF | yes (strips, tiles, LZW, Deflate, JPEG, CCITT, planar, float) | yes (`tiff`) |
| WebP | lossy and lossless decode, lossless encode, lossy encode, animation | decode lossy and lossless, lossless encode (`image-webp`) |
| AVIF | decode (pure Rust `rav1d`), no encoder | encode (`ravif`), decode only with C `dav1d` |
| HEIC / HEIF | decode, uncompressed and JPEG item encode | no |
| Camera RAW | own decoder (`docs/FORMATS.md`), DNG encode | no |
| SVG | decode (own interpreter of the static subset, see `docs/FORMATS.md`; compared with resvg on its test suite) | no (a separate crate, `resvg`, is needed) |
| GIF, BMP, ICO, TGA, QOI, PNM, DDS | yes | yes |
| OpenEXR, Radiance HDR | yes, also as float images (`decode_float`) | yes |
| PSD, DPX, ICNS and other formats | yes (see `docs/FORMATS.md`) | no |
| Metadata (EXIF, ICC, XMP, CICP, MakerNote, DPI) read and write | yes (`metadata`, `inspect`, `strip_metadata`, `edit_exif`, `embed_metadata`) | reading ICC and EXIF through decoders, no writing API |
| HDR gain maps (Ultra HDR, HEIC/AVIF `tmap`) | decode | no |

## Image API

| | imagia | image 0.25 |
|---|---|---|
| Format detection | by content first (a text file named `.jpg` is `UnknownFormat`, a JPEG named `.nef` decodes), the extension only as a hint | by extension or `ImageReader::with_guessed_format` |
| Open and save by extension | `decode_file`, `Image::save` (default encoder per format, `Encode::for_format`), `Image::save_with` | `image::open`, `DynamicImage::save` |
| RGBA8 for GUI textures | `Image::into_rgba8` / `write_rgba8`, `Decode::run_rgba_into` (JPEG decodes straight into a reused buffer) | `into_rgba8`; zune-jpeg can output RGBA |
| Pixel buffer typed by pixel (`ImageBuffer<Rgb<u8>>`, `put_pixel`) | partial: one `Image` for every layout, `pixel8`, `Canvas::put` for drawing | yes |
| Filled image, paste, alpha compositing | `Image::filled`, `Image::paste` (in place), `composite_over` (new image) | `ImageBuffer::from_pixel`, `imageops::replace`, `imageops::overlay` (in place) |
| Blur and sharpen | `gaussian_blur`, `sharpen`, `sharpen_threshold` cut the kernel at three sigmas and clamp edges, so samples differ slightly from `image::blur` / `unsharpen` (not bit-exact); `fast_blur` is a 3-box approximation | `imageops::blur`, `unsharpen` |
| Drawing (lines, circles, polygons) | `proc::Canvas` | no (`imageproc`) |

## Speed against the crates image-rs is built on

Ratio = time of imagia divided by the time of the other implementation, single thread, below 1 imagia is faster.

| operation | other | ratio |
|---|---|---|
| decode ICO, PNM, HDR, GIF | `image` | 0.49, 0.56, 0.62, 0.81, 0.93 |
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

What this means: our decoders of the common formats (PNG, TIFF, JPEG, WebP) are currently slower than the specialised crates, and the formats only imagia offers (JPEG 2000, JPEG XL decoding, HEIC) are slower than their C references (`opj_decompress`, `djxl`). The strengths are the number of formats and the threading (with 4 threads JPEG XL, JPEG 2000 and PNG encoding speed up, see the multi-thread tables). Checks of pixel equality against the references are in the `check` column of the reports.

Regenerate the numbers with `just bench-fast` and `just bench-report`.

## Notes on other implementations

Notes on the other decoders, encoders and tools imagia was compared with: what they do differently, which bugs and conventions we met, what they offer that we do not (and the reverse). Everything here was observed during the pixel-comparison survey (`scripts/survey_tree.py`, `scripts/compare_tree.py`), the benchmarks (`bench/`, `benchmark-results/`) or while porting code. Statements that were not re-checked against the current version of the other project are marked "unverified". Specifications that decide disputes are listed in `docs/FORMATS.md`; open differences still to resolve are in `docs/TODO.md`; deliberate choices are in `docs/DECISIONS.md`.

How to read the verdicts used in the survey: SAME is bit-exact, CLOSE is at most 1/255 per sample (rounding), DIFF is a real difference, SIZE is a different canvas, REFFAIL is a reference that could not decode the file, a `-ffmpeg` suffix means only RGB was compared.

### Comparison tools (not codecs we compete with)

#### ImageMagick (`magick`)
- Used as the default reference for most formats; `compare -metric` run 16-bit aware.
- Conventions that produce false differences: ignores the BMP alpha masks, reads only the first image of an ICO, reads TGA alpha bits literally (does not honour the attribute-bits field), renders GIF on the logical canvas, flattens animated WebP differently from the frame-by-frame rules, treats float TIFF through its own quantum range.
- Returns every frame of an animated file, so comparing a still against it flags animated WebP (`tests/animation/clear.webp`, `keep.webp`); our first frame equals frame 0 of the reference PNGs next to them.
- Unassociates TIFF premultiplied alpha (ExtraSamples 1) and keeps CMYK+alpha as RGBA; the TIFF decoder had neither (fixed, see TIFF below).

#### PIL / Pillow
- Ignores `tRNS` on grayscale PNG. Low-bit-depth images are expanded to 8 bits, whereas imagia keeps the raw range (`bits()` is 1 or 4), so comparisons must scale.

#### OpenImageIO (`oiiotool`)
- Reference for EXR. EXR alpha is premultiplied; compare with `oiio:UnassociatedAlpha` set, otherwise every pixel with alpha < 1 differs.

#### ffmpeg
- Last-resort reference only. Ignores colour range and alpha for several formats, so it produced large false DIFFs; only RGB is compared and the verdict is suffixed `-ffmpeg`.

### JPEG-LS

#### codecsls
- Our JPEG-LS coder reproduces its streams byte for byte and is at or above its speed on the JPEG-LS test corpus after the rewrite (64-bit bit writer and reader, per-context incremental state, lossless const-generic specialisation, closed-form Golomb parameter).
- The near-lossless path is the generic one (not specialised); it matches CharLS pixel for pixel, see below.

#### dcmnorm-jpegls
- About 30 percent faster than our generic near-lossless path (measured earlier); a near-lossless specialisation would close the gap.

#### CharLS (through DCMTK)
- `scripts/verify_jpegls_charls.py` wraps our streams in DICOM (`dcmdjpls`, which uses CharLS) and decodes CharLS streams from `dcmcjpls` with ours. Lossless, near-lossless (NEAR 2, 3, 7), line, sample and non-interleaved modes are pixel-identical in both directions for 8-bit gray and RGB, including a 2048x1536 image. 16-bit and restart-interval streams are not covered yet.
- ffmpeg's `jpegls` decoder returns garbage for sample-interleaved (ILV 2) streams, lossless or not, so it must not be used as reference for them; the line and non-interleaved modes match ffmpeg.

### JPEG

#### libjpeg-turbo / zune-jpeg
- Our decoder falls back to the standard K.3 Huffman tables when a stream has no DHT (MJPEG-style frames), as libjpeg-turbo does. Files like that decoded as errors before.
- `scripts/verify_jpeg_libjpeg.py` decodes our arithmetic, arithmetic progressive, progressive, restart-interval, arithmetic restart, progressive restart and conditioned-table streams (4:4:4, 4:2:2, 4:2:0) with `djpeg` (libjpeg-turbo): all pixel-identical to our decoder.
- 12-bit lossy JPEG (`Encode::Jpeg12`): ffmpeg decodes our files within 4/4095 at most (mean 0.7); libjpeg-turbo 2.1 has no 12-bit `djpeg`, so no second exact reference.
- libjpeg-turbo is the source of the vendored SIMD kernels (see `LICENSE_THIRD_PARTY`).

#### DCMTK (libijg, through `dcmcjpeg` and `dcmdjpeg`)
- `scripts/verify_jpeg_dcmtk.py` wraps streams in DICOM and cross-checks both directions: lossless predictors 1 to 7, baseline 4:2:2 and 4:4:4, extended and progressive (DCMTK to ours), baseline, optimised Huffman and lossless 1 to 7 (ours to DCMTK). Every case is bit-identical, also for a 2048x1536 image, so the lossy IDCT and chroma upsampling equal libijg's. Only 8-bit gray and RGB are covered.
- The wrapper helpers are in `scripts/dicom_wrap.py`; `scripts/verify_jpegls_charls.py` uses them for JPEG-LS.

### PNG, BMP, TGA, GIF, ICO, PSD

- PNG: compared with ImageMagick / PIL; remaining differences are the conventions above (tRNS on L, low bit depth).
- BMP: alpha masks and bitfields are honoured by us and ignored by ImageMagick.
- TGA: attribute-bits alpha handling differs between decoders; the file header is ambiguous for 24-bit files with an alpha channel flag.
- GIF: logical-screen canvas versus frame size.
- ICO: several images per file; ImageMagick returns the first only.
- PSD: a flattened composite is read; layer decoding is not done by us.

### WebP

#### libwebp (`cwebp`, `dwebp`)
- `scripts/verify_webp_libwebp.py` encodes with `cwebp` under 19 option sets (lossless at several effort levels, near-lossless, lossy quality 30 to 90, sharp YUV, segments, filter strength, alpha quality, `-exact`) and decodes with ours and `dwebp`; it also decodes our three encoders' output with `dwebp`. Everything is bit-identical for small and 2048x1536 RGB and RGBA images and a 1200 px photo, so the lossy path (including fancy upsampling and alpha) equals libwebp.

#### libwebp / image-webp
- image-webp (vendored, see `LICENSE_THIRD_PARTY`) is the base of our VP8 code and was the reference for our VP8L code. Our VP8L decoder is faster after the bit-reader refill, fast Huffman table and cached prefix-group lookups.
- Animated WebP: ImageMagick returns all frames, our still decode returns the first; no difference found.

### JPEG 2000

#### OpenJPEG (`opj_decompress`, openjp2)
- Reference for JP2/J2K. By default it writes subsampled components at their own size; with `-upsample` (now used by `compare_tree.py`) the output equals ours bit for bit (`codestream_subsampling_*.j2k`).
- `scripts/verify_j2k_openjpeg.py` encodes with `opj_compress` under 34 option sets (irreversible, resolutions, code-block sizes, all progressions, tiles, SOP/EPH, every code-block style, layers, precincts, tile-parts, ROI, MCT off, image offset, POC, Cinema 2K) and compares our decoder with `opj_decompress`: reversible files are identical, 9/7 files differ by at most 1/255. The POC set fails in OpenJPEG itself. The other way round, files from our lossless, lossy (quality 30 and 80) and HTJ2K encoders decode in `opj_decompress` identically (lossy within 1/255).
- `opj_decompress` converts CMYK (colr EnumCS 12) to RGB with truncation `(max - c) * (max - k) / max` and sYCC to RGB when writing PNG. We used to return the four CMYK channels as RGBA (`integration_cmyk.jp2`); we now convert the same way and match within 1/255.
- sYCC (EnumCS 18) is converted by `opj_decompress` with `r = y + 1.402 cr`, `g = y - 0.344 cb - 0.714 cr`, `b = y + 1.772 cb` truncated; we do the same and match the `jp2_colr_sycc_*` files.

#### hayro-jpeg2000
- Pure Rust decoder whose test suite (`tests/streams`, `tests/references`) was generated with OpenJPEG; `scripts/compare_hayro_j2k.py <tests dir>` runs our decoder over it (169 streams equal; the others are lossy rounding below 1/255, subsampled components that hayro writes at their own size, YCCK that hayro leaves as CMYK, the raw sYCC guess, and the deliberately corrupt `packets_invalid_stuff_bit`).
- Found with it and fixed in our decoder: reserved markers 0xFF30-0xFF3F without a length, tile-parts holding only an SOT, MCT on fewer than three components (ignored), components mixing reversible and irreversible transforms, channels of different bit depths (shallower ones are scaled to the deepest, `jp2_bpcc`), pclr/cmap/cdef boxes outside jp2h, YCCK (EnumCS 13).
- It does not apply ICC profiles and leaves CIELab untouched; `opj_decompress` applies ICC through lcms and also guesses sYCC for raw three-component codestreams with subsampled chroma (a command line convention, not in T.800), which we do not.

### JPEG XL

#### libjxl (`cjxl`, `djxl`)
- `scripts/verify_jxl_libjxl.py` encodes with `cjxl` under 38 option sets (lossless at effort 1 to 9, modular with predictors, group sizes, squeeze, palette, patches, progressive modes, faster decoding; lossy distance 0.5 to 8, effort 3 to 7, EPF, gaborish, noise, photon noise, dots, resampling, group order) and decodes with ours and `djxl`. Lossless files are identical; lossy files differ by at most 1/255 (mean 0.26), for small RGB, RGBA and a 1200 px photo.
#### jxl-oxide / zune-jpegxl
- Vendored pieces, see `LICENSE_THIRD_PARTY`.

### AVIF / AV1

#### libavif (`avifdec`)
- `scripts/verify_avif_libavif.py` encodes with `avifenc` under 25 option sets (lossless, quality, speed, 4:4:4/4:2:2/4:2:0/4:0:0, 8/10/12 bit, limited range, several CICP triples, grid, tiles, tune, sharp YUV, alpha quality, irot, imir) and compares ours with `avifdec`. 4:4:4 and 4:0:0 files and the lossless ones are identical or within 1/255 (the YUV to RGB rounding); `irot`/`imir` differences are avifdec ignoring the transforms.
- Chroma upsampling: libavif's default (`-u automatic`) is bilinear, we replicate the chroma samples (nearest), as libheif does for HEIC. Against `avifdec -u nearest` we are within 1/255; against the default 4:2:0 and 4:2:2 photos differ by up to 8/255 (mean 0.2). Both are allowed by the specifications; bilinear would need libyuv's exact kernels to match bit for bit.
- `avifdec` ignores `irot` and `clap` when writing PNG, so rotated files must be compared after applying the transform ourselves.
- A single alpha item shared by two grid tiles (`color_grid_alpha_item_shared_in_auxl.avif`): libavif drops the alpha; we apply it. The AVIF spec is silent about alpha shared across tiles; the MIAF per-tile `auxl` reading supports our behaviour (`docs/TODO.md` keeps the item until decided).
- The AVIF spec forbids transformative properties on grid input tiles, yet the clap crop for oversized tiles is a HEIF case we handle for both containers (unverified for AVIF grids).

#### dav1d / rav1d
- rav1d is vendored; dav1d is the reference for AV1 pixels in the benchmarks.

### HEIF / HEIC

#### libheif 1.23.7 with libde265
- Built locally by `scripts/build_heif_reference.sh` into `tmp/tools/prefix`; `scripts/compare_tree.py` uses `heif-dec` and picks the primary image index from `heif-info` (heif-dec writes every image of a file).
- Two real bugs of ours were found with it and fixed: grid tiles coded larger than the grid tile size must be trimmed with their own `clap` (10-bit `grid.heic` now matches), and `unci` items carry RGB, so the `nclx` matrix must not be applied.
- `transforms-odd.heic` and `transforms-alpha.heic` (odd `clap`, then `irot`/`imir`) differ from libheif by a mean of 13/255. Checked by rewriting the properties: without transforms we match libheif (0.1/255); our rotated and mirrored output is an exact permutation of that, while libheif's is not (difference 38 summed over channels for a mirror alone, same for a rotation alone). libheif transforms the 4:2:0 planes before upsampling, so on odd dimensions the chroma moves by one luma sample relative to the luma. We transform after the conversion, which keeps chroma and luma aligned; the standard leaves the output of non-essential transformative properties to the reader, so we keep our behaviour (`docs/DECISIONS.md`). Even-sized files are identical.
- `C005.heic` and `invalid_id.heic`: the primary item is the `thmb` thumbnail of another image; libheif returns the main image. ISO/IEC 23008-12 only recommends against such files; we now follow libheif (pixels match within rounding).
- Grids: the standard requires equal tile sizes and a canvas covered by `rows*columns` tiles, trimmed right and bottom; cropping oversized tiles by their `clap` is lenient behaviour shared with libheif.
- Extras libheif has that we lack: HEIC with JPEG 2000 and VVC payloads, HTJ2K, `unci` with brotli/zlib compression, depth and gain-map handling, sequences (`msf1`) with inter prediction, encoding.

#### imazen-heic / zune-heic
- Fuzz samples from zune-heic (`transforms-odd`, `transforms-alpha`) are among our open differences.

### TIFF

- ExtraSamples 1 (associated, premultiplied alpha, what OpenImageIO and Photoshop write): the `tiff` crate and libtiff hand the stored samples out; ImageMagick and oiiotool `--unpremult` divide by alpha. We now divide too (our `Image` alpha is straight). The `tiff` crate based differential test unassociates its reference for the `-associated` corpus files.
- CMYK with an unassociated alpha sample (`hpredict_cmyk.tiff`): ImageMagick returns RGBA, we used to drop the alpha and now return RGBA. Associated alpha on CMYK is still dropped.
- RGB with four samples and no ExtraSamples tag: libtiff and ImageMagick treat the fourth sample as unspecified, not alpha (`cropping - uncropped original.exr.tiff` has zeros in it); we now drop it.
- JPEG-compressed YCbCr: libtiff converts to RGB inside libjpeg and ignores ReferenceBlackWhite; we did apply it to the converted RGB (fixed). Other YCbCr files match `tiff2rgba` within 2/255; ImageMagick ignores the luma coefficients, so `-bt709` files differ from it.
- CIELab: `tiff2rgba` differs from us by up to 27/255, ImageMagick by up to 4/255; the whitepoint and the transfer function are not specified by TIFF, so neither is wrong.
- 32-bit float: the float API keeps the stored values (premultiplied for ExtraSamples 1); the integer API reduces to 16 bit and unassociates.
- The TIFF 6.0 and Adobe Technical Note 3 texts decide predictor behaviour (see `LICENSE_THIRD_PARTY`).

### EXR

- Alpha is premultiplied by definition. oiiotool unpremultiplies on request. Data window versus display window decides the canvas size; the survey saw SIZE verdicts when readers use the display window.

### Not covered by any reference decoder

- HEIC with JPEG 2000 payload, brotli/zlib-compressed `unci`, the cgohlke sequence files.
