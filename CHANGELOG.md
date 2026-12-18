## Version 0.3.0 - 18.12.2026r

### Core
- **Breaking:** removed the less popular formats (FITS, Cineon, MIFF, NRRD, MAT, Bio-Rad, PGX, farbfeld, PCX, SGI, Sun, WBMP, XBM, XPM, XWD, AVS, KTX, VTF, ASTC and the retro and rare raster formats); decoders for other formats can be added with `register_decoder` - https://github.com/qarmin/imagia/pull/14
- AVIF encoder (8 and 10 bit, alpha) with the vendored pure Rust `rav1e` - https://github.com/qarmin/imagia/pull/14
- Own SVG renderer rewritten and extended (CSS, colour fonts, `context-fill`, `transform-box`, filters, much faster) - https://github.com/qarmin/imagia/pull/13
- `imagia::proc` (imageproc-like processing), many more image operations, FloatImage operations, quantised PNG and GIF encoders (median cut, NeuQuant) - https://github.com/qarmin/imagia/pull/13
- IPTC read, embed and edit, physical resolution, `Decode::to_srgb` for CMYK, `colour_space` classification - https://github.com/qarmin/imagia/pull/13
- `png_raw` (scanlines in the file's own colour model for repair tools), `YuvImage` for JPEG, lower MSRV (1.96) - https://github.com/qarmin/imagia/pull/12
- JPEG: any chroma sampling, CMYK/YCCK, DCT scaling 3/8 to 7/8, `Decode::partial` of lossless and hierarchical files - https://github.com/qarmin/imagia/pull/15
- `Decode::repair` and `imagia repair` rewrite a damaged file as a valid one, more accurate damage extents - https://github.com/qarmin/imagia/pull/15
- JPEG 2000 and HTJ2K encoder gets precincts, byte budget, quality layers and tile-parts, parallel code blocks - https://github.com/qarmin/imagia/pull/15
- BigTIFF metadata, `convert_profile` between ICC profiles, threaded resize, faster PNG, better Zstandard encoder - https://github.com/qarmin/imagia/pull/15
- Lossy WebP encoder with rate-distortion mode and level choice, much closer in size to `cwebp` at equal quality - https://github.com/qarmin/imagia/pull/16
- Lossless WebP encoder chooses copies by price (also for palette images) and runs on threads with output independent of their number - https://github.com/qarmin/imagia/pull/16
- `Encode::JpegTrellis` and `Encode::JpegProgressiveTrellis`, rate-distortion optimised JPEG quantisation (about 8 to 14 percent smaller at equal PSNR) - https://github.com/qarmin/imagia/pull/16
- JPEG XL lossy encoder (rANS, per-block quantisers, Gaborish, EPF, larger DCTs, threads) and new `Encode::JxlLosslessWp` - https://github.com/qarmin/imagia/pull/16
- PNG level 11 with an own deflate as small as zopflipng, smarter automatic level choice - https://github.com/qarmin/imagia/pull/16
- OpenEXR DWAA and DWAB encoder, BC6H endpoint refinement, better Bayer demosaic for camera raw - https://github.com/qarmin/imagia/pull/16
- `Decode::partial` with `Extent` for EXR, HDR, DPX and bottom-up BMP and TGA; much stricter `Decode::strict`, new cheap `Decode::check` for file finders - https://github.com/qarmin/imagia/pull/16
- Codecs report the kind of damage (`Truncated`, `BadChecksum`, ...) explicitly instead of it being guessed from the message - https://github.com/qarmin/imagia/pull/16
- ICC rendering intents (`to_srgb_with`, `convert_profile_with`, `Decode::rendering_intent`) and black point compensation - https://github.com/qarmin/imagia/pull/16
- EXIF, XMP, ICC and CICP can be listed, embedded and removed in HEIF/AVIF image sequences - https://github.com/qarmin/imagia/pull/16
- DICOM: Planar Configuration 1, Explicit VR Big Endian and Palette Color frames, new feature `dicom-object` with `dicom_rs::display` (breaking: `FrameShape` has a new field `planar`) - https://github.com/qarmin/imagia/pull/16
- SVG: CSS selectors and at-rules (`:has()`, `@supports`, `var()`), text direction and bidi, `text-transform`, `text-decoration-style` and more - https://github.com/qarmin/imagia/pull/16
- `imagia::Filter` at the crate root, files written by ffmpeg are detected and read - https://github.com/qarmin/imagia/pull/16

### CLI
- `process` subcommand and SVG font options - https://github.com/qarmin/imagia/pull/13
- `repair` subcommand and new JPEG 2000 and CMYK options - https://github.com/qarmin/imagia/pull/15
- `resize` and `fit` honour `--threads`, new encoders `JpegTrellis`, `JpegProgressiveTrellis` and `JxlLosslessWp` - https://github.com/qarmin/imagia/pull/16

## Version 0.2.0 - 12.12.2026r

- Initial version of imaga - alternative of image-rs

## Version 0.1.0 - 03.11.2026r

- Initial release
