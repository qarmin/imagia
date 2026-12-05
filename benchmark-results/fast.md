# Benchmark report

Source: fast.csv, 4983 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (37): pnm encode 0.06 (magick), bmp encode 0.07 (ppmtobmp), dds encode 0.09 (magick), tga encode 0.10 (magick), miff encode 0.11 (magick), psd encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), viff decode 0.14 (magick), avs decode 0.16 (magick), jxl-lossless encode 0.17 (jxl-encoder), webp-lossy encode-lossy 0.22 (magick), sun encode 0.22 (pnmtorast), tga decode 0.29 (ffmpeg), psd decode 0.35 (magick), pcx encode 0.37 (ppmtopcx), dpx decode 0.39 (magick), miff decode 0.42 (magick), fits decode 0.42 (magick), dcx decode 0.46 (pillow), farbfeld encode 0.47 (magick), farbfeld decode 0.49 (image), ico decode 0.56 (image), jpeg-baseline encode-lossy 0.61 (cjpeg), pnm decode 0.62 (image), sgi encode 0.63 (pnmtosgi), jpeg-optimized encode-lossy 0.70 (cjpeg -optimize), pcx decode 0.71 (pcxtoppm), jpeg-ls-lossless encode 0.72 (ffmpeg), png-optimized encode 0.75 (oxipng), wbmp decode 0.77 (wbmptopbm), qoi encode 0.79 (pamtoqoi), hdr decode 0.81 (image), heif decode 0.88 (magick), avif decode 0.89 (magick), png encode 0.90 (png), gif decode 0.93 (image), xbm decode 0.93 (xbmtopbm)
- **On par** (3): sgi decode 0.96 (sgitopnm), dds decode 1.03 (image), xwd decode 1.05 (xwdtopnm)
- **Slower** (18): bmp decode 1.14 (image), pix decode 1.15 (magick), xpm decode 1.16 (xpmtoppm), jpeg-lossless decode 1.20 (djpeg (libjpeg-turbo 3)), jpeg decode 1.21 (zune-jpeg), exr decode 1.26 (magick), sun decode 1.41 (rasttopnm), qoi decode 1.42 (image), webp decode 1.49 (image-webp), jpeg-progressive encode-lossy 1.53 (cjpeg -progressive), jpeg2000-lossless encode 1.74 (magick), tiff decode 1.98 (tiff), jpeg2000 decode 2.16 (hayro-jpeg2000), jpeg-ls decode 2.17 (dcmnorm-jpegls), png decode 2.47 (png), jxl decode 3.18 (djxl), tiff-deflate encode 5.20 (tiff), webp-lossless encode 68.42 (image-webp)

### imgalifier, 4 threads

- **Faster** (25): jxl-lossless encode 0.10 (cjxl -e 3), viff decode 0.14 (magick), mtv decode 0.14 (mtvtoppm), avs decode 0.16 (magick), tga decode 0.31 (ffmpeg), png-optimized encode 0.33 (oxipng), png encode 0.33 (png), psd decode 0.33 (magick), dpx decode 0.36 (magick), miff decode 0.44 (magick), fits decode 0.45 (magick), dcx decode 0.47 (pillow), farbfeld decode 0.50 (image), avif decode 0.56 (magick), ico decode 0.57 (image), jpeg-baseline encode-lossy 0.60 (cjpeg), pnm decode 0.62 (image), pcx decode 0.73 (pcxtoppm), dds decode 0.76 (image), jpeg-optimized encode-lossy 0.76 (cjpeg -optimize), hdr decode 0.81 (image), wbmp decode 0.86 (wbmptopbm), heif decode 0.87 (magick), gif decode 0.92 (image), xbm decode 0.93 (xbmtopbm)
- **On par** (2): sgi decode 0.96 (sgitopnm), exr decode 1.02 (magick)
- **Slower** (18): xwd decode 1.06 (xwdtopnm), pix decode 1.09 (magick), xpm decode 1.13 (xpmtoppm), bmp decode 1.15 (image), jpeg2000-lossless encode 1.16 (magick), jpeg2000 decode 1.17 (hayro-jpeg2000), jpeg-lossless decode 1.26 (djpeg (libjpeg-turbo 3)), jpeg decode 1.26 (zune-jpeg), tiff-deflate encode 1.38 (tiff), sun decode 1.44 (rasttopnm), qoi decode 1.46 (image), webp decode 1.48 (image-webp), tiff decode 1.51 (tiff), jpeg-progressive encode-lossy 1.53 (cjpeg -progressive), png decode 1.91 (png), jpeg-ls decode 2.21 (dcmnorm-jpegls), jxl decode 3.17 (djxl), webp-lossless encode 37.22 (image-webp)

### imgalifier, 24 threads

