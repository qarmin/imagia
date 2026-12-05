# Benchmark report

Source: ultrafast.csv, 1952 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column.

## Problems

145 rows with status error, limit_hit, timeout or mismatch.

| status | mode | format | file | operation | implementation | threads | note |
|---|---|---|---|---|---|---|---|
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x63f76851ef40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5e682a63df40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5acdd8154040] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwaa.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwab.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwaa.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwab.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a6af7ec2800] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | ico | bench_corpus/ico/src00-2048x1536-cur-hotspot.cur | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | ultrafast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5576af020b40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-colormapped.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-gray-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-gray.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-origin-top.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-palette.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgb-15bit.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgb-extension-area.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgb-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgba-extension-alpha.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgba-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-rgba.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tga | bench_corpus/tga/src00-2048x1536-uncompressed-rgb.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5806a4692900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x565923622900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x64d449640900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x580e83508940] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x6107ae28f940] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x612cfd43c900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5cee7aae4900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x633293a7dbc0] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5fcbffc54bc0] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/webp @ 0x594a737152c0] [dec:webp @ 0x594a73717b40] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x6525dac87bc0] Task finished with error code: -22 (Invalid argument) |
| mismatch | ultrafast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 1 | psnr 12.7 |
| mismatch | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 1 | psnr 31.7 |
| mismatch | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 1 | psnr 31.7 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 1 | psnr 21.8 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | ultrafast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 1 | psnr 6.1 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 1 | psnr 6.5 |
| mismatch | ultrafast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 1 | psnr 18.2 |
| mismatch | ultrafast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 1 | psnr 7.4 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-cmyk.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 1 | psnr 13.9 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 1 | psnr 11.4 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 1 | psnr 11.8 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-magick-ycck.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.1 |
| mismatch | ultrafast | jpeg | bench_corpus/jpeg/src00-2048x1536-pillow-cmyk-adobe.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-gray-16bit-lossless.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 4.3 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 1 | psnr 14.8 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 1 | psnr 8.7 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 8.9 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 1 | psnr 9.2 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier-j2k-own [decode] | 1 | psnr 9.2 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 1 | psnr 9.2 |
| mismatch | ultrafast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | ultrafast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 1 | psnr 10.1 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 1 | psnr 7.2 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 1 | psnr 7.1 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 1 | psnr 7.1 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 1 | psnr 32.4 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 1 | psnr 32.4 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 1 | psnr 32.4 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 1 | psnr 3.9 |

## Mode ultrafast

