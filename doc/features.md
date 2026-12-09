# Features

Every format, function and adapter is behind its own Cargo feature (`default = []`).

| feature | what |
|---|---|
| `common` | JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, TGA, QOI, PNM, HDR, OpenEXR, DDS, JPEG XL, AVIF, HEIF |
| `professional` | lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, DICOM RLE, FITS, DPX, Cineon, PSD, MIFF, NRRD, MAT, Bio-Rad, PGX |
| `uncommon` | farbfeld, PCX, SGI, Sun, WBMP, XBM, XPM, XWD, ICNS, AVS, MTV, VIFF, RLA, Softimage, Utah RLE, PIX, KTX, VTF, PKM, Palm, OTB, CUT, Xcursor, MSP, GIMP pattern and brush, FLI |
| `retro` | HRZ, Amiga ILBM, Sixel, Atari Degas and NEOchrome, GEM, ZX Spectrum, PlayStation TIM, C64 Koala, Art Studio and Doodle, MSX, MacPaint |
| `raw` | the own clean-room camera RAW decoder (`doc/raw_own.md`) |
| `resize` | `Image::resize` through `fast_image_resize` |
| `proc` | `imageproc`-like processing in `imgalifier::proc`: morphology, perspective/affine warps, connected components and contours, drawing (`Canvas`), Canny, Harris and FAST corners, Hough lines, template matching, distance transform, integral image, Otsu and adaptive thresholds |
| `image-rs` | conversions between `Image` and `image::DynamicImage` |
| `dicom-rs` | adapters that back the pixel data codecs of `dicom-rs` (the `dicom` module with frame codecs needs no feature) |
| `metadata` | changing EXIF tags (tag table with names and types), XMP properties and IPTC datasets; listing and stripping metadata need only the format's own feature |
| `catch-panics` | a panic inside a codec becomes `Error::Panic` instead of unwinding (off by default; the size limits are always on, `Limits::none()` removes them) |
| `all` | every format and `raw`; functions and adapters (`resize`, `metadata`, `image-rs`, `dicom-rs`) and `catch-panics` are separate |

## Published crate

The published package leaves out `bench/`, `fuzz/`, `verify/`, `corpuss/`, `tmp/`, `scripts/`, the generated `tests/corpus/` and two fuzz fixtures derived from third-party samples (`exclude` in `Cargo.toml`). The reference implementations (`zune-jpeg`, `openjp2`, `jxl-oxide`, `png`, `tiff`, `rawler` and others) are dependencies of `verify/`, a separate crate with its own `Cargo.lock`; the library has no dev-dependencies.

## Using it in Czkawka

Instead of `libheif_rs::integration::image::register_all_decoding_hooks()`, decode with `imgalifier::decode` (features `heif`, `avif`) and turn the result into an `image::DynamicImage` with `DynamicImage::from(image)` (feature `image-rs`). Orientation (`irot`/`imir`) is already applied, like with libheif. Threads are a runtime choice, not a feature (see `DECISIONS.md`).