- **Faster** (26): jxl-lossless encode 0.09 (cjxl -e 3), png-optimized encode 0.14 (oxipng), mtv decode 0.14 (mtvtoppm), viff decode 0.16 (magick), avs decode 0.18 (magick), png encode 0.18 (png), tga decode 0.29 (magick), psd decode 0.35 (magick), dpx decode 0.38 (magick), fits decode 0.42 (magick), miff decode 0.43 (magick), tiff-deflate encode 0.43 (tiff), dcx decode 0.46 (pillow), farbfeld decode 0.57 (image), avif decode 0.58 (magick), ico decode 0.58 (image), pnm decode 0.59 (image), jpeg-baseline encode-lossy 0.61 (cjpeg), dds decode 0.68 (image), jpeg-optimized encode-lossy 0.73 (cjpeg -optimize), pcx decode 0.76 (pcxtoppm), wbmp decode 0.81 (wbmptopbm), heif decode 0.89 (magick), hdr decode 0.89 (image), xbm decode 0.90 (xbmtopbm), exr decode 0.92 (magick)
- **On par** (3): jpeg2000-lossless encode 0.95 (magick), gif decode 0.95 (image), sgi decode 0.96 (sgitopnm)
- **Slower** (16): xpm decode 1.08 (xpmtoppm), pix decode 1.11 (magick), xwd decode 1.14 (xwdtopnm), jpeg-lossless decode 1.17 (djpeg (libjpeg-turbo 3)), bmp decode 1.26 (image), jpeg decode 1.27 (zune-jpeg), sun decode 1.31 (rasttopnm), tiff decode 1.33 (tiff), qoi decode 1.45 (image), webp decode 1.51 (image-webp), jpeg-progressive encode-lossy 1.56 (cjpeg -progressive), jpeg2000 decode 1.64 (hayro-jpeg2000), png decode 1.87 (png), jpeg-ls decode 2.24 (dcmnorm-jpegls), jxl decode 7.02 (djxl), webp-lossless encode 38.97 (image-webp)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 89.3 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 27 | 100.4 | 1.12 | 1.00 | - | exact 11, psnr>=12.7 16 | mismatch 1 |
| imgalifier | wrapper | partial | 4 | 27 | 58.6 | 0.66 | 1.88 | - | - | - |
| magick | external | partial | 4 | 27 | 103.7 | 1.16 | 1.00 | - | exact 11, psnr>=12.7 16 | mismatch 1 |
| imgalifier | wrapper | partial | 24 | 27 | 58.7 | 0.66 | 2.47 | - | - | - |
| magick | external | partial | 24 | 27 | 101.4 | 1.13 | 1.08 | - | exact 11, psnr>=12.7 16 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 5.9 | 1.00 | 0.82 | - | - | - |
| avstopam | external | no | 1 | 2 | 55.7 | 9.46 | 1.00 | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 35.9 | 6.10 | 1.00 | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 6.0 | 1.02 | 1.00 | - | - | - |
| magick | external | partial | 4 | 2 | 36.6 | 6.23 | 1.00 | - | exact 2 | - |
| imgalifier | own | partial | 24 | 2 | 6.4 | 1.09 | 0.99 | - | - | - |
| magick | external | partial | 24 | 2 | 35.4 | 6.02 | 1.23 | - | exact 2 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 14.1 | 1.00 | 0.94 | - | exact 22, psnr>=51.2 2 | - |
| bmptopnm | external | no | 1 | 24 | 16.0 | 1.18 | 0.98 | - | exact 22, psnr>=51.2 2 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 52.6 | 3.88 | 1.00 | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 11.6 | 0.85 | 0.99 | - | - | error 2 |
| magick | external | partial | 1 | 26 | 42.7 | 3.03 | 1.00 | - | exact 21, psnr>=31.7 3 | mismatch 1 |
| imgalifier | own | partial | 4 | 26 | 14.2 | 1.01 | 1.01 | - | exact 22, psnr>=51.2 2 | - |
| ffmpeg | external | yes | 4 | 24 | 49.5 | 3.65 | 1.05 | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| magick | external | partial | 4 | 26 | 43.1 | 3.06 | 1.00 | - | exact 21, psnr>=31.7 3 | mismatch 1 |
| imgalifier | own | partial | 24 | 26 | 15.5 | 1.10 | 1.01 | - | exact 22, psnr>=51.2 2 | - |
| ffmpeg | external | yes | 24 | 24 | 53.7 | 3.96 | 1.10 | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| magick | external | partial | 24 | 26 | 39.8 | 2.82 | 1.26 | - | exact 21, psnr>=31.7 3 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 127.0 | 27.81 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 77.3 | 16.93 | 1.00 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 68.8 | 15.06 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 126.7 | 27.74 | 1.04 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 80.9 | 17.71 | 0.98 | 1.173 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 129.5 | 28.37 | 1.03 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 74.9 | 16.41 | 1.00 | 1.173 | exact 3 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 17.4 | 1.00 | 0.86 | - | - | - |
| magick | external | partial | 1 | 7 | 166.4 | 9.59 | 1.00 | - | psnr>=21.8 7 | mismatch 7 |
| imgalifier | own | partial | 4 | 7 | 18.1 | 1.04 | 1.00 | - | - | - |
| magick | external | partial | 4 | 7 | 169.3 | 9.76 | 1.00 | - | psnr>=21.8 7 | mismatch 7 |
| imgalifier | own | partial | 24 | 7 | 17.1 | 0.99 | 1.00 | - | - | - |
| magick | external | partial | 24 | 7 | 116.3 | 6.70 | 1.65 | - | psnr>=21.8 7 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 37.7 | 1.00 | 0.94 | - | - | - |
| magick | external | partial | 1 | 1 | 103.0 | 2.73 | 1.00 | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 82.5 | 2.19 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 38.6 | 1.02 | 1.00 | - | - | - |
| magick | external | partial | 4 | 1 | 94.1 | 2.50 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 24 | 1 | 38.1 | 1.01 | 1.00 | - | - | - |
| magick | external | partial | 24 | 1 | 85.1 | 2.26 | 1.22 | - | exact 1 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 21.3 | 1.00 | 0.94 | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 54.5 | 2.56 | 1.00 | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 11.8 | 0.68 | 0.98 | - | - | error 3 |
| magick | external | partial | 1 | 8 | 56.2 | 2.64 | 0.99 | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 265.1 | 12.45 | 1.00 | - | psnr>=52.3 5 | - |
| imgalifier | own | partial | 4 | 8 | 15.5 | 0.73 | 1.24 | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 4 | 8 | 50.6 | 2.38 | 1.07 | - | psnr>=52.4 5 | - |
| magick | external | partial | 4 | 8 | 57.0 | 2.68 | 1.00 | - | psnr>=52.3 5 | - |
| imgalifier | own | partial | 24 | 8 | 14.1 | 0.66 | 1.79 | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 24 | 8 | 53.9 | 2.53 | 1.18 | - | psnr>=52.4 5 | - |
| magick | external | partial | 24 | 8 | 48.6 | 2.28 | 1.39 | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 17.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 196.4 | 11.09 | 1.00 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 4 | 3 | 196.3 | 11.09 | 1.00 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 24 | 3 | 195.3 | 11.03 | 1.00 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 16.1 | 1.00 | 0.86 | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 70.1 | 4.76 | 1.00 | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 1 | 10 | 41.7 | 2.59 | 1.00 | - | exact 5, psnr>=48.1 5 | - |
| imgalifier | own | partial | 4 | 10 | 16.2 | 1.01 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 9 | 68.0 | 4.62 | 1.08 | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 4 | 10 | 45.4 | 2.83 | 1.00 | - | exact 5, psnr>=48.1 5 | - |
| imgalifier | own | partial | 24 | 10 | 16.0 | 0.99 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 9 | 71.2 | 4.84 | 1.16 | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 24 | 10 | 42.5 | 2.64 | 1.17 | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 101.4 | 1.00 | 0.90 | - | exact 14, psnr>=51.6 8 | error 4 |
| ffmpeg | external | yes | 1 | 28 | 114.8 | 1.09 | 1.00 | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 105.6 | 0.90 | 1.00 | - | - | error 2 |
| magick | external | partial | 1 | 27 | 82.3 | 0.80 | 1.00 | - | exact 6, psnr>=50.1 20 | error 1 |
| imgalifier | own | partial | 4 | 24 | 82.1 | 0.81 | 1.34 | - | exact 14, psnr>=51.6 8 | error 4 |
| ffmpeg | external | yes | 4 | 28 | 99.5 | 0.93 | 1.19 | - | psnr>=51.9 26 | - |
| magick | external | partial | 4 | 27 | 83.5 | 0.81 | 1.00 | - | exact 6, psnr>=50.1 20 | error 1 |
| imgalifier | own | partial | 24 | 24 | 74.0 | 0.73 | 1.74 | - | exact 14, psnr>=51.6 8 | error 4 |
| ffmpeg | external | yes | 24 | 28 | 112.3 | 1.05 | 1.37 | - | psnr>=51.9 26 | - |
| magick | external | partial | 24 | 27 | 82.0 | 0.79 | 1.09 | - | exact 6, psnr>=50.1 20 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 10.5 | 1.00 | 0.82 | - | exact 2 | - |
| image | external | no | 1 | 2 | 21.5 | 2.04 | 1.00 | - | - | - |
| magick | external | partial | 1 | 2 | 38.2 | 3.64 | 0.99 | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 10.7 | 1.02 | 1.00 | - | exact 2 | - |
| magick | external | partial | 4 | 2 | 36.2 | 3.44 | 1.00 | - | exact 2 | - |
| imgalifier | own | partial | 24 | 2 | 12.1 | 1.15 | 1.00 | - | exact 2 | - |
| magick | external | partial | 24 | 2 | 37.0 | 3.52 | 1.21 | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 42.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 91.3 | 2.14 | 0.98 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 92.5 | 2.17 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 92.4 | 2.17 | 1.00 | 1.000 | exact 3 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 18.6 | 1.00 | 0.88 | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 53.4 | 2.84 | 1.00 | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 52.2 | 2.80 | 1.00 | - | psnr>=5.6 6 | mismatch 6 |
| magick | external | partial | 1 | 6 | 49.1 | 2.63 | 1.00 | - | exact 4, psnr>=0.0 2 | mismatch 2 |
| imgalifier | own | partial | 4 | 6 | 18.3 | 0.98 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 48.5 | 2.58 | 1.08 | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| magick | external | partial | 4 | 6 | 49.8 | 2.67 | 1.00 | - | exact 4, psnr>=0.0 2 | mismatch 2 |
| imgalifier | own | partial | 24 | 6 | 18.4 | 0.99 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 5 | 54.7 | 2.91 | 1.13 | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| magick | external | partial | 24 | 6 | 50.1 | 2.69 | 1.11 | - | exact 4, psnr>=0.0 2 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 17.9 | 1.00 | 0.99 | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 56.4 | 3.15 | 1.00 | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| image | external | no | 1 | 15 | 19.3 | 1.07 | 1.00 | - | - | - |
| magick | external | partial | 1 | 15 | 55.9 | 3.12 | 1.00 | - | exact 15 | - |
| imgalifier | own | partial | 4 | 15 | 17.8 | 0.99 | 1.00 | - | exact 15 | - |
| ffmpeg | external | yes | 4 | 15 | 52.6 | 2.93 | 1.08 | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| magick | external | partial | 4 | 15 | 57.4 | 3.20 | 1.00 | - | exact 15 | - |
| imgalifier | own | partial | 24 | 15 | 18.4 | 1.02 | 1.00 | - | exact 15 | - |
| ffmpeg | external | yes | 24 | 15 | 56.9 | 3.17 | 1.14 | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| magick | external | partial | 24 | 15 | 54.6 | 3.05 | 1.17 | - | exact 15 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 51.9 | 1.00 | 0.97 | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 64.0 | 1.23 | 1.00 | - | - | - |
| magick | external | partial | 1 | 3 | 72.6 | 1.40 | 1.00 | - | psnr>=51.4 3 | - |
| imgalifier | own | partial | 4 | 3 | 52.1 | 1.00 | 1.00 | - | psnr>=55.1 3 | - |
| magick | external | partial | 4 | 3 | 73.4 | 1.41 | 1.00 | - | psnr>=51.4 3 | - |
| imgalifier | own | partial | 24 | 3 | 56.9 | 1.10 | 1.00 | - | psnr>=55.1 3 | - |
| magick | external | partial | 24 | 3 | 73.7 | 1.42 | 1.10 | - | psnr>=51.4 3 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 164.8 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 12 | 185.4 | 1.13 | 1.00 | - | exact 4, psnr>=7.4 8 | mismatch 1 |
| imgalifier | own | partial | 4 | 12 | 164.2 | 1.00 | 1.02 | - | - | - |
| magick | external | partial | 4 | 12 | 187.0 | 1.13 | 1.01 | - | exact 4, psnr>=7.4 8 | mismatch 1 |
| imgalifier | own | partial | 24 | 12 | 168.9 | 1.02 | 1.05 | - | - | - |
| magick | external | partial | 24 | 12 | 188.9 | 1.15 | 1.05 | - | exact 4, psnr>=7.4 8 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 56.5 | 1.00 | 0.97 | - | - | - |
| imgalifier | wrapper | partial | 4 | 8 | 52.2 | 0.92 | 1.08 | - | - | - |
| imgalifier | wrapper | partial | 24 | 8 | 57.5 | 1.02 | 1.00 | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 47.0 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 47.3 | 1.01 | 1.05 | 1.000 | exact 3 | - |
| imgalifier | wrapper | partial | 24 | 3 | 47.7 | 1.01 | 1.06 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.87 | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.56 | 0.93 | - | - | error 1 |
| magick | external | partial | 1 | 4 | 4.7 | 19.70 | 0.97 | - | exact 3 | - |
| imgalifier | own | partial | 4 | 4 | 0.2 | 0.94 | 0.95 | - | exact 3 | - |
| magick | external | partial | 4 | 4 | 3.8 | 15.75 | 0.96 | - | exact 3 | - |
| imgalifier | own | partial | 24 | 4 | 0.2 | 0.97 | 0.95 | - | exact 3 | - |
| magick | external | partial | 24 | 4 | 4.0 | 16.56 | 0.97 | - | exact 3 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 16.4 | 1.00 | 0.99 | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 19.1 | 1.16 | 0.99 | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 57.5 | 3.50 | 1.00 | - | psnr>=11.4 20 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 22.2 | 1.35 | 1.00 | - | psnr>=7.1 24 | mismatch 3 |
| magick | external | partial | 1 | 24 | 54.9 | 3.34 | 0.99 | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 13.9 | 0.84 | 0.99 | - | - | - |
| imgalifier | own | partial | 4 | 24 | 17.1 | 1.04 | 1.03 | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 4 | 24 | 56.4 | 3.44 | 1.05 | - | psnr>=11.4 20 | mismatch 7 |
| magick | external | partial | 4 | 24 | 55.8 | 3.40 | 1.00 | - | exact 24 | - |
| imgalifier | own | partial | 24 | 24 | 17.3 | 1.05 | 1.08 | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 24 | 24 | 60.0 | 3.66 | 1.11 | - | psnr>=11.4 20 | mismatch 7 |
| magick | external | partial | 24 | 24 | 51.7 | 3.15 | 1.24 | - | exact 24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.4 | 1.00 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 12.2 | 1.64 | 0.98 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 23.9 | 3.21 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 96.2 | 12.92 | 1.00 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 127.2 | 17.09 | 1.00 | 0.664 | psnr>=42.2 3 | - |
| imgalifier | own | partial | 4 | 3 | 7.3 | 0.99 | 1.10 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 4 | 3 | 98.1 | 13.18 | 1.00 | 0.961 | psnr>=42.6 3 | - |
| imgalifier | own | partial | 24 | 3 | 7.5 | 1.00 | 1.10 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 24 | 3 | 97.6 | 13.11 | 1.04 | 0.961 | psnr>=42.6 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 19.1 | 1.00 | 0.99 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 27.2 | 1.42 | 0.97 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 20.8 | 1.09 | 1.09 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 24 | 3 | 20.0 | 1.04 | 1.07 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 79.5 | 1.00 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 52.0 | 0.65 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 79.8 | 1.00 | 1.12 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 24 | 3 | 81.1 | 1.02 | 1.13 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 61.6 | 1.00 | 0.98 | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 51.5 | 0.84 | 1.00 | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 100.7 | 1.63 | 1.00 | - | psnr>=13.1 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 1 | 64.6 | 1.05 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 99.2 | 1.61 | 1.02 | - | psnr>=13.1 1 | mismatch 1 |
| imgalifier | own | partial | 24 | 1 | 60.1 | 0.97 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 1 | 105.9 | 1.72 | 1.03 | - | psnr>=13.1 1 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 104.0 | 1.00 | 0.99 | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 55.1 | 0.53 | 1.00 | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 48.0 | 0.46 | 1.00 | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 214.4 | 2.06 | 1.00 | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 106.2 | 1.02 | 1.00 | - | exact 2 | - |
| ffmpeg | external | yes | 4 | 2 | 218.0 | 2.10 | 1.01 | - | exact 2 | - |
| imgalifier | own | partial | 24 | 2 | 107.4 | 1.03 | 1.00 | - | exact 2 | - |
| ffmpeg | external | yes | 24 | 2 | 229.4 | 2.21 | 1.02 | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 284.5 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 397.2 | 1.40 | 1.00 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 410.9 | 1.44 | 1.01 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 408.2 | 1.43 | 1.01 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 30 | 552.4 | 1.00 | 1.00 | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 483.4 | 0.88 | 1.00 | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 259.5 | 0.47 | 1.00 | - | exact 25, psnr>=4.3 5 | mismatch 2 |
| magick | external | partial | 1 | 30 | 276.7 | 0.50 | 1.00 | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 371.8 | 0.67 | 1.00 | - | - | - |
| imgalifier | own | partial | 4 | 30 | 300.8 | 0.54 | 1.61 | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 4 | 30 | 504.2 | 0.91 | 1.00 | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| magick | external | partial | 4 | 30 | 281.3 | 0.51 | 1.00 | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 4 | 30 | 387.5 | 0.70 | 1.00 | - | - | - |
| imgalifier | wrapper | partial | 24 | 30 | 420.1 | 0.76 | 1.00 | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| ffmpeg | external | yes | 24 | 30 | 511.5 | 0.93 | 1.00 | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| magick | external | partial | 24 | 30 | 279.2 | 0.51 | 1.03 | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 24 | 30 | 386.7 | 0.70 | 1.00 | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 759.4 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1033 | 1.36 | 1.00 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 435.6 | 0.57 | 1.00 | 1.000 | psnr>=91.7 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 515.1 | 0.68 | 2.16 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 2198 | 2.90 | 5.64 | 1.765 | exact 3 | - |
| magick | external | partial | 4 | 3 | 443.9 | 0.58 | 1.00 | 1.000 | psnr>=91.7 3 | - |
| imgalifier | wrapper | partial | 24 | 3 | 422.2 | 0.56 | 1.01 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 2210 | 2.91 | 5.31 | 1.765 | exact 3 | - |
| magick | external | partial | 24 | 3 | 443.5 | 0.58 | 1.00 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 531.8 | 1.00 | 1.00 | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 25 | 167.5 | 0.29 | 1.00 | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 305.3 | 0.57 | 1.00 | - | - | - |
| imgalifier | own | partial | 4 | 28 | 226.3 | 0.43 | 3.08 | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 4 | 25 | 71.7 | 0.12 | 2.77 | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 4 | 28 | 152.4 | 0.29 | 3.62 | - | - | - |
| imgalifier | wrapper | partial | 24 | 28 | 337.1 | 0.63 | 1.65 | - | exact 28 | - |
| djxl | external | yes | 24 | 25 | 48.8 | 0.08 | 8.41 | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 24 | 28 | 113.2 | 0.21 | 5.44 | - | - | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 55.8 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 451.3 | 8.08 | 1.00 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 337.3 | 6.04 | 1.00 | 1.107 | - | - |
| imgalifier | own | yes | 4 | 3 | 20.8 | 0.37 | 3.28 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 198.7 | 3.56 | 2.49 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 4 | 3 | 341.6 | 6.12 | 1.02 | 1.107 | - | - |
| imgalifier | own | yes | 24 | 3 | 13.4 | 0.24 | 1.59 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 24 | 3 | 143.7 | 2.57 | 5.64 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 24 | 3 | 336.0 | 6.02 | 1.02 | 1.107 | - | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 21.0 | 1.00 | 0.91 | - | - | - |
| magick | external | partial | 1 | 8 | 50.0 | 2.38 | 1.00 | - | exact 8 | - |
| imgalifier | own | partial | 4 | 8 | 22.0 | 1.05 | 1.00 | - | - | - |
| magick | external | partial | 4 | 8 | 50.4 | 2.40 | 1.00 | - | exact 8 | - |
| imgalifier | own | partial | 24 | 8 | 21.4 | 1.02 | 1.00 | - | - | - |
| magick | external | partial | 24 | 8 | 49.9 | 2.37 | 1.16 | - | exact 8 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 7.9 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 73.6 | 9.30 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 76.6 | 9.68 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 77.4 | 9.78 | 1.00 | 1.000 | exact 3 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 3.7 | 1.00 | 0.81 | - | - | - |
| magick | external | partial | 1 | 1 | 31.6 | 8.59 | 0.99 | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 28.4 | 7.70 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 4.0 | 1.08 | 0.99 | - | - | - |
| magick | external | partial | 4 | 1 | 32.1 | 8.72 | 0.99 | - | exact 1 | - |
| imgalifier | own | partial | 24 | 1 | 4.0 | 1.08 | 0.99 | - | - | - |
| magick | external | partial | 24 | 1 | 30.6 | 8.32 | 1.27 | - | exact 1 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.3 | 1.00 | 0.94 | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 55.4 | 3.39 | 1.00 | - | exact 5 | error 1 |
| magick | external | partial | 1 | 6 | 84.2 | 4.35 | 1.00 | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 22.8 | 1.18 | 0.99 | - | exact 5, psnr>=12.6 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 6 | 19.7 | 1.02 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 52.9 | 3.24 | 1.03 | - | exact 5 | error 1 |
| magick | external | partial | 4 | 6 | 82.5 | 4.27 | 1.00 | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| imgalifier | own | partial | 24 | 6 | 20.3 | 1.05 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 5 | 56.5 | 3.46 | 1.06 | - | exact 5 | error 1 |
| magick | external | partial | 24 | 6 | 73.6 | 3.81 | 1.33 | - | exact 5, psnr>=0.0 1 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 29.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 144.6 | 4.88 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 132.4 | 4.46 | 0.98 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 80.1 | 2.70 | 1.00 | 1.010 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 147.0 | 4.96 | 1.01 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 134.8 | 4.55 | 0.99 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 146.6 | 4.94 | 1.01 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 136.1 | 4.59 | 1.00 | 1.000 | exact 3 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 65.6 | 1.00 | 0.98 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 94.9 | 1.45 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 57.2 | 0.87 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 64.1 | 0.98 | 1.05 | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 100.3 | 1.53 | 1.00 | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 58.6 | 0.89 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 24 | 1 | 64.1 | 0.98 | 1.17 | - | - | - |
| ffmpeg | external | yes | 24 | 1 | 97.6 | 1.49 | 1.02 | - | exact 1 | - |
| magick | external | partial | 24 | 1 | 57.7 | 0.88 | 1.13 | - | exact 1 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 39.7 | 1.00 | 0.98 | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 95.7 | 2.41 | 1.00 | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 60.4 | 1.52 | 1.00 | - | exact 42 | - |
| png | external | no | 1 | 42 | 16.1 | 0.40 | 0.99 | - | - | - |
| imgalifier | own | partial | 4 | 42 | 30.8 | 0.77 | 1.15 | - | exact 42 | - |
| ffmpeg | external | yes | 4 | 42 | 92.8 | 2.33 | 1.05 | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 4 | 42 | 61.6 | 1.55 | 1.00 | - | exact 42 | - |
| imgalifier | own | partial | 24 | 42 | 30.0 | 0.76 | 1.34 | - | exact 42 | - |
| ffmpeg | external | yes | 24 | 42 | 98.5 | 2.48 | 1.10 | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 24 | 42 | 59.2 | 1.49 | 1.14 | - | exact 42 | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 198.0 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 681.7 | 3.44 | 1.00 | 0.963 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1381 | 6.97 | 1.00 | 0.893 | exact 3 | - |
| png | external | no | 1 | 3 | 221.2 | 1.12 | 1.00 | 0.896 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 73.7 | 0.37 | 1.92 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 689.7 | 3.48 | 1.00 | 0.963 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1374 | 6.94 | 1.00 | 0.893 | exact 3 | - |
| imgalifier | own | yes | 24 | 3 | 40.9 | 0.21 | 2.87 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 700.0 | 3.54 | 1.00 | 0.963 | exact 3 | - |
| magick | external | partial | 24 | 3 | 1363 | 6.88 | 1.02 | 0.893 | exact 3 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 1969 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8159 | 4.14 | 1.00 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2620 | 1.33 | 1.00 | 0.914 | exact 3 | tool_missing 1 |
| imgalifier | own | yes | 4 | 3 | 547.5 | 0.28 | 3.27 | 1.003 | exact 3 | - |
| oxipng | external | yes | 4 | 3 | 1669 | 0.85 | 1.49 | 0.914 | exact 3 | - |
| imgalifier | own | yes | 24 | 3 | 226.5 | 0.12 | 8.40 | 1.003 | exact 3 | - |
| oxipng | external | yes | 24 | 3 | 1621 | 0.82 | 1.53 | 0.914 | exact 3 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 12.6 | 1.00 | 0.87 | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 66.3 | 5.25 | 1.00 | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 15.2 | 1.61 | 0.99 | - | - | error 7 |
| magick | external | partial | 1 | 26 | 45.4 | 3.60 | 1.00 | - | exact 17, psnr>=52.5 2 | - |
| imgalifier | own | partial | 4 | 26 | 12.8 | 1.02 | 1.00 | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 4 | 26 | 62.3 | 4.93 | 1.08 | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 4 | 26 | 45.4 | 3.60 | 1.00 | - | exact 17, psnr>=52.5 2 | - |
| imgalifier | own | partial | 24 | 26 | 12.2 | 0.96 | 1.00 | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 24 | 26 | 65.9 | 5.22 | 1.16 | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 24 | 26 | 45.0 | 3.56 | 1.15 | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 128.0 | 28.86 | 1.00 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.9 | 17.34 | 1.00 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 128.0 | 28.86 | 1.02 | 1.442 | exact 3 | - |
| magick | external | partial | 4 | 3 | 77.8 | 17.54 | 1.00 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 134.4 | 30.29 | 1.02 | 1.442 | exact 3 | - |
| magick | external | partial | 24 | 3 | 79.4 | 17.91 | 1.00 | 1.442 | exact 3 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 20.9 | 1.00 | 0.86 | - | - | - |
| magick | external | partial | 1 | 7 | 63.1 | 3.02 | 1.00 | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| pillow | external | no | 1 | 6 | 81.6 | 4.15 | 1.00 | - | exact 5, psnr>=53.1 1 | error 1 |
| imgalifier | own | partial | 4 | 7 | 20.6 | 0.99 | 1.00 | - | - | - |
| magick | external | partial | 4 | 7 | 65.0 | 3.11 | 1.00 | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| imgalifier | own | partial | 24 | 7 | 20.5 | 0.98 | 1.00 | - | - | - |
| magick | external | partial | 24 | 7 | 59.3 | 2.84 | 1.21 | - | exact 5, psnr>=10.1 2 | mismatch 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 57.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 479.9 | 8.32 | 1.00 | 1.550 | exact 3 | - |
| magick | external | partial | 4 | 3 | 481.4 | 8.35 | 1.00 | 1.550 | exact 3 | - |
| magick | external | partial | 24 | 3 | 492.1 | 8.53 | 1.00 | 1.550 | exact 3 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 29.9 | 1.00 | 0.96 | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 63.6 | 2.13 | 1.00 | - | exact 4 | - |
| image | external | no | 1 | 4 | 21.1 | 0.71 | 1.00 | - | - | - |
| magick | external | partial | 1 | 4 | 69.9 | 2.34 | 1.00 | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 30.9 | 1.03 | 1.00 | - | exact 4 | - |
| ffmpeg | external | yes | 4 | 4 | 67.6 | 2.26 | 1.01 | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 71.0 | 2.37 | 1.00 | - | exact 4 | - |
| imgalifier | own | partial | 24 | 4 | 30.7 | 1.02 | 1.00 | - | exact 4 | - |
| ffmpeg | external | yes | 24 | 4 | 70.8 | 2.37 | 1.05 | - | exact 4 | - |
| magick | external | partial | 24 | 4 | 67.6 | 2.26 | 1.11 | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 178.1 | 4.74 | 0.96 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 113.7 | 3.03 | 1.00 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 47.4 | 1.26 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 178.4 | 4.75 | 1.03 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 114.9 | 3.06 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 178.2 | 4.75 | 1.03 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 115.6 | 3.08 | 1.00 | 1.000 | exact 3 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 33.9 | 1.00 | 0.93 | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 58.1 | 1.72 | 1.00 | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 47.0 | 1.39 | 1.00 | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 37.1 | 1.16 | 0.98 | - | exact 5 | error 1 |
| imgalifier | own | partial | 4 | 6 | 34.3 | 1.01 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 54.1 | 1.60 | 1.07 | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 4 | 6 | 48.7 | 1.44 | 1.03 | - | exact 6 | - |
| imgalifier | own | partial | 24 | 6 | 34.1 | 1.01 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 6 | 57.7 | 1.70 | 1.11 | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 24 | 6 | 46.8 | 1.38 | 1.74 | - | exact 6 | - |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 44.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 170.6 | 3.82 | 1.00 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 100.4 | 2.25 | 1.00 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 71.2 | 1.59 | 1.00 | 0.999 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 174.6 | 3.91 | 1.00 | 0.999 | exact 3 | - |
| magick | external | partial | 4 | 3 | 101.9 | 2.28 | 1.00 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 177.5 | 3.97 | 1.01 | 0.999 | exact 3 | - |
| magick | external | partial | 24 | 3 | 105.3 | 2.36 | 1.03 | 1.001 | exact 3 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 16.3 | 1.00 | 0.92 | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 45.1 | 2.77 | 1.00 | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 40.9 | 2.51 | 1.00 | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 11.6 | 0.71 | 0.99 | - | exact 6 | - |
| imgalifier | own | partial | 4 | 6 | 16.7 | 1.03 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 43.8 | 2.69 | 1.05 | - | exact 6 | - |
| magick | external | partial | 4 | 6 | 42.5 | 2.61 | 1.00 | - | exact 6 | - |
| imgalifier | own | partial | 24 | 6 | 15.2 | 0.93 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 6 | 45.5 | 2.79 | 1.09 | - | exact 6 | - |
| magick | external | partial | 24 | 6 | 37.5 | 2.30 | 1.27 | - | exact 6 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 10.0 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 151.3 | 15.19 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 80.1 | 8.05 | 1.00 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 45.7 | 4.59 | 0.99 | 0.996 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 152.0 | 15.27 | 1.03 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 82.3 | 8.27 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 153.9 | 15.46 | 1.03 | 1.000 | exact 3 | - |
| magick | external | partial | 24 | 3 | 82.3 | 8.26 | 1.02 | 1.000 | exact 3 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 14.2 | 1.00 | 0.89 | - | - | - |
| ffmpeg | external | yes | 1 | 12 | 49.4 | 3.48 | 1.00 | - | - | - |
| magick | external | partial | 1 | 12 | 52.5 | 3.70 | 1.00 | - | - | - |
| tgatoppm | external | no | 1 | 12 | 72.4 | 5.10 | 1.00 | - | - | - |
| imgalifier | own | partial | 4 | 12 | 14.7 | 1.04 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 12 | 47.5 | 3.35 | 1.04 | - | - | - |
| magick | external | partial | 4 | 12 | 52.9 | 3.73 | 1.00 | - | - | - |
| imgalifier | own | partial | 24 | 12 | 14.1 | 0.99 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 12 | 51.6 | 3.64 | 1.10 | - | - | - |
| magick | external | partial | 24 | 12 | 51.6 | 3.63 | 1.14 | - | - | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 12.0 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 145.2 | 12.14 | 1.00 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 117.3 | 9.82 | 1.00 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 120.0 | 10.04 | 1.00 | 0.951 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 146.2 | 12.23 | 1.03 | 0.927 | exact 3 | - |
| magick | external | partial | 4 | 3 | 112.2 | 9.39 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 150.8 | 12.61 | 1.03 | 0.927 | exact 3 | - |
| magick | external | partial | 24 | 3 | 123.4 | 10.32 | 1.03 | 1.000 | exact 3 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 31.5 | 1.00 | 0.95 | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 1 | 37 | 58.8 | 1.87 | 1.00 | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 44.6 | 1.42 | 0.99 | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| tiff | external | no | 1 | 35 | 12.3 | 0.39 | 0.99 | - | - | error 9 |
| imgalifier | own | partial | 4 | 44 | 24.3 | 0.77 | 1.39 | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 4 | 37 | 56.4 | 1.79 | 1.05 | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 4 | 44 | 45.5 | 1.45 | 1.00 | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| imgalifier | own | partial | 24 | 44 | 21.2 | 0.67 | 1.68 | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 24 | 37 | 63.1 | 2.00 | 1.09 | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 24 | 44 | 44.9 | 1.43 | 1.20 | - | exact 26, psnr>=3.9 5 | mismatch 7 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 538.1 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 355.5 | 0.66 | 1.00 | 1.426 | exact 3 | - |
| magick | external | partial | 1 | 3 | 846.5 | 1.57 | 1.00 | 0.962 | exact 3 | - |
| tiff | external | no | 1 | 3 | 103.5 | 0.19 | 1.00 | 1.514 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 142.3 | 0.26 | 3.15 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 361.7 | 0.67 | 1.01 | 1.426 | exact 3 | - |
| magick | external | partial | 4 | 3 | 844.4 | 1.57 | 1.00 | 0.962 | exact 3 | - |
| imgalifier | own | yes | 24 | 3 | 44.8 | 0.08 | 7.89 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 361.9 | 0.67 | 1.01 | 1.426 | exact 3 | - |
| magick | external | partial | 24 | 3 | 834.6 | 1.55 | 1.00 | 0.962 | exact 3 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 8.4 | 1.00 | 0.88 | - | - | - |
| magick | external | partial | 1 | 3 | 60.1 | 7.12 | 1.00 | - | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 8.3 | 0.98 | 1.00 | - | - | - |
| magick | external | partial | 4 | 3 | 61.2 | 7.24 | 1.00 | - | exact 3 | - |
| imgalifier | own | partial | 24 | 3 | 8.7 | 1.03 | 0.99 | - | - | - |
| magick | external | partial | 24 | 3 | 53.1 | 6.29 | 1.38 | - | exact 3 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.7 | 1.00 | 0.95 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 49.4 | 10.54 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 62.2 | 13.26 | 1.00 | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 6.1 | 1.30 | 0.97 | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 5.2 | 1.11 | 0.99 | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 40.3 | 8.59 | 1.19 | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 62.8 | 13.38 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 24 | 1 | 5.0 | 1.06 | 0.99 | - | - | - |
| ffmpeg | external | yes | 24 | 1 | 48.2 | 10.28 | 1.30 | - | exact 1 | - |
| magick | external | partial | 24 | 1 | 53.4 | 11.39 | 1.44 | - | exact 1 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 47.6 | 1.00 | 0.99 | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 34 | 92.1 | 2.04 | 1.00 | - | exact 17, psnr>=45.2 17 | error 4 |
| image-webp | dependency | no | 1 | 38 | 32.2 | 0.68 | 1.00 | - | - | - |
| magick | external | partial | 1 | 38 | 55.3 | 1.16 | 1.00 | - | exact 36, psnr>=50.1 2 | - |
| imgalifier | own | partial | 4 | 38 | 47.4 | 1.00 | 1.00 | - | exact 38 | - |
| ffmpeg | external | yes | 4 | 34 | 92.7 | 2.05 | 1.01 | - | exact 17, psnr>=45.2 17 | error 4 |
| magick | external | partial | 4 | 38 | 56.7 | 1.19 | 1.00 | - | exact 36, psnr>=50.1 2 | - |
| imgalifier | own | partial | 24 | 38 | 48.4 | 1.02 | 1.00 | - | exact 38 | - |
| ffmpeg | external | yes | 24 | 34 | 98.1 | 2.17 | 1.04 | - | exact 17, psnr>=45.2 17 | error 4 |
| magick | external | partial | 24 | 38 | 55.8 | 1.17 | 1.13 | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 2504 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1624 | 0.65 | 1.00 | 0.829 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 36.6 | 0.01 | 1.00 | 1.092 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1563 | 0.62 | 1.00 | 0.829 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 1362 | 0.54 | 2.19 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 1632 | 0.65 | 1.00 | 0.829 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1576 | 0.63 | 1.00 | 0.829 | exact 3 | - |
| imgalifier | own | partial | 24 | 3 | 1426 | 0.57 | 2.49 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 24 | 3 | 1627 | 0.65 | 1.00 | 0.829 | exact 3 | - |
| magick | external | partial | 24 | 3 | 1558 | 0.62 | 1.00 | 0.829 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 62.8 | 1.00 | 1.00 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 342.8 | 5.46 | 1.00 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 291.7 | 4.65 | 1.00 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 4 | 3 | 346.0 | 5.51 | 1.02 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 4 | 3 | 293.3 | 4.67 | 1.00 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 24 | 3 | 346.4 | 5.52 | 1.03 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 24 | 3 | 291.5 | 4.64 | 1.00 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.9 | 1.00 | 0.92 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 51.7 | 5.23 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 51.0 | 5.16 | 1.00 | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.6 | 1.07 | 0.98 | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 9.8 | 0.99 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 46.3 | 4.69 | 1.19 | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 48.1 | 4.87 | 1.00 | - | exact 1 | - |
| imgalifier | own | partial | 24 | 1 | 9.6 | 0.97 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 1 | 52.0 | 5.26 | 1.43 | - | exact 1 | - |
| magick | external | partial | 24 | 1 | 40.5 | 4.10 | 1.32 | - | exact 1 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 44.9 | 1.00 | 0.97 | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 53.7 | 1.19 | 1.00 | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 124.5 | 2.77 | 1.00 | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 48.6 | 1.08 | 0.99 | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 43.7 | 0.97 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 52.9 | 1.18 | 1.03 | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 125.3 | 2.79 | 1.00 | - | exact 4 | - |
| imgalifier | own | partial | 24 | 4 | 41.3 | 0.92 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 4 | 53.1 | 1.18 | 1.08 | - | exact 4 | - |
| magick | external | partial | 24 | 4 | 122.0 | 2.72 | 1.07 | - | exact 4 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 36.4 | 1.00 | 0.94 | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 50.5 | 1.39 | 1.00 | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 56.3 | 1.55 | 1.00 | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 31.8 | 0.87 | 0.99 | - | exact 1, psnr>=9.4 3 | mismatch 2 |
| imgalifier | own | partial | 4 | 4 | 36.8 | 1.01 | 1.00 | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 48.6 | 1.34 | 1.02 | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 4 | 4 | 58.6 | 1.61 | 1.00 | - | exact 3, psnr>=51.1 1 | - |
| imgalifier | own | partial | 24 | 4 | 38.7 | 1.06 | 1.00 | - | - | - |
| ffmpeg | external | yes | 24 | 4 | 48.8 | 1.34 | 1.06 | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 24 | 4 | 54.8 | 1.51 | 1.15 | - | exact 3, psnr>=51.1 1 | - |