### avif decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 98.7 | 1.00 | - |
| avifdec | external | yes | 1 | 0 | - | - | tool_missing 1 |
| magick | external | partial | 1 | 27 | 114.1 | 1.00 | mismatch 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 27 | 98.7 | magick (1t) | 114.1 | 0.87 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): avifdec (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### avs decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 7.4 | 1.00 | - |
| magick | external | partial | 1 | 2 | 39.9 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 2 | 7.4 | magick (1t) | 39.9 | 0.19 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### bmp decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 17.0 | 1.00 | - |
| ffmpeg | external | yes | 1 | 24 | 70.3 | 1.00 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 14.8 | 0.99 | error 2 |
| magick | external | partial | 1 | 26 | 49.7 | 1.00 | mismatch 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 26 | 17.0 | image (1t) | 16.3 | 1.04 | 2 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### bmp encode (bmp-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 5.0 | 0.98 | - |
| ffmpeg | external | yes | 1 | 3 | 134.7 | 0.99 | - |
| magick | external | partial | 1 | 3 | 78.8 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 5.0 | magick (1t) | 78.8 | 0.06 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### cineon decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 19.1 | 1.00 | - |
| magick | external | partial | 1 | 7 | 182.6 | 1.00 | mismatch 7 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 7 | 19.1 | magick (1t) | 182.6 | 0.10 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### dcx decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 41.0 | 1.00 | - |
| magick | external | partial | 1 | 1 | 110.9 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 1 | 41.0 | magick (1t) | 110.9 | 0.37 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### dds decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 24.1 | 1.00 | - |
| ffmpeg | external | yes | 1 | 8 | 70.4 | 1.00 | - |
| image | external | no | 1 | 5 | 15.1 | 0.99 | error 3 |
| magick | external | partial | 1 | 8 | 61.9 | 1.00 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 8 | 24.1 | image (1t) | 26.3 | 0.92 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### dds encode (dds-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 19.4 | 1.00 | - |
| magick | external | partial | 1 | 3 | 208.5 | 0.97 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 19.4 | magick (1t) | 208.5 | 0.09 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### dpx decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 17.9 | 1.00 | - |
| ffmpeg | external | yes | 1 | 9 | 85.9 | 1.00 | error 1 |
| magick | external | partial | 1 | 10 | 48.8 | 1.00 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 10 | 17.9 | magick (1t) | 48.8 | 0.37 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### exr decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 104.7 | 0.99 | error 4 |
| ffmpeg | external | yes | 1 | 28 | 126.8 | 1.00 | - |
| image | external | no | 1 | 26 | 112.6 | 1.00 | error 2 |
| magick | external | partial | 1 | 27 | 87.5 | 1.00 | error 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 24 | 104.7 | magick (1t) | 86.1 | 1.22 | 1 | slower |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### farbfeld decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 13.1 | 1.00 | - |
| image | external | no | 1 | 2 | 28.2 | 1.00 | - |
| magick | external | partial | 1 | 2 | 43.8 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 2 | 13.1 | image (1t) | 28.2 | 0.46 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### farbfeld encode (farbfeld-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 44.7 | 1.00 | - |
| magick | external | partial | 1 | 3 | 93.5 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 44.7 | magick (1t) | 93.5 | 0.48 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### fits decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.5 | 1.00 | - |
| ffmpeg | external | yes | 1 | 5 | 61.1 | 1.00 | error 1, mismatch 1 |
| magick | external | partial | 1 | 6 | 51.1 | 1.00 | mismatch 2 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 6 | 19.5 | magick (1t) | 51.1 | 0.38 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### gif decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 19.8 | 0.99 | - |
| ffmpeg | external | yes | 1 | 15 | 67.6 | 1.00 | mismatch 1 |
| image | external | no | 1 | 15 | 21.8 | 0.99 | - |
| magick | external | partial | 1 | 15 | 61.5 | 0.99 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 15 | 19.8 | image (1t) | 21.8 | 0.91 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### hdr decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 58.6 | 1.00 | - |
| image | external | no | 1 | 3 | 73.4 | 1.00 | - |
| magick | external | partial | 1 | 3 | 80.9 | 1.00 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 58.6 | image (1t) | 73.4 | 0.80 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### heif decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 174.2 | 1.00 | - |
| heif-dec | external | partial | 1 | 0 | - | - | tool_missing 1 |
| magick | external | partial | 1 | 12 | 196.3 | 1.00 | mismatch 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 12 | 174.2 | magick (1t) | 196.3 | 0.89 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): heif-dec (threads_requested 1, mt_capable partial); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### htj2k decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 59.1 | 0.99 | - |
| ojph_expand | external | no | 1 | 0 | - | - | tool_missing 1 |
| opj_decompress | external | yes | 1 | 0 | - | - | tool_missing 1 |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): opj_decompress (threads_requested 1, mt_capable yes).

### htj2k encode (htj2k-lossless)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 52.1 | 1.00 | - |
| ojph_compress | external | no | 1 | 0 | - | - | tool_missing 1 |

