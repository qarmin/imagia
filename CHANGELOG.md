## Version 0.4.1 - 22.12.2026r

### Core
- Every format feature implies `alloc` and every feature that needs `std` (`svg`, `avif`, `heif`, `jxl`, `resize`, `raw`, `proc`, `rayon`, `catch-panics`, `dicom-rs`) implies `std`, so `default-features = false` with a single feature builds instead of stopping with a compile error

## Version 0.4.0 - 22.12.2026r

### Core
- **Breaking:** new `Format::Custom` (reported by `info` for files read by a registered decoder, not in `Format::ALL`) and `FormatGroup::Custom`; exhaustive matches over `Format` and `FormatGroup` need a new arm
- `CustomDecoder` gets the optional methods `info`, `frame_count`, `frames`, `decode_float` and `format_name`, used by `imagia::info`, `frame_count`, `Decode::frames`, `decode_float` and the new `imagia::custom_format_name`; `CustomInfo` is exported
- `imagia::bcn` (BC1 to BC7 block codecs, feature `dds`) and `imagia::zstd` (`compress`, `decompress`, `decompress_partial`) are public
- New feature `zstd` (the Zstandard codec without TIFF)
- New crate `imagia-extras` with the formats removed in 0.3 (decoders and encoders, one feature per format, `register_all`), plus KTX/KTX2, VTF, ASTC and PKM/ETC texture formats

## Version 0.3.0 - 18.12.2026r

### Core
- **Breaking:** removed the less popular formats (FITS, Cineon, MIFF, NRRD, MAT, Bio-Rad, PGX, farbfeld, PCX, SGI, Sun, WBMP, XBM, XPM, XWD, AVS, KTX, VTF, ASTC and the retro and rare raster formats); decoders for other formats can be added with `register_decoder`
- AVIF encoder (8 and 10 bit, alpha) with the vendored pure Rust `rav1e`
- Own SVG renderer rewritten and extended (CSS, colour fonts, `context-fill`, `transform-box`, filters, much faster)
- `imagia::proc` (imageproc-like processing), many more image operations, FloatImage operations, quantised PNG and GIF encoders (median cut, NeuQuant)
- IPTC read, embed and edit, physical resolution, `Decode::to_srgb` for CMYK, `colour_space` classification
- `png_raw` (scanlines in the file's own colour model for repair tools), `YuvImage` for JPEG, lower MSRV (1.96)
- JPEG: any chroma sampling, CMYK/YCCK, DCT scaling 3/8 to 7/8, `Decode::partial` of lossless and hierarchical files
- `Decode::repair` and `imagia repair` rewrite a damaged file as a valid one, more accurate damage extents
- JPEG 2000 and HTJ2K encoder gets precincts, byte budget, quality layers and tile-parts, parallel code blocks
- BigTIFF metadata, `convert_profile` between ICC profiles, threaded resize, faster PNG, better Zstandard encoder
- Lossy WebP encoder with rate-distortion mode and level choice, much closer in size to `cwebp` at equal quality
- Lossless WebP encoder chooses copies by price (also for palette images) and runs on threads with output independent of their number
- `Encode::JpegTrellis` and `Encode::JpegProgressiveTrellis`, rate-distortion optimised JPEG quantisation (about 8 to 14 percent smaller at equal PSNR)
- JPEG XL lossy encoder (rANS, per-block quantisers, Gaborish, EPF, larger DCTs, threads) and new `Encode::JxlLosslessWp`
- PNG level 11 with an own deflate as small as zopflipng, smarter automatic level choice
- OpenEXR DWAA and DWAB encoder, BC6H endpoint refinement, better Bayer demosaic for camera raw
- `Decode::partial` with `Extent` for EXR, HDR, DPX and bottom-up BMP and TGA; much stricter `Decode::strict`, new cheap `Decode::check` for file finders
- Codecs report the kind of damage (`Truncated`, `BadChecksum`, ...) explicitly instead of it being guessed from the message
- ICC rendering intents (`to_srgb_with`, `convert_profile_with`, `Decode::rendering_intent`) and black point compensation
- EXIF, XMP, ICC and CICP can be listed, embedded and removed in HEIF/AVIF image sequences
- DICOM: Planar Configuration 1, Explicit VR Big Endian and Palette Color frames, new feature `dicom-object` with `dicom_rs::display` (breaking: `FrameShape` has a new field `planar`)
- SVG: CSS selectors and at-rules (`:has()`, `@supports`, `var()`), text direction and bidi, `text-transform`, `text-decoration-style` and more
- `imagia::Filter` at the crate root, files written by ffmpeg are detected and read

### CLI
- `process` subcommand and SVG font options
- `repair` subcommand and new JPEG 2000 and CMYK options
- `resize` and `fit` honour `--threads`, new encoders `JpegTrellis`, `JpegProgressiveTrellis` and `JxlLosslessWp`

## Version 0.2.0 - 12.12.2026r

- Initial version of imaga - alternative of image-rs

## Version 0.1.0 - 03.11.2026r

- Initial release