## No results

Rows without a timing (tool not installed, error, timeout), kept out of the tables above.

| mode | format | operation | implementation | threads | statuses |
|---|---|---|---|---|---|
| fast | avif | decode | avifdec [decode] | 1 | tool_missing 1 |
| fast | avif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | bmp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | cineon | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | dds | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | dpx | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | exr | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | fits | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | gif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | hdr | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | heif | decode | heif-dec [decode] | 1 | tool_missing 1 |
| fast | heif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | htj2k | decode | ojph_expand [decode] | 1 | tool_missing 1 |
| fast | htj2k | decode | opj_decompress [decode] | 1 | tool_missing 1 |
| fast | htj2k | encode | ojph_compress [htj2k-lossless] | 1 | tool_missing 1 |
| fast | ico | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | jpeg | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | jpeg | encode-lossy | cjpegli [jpeg-baseline] | 1 | tool_missing 1 |
| fast | jpeg2000 | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | jpeg2000 | decode | opj_decompress [decode] | 1 | tool_missing 1 |
| fast | jpeg2000 | encode | opj_compress [jpeg2000-lossless] | 1 | tool_missing 1 |
| fast | jxl | decode | magick [decode] | 1 | error 28 |
| fast | jxl | decode | magick [decode] | 24 | error 28 |
| fast | jxl | decode | magick [decode] | 4 | error 28 |
| fast | png | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | png | encode | pngcrush [png-optimized] | 1 | tool_missing 1 |
| fast | pnm | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | psd | decode | ffmpeg [decode] | 1 | error 7 |
| fast | psd | decode | ffmpeg [decode] | 24 | error 7 |
| fast | psd | decode | ffmpeg [decode] | 4 | error 7 |
| fast | psd | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | sgi | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | tga | decode | image [decode] | 1 | error 12 |
| fast | tga | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | tiff | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | webp | decode | dwebp [decode] | 1 | tool_missing 1 |
| fast | webp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | webp | encode | cwebp -lossless [webp-lossless] | 1 | tool_missing 1 |
| fast | webp | encode-lossy | cwebp -q 75 [webp-lossy] | 1 | tool_missing 1 |

