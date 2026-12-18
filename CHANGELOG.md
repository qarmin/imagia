## Version 0.3.0 - 18.12.2026r

### Core
- Lossy WebP encoder with rate-distortion mode and level choice, much closer in size to `cwebp` at equal quality
- Lossless WebP encoder chooses copies by price (also for palette images), runs on threads with output independent of the thread count
- `Encode::JpegTrellis` and `Encode::JpegProgressiveTrellis`, rate-distortion optimised JPEG quantisation (about 8 to 14 percent smaller at equal PSNR)
- JPEG XL lossy encoder with rANS coding, per-block quantisers, Gaborish, EPF and larger DCTs, new `Encode::JxlLosslessWp`, both using threads
- PNG level 11 with an own deflate as small as zopflipng, smarter automatic level choice
- OpenEXR DWAA and DWAB encoder (`ExrCompression::DwaaWith`, `DwabWith`), BC6H endpoint refinement, better Bayer demosaic for camera raw
- `Decode::partial` with `Extent` for EXR, HDR, DPX and bottom-up BMP and TGA
- `Decode::strict` checks many more formats and structures (HEIF/AVIF boxes, TIFF sub-IFDs, JPEG 2000, ICNS, ICO, lossless JPEG, EXR, HDR, DPX), new cheap `Decode::check` for file finders
- Codecs report the kind of damage (`Truncated`, `BadChecksum`, ...) explicitly instead of it being guessed from the message
- ICC rendering intents (`to_srgb_with`, `convert_profile_with`, `Decode::rendering_intent`), black point compensation and gray profiles through `B2A`
- EXIF, XMP, ICC and CICP can be listed, embedded and removed in HEIF/AVIF image sequences
- DICOM: Planar Configuration 1, Explicit VR Big Endian and Palette Color frames, new feature `dicom-object` with `dicom_rs::display` that returns a display-ready frame of a parsed dataset (breaking: `FrameShape` has a new field `planar`)
- SVG: `transform-box`, CSS selectors and at-rules (`:has()`, `@supports`, `var()`, attribute operators), text direction and `bidi-override`, `text-transform`, `font-variant-caps`, `text-decoration-style`, marker fixes
- `imagia::Filter` is available at the crate root, files written by ffmpeg are detected and read

### CLI
- `resize` and `fit` honour `--threads`, new encoders `JpegTrellis`, `JpegProgressiveTrellis` and `JxlLosslessWp`

## Version 0.2.0 - 12.12.2026r

- Initial version of imaga - alternative of image-rs

## Version 0.1.0 - 03.11.2026r

- Initial release