### ico decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 0.95 | - |
| image | external | no | 1 | 3 | 0.2 | 0.94 | error 1 |
| magick | external | partial | 1 | 4 | 6.0 | 0.97 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 4 | 0.2 | image (1t) | 0.4 | 0.49 | 2 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### jpeg decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 18.9 | 0.99 | - |
| djpeg | external | no | 1 | 24 | 21.4 | 0.99 | - |
| ffmpeg | external | yes | 1 | 24 | 71.3 | 1.00 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 26.5 | 1.00 | mismatch 3 |
| magick | external | partial | 1 | 24 | 61.8 | 0.98 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |
| zune-jpeg | external | no | 1 | 24 | 15.7 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 24 | 18.9 | zune-jpeg (1t) | 15.4 | 1.23 | 3 | slower |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### jpeg encode-lossy (jpeg-baseline)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.9 | 1.00 | - |
| cjpeg | external | no | 1 | 3 | 12.7 | 0.98 | - |
| cjpegli | external | yes | 1 | 0 | - | - | tool_missing 1 |
| jpeg-encoder | external | no | 1 | 3 | 24.3 | 1.00 | - |
| magick | external | partial | 1 | 3 | 100.0 | 1.00 | - |
| mozjpeg-rs | external | no | 1 | 3 | 132.4 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 7.9 | cjpeg (1t) | 12.7 | 0.62 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): cjpegli (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### jpeg encode-lossy (jpeg-optimized)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 21.3 | 1.00 | - |
| cjpeg -optimize | external | no | 1 | 3 | 27.7 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 21.3 | cjpeg -optimize (1t) | 27.7 | 0.77 | 0 |  |

### jpeg encode-lossy (jpeg-progressive)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 95.4 | 1.00 | - |
| cjpeg -progressive | external | no | 1 | 3 | 57.1 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 95.4 | cjpeg -progressive (1t) | 57.1 | 1.67 | 0 | slower |

### jpeg-lossless decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 64.1 | 1.00 | - |

### jpeg-ls decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 107.4 | 1.00 | - |
| codecsls | external | no | 1 | 2 | 56.2 | 1.00 | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 49.2 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 2 | 107.4 | dcmnorm-jpegls (1t) | 49.2 | 2.18 | 2 | **SLOWER over 2x** |

### jpeg-ls encode (jpeg-ls-lossless)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 289.9 | 1.00 | - |

### jpeg2000 decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 30 | 421.8 | 1.00 | mismatch 1 |
| imgalifier-j2k-own | own | yes | 1 | 30 | 563.8 | 1.00 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 516.4 | 1.00 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 279.4 | 1.00 | mismatch 2 |
| magick | external | partial | 1 | 30 | 295.3 | 1.00 | mismatch 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |
| openjp2 | dependency | partial | 1 | 30 | 393.7 | 1.00 | - |
| opj_decompress | external | yes | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 30 | 421.8 | hayro-jpeg2000 (1t) | 274.0 | 1.54 | 3 | slower |
| imgalifier-j2k-own | 1 | 30 | 563.8 | hayro-jpeg2000 (1t) | 274.0 | 2.06 | 25 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial); openjp2 (threads_requested 1, mt_capable partial); opj_decompress (threads_requested 1, mt_capable yes).

### jpeg2000 encode (jpeg2000-lossless)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 441.4 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 1086 | 1.00 | - |
| magick | external | partial | 1 | 3 | 452.5 | 1.00 | - |
| opj_compress | external | yes | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 441.4 | magick (1t) | 452.5 | 0.98 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); opj_compress (threads_requested 1, mt_capable yes).

### jxl decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 28 | 355.0 | 1.00 | - |
| imgalifier-jxl-own | own | yes | 1 | 28 | 535.3 | 1.00 | - |
| djxl | external | yes | 1 | 25 | 187.0 | 0.99 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 335.0 | 1.00 | - |
| magick | external | partial | 1 | 0 | - | 0.94 | error 28 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 28 | 355.0 | djxl (1t) | 185.3 | 1.92 | 12 | slower |
| imgalifier-jxl-own | 1 | 28 | 535.3 | djxl (1t) | 185.3 | 2.89 | 16 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): djxl (threads_requested 1, mt_capable yes); jxl-oxide (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### jxl encode (jxl-lossless)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 58.1 | 1.00 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 476.7 | 1.00 | - |
| jxl-encoder | external | yes | 1 | 3 | 354.3 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 58.1 | jxl-encoder (1t) | 354.3 | 0.16 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): cjxl -e 3 (threads_requested 1, mt_capable yes); jxl-encoder (threads_requested 1, mt_capable yes).

### miff decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 24.6 | 1.00 | - |
| magick | external | partial | 1 | 8 | 56.4 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 8 | 24.6 | magick (1t) | 56.4 | 0.44 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### miff encode (miff-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 9.0 | 1.00 | - |
| magick | external | partial | 1 | 3 | 78.0 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 9.0 | magick (1t) | 78.0 | 0.12 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### mtv decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.8 | 1.00 | - |
| magick | external | partial | 1 | 1 | 37.0 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 1 | 4.8 | magick (1t) | 37.0 | 0.13 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### pcx decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 21.1 | 0.99 | - |
| ffmpeg | external | yes | 1 | 5 | 67.5 | 1.00 | error 1 |
| magick | external | partial | 1 | 6 | 89.6 | 1.00 | mismatch 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 6 | 21.1 | ffmpeg (1t) | 76.1 | 0.28 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### pcx encode (pcx-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 31.8 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 151.1 | 1.00 | - |
| magick | external | partial | 1 | 3 | 137.4 | 0.98 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 31.8 | magick (1t) | 133.5 | 0.24 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### pix decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 69.9 | 1.00 | - |
| magick | external | partial | 1 | 1 | 60.5 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 1 | 69.9 | magick (1t) | 60.5 | 1.16 | 0 | slower |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### png decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 42.2 | 1.00 | - |
| ffmpeg | external | yes | 1 | 42 | 106.7 | 1.00 | - |
| magick | external | partial | 1 | 42 | 64.2 | 1.00 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |
| png | external | no | 1 | 42 | 17.1 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 42 | 42.2 | png (1t) | 17.1 | 2.46 | 32 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### png encode (png-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 206.8 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 706.4 | 1.00 | - |
| magick | external | partial | 1 | 3 | 1434 | 1.00 | - |
| png | external | no | 1 | 3 | 230.9 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 206.8 | png (1t) | 230.9 | 0.90 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### png encode (png-optimized)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| oxipng | external | yes | 1 | 0 | - | - | tool_missing 1 |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): oxipng (threads_requested 1, mt_capable yes).

