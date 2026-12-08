# Features

Every format and operation is behind its own Cargo feature (`default = []`).

| feature | what |
|---|---|
| `common` | JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, TGA, QOI, PNM, HDR, OpenEXR, DDS, JPEG XL, AVIF, HEIF |
| `professional` | lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, DICOM RLE, FITS, DPX, Cineon, PSD, MIFF, NRRD, MAT, Bio-Rad, PGX |
| `uncommon` | farbfeld, PCX, SGI, Sun, WBMP, XBM, XPM, XWD, ICNS, AVS, MTV, VIFF, RLA, Softimage, Utah RLE, PIX, KTX, VTF, PKM, Palm, OTB, CUT, Xcursor, MSP, GIMP pattern and brush, FLI |
| `retro` | HRZ, Amiga ILBM, Sixel, Atari Degas and NEOchrome, GEM, ZX Spectrum, PlayStation TIM, C64 Koala, Art Studio and Doodle, MSX, MacPaint |
| `raw`, `resize` | the own clean-room camera RAW decoder (`doc/raw_own.md`); `Image::resize` through `fast_image_resize` |
| `image`, `dicom-rs` | conversions for the `image` crate and decoding hooks, adapters for `dicom-rs` |
| `metadata` | changing EXIF tags (tag table with names and types), XMP properties and IPTC datasets; listing and stripping metadata need only the format's own feature |
| `catch-panics` | a panic inside a codec becomes `Error::Panic` instead of unwinding (off by default; the size limits are always on, `Limits::none()` removes them) |
| `all` | everything above except `catch-panics` |

## Published crate

The published package leaves out `bench/`, `fuzz/`, `corpuss/`, `tmp/`, `scripts/`, the generated `tests/corpus/` and two fuzz fixtures derived from third-party samples (`exclude` in `Cargo.toml`). `zune-jpeg`, `zune-core`, `openjp2` and `jxl-oxide` are dev-dependencies used as test references.

## Using it in Czkawka

Instead of `libheif_rs::integration::image::register_all_decoding_hooks()`, decode with `imgalifier::decode` (features `heif`, `avif`) and turn the result into an `image::DynamicImage` with `DynamicImage::from(image)` (feature `image`). Orientation (`irot`/`imir`) is already applied, like with libheif. Threads are a runtime choice, not a feature (see `DECISIONS.md`).
