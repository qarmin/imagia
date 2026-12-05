# Features

Every format and operation is behind its own Cargo feature (`default = []`).

| feature | what |
|---|---|
| `jpeg`, `jpeg-lossless`, `jpeg-ls`, `jpeg2000`, `htj2k`, `jxl`, `rle` | JPEG family, JPEG 2000, JPEG XL, DICOM RLE |
| `png`, `tiff`, `webp` | common web and photo formats |
| `qoi`, `farbfeld`, `pnm`, `bmp`, `tga`, `gif`, `ico`, `pcx`, `sgi`, `sun`, `wbmp`, `xbm`, `xpm`, `xwd`, `miff`, `icns`, `pgx`, `hdr`, `exr`, `fits`, `dpx`, `dds`, `psd`, `avs` | simple raster formats (group `simple`) |
| `heif`, `avif` | HEIC/HEIF (own container and HEVC decoder) and AVIF (vendored rav1d) |
| `raw` | camera RAW through rawler |
| `resize` | `Image::resize` through fast_image_resize |
| `image` | conversions to and from the `image` crate and `register_decoding_hooks()` for HEIC and AVIF |
| `dicom`, `photo`, `simple`, `all` | groups |

## Published crate

The published package leaves out `bench/`, `fuzz/`, `references/`, `corpuss/`, `tmp/`, `scripts/`, the generated `tests/corpus/` and two fuzz fixtures derived from third-party samples (`exclude` in `Cargo.toml`). `zune-jpeg`, `zune-core`, `openjp2` and `jxl-oxide` are dev-dependencies used as test references.

## Using it in Czkawka

Replace `libheif_rs::integration::image::register_all_decoding_hooks()` with `imgalifier::codecs::heif::register_decoding_hooks()` (features `heif`, `image`) and `imgalifier::codecs::avif::register_decoding_hooks()` (features `avif`, `image`). Orientation (`irot`/`imir`) is already applied, like with libheif. Threads are a runtime choice, not a feature (see `DECISIONS.md`).