## Problems

387 rows with status error, limit_hit, timeout or mismatch.

| status | mode | format | file | operation | implementation | threads | note |
|---|---|---|---|---|---|---|---|
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 4.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5c808917ef40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5be042e8cf40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x61667798ff40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 5.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5915d1713f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5659a8bf2f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5834b719ef40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5981111e6040] Task finished with error code: -22 (Invalid argument) |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/dpx @ 0x5d4c1bd35680] [dec:dpx @ 0x5d4c1bd37e80] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x56d06fb9a040] Task finished with error code: -22 (Invalid argument) |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwaa.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwaa.exr | decode | imgalifier [decode] | 24 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwaa.exr | decode | imgalifier [decode] | 4 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwab.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwab.exr | decode | imgalifier [decode] | 24 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-rgb-dwab.exr | decode | imgalifier [decode] | 4 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwaa.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwaa.exr | decode | imgalifier [decode] | 24 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwaa.exr | decode | imgalifier [decode] | 4 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwab.exr | decode | imgalifier [decode] | 1 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwab.exr | decode | imgalifier [decode] | 24 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-half-rgb-dwab.exr | decode | imgalifier [decode] | 4 | exr: unsupported: DWAA and DWAB compression |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 24 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 4 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x63218a01d800] Task finished with error code: -22 (Invalid argument) |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x61f719bad800] Task finished with error code: -22 (Invalid argument) |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x566a4e545800] Task finished with error code: -22 (Invalid argument) |
| error | fast | ico | bench_corpus/ico/src00-2048x1536-cur-hotspot.cur | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 24 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 24 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 24 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 24 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a77e3f62b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x56481ef4eb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x620df6534b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x59f08da16980] [dec:psd @ 0x59f08da1a100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x55de4bac0980] [dec:psd @ 0x55de4bac4100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5ffb5b9c6980] [dec:psd @ 0x5ffb5b9ca100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x63cf55e04980] [dec:psd @ 0x63cf55e08100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x589d5a9ae980] [dec:psd @ 0x589d5a9b2100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x6527ab987980] [dec:psd @ 0x6527ab98b100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x59529bdcc980] [dec:psd @ 0x59529bdd0100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x5d4a6c963980] [dec:psd @ 0x5d4a6c967100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5748245e6980] [dec:psd @ 0x5748245ea100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5c5348544980] [dec:psd @ 0x5c5348548100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x5a28e164d980] [dec:psd @ 0x5a28e1651100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5aea6e03c980] [dec:psd @ 0x5aea6e040100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x57b8c4ea9980] [dec:psd @ 0x57b8c4ead100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x5e066b4ba980] [dec:psd @ 0x5e066b4be100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5e3a1d397980] [dec:psd @ 0x5e3a1d39b100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5a3a77cf8980] [dec:psd @ 0x5a3a77cfc100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x5be049371980] [dec:psd @ 0x5be049375100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5b3432b02980] [dec:psd @ 0x5b3432b06100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | pillow [decode] | 1 | exit 1: PIL.UnidentifiedImageError: cannot identify image file '/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/psd/src00-2048x1536-rgb16.psd' |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x62efb6cd2980] [dec:psd @ 0x62efb6cd6100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 24 | exit 69: [vist#0:0/psd @ 0x5e140fad5980] [dec:psd @ 0x5e140fad9100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x60a8e2a41980] [dec:psd @ 0x60a8e2a45100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | sgi | bench_corpus/sgi/src00-2048x1536-rgb-ffmpeg.sgi | decode | sgitopnm [decode] | 1 | exit 1: sgitopnm: RLE error: no terminating 0-byte |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-colormapped.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-gray-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-gray.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-origin-top.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-palette.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgb-15bit.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgb-extension-area.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgb-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgba-extension-alpha.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgba-rle.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-rgba.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tga | bench_corpus/tga/src00-2048x1536-uncompressed-rgb.tga | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x654331687900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5e98d2619900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5dbeb45ae900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5c27bbff9900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5b985eb8f900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x593b51d70900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x591873455900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5bb452cdb900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x597d152e9900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x61363de43940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5b24b0dd1940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x640f00974940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x649a7a3ec940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x60dee1e6c940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x561ea5e9a940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5f61ec385900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x59530e7ad900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/tiff @ 0x61220b227440] [dec:tiff @ 0x61220b221540] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5c45784e2900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x650933a91900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/tiff @ 0x599605eec440] [dec:tiff @ 0x599605ee6540] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x59c885788bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x5e1e0bd12bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/webp @ 0x5fde393ba340] [dec:webp @ 0x5fde393bcbc0] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x6020d8537bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x631854cf7bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x615758969bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5d0cd5d8bb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x595167fb8b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x581a80620b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x626ebc3ccbc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 24 | exit 69: [vost#0:0/ppm @ 0x606d37f9abc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/webp @ 0x5dc251007340] [dec:webp @ 0x5dc251009bc0] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| mismatch | fast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 1 | psnr 12.7 |
| mismatch | fast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 24 | psnr 12.7 |
| mismatch | fast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 4 | psnr 12.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 1 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 24 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 4 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 1 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 24 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 4 | psnr 31.7 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 24 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 4 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 1 | psnr 21.8 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 24 | psnr 21.8 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 4 | psnr 21.8 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 24 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 24 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 24 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 24 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 24 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 4 | psnr 21.9 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 1 | psnr 6.1 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 24 | psnr 6.1 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 4 | psnr 6.1 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | fitstopnm [decode] | 1 | psnr 6.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 24 | psnr 0.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 4 | psnr 0.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | fitstopnm [decode] | 1 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 1 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 24 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 4 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray-ffmpeg.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray16.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray32.fits | decode | fitstopnm [decode] | 1 | psnr 5.6 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray8.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 1 | psnr 18.2 |
| mismatch | fast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 24 | psnr 18.2 |
| mismatch | fast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 4 | psnr 18.2 |
| mismatch | fast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 1 | psnr 7.4 |
| mismatch | fast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 24 | psnr 7.4 |
| mismatch | fast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 4 | psnr 7.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-cmyk.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 1 | psnr 13.9 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 24 | psnr 13.9 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 4 | psnr 13.9 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 1 | psnr 11.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 24 | psnr 11.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 4 | psnr 11.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 1 | psnr 11.8 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 24 | psnr 11.8 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 4 | psnr 11.8 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 24 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 24 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 24 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 24 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-magick-ycck.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.1 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-pillow-cmyk-adobe.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | fast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 1 | psnr 13.1 |
| mismatch | fast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 24 | psnr 13.1 |
| mismatch | fast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 4 | psnr 13.1 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-gray-16bit-lossless.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 4.3 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 1 | psnr 14.8 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 24 | psnr 14.8 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 4 | psnr 14.8 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 1 | psnr 8.7 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 24 | psnr 8.7 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 4 | psnr 8.7 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 8.9 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 1 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 24 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 4 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 1 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 24 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 4 | psnr 9.2 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 24 | psnr 0.0 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 4 | psnr 0.0 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | pcxtoppm [decode] | 1 | psnr 12.6 |
| mismatch | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 1 | psnr 10.1 |
| mismatch | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 24 | psnr 10.1 |
| mismatch | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 4 | psnr 10.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 1 | psnr 7.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 24 | psnr 7.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 4 | psnr 7.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 1 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 24 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 4 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 1 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 24 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 4 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 24 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 24 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 24 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 24 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 24 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 24 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 24 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 24 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 1 | psnr 3.9 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 24 | psnr 3.9 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 4 | psnr 3.9 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb-magick.xwd | decode | xwdtopnm [decode] | 1 | psnr 9.4 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb.xwd | decode | xwdtopnm [decode] | 1 | psnr 30.4 |