### pnm decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 13.8 | 0.99 | - |
| ffmpeg | external | yes | 1 | 26 | 82.4 | 1.00 | - |
| image | external | no | 1 | 19 | 18.4 | 0.99 | error 7 |
| magick | external | partial | 1 | 26 | 50.7 | 0.99 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 26 | 13.8 | image (1t) | 24.2 | 0.57 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### pnm encode (pnm-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 5.0 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 134.3 | 0.99 | - |
| magick | external | partial | 1 | 3 | 83.2 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 5.0 | magick (1t) | 83.2 | 0.06 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### psd decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 23.2 | 1.00 | - |
| magick | external | partial | 1 | 7 | 75.0 | 0.98 | mismatch 1 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 7 | 23.2 | magick (1t) | 75.0 | 0.31 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### psd encode (psd-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 59.7 | 1.00 | - |
| magick | external | partial | 1 | 3 | 499.3 | 0.99 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 59.7 | magick (1t) | 499.3 | 0.12 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### qoi decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 32.3 | 1.00 | - |
| ffmpeg | external | yes | 1 | 4 | 74.3 | 1.00 | - |
| image | external | no | 1 | 4 | 25.5 | 1.00 | - |
| magick | external | partial | 1 | 4 | 74.3 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 4 | 32.3 | image (1t) | 25.5 | 1.27 | 0 | slower |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### qoi encode (qoi-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 39.2 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 174.5 | 1.00 | - |
| magick | external | partial | 1 | 3 | 118.5 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 39.2 | magick (1t) | 118.5 | 0.33 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### sgi decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 37.0 | 0.99 | - |
| ffmpeg | external | yes | 1 | 6 | 73.6 | 1.00 | - |
| magick | external | partial | 1 | 6 | 59.2 | 0.95 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 6 | 37.0 | ffmpeg (1t) | 58.5 | 0.63 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### sgi encode (sgi-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 50.1 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 177.7 | 1.00 | - |
| magick | external | partial | 1 | 3 | 105.1 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 50.1 | magick (1t) | 105.1 | 0.48 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### sun decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 20.0 | 0.96 | - |
| ffmpeg | external | yes | 1 | 6 | 57.0 | 0.99 | - |
| magick | external | partial | 1 | 6 | 48.0 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 6 | 20.0 | magick (1t) | 48.0 | 0.42 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### sun encode (sun-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 12.7 | 1.00 | - |
| magick | external | partial | 1 | 3 | 83.3 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 12.7 | magick (1t) | 83.3 | 0.15 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### tga decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 15.5 | 0.99 | - |
| ffmpeg | external | yes | 1 | 12 | 62.6 | 1.00 | - |
| image | external | no | 1 | 0 | - | 0.97 | error 12 |
| magick | external | partial | 1 | 12 | 57.0 | 1.00 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 12 | 15.5 | magick (1t) | 55.4 | 0.28 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### tga encode (tga-default)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 12.6 | 0.98 | - |
| ffmpeg | external | yes | 1 | 3 | 153.3 | 1.00 | - |
| magick | external | partial | 1 | 3 | 121.0 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 12.6 | magick (1t) | 121.0 | 0.10 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### tiff decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 34.9 | 1.00 | mismatch 6 |
| ffmpeg | external | yes | 1 | 37 | 66.8 | 1.00 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 48.0 | 1.00 | mismatch 7 |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |
| tiff | external | no | 1 | 35 | 13.5 | 0.99 | error 9 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 44 | 34.9 | tiff (1t) | 17.1 | 2.04 | 18 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### tiff encode (tiff-deflate)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 561.7 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 367.9 | 1.00 | - |
| magick | external | partial | 1 | 3 | 882.0 | 1.00 | - |
| tiff | external | no | 1 | 3 | 106.4 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 561.7 | tiff (1t) | 106.4 | 5.28 | 3 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### viff decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 10.1 | 1.00 | - |
| magick | external | partial | 1 | 3 | 66.6 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 10.1 | magick (1t) | 66.6 | 0.15 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### wbmp decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 5.4 | 0.99 | - |
| magick | external | partial | 1 | 1 | 67.3 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 1 | 5.4 | magick (1t) | 67.3 | 0.08 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### webp decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 50.9 | 1.00 | - |
| dwebp | external | partial | 1 | 0 | - | - | tool_missing 1 |
| ffmpeg | external | yes | 1 | 34 | 102.4 | 1.00 | error 4 |
| image-webp | dependency | no | 1 | 38 | 34.1 | 1.00 | - |
| magick | external | partial | 1 | 38 | 60.1 | 0.99 | - |
| oiiotool | external | partial | 1 | 0 | - | - | tool_missing 1 |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 38 | 50.9 | image-webp (1t) | 34.0 | 1.50 | 4 | slower |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): dwebp (threads_requested 1, mt_capable partial); ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial); oiiotool (threads_requested 1, mt_capable partial).

