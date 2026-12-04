# Features

Every format and operation is behind its own Cargo feature (`default = []`).

| feature | what |
|---|---|
| `jpeg`, `jpeg-lossless`, `jpeg-ls`, `jpeg2000`, `htj2k`, `jxl`, `rle` | the DICOM-relevant codecs |
| `png`, `tiff`, `webp` | common web and photo formats |
| `qoi`, `farbfeld`, `pnm`, `bmp`, `tga`, `gif`, `ico`, `pcx`, `sgi`, `sun`, `wbmp`, `xbm`, `xpm`, `xwd`, `miff`, `icns`, `pgx`, `hdr`, `exr`, `fits`, `dpx`, `dds`, `psd`, `avs` | simple raster formats (group `simple`) |
| `heif`, `avif` | HEIC/HEIF (own container and HEVC decoder) and AVIF (vendored rav1d) |
| `raw` | camera RAW through rawler |
| `resize` | `Image::resize` through fast_image_resize |
| `image` | conversions to and from the `image` crate and `register_decoding_hooks()` for HEIC and AVIF |
| `threads` | splits grid tiles and the colour conversion over `Limits::max_threads` threads |
| `dicom`, `photo`, `simple`, `all` | groups |