### webp encode (webp-lossless)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 3234 | 1.00 | - |
| cwebp -lossless | external | partial | 1 | 0 | - | - | tool_missing 1 |
| ffmpeg | external | yes | 1 | 3 | 1685 | 1.00 | - |
| image-webp | dependency | no | 1 | 3 | 39.0 | 1.00 | - |
| magick | external | partial | 1 | 3 | 1628 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 3234 | image-webp (1t) | 39.0 | 82.85 | 3 | **SLOWER over 2x** |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): cwebp -lossless (threads_requested 1, mt_capable partial); ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### webp encode-lossy (webp-lossy)

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 65.8 | 1.00 | - |
| cwebp -q 75 | external | partial | 1 | 0 | - | - | tool_missing 1 |
| ffmpeg | external | yes | 1 | 3 | 354.5 | 1.00 | - |
| magick | external | partial | 1 | 3 | 299.5 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 3 | 65.8 | magick (1t) | 299.5 | 0.22 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): cwebp -q 75 (threads_requested 1, mt_capable partial); ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

### xbm decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 10.7 | 0.99 | - |
| magick | external | partial | 1 | 1 | 51.8 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 1 | 10.7 | magick (1t) | 51.8 | 0.21 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### xpm decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 43.0 | 1.00 | - |
| magick | external | partial | 1 | 4 | 133.8 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 4 | 43.0 | magick (1t) | 133.8 | 0.32 | 0 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): magick (threads_requested 1, mt_capable partial).

### xwd decode

| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 40.6 | 1.00 | - |
| ffmpeg | external | yes | 1 | 4 | 55.1 | 1.00 | - |
| magick | external | partial | 1 | 4 | 58.9 | 1.00 | - |

Ours against the fastest comparable reference per file (ratio above 1 = ours slower):

| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |
|---|---|---|---|---|---|---|---|---|
| imgalifier | 1 | 4 | 40.6 | ffmpeg (1t) | 54.9 | 0.74 | 1 |  |

Not comparable with the multi-thread rows of ours (only a one-thread row exists): ffmpeg (threads_requested 1, mt_capable yes); magick (threads_requested 1, mt_capable partial).

Tool missing: avifdec (avif), cjpegli (jpeg), cwebp -lossless (webp), cwebp -q 75 (webp), dwebp (webp), heif-dec (heif), oiiotool (avif), oiiotool (bmp), oiiotool (dds), oiiotool (dpx), oiiotool (exr), oiiotool (fits), oiiotool (gif), oiiotool (hdr), oiiotool (heif), oiiotool (ico), oiiotool (jpeg), oiiotool (jpeg2000), oiiotool (png), oiiotool (pnm), oiiotool (psd), oiiotool (tga), oiiotool (tiff), oiiotool (webp), ojph_compress (htj2k), ojph_expand (htj2k), opj_compress (jpeg2000), opj_decompress (htj2k), opj_decompress (jpeg2000), oxipng (png).

Ultrafast timings were taken with several jobs running at once (shared caches, memory bandwidth, turbo clocks): use them to find crashes, mismatches and large gaps, not for exact ratios.

