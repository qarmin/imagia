# Benchmark report

Source: fast.csv, 5157 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (37): pnm encode 0.06 (magick), bmp encode 0.06 (ppmtobmp), dds encode 0.09 (magick), tga encode 0.10 (magick), miff encode 0.11 (magick), psd encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), viff decode 0.16 (magick), avs decode 0.16 (magick), jxl-lossless encode 0.17 (jxl-encoder), webp-lossy encode-lossy 0.21 (magick), sun encode 0.22 (pnmtorast), tga decode 0.29 (ffmpeg), psd decode 0.34 (magick), dpx decode 0.37 (magick), pcx encode 0.37 (ppmtopcx), fits decode 0.42 (magick), miff decode 0.44 (magick), farbfeld encode 0.46 (magick), dcx decode 0.46 (pillow), farbfeld decode 0.49 (image), ico decode 0.58 (image), jpeg-baseline encode-lossy 0.61 (cjpeg), pnm decode 0.61 (image), sgi encode 0.63 (pnmtosgi), jpeg-optimized encode-lossy 0.71 (cjpeg -optimize), jpeg-ls-lossless encode 0.72 (ffmpeg), pcx decode 0.74 (pcxtoppm), png-optimized encode 0.76 (oxipng), qoi encode 0.78 (pamtoqoi), wbmp decode 0.79 (wbmptopbm), hdr decode 0.82 (image), heif decode 0.86 (magick), xbm decode 0.87 (xbmtopbm), avif decode 0.88 (magick), png encode 0.89 (png), gif decode 0.92 (image)
- **On par** (5): jpeg2000-lossless encode 0.95 (magick), sgi decode 0.97 (sgitopnm), xwd decode 0.97 (xwdtopnm), dds decode 1.00 (image), xpm decode 1.05 (xpmtoppm)
- **Slower** (16): pix decode 1.14 (magick), jpeg-lossless decode 1.16 (djpeg (libjpeg-turbo 3)), bmp decode 1.21 (image), jpeg decode 1.21 (zune-jpeg), exr decode 1.25 (magick), sun decode 1.37 (rasttopnm), qoi decode 1.41 (image), webp decode 1.48 (image-webp), jpeg-progressive encode-lossy 1.51 (cjpeg -progressive), jpeg2000 decode 1.57 (hayro-jpeg2000), jxl decode 1.95 (djxl), tiff decode 2.00 (tiff), jpeg-ls decode 2.13 (dcmnorm-jpegls), png decode 2.49 (png), tiff-deflate encode 5.24 (tiff), webp-lossless encode 67.82 (image-webp)

### imgalifier-j2k-own, 1 thread

- **Faster** (0): none
- **On par** (0): none
- **Slower** (1): jpeg2000 decode 2.08 (hayro-jpeg2000)

### imgalifier-jxl-own, 1 thread

- **Faster** (0): none
- **On par** (0): none
- **Slower** (1): jxl decode 2.96 (djxl)

### imgalifier, 4 threads

- **Faster** (25): jxl-lossless encode 0.11 (cjxl -e 3), mtv decode 0.12 (mtvtoppm), viff decode 0.17 (magick), avs decode 0.17 (magick), tga decode 0.30 (ffmpeg), png-optimized encode 0.33 (oxipng), png encode 0.33 (png), psd decode 0.33 (magick), dpx decode 0.35 (magick), fits decode 0.45 (magick), miff decode 0.46 (magick), dcx decode 0.46 (pillow), farbfeld decode 0.51 (image), ico decode 0.58 (image), avif decode 0.58 (magick), pnm decode 0.61 (image), jpeg-baseline encode-lossy 0.62 (cjpeg), dds decode 0.75 (image), pcx decode 0.76 (pcxtoppm), wbmp decode 0.77 (wbmptopbm), jpeg-optimized encode-lossy 0.81 (cjpeg -optimize), hdr decode 0.83 (image), heif decode 0.88 (magick), xbm decode 0.91 (xbmtopbm), gif decode 0.94 (image)
- **On par** (4): jpeg2000-lossless encode 0.96 (magick), sgi decode 0.96 (sgitopnm), xwd decode 0.99 (xwdtopnm), exr decode 1.02 (magick)
- **Slower** (16): xpm decode 1.06 (xpmtoppm), pix decode 1.15 (magick), jpeg-lossless decode 1.15 (djpeg (libjpeg-turbo 3)), bmp decode 1.24 (image), jpeg decode 1.25 (zune-jpeg), sun decode 1.38 (rasttopnm), tiff-deflate encode 1.40 (tiff), qoi decode 1.45 (image), webp decode 1.52 (image-webp), tiff decode 1.55 (tiff), jpeg-progressive encode-lossy 1.59 (cjpeg -progressive), jpeg2000 decode 1.63 (hayro-jpeg2000), png decode 1.96 (png), jpeg-ls decode 2.14 (dcmnorm-jpegls), jxl decode 4.72 (djxl), webp-lossless encode 42.45 (image-webp)

### imgalifier-j2k-own, 4 threads

- **Faster** (0): none
- **On par** (0): none
- **Slower** (1): jpeg2000 decode 1.16 (hayro-jpeg2000)

### imgalifier-jxl-own, 4 threads

- **Faster** (0): none
- **On par** (0): none
- **Slower** (1): jxl decode 3.09 (djxl)

### imgalifier, 24 threads

- **Faster** (26): jxl-lossless encode 0.09 (cjxl -e 3), png-optimized encode 0.14 (oxipng), mtv decode 0.14 (mtvtoppm), viff decode 0.16 (magick), avs decode 0.18 (magick), png encode 0.18 (png), tga decode 0.29 (magick), psd decode 0.35 (magick), dpx decode 0.38 (magick), fits decode 0.42 (magick), miff decode 0.43 (magick), tiff-deflate encode 0.43 (tiff), dcx decode 0.46 (pillow), farbfeld decode 0.57 (image), avif decode 0.58 (magick), ico decode 0.58 (image), pnm decode 0.59 (image), jpeg-baseline encode-lossy 0.61 (cjpeg), dds decode 0.68 (image), jpeg-optimized encode-lossy 0.73 (cjpeg -optimize), pcx decode 0.76 (pcxtoppm), wbmp decode 0.81 (wbmptopbm), heif decode 0.89 (magick), hdr decode 0.89 (image), xbm decode 0.90 (xbmtopbm), exr decode 0.92 (magick)
- **On par** (3): jpeg2000-lossless encode 0.95 (magick), gif decode 0.95 (image), sgi decode 0.96 (sgitopnm)
- **Slower** (16): xpm decode 1.08 (xpmtoppm), pix decode 1.11 (magick), xwd decode 1.14 (xwdtopnm), jpeg-lossless decode 1.17 (djpeg (libjpeg-turbo 3)), bmp decode 1.26 (image), jpeg decode 1.27 (zune-jpeg), sun decode 1.31 (rasttopnm), tiff decode 1.33 (tiff), qoi decode 1.45 (image), webp decode 1.51 (image-webp), jpeg-progressive encode-lossy 1.56 (cjpeg -progressive), jpeg2000 decode 1.64 (hayro-jpeg2000), png decode 1.87 (png), jpeg-ls decode 2.24 (dcmnorm-jpegls), jxl decode 7.02 (djxl), webp-lossless encode 38.97 (image-webp)

### imgalifier-j2k-own, 24 threads

- **Faster** (1): jpeg2000 decode 0.56 (hayro-jpeg2000)
- **On par** (0): none
- **Slower** (0): none

### imgalifier-jxl-own, 24 threads

- **Faster** (0): none
- **On par** (0): none
- **Slower** (1): jxl decode 3.12 (djxl)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 88.7 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 27 | 100.4 | 1.13 | 1.00 | mismatch 1 |
| imgalifier | wrapper | partial | 4 | 27 | 60.5 | 0.68 | 1.84 | - |
| magick | external | partial | 4 | 27 | 103.7 | 1.17 | 1.00 | mismatch 1 |
| imgalifier | wrapper | partial | 24 | 27 | 58.7 | 0.66 | 2.47 | - |
| magick | external | partial | 24 | 27 | 101.4 | 1.14 | 1.08 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 5.9 | 1.00 | 0.99 | - |
| avstopam | external | no | 1 | 2 | 55.7 | 9.50 | 1.00 | - |
| magick | external | partial | 1 | 2 | 35.9 | 6.12 | 1.00 | - |
| imgalifier | own | partial | 4 | 2 | 6.3 | 1.08 | 1.00 | - |
| magick | external | partial | 4 | 2 | 36.6 | 6.25 | 1.00 | - |
| imgalifier | own | partial | 24 | 2 | 6.4 | 1.09 | 0.99 | - |
| magick | external | partial | 24 | 2 | 35.4 | 6.04 | 1.23 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 14.9 | 1.00 | 1.00 | - |
| bmptopnm | external | no | 1 | 24 | 16.0 | 1.12 | 0.98 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 52.6 | 3.66 | 1.00 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 11.6 | 0.81 | 0.99 | error 2 |
| magick | external | partial | 1 | 26 | 42.7 | 2.88 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 4 | 26 | 15.2 | 1.02 | 1.01 | - |
| ffmpeg | external | yes | 4 | 24 | 49.5 | 3.45 | 1.05 | error 2, mismatch 1 |
| magick | external | partial | 4 | 26 | 43.1 | 2.90 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 24 | 26 | 15.5 | 1.04 | 1.01 | - |
| ffmpeg | external | yes | 24 | 24 | 53.7 | 3.74 | 1.10 | error 2, mismatch 1 |
| magick | external | partial | 24 | 26 | 39.8 | 2.68 | 1.26 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 127.0 | 28.98 | 1.00 | - |
| magick | external | partial | 1 | 3 | 77.3 | 17.64 | 1.00 | - |
| ppmtobmp | external | no | 1 | 3 | 68.8 | 15.70 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 126.7 | 28.91 | 1.04 | - |
| magick | external | partial | 4 | 3 | 80.9 | 18.46 | 0.98 | - |
| ffmpeg | external | yes | 24 | 3 | 129.5 | 29.56 | 1.03 | - |
| magick | external | partial | 24 | 3 | 74.9 | 17.10 | 1.00 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 16.2 | 1.00 | 0.99 | - |
| magick | external | partial | 1 | 7 | 166.4 | 10.27 | 1.00 | mismatch 7 |
| imgalifier | own | partial | 4 | 7 | 16.9 | 1.04 | 1.00 | - |
| magick | external | partial | 4 | 7 | 169.3 | 10.45 | 1.00 | mismatch 7 |
| imgalifier | own | partial | 24 | 7 | 17.1 | 1.06 | 1.00 | - |
| magick | external | partial | 24 | 7 | 116.3 | 7.18 | 1.65 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 38.2 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 1 | 103.0 | 2.70 | 1.00 | - |
| pillow | external | no | 1 | 1 | 82.5 | 2.16 | 1.00 | - |
| imgalifier | own | partial | 4 | 1 | 38.3 | 1.00 | 1.00 | - |
| magick | external | partial | 4 | 1 | 94.1 | 2.46 | 1.00 | - |
| imgalifier | own | partial | 24 | 1 | 38.1 | 1.00 | 1.00 | - |
| magick | external | partial | 24 | 1 | 85.1 | 2.23 | 1.22 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 20.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 8 | 54.5 | 2.63 | 1.00 | - |
| image | external | no | 1 | 5 | 11.8 | 0.71 | 0.98 | error 3 |
| magick | external | partial | 1 | 8 | 56.2 | 2.71 | 0.99 | - |
| pillow | external | no | 1 | 8 | 265.1 | 12.81 | 1.00 | - |
| imgalifier | own | partial | 4 | 8 | 15.2 | 0.73 | 1.24 | - |
| ffmpeg | external | yes | 4 | 8 | 50.6 | 2.45 | 1.07 | - |
| magick | external | partial | 4 | 8 | 57.0 | 2.76 | 1.00 | - |
| imgalifier | own | partial | 24 | 8 | 14.1 | 0.68 | 1.79 | - |
| ffmpeg | external | yes | 24 | 8 | 53.9 | 2.60 | 1.18 | - |
| magick | external | partial | 24 | 8 | 48.6 | 2.35 | 1.39 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 17.3 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 3 | 196.4 | 11.37 | 1.00 | - |
| magick | external | partial | 4 | 3 | 196.3 | 11.37 | 1.00 | - |
| magick | external | partial | 24 | 3 | 195.3 | 11.31 | 1.00 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 15.4 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 9 | 70.1 | 4.96 | 1.00 | error 1 |
| magick | external | partial | 1 | 10 | 41.7 | 2.70 | 1.00 | - |
| imgalifier | own | partial | 4 | 10 | 15.8 | 1.03 | 1.00 | - |
| ffmpeg | external | yes | 4 | 9 | 68.0 | 4.81 | 1.08 | error 1 |
| magick | external | partial | 4 | 10 | 45.4 | 2.95 | 1.00 | - |
| imgalifier | own | partial | 24 | 10 | 16.0 | 1.04 | 1.00 | - |
| ffmpeg | external | yes | 24 | 9 | 71.2 | 5.04 | 1.16 | error 1 |
| magick | external | partial | 24 | 10 | 42.5 | 2.75 | 1.17 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 101.0 | 1.00 | 0.99 | error 4 |
| ffmpeg | external | yes | 1 | 28 | 114.8 | 1.09 | 1.00 | - |
| image | external | no | 1 | 26 | 105.6 | 0.91 | 1.00 | error 2 |
| magick | external | partial | 1 | 27 | 82.3 | 0.80 | 1.00 | error 1 |
| imgalifier | own | partial | 4 | 24 | 82.6 | 0.82 | 1.33 | error 4 |
| ffmpeg | external | yes | 4 | 28 | 99.5 | 0.93 | 1.19 | - |
| magick | external | partial | 4 | 27 | 83.5 | 0.81 | 1.00 | error 1 |
| imgalifier | own | partial | 24 | 24 | 74.0 | 0.73 | 1.74 | error 4 |
| ffmpeg | external | yes | 24 | 28 | 112.3 | 1.06 | 1.37 | - |
| magick | external | partial | 24 | 27 | 82.0 | 0.80 | 1.09 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 10.5 | 1.00 | 1.00 | - |
| image | external | no | 1 | 2 | 21.5 | 2.05 | 1.00 | - |
| magick | external | partial | 1 | 2 | 38.2 | 3.65 | 0.99 | - |
| imgalifier | own | partial | 4 | 2 | 10.8 | 1.03 | 1.00 | - |
| magick | external | partial | 4 | 2 | 36.2 | 3.45 | 1.00 | - |
| imgalifier | own | partial | 24 | 2 | 12.1 | 1.16 | 1.00 | - |
| magick | external | partial | 24 | 2 | 37.0 | 3.53 | 1.21 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 41.8 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 3 | 91.3 | 2.18 | 0.98 | - |
| magick | external | partial | 4 | 3 | 92.5 | 2.21 | 1.00 | - |
| magick | external | partial | 24 | 3 | 92.4 | 2.21 | 1.00 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 18.3 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 5 | 53.4 | 2.87 | 1.00 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 52.2 | 2.85 | 1.00 | mismatch 6 |
| magick | external | partial | 1 | 6 | 49.1 | 2.68 | 1.00 | mismatch 2 |
| imgalifier | own | partial | 4 | 6 | 18.5 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 5 | 48.5 | 2.61 | 1.08 | error 1, mismatch 1 |
| magick | external | partial | 4 | 6 | 49.8 | 2.72 | 1.00 | mismatch 2 |
| imgalifier | own | partial | 24 | 6 | 18.4 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 24 | 5 | 54.7 | 2.94 | 1.13 | error 1, mismatch 1 |
| magick | external | partial | 24 | 6 | 50.1 | 2.74 | 1.11 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 17.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 15 | 56.4 | 3.18 | 1.00 | mismatch 1 |
| image | external | no | 1 | 15 | 19.3 | 1.09 | 1.00 | - |
| magick | external | partial | 1 | 15 | 55.9 | 3.15 | 1.00 | - |
| imgalifier | own | partial | 4 | 15 | 18.0 | 1.02 | 1.00 | - |
| ffmpeg | external | yes | 4 | 15 | 52.6 | 2.97 | 1.08 | mismatch 1 |
| magick | external | partial | 4 | 15 | 57.4 | 3.24 | 1.00 | - |
| imgalifier | own | partial | 24 | 15 | 18.4 | 1.04 | 1.00 | - |
| ffmpeg | external | yes | 24 | 15 | 56.9 | 3.21 | 1.14 | mismatch 1 |
| magick | external | partial | 24 | 15 | 54.6 | 3.08 | 1.17 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 52.3 | 1.00 | 1.00 | - |
| image | external | no | 1 | 3 | 64.0 | 1.22 | 1.00 | - |
| magick | external | partial | 1 | 3 | 72.6 | 1.39 | 1.00 | - |
| imgalifier | own | partial | 4 | 3 | 53.1 | 1.01 | 1.00 | - |
| magick | external | partial | 4 | 3 | 73.4 | 1.40 | 1.00 | - |
| imgalifier | own | partial | 24 | 3 | 56.9 | 1.09 | 1.00 | - |
| magick | external | partial | 24 | 3 | 73.7 | 1.41 | 1.10 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 160.5 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 12 | 185.4 | 1.16 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 4 | 12 | 166.6 | 1.04 | 1.02 | - |
| magick | external | partial | 4 | 12 | 187.0 | 1.17 | 1.01 | mismatch 1 |
| imgalifier | own | partial | 24 | 12 | 168.9 | 1.05 | 1.05 | - |
| magick | external | partial | 24 | 12 | 188.9 | 1.18 | 1.05 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 54.1 | 1.00 | 1.00 | - |
| imgalifier | wrapper | partial | 4 | 8 | 55.6 | 1.03 | 0.99 | - |
| imgalifier | wrapper | partial | 24 | 8 | 57.5 | 1.06 | 1.00 | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 46.3 | 1.00 | 1.00 | - |
| imgalifier | wrapper | partial | 4 | 3 | 46.9 | 1.01 | 1.05 | - |
| imgalifier | wrapper | partial | 24 | 3 | 47.7 | 1.03 | 1.06 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.93 | - |
| image | external | no | 1 | 3 | 0.2 | 0.47 | 0.93 | error 1 |
| magick | external | partial | 1 | 4 | 4.7 | 18.97 | 0.97 | - |
| imgalifier | own | partial | 4 | 4 | 0.2 | 0.92 | 0.94 | - |
| magick | external | partial | 4 | 4 | 3.8 | 15.17 | 0.96 | - |
| imgalifier | own | partial | 24 | 4 | 0.2 | 0.93 | 0.95 | - |
| magick | external | partial | 24 | 4 | 4.0 | 15.95 | 0.97 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 16.5 | 1.00 | 1.00 | - |
| djpeg | external | no | 1 | 24 | 19.1 | 1.16 | 0.99 | - |
| ffmpeg | external | yes | 1 | 24 | 57.5 | 3.49 | 1.00 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 22.2 | 1.35 | 1.00 | mismatch 3 |
| magick | external | partial | 1 | 24 | 54.9 | 3.33 | 0.99 | - |
| zune-jpeg | external | no | 1 | 24 | 13.9 | 0.84 | 0.99 | - |
| imgalifier | own | partial | 4 | 24 | 17.0 | 1.03 | 1.03 | - |
| ffmpeg | external | yes | 4 | 24 | 56.4 | 3.43 | 1.05 | mismatch 7 |
| magick | external | partial | 4 | 24 | 55.8 | 3.38 | 1.00 | - |
| imgalifier | own | partial | 24 | 24 | 17.3 | 1.05 | 1.08 | - |
| ffmpeg | external | yes | 24 | 24 | 60.0 | 3.64 | 1.11 | mismatch 7 |
| magick | external | partial | 24 | 24 | 51.7 | 3.13 | 1.24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.4 | 1.00 | 1.00 | - |
| cjpeg | external | no | 1 | 3 | 12.2 | 1.65 | 0.98 | - |
| jpeg-encoder | external | no | 1 | 3 | 23.9 | 3.23 | 1.00 | - |
| magick | external | partial | 1 | 3 | 96.2 | 12.98 | 1.00 | - |
| mozjpeg-rs | external | no | 1 | 3 | 127.2 | 17.17 | 1.00 | - |
| imgalifier | own | partial | 4 | 3 | 7.6 | 1.03 | 1.08 | - |
| magick | external | partial | 4 | 3 | 98.1 | 13.24 | 1.00 | - |
| imgalifier | own | partial | 24 | 3 | 7.5 | 1.01 | 1.10 | - |
| magick | external | partial | 24 | 3 | 97.6 | 13.17 | 1.04 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 19.5 | 1.00 | 1.00 | - |
| cjpeg -optimize | external | no | 1 | 3 | 27.2 | 1.40 | 0.97 | - |
| imgalifier | own | partial | 4 | 3 | 22.1 | 1.14 | 1.09 | - |
| imgalifier | own | partial | 24 | 3 | 20.0 | 1.03 | 1.07 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 78.8 | 1.00 | 1.00 | - |
| cjpeg -progressive | external | no | 1 | 3 | 52.0 | 0.66 | 1.00 | - |
| imgalifier | own | partial | 4 | 3 | 82.8 | 1.05 | 1.12 | - |
| imgalifier | own | partial | 24 | 3 | 81.1 | 1.03 | 1.13 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 59.5 | 1.00 | 1.00 | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 51.5 | 0.86 | 1.00 | - |
| ffmpeg | external | yes | 1 | 1 | 100.7 | 1.69 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 4 | 1 | 59.0 | 0.99 | 1.00 | - |
| ffmpeg | external | yes | 4 | 1 | 99.2 | 1.67 | 1.02 | mismatch 1 |
| imgalifier | own | partial | 24 | 1 | 60.1 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 24 | 1 | 105.9 | 1.78 | 1.03 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 102.4 | 1.00 | 1.00 | - |
| codecsls | external | no | 1 | 2 | 55.1 | 0.54 | 1.00 | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 48.0 | 0.47 | 1.00 | - |
| ffmpeg | external | yes | 1 | 2 | 214.4 | 2.09 | 1.00 | - |
| imgalifier | own | partial | 4 | 2 | 102.5 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 4 | 2 | 218.0 | 2.13 | 1.01 | - |
| imgalifier | own | partial | 24 | 2 | 107.4 | 1.05 | 1.00 | - |
| ffmpeg | external | yes | 24 | 2 | 229.4 | 2.24 | 1.02 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 285.9 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 397.2 | 1.39 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 410.9 | 1.44 | 1.01 | - |
| ffmpeg | external | yes | 24 | 3 | 408.2 | 1.43 | 1.01 | - |

### jpeg2000 decode

Scale: imgalifier-j2k-own with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 30 | 401.9 | 0.76 | 1.00 | mismatch 1 |
| imgalifier-j2k-own | own | yes | 1 | 30 | 531.5 | 1.00 | 1.00 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 483.4 | 0.91 | 1.00 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 259.5 | 0.49 | 1.00 | mismatch 2 |
| magick | external | partial | 1 | 30 | 276.7 | 0.52 | 1.00 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 371.8 | 0.70 | 1.00 | - |
| imgalifier | wrapper | partial | 4 | 30 | 419.4 | 0.79 | 1.00 | mismatch 1 |
| imgalifier-j2k-own | own | yes | 4 | 30 | 297.0 | 0.56 | 1.58 | mismatch 1 |
| ffmpeg | external | yes | 4 | 30 | 504.2 | 0.95 | 1.00 | mismatch 2 |
| magick | external | partial | 4 | 30 | 281.3 | 0.53 | 1.00 | mismatch 1 |
| openjp2 | dependency | partial | 4 | 30 | 387.5 | 0.73 | 1.00 | - |
| imgalifier | wrapper | partial | 24 | 30 | 420.1 | 0.79 | 1.00 | mismatch 1 |
| imgalifier-j2k-own | own | yes | 24 | 30 | 142.4 | 0.27 | 2.84 | mismatch 1 |
| ffmpeg | external | yes | 24 | 30 | 511.5 | 0.96 | 1.00 | mismatch 2 |
| magick | external | partial | 24 | 30 | 279.2 | 0.53 | 1.03 | mismatch 1 |
| openjp2 | dependency | partial | 24 | 30 | 386.7 | 0.73 | 1.00 | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 414.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 1033 | 2.49 | 1.00 | - |
| magick | external | partial | 1 | 3 | 435.6 | 1.05 | 1.00 | - |
| imgalifier | wrapper | partial | 4 | 3 | 424.3 | 1.02 | 1.01 | - |
| ffmpeg | external | yes | 4 | 3 | 2198 | 5.30 | 5.64 | - |
| magick | external | partial | 4 | 3 | 443.9 | 1.07 | 1.00 | - |
| imgalifier | wrapper | partial | 24 | 3 | 422.2 | 1.02 | 1.01 | - |
| ffmpeg | external | yes | 24 | 3 | 2210 | 5.33 | 5.31 | - |
| magick | external | partial | 24 | 3 | 443.5 | 1.07 | 1.00 | - |

### jxl decode

Scale: imgalifier-jxl-own with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 28 | 326.3 | 0.66 | 1.00 | - |
| imgalifier-jxl-own | own | yes | 1 | 28 | 495.1 | 1.00 | 1.00 | - |
| djxl | external | yes | 1 | 25 | 167.5 | 0.31 | 1.00 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 305.3 | 0.62 | 1.00 | - |
| imgalifier | wrapper | partial | 4 | 28 | 336.7 | 0.68 | 1.64 | - |
| imgalifier-jxl-own | own | yes | 4 | 28 | 220.6 | 0.45 | 3.04 | - |
| djxl | external | yes | 4 | 25 | 71.7 | 0.13 | 2.77 | error 3 |
| jxl-oxide | dependency | yes | 4 | 28 | 152.4 | 0.31 | 3.62 | - |
| imgalifier | wrapper | partial | 24 | 28 | 337.1 | 0.68 | 1.65 | - |
| imgalifier-jxl-own | own | yes | 24 | 28 | 150.0 | 0.30 | 5.62 | - |
| djxl | external | yes | 24 | 25 | 48.8 | 0.09 | 8.41 | error 3 |
| jxl-oxide | dependency | yes | 24 | 28 | 113.2 | 0.23 | 5.44 | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 55.7 | 1.00 | 1.00 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 451.3 | 8.10 | 1.00 | - |
| jxl-encoder | external | yes | 1 | 3 | 337.3 | 6.05 | 1.00 | - |
| imgalifier | own | yes | 4 | 3 | 21.7 | 0.39 | 1.31 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 198.7 | 3.57 | 2.49 | - |
| jxl-encoder | external | yes | 4 | 3 | 341.6 | 6.13 | 1.02 | - |
| imgalifier | own | yes | 24 | 3 | 13.4 | 0.24 | 1.59 | - |
| cjxl -e 3 | external | yes | 24 | 3 | 143.7 | 2.58 | 5.64 | - |
| jxl-encoder | external | yes | 24 | 3 | 336.0 | 6.03 | 1.02 | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 22.1 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 8 | 50.0 | 2.26 | 1.00 | - |
| imgalifier | own | partial | 4 | 8 | 23.1 | 1.04 | 1.00 | - |
| magick | external | partial | 4 | 8 | 50.4 | 2.28 | 1.00 | - |
| imgalifier | own | partial | 24 | 8 | 21.4 | 0.97 | 1.00 | - |
| magick | external | partial | 24 | 8 | 49.9 | 2.25 | 1.16 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 7.8 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 3 | 73.6 | 9.37 | 1.00 | - |
| magick | external | partial | 4 | 3 | 76.6 | 9.76 | 1.00 | - |
| magick | external | partial | 24 | 3 | 77.4 | 9.86 | 1.00 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 3.6 | 1.00 | 0.99 | - |
| magick | external | partial | 1 | 1 | 31.6 | 8.66 | 0.99 | - |
| mtvtoppm | external | no | 1 | 1 | 28.4 | 7.77 | 1.00 | - |
| imgalifier | own | partial | 4 | 1 | 3.5 | 0.97 | 0.99 | - |
| magick | external | partial | 4 | 1 | 32.1 | 8.79 | 0.99 | - |
| imgalifier | own | partial | 24 | 1 | 4.0 | 1.09 | 0.99 | - |
| magick | external | partial | 24 | 1 | 30.6 | 8.38 | 1.27 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 20.2 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 5 | 55.4 | 3.29 | 1.00 | error 1 |
| magick | external | partial | 1 | 6 | 84.2 | 4.18 | 1.00 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 22.8 | 1.13 | 0.99 | mismatch 1 |
| imgalifier | own | partial | 4 | 6 | 20.3 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 5 | 52.9 | 3.14 | 1.03 | error 1 |
| magick | external | partial | 4 | 6 | 82.5 | 4.09 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 24 | 6 | 20.3 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 24 | 5 | 56.5 | 3.35 | 1.06 | error 1 |
| magick | external | partial | 24 | 6 | 73.6 | 3.65 | 1.33 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 29.9 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 144.6 | 4.84 | 1.00 | - |
| magick | external | partial | 1 | 3 | 132.4 | 4.43 | 0.98 | - |
| ppmtopcx | external | no | 1 | 3 | 80.1 | 2.68 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 147.0 | 4.92 | 1.01 | - |
| magick | external | partial | 4 | 3 | 134.8 | 4.51 | 0.99 | - |
| ffmpeg | external | yes | 24 | 3 | 146.6 | 4.91 | 1.01 | - |
| magick | external | partial | 24 | 3 | 136.1 | 4.55 | 1.00 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 65.2 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 1 | 94.9 | 1.46 | 1.00 | - |
| magick | external | partial | 1 | 1 | 57.2 | 0.88 | 1.00 | - |
| imgalifier | own | partial | 4 | 1 | 67.2 | 1.03 | 1.05 | - |
| ffmpeg | external | yes | 4 | 1 | 100.3 | 1.54 | 1.00 | - |
| magick | external | partial | 4 | 1 | 58.6 | 0.90 | 1.00 | - |
| imgalifier | own | partial | 24 | 1 | 64.1 | 0.98 | 1.17 | - |
| ffmpeg | external | yes | 24 | 1 | 97.6 | 1.50 | 1.02 | - |
| magick | external | partial | 24 | 1 | 57.7 | 0.88 | 1.13 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 40.0 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 42 | 95.7 | 2.39 | 1.00 | - |
| magick | external | partial | 1 | 42 | 60.4 | 1.51 | 1.00 | - |
| png | external | no | 1 | 42 | 16.1 | 0.40 | 0.99 | - |
| imgalifier | own | partial | 4 | 42 | 31.6 | 0.79 | 1.14 | - |
| ffmpeg | external | yes | 4 | 42 | 92.8 | 2.32 | 1.05 | - |
| magick | external | partial | 4 | 42 | 61.6 | 1.54 | 1.00 | - |
| imgalifier | own | partial | 24 | 42 | 30.0 | 0.75 | 1.34 | - |
| ffmpeg | external | yes | 24 | 42 | 98.5 | 2.46 | 1.10 | - |
| magick | external | partial | 24 | 42 | 59.2 | 1.48 | 1.14 | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 197.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 681.7 | 3.45 | 1.00 | - |
| magick | external | partial | 1 | 3 | 1381 | 6.98 | 1.00 | - |
| png | external | no | 1 | 3 | 221.2 | 1.12 | 1.00 | - |
| imgalifier | own | yes | 4 | 3 | 73.6 | 0.37 | 1.89 | - |
| ffmpeg | external | yes | 4 | 3 | 689.7 | 3.49 | 1.00 | - |
| magick | external | partial | 4 | 3 | 1374 | 6.95 | 1.00 | - |
| imgalifier | own | yes | 24 | 3 | 40.9 | 0.21 | 2.87 | - |
| ffmpeg | external | yes | 24 | 3 | 700.0 | 3.54 | 1.00 | - |
| magick | external | partial | 24 | 3 | 1363 | 6.90 | 1.02 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 1987 | 1.00 | 1.00 | - |
| optipng -o2 | external | no | 1 | 3 | 8159 | 4.11 | 1.00 | - |
| oxipng | external | yes | 1 | 3 | 2620 | 1.32 | 1.00 | tool_missing 1 |
| imgalifier | own | yes | 4 | 3 | 551.0 | 0.28 | 3.26 | - |
| oxipng | external | yes | 4 | 3 | 1669 | 0.84 | 1.49 | - |
| imgalifier | own | yes | 24 | 3 | 226.5 | 0.11 | 8.40 | - |
| oxipng | external | yes | 24 | 3 | 1621 | 0.82 | 1.53 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 12.4 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 26 | 66.3 | 5.36 | 1.00 | - |
| image | external | no | 1 | 19 | 15.2 | 1.66 | 0.99 | error 7 |
| magick | external | partial | 1 | 26 | 45.4 | 3.68 | 1.00 | - |
| imgalifier | own | partial | 4 | 26 | 12.5 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 26 | 62.3 | 5.04 | 1.08 | - |
| magick | external | partial | 4 | 26 | 45.4 | 3.68 | 1.00 | - |
| imgalifier | own | partial | 24 | 26 | 12.2 | 0.98 | 1.00 | - |
| ffmpeg | external | yes | 24 | 26 | 65.9 | 5.33 | 1.16 | - |
| magick | external | partial | 24 | 26 | 45.0 | 3.64 | 1.15 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.3 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 128.0 | 29.48 | 1.00 | - |
| magick | external | partial | 1 | 3 | 76.9 | 17.72 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 128.0 | 29.48 | 1.02 | - |
| magick | external | partial | 4 | 3 | 77.8 | 17.92 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 134.4 | 30.94 | 1.02 | - |
| magick | external | partial | 24 | 3 | 79.4 | 18.29 | 1.00 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 20.7 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 7 | 63.1 | 3.06 | 1.00 | mismatch 1 |
| pillow | external | no | 1 | 6 | 81.6 | 4.24 | 1.00 | error 1 |
| imgalifier | own | partial | 4 | 7 | 20.6 | 1.00 | 1.00 | - |
| magick | external | partial | 4 | 7 | 65.0 | 3.15 | 1.00 | mismatch 1 |
| imgalifier | own | partial | 24 | 7 | 20.5 | 0.99 | 1.00 | - |
| magick | external | partial | 24 | 7 | 59.3 | 2.87 | 1.21 | mismatch 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 56.3 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 3 | 479.9 | 8.52 | 1.00 | - |
| magick | external | partial | 4 | 3 | 481.4 | 8.55 | 1.00 | - |
| magick | external | partial | 24 | 3 | 492.1 | 8.74 | 1.00 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 29.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 4 | 63.6 | 2.14 | 1.00 | - |
| image | external | no | 1 | 4 | 21.1 | 0.71 | 1.00 | - |
| magick | external | partial | 1 | 4 | 69.9 | 2.35 | 1.00 | - |
| imgalifier | own | partial | 4 | 4 | 30.6 | 1.03 | 1.00 | - |
| ffmpeg | external | yes | 4 | 4 | 67.6 | 2.27 | 1.01 | - |
| magick | external | partial | 4 | 4 | 71.0 | 2.39 | 1.00 | - |
| imgalifier | own | partial | 24 | 4 | 30.7 | 1.03 | 1.00 | - |
| ffmpeg | external | yes | 24 | 4 | 70.8 | 2.38 | 1.05 | - |
| magick | external | partial | 24 | 4 | 67.6 | 2.27 | 1.11 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.1 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 178.1 | 4.80 | 0.96 | - |
| magick | external | partial | 1 | 3 | 113.7 | 3.07 | 1.00 | - |
| pamtoqoi | external | no | 1 | 3 | 47.4 | 1.28 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 178.4 | 4.81 | 1.03 | - |
| magick | external | partial | 4 | 3 | 114.9 | 3.10 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 178.2 | 4.80 | 1.03 | - |
| magick | external | partial | 24 | 3 | 115.6 | 3.12 | 1.00 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 34.0 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 6 | 58.1 | 1.71 | 1.00 | - |
| magick | external | partial | 1 | 6 | 47.0 | 1.38 | 1.00 | - |
| sgitopnm | external | no | 1 | 5 | 37.1 | 1.15 | 0.98 | error 1 |
| imgalifier | own | partial | 4 | 6 | 34.3 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 6 | 54.1 | 1.59 | 1.07 | - |
| magick | external | partial | 4 | 6 | 48.7 | 1.43 | 1.03 | - |
| imgalifier | own | partial | 24 | 6 | 34.1 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 24 | 6 | 57.7 | 1.70 | 1.11 | - |
| magick | external | partial | 24 | 6 | 46.8 | 1.38 | 1.74 | - |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 44.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 170.6 | 3.82 | 1.00 | - |
| magick | external | partial | 1 | 3 | 100.4 | 2.25 | 1.00 | - |
| pnmtosgi | external | no | 1 | 3 | 71.2 | 1.59 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 174.6 | 3.91 | 1.00 | - |
| magick | external | partial | 4 | 3 | 101.9 | 2.28 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 177.5 | 3.97 | 1.01 | - |
| magick | external | partial | 24 | 3 | 105.3 | 2.36 | 1.03 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 15.9 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 6 | 45.1 | 2.83 | 1.00 | - |
| magick | external | partial | 1 | 6 | 40.9 | 2.57 | 1.00 | - |
| rasttopnm | external | no | 1 | 6 | 11.6 | 0.73 | 0.99 | - |
| imgalifier | own | partial | 4 | 6 | 16.0 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 4 | 6 | 43.8 | 2.75 | 1.05 | - |
| magick | external | partial | 4 | 6 | 42.5 | 2.67 | 1.00 | - |
| imgalifier | own | partial | 24 | 6 | 15.2 | 0.95 | 1.00 | - |
| ffmpeg | external | yes | 24 | 6 | 45.5 | 2.86 | 1.09 | - |
| magick | external | partial | 24 | 6 | 37.5 | 2.36 | 1.27 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 9.9 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 151.3 | 15.25 | 1.00 | - |
| magick | external | partial | 1 | 3 | 80.1 | 8.08 | 1.00 | - |
| pnmtorast | external | no | 1 | 3 | 45.7 | 4.60 | 0.99 | - |
| ffmpeg | external | yes | 4 | 3 | 152.0 | 15.33 | 1.03 | - |
| magick | external | partial | 4 | 3 | 82.3 | 8.30 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 153.9 | 15.52 | 1.03 | - |
| magick | external | partial | 24 | 3 | 82.3 | 8.29 | 1.02 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 14.2 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 12 | 49.4 | 3.48 | 1.00 | - |
| magick | external | partial | 1 | 12 | 52.5 | 3.70 | 1.00 | - |
| tgatoppm | external | no | 1 | 12 | 72.4 | 5.09 | 1.00 | - |
| imgalifier | own | partial | 4 | 12 | 14.3 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 12 | 47.5 | 3.34 | 1.04 | - |
| magick | external | partial | 4 | 12 | 52.9 | 3.72 | 1.00 | - |
| imgalifier | own | partial | 24 | 12 | 14.1 | 0.99 | 1.00 | - |
| ffmpeg | external | yes | 24 | 12 | 51.6 | 3.63 | 1.10 | - |
| magick | external | partial | 24 | 12 | 51.6 | 3.63 | 1.14 | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 11.3 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 145.2 | 12.82 | 1.00 | - |
| magick | external | partial | 1 | 3 | 117.3 | 10.37 | 1.00 | - |
| ppmtotga | external | no | 1 | 3 | 120.0 | 10.60 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 146.2 | 12.91 | 1.03 | - |
| magick | external | partial | 4 | 3 | 112.2 | 9.91 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 150.8 | 13.32 | 1.03 | - |
| magick | external | partial | 24 | 3 | 123.4 | 10.90 | 1.03 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 31.7 | 1.00 | 1.00 | mismatch 6 |
| ffmpeg | external | yes | 1 | 37 | 58.8 | 1.84 | 1.00 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 44.6 | 1.41 | 0.99 | mismatch 7 |
| tiff | external | no | 1 | 35 | 12.3 | 0.39 | 0.99 | error 9 |
| imgalifier | own | partial | 4 | 44 | 24.8 | 0.78 | 1.38 | mismatch 6 |
| ffmpeg | external | yes | 4 | 37 | 56.4 | 1.76 | 1.05 | error 7, mismatch 10 |
| magick | external | partial | 4 | 44 | 45.5 | 1.43 | 1.00 | mismatch 7 |
| imgalifier | own | partial | 24 | 44 | 21.2 | 0.67 | 1.68 | mismatch 6 |
| ffmpeg | external | yes | 24 | 37 | 63.1 | 1.98 | 1.09 | error 7, mismatch 10 |
| magick | external | partial | 24 | 44 | 44.9 | 1.42 | 1.20 | mismatch 7 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 541.8 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 355.5 | 0.66 | 1.00 | - |
| magick | external | partial | 1 | 3 | 846.5 | 1.56 | 1.00 | - |
| tiff | external | no | 1 | 3 | 103.5 | 0.19 | 1.00 | - |
| imgalifier | own | yes | 4 | 3 | 144.8 | 0.27 | 3.14 | - |
| ffmpeg | external | yes | 4 | 3 | 361.7 | 0.67 | 1.01 | - |
| magick | external | partial | 4 | 3 | 844.4 | 1.56 | 1.00 | - |
| imgalifier | own | yes | 24 | 3 | 44.8 | 0.08 | 7.89 | - |
| ffmpeg | external | yes | 24 | 3 | 361.9 | 0.67 | 1.01 | - |
| magick | external | partial | 24 | 3 | 834.6 | 1.54 | 1.00 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 9.8 | 1.00 | 1.00 | - |
| magick | external | partial | 1 | 3 | 60.1 | 6.12 | 1.00 | - |
| imgalifier | own | partial | 4 | 3 | 10.2 | 1.04 | 1.00 | - |
| magick | external | partial | 4 | 3 | 61.2 | 6.23 | 1.00 | - |
| imgalifier | own | partial | 24 | 3 | 8.7 | 0.89 | 0.99 | - |
| magick | external | partial | 24 | 3 | 53.1 | 5.41 | 1.38 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.8 | 1.00 | 0.99 | - |
| ffmpeg | external | yes | 1 | 1 | 49.4 | 10.32 | 1.00 | - |
| magick | external | partial | 1 | 1 | 62.2 | 12.98 | 1.00 | - |
| wbmptopbm | external | no | 1 | 1 | 6.1 | 1.27 | 0.97 | - |
| imgalifier | own | partial | 4 | 1 | 4.7 | 0.98 | 0.99 | - |
| ffmpeg | external | yes | 4 | 1 | 40.3 | 8.42 | 1.19 | - |
| magick | external | partial | 4 | 1 | 62.8 | 13.10 | 1.00 | - |
| imgalifier | own | partial | 24 | 1 | 5.0 | 1.04 | 0.99 | - |
| ffmpeg | external | yes | 24 | 1 | 48.2 | 10.07 | 1.30 | - |
| magick | external | partial | 24 | 1 | 53.4 | 11.15 | 1.44 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 47.4 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 34 | 92.1 | 2.05 | 1.00 | error 4 |
| image-webp | dependency | no | 1 | 38 | 32.2 | 0.68 | 1.00 | - |
| magick | external | partial | 1 | 38 | 55.3 | 1.17 | 1.00 | - |
| imgalifier | own | partial | 4 | 38 | 48.7 | 1.03 | 1.00 | - |
| ffmpeg | external | yes | 4 | 34 | 92.7 | 2.06 | 1.01 | error 4 |
| magick | external | partial | 4 | 38 | 56.7 | 1.20 | 1.00 | - |
| imgalifier | own | partial | 24 | 38 | 48.4 | 1.02 | 1.00 | - |
| ffmpeg | external | yes | 24 | 34 | 98.1 | 2.18 | 1.04 | error 4 |
| magick | external | partial | 24 | 38 | 55.8 | 1.18 | 1.13 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 2482 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 1624 | 0.65 | 1.00 | - |
| image-webp | dependency | no | 1 | 3 | 36.6 | 0.01 | 1.00 | - |
| magick | external | partial | 1 | 3 | 1563 | 0.63 | 1.00 | - |
| imgalifier | own | partial | 4 | 3 | 1553 | 0.63 | 2.22 | - |
| ffmpeg | external | yes | 4 | 3 | 1632 | 0.66 | 1.00 | - |
| magick | external | partial | 4 | 3 | 1576 | 0.64 | 1.00 | - |
| imgalifier | own | partial | 24 | 3 | 1426 | 0.57 | 2.49 | - |
| ffmpeg | external | yes | 24 | 3 | 1627 | 0.66 | 1.00 | - |
| magick | external | partial | 24 | 3 | 1558 | 0.63 | 1.00 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 62.1 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 3 | 342.8 | 5.52 | 1.00 | - |
| magick | external | partial | 1 | 3 | 291.7 | 4.70 | 1.00 | - |
| ffmpeg | external | yes | 4 | 3 | 346.0 | 5.58 | 1.02 | - |
| magick | external | partial | 4 | 3 | 293.3 | 4.73 | 1.00 | - |
| ffmpeg | external | yes | 24 | 3 | 346.4 | 5.58 | 1.03 | - |
| magick | external | partial | 24 | 3 | 291.5 | 4.70 | 1.00 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.2 | 1.00 | 0.99 | - |
| ffmpeg | external | yes | 1 | 1 | 51.7 | 5.60 | 1.00 | - |
| magick | external | partial | 1 | 1 | 51.0 | 5.53 | 1.00 | - |
| xbmtopbm | external | no | 1 | 1 | 10.6 | 1.15 | 0.98 | - |
| imgalifier | own | partial | 4 | 1 | 9.6 | 1.04 | 1.00 | - |
| ffmpeg | external | yes | 4 | 1 | 46.3 | 5.02 | 1.19 | - |
| magick | external | partial | 4 | 1 | 48.1 | 5.22 | 1.00 | - |
| imgalifier | own | partial | 24 | 1 | 9.6 | 1.04 | 1.00 | - |
| ffmpeg | external | yes | 24 | 1 | 52.0 | 5.64 | 1.43 | - |
| magick | external | partial | 24 | 1 | 40.5 | 4.39 | 1.32 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 40.7 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 4 | 53.7 | 1.32 | 1.00 | - |
| magick | external | partial | 1 | 4 | 124.5 | 3.06 | 1.00 | - |
| xpmtoppm | external | no | 1 | 4 | 48.6 | 1.19 | 0.99 | - |
| imgalifier | own | partial | 4 | 4 | 41.2 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 4 | 52.9 | 1.30 | 1.03 | - |
| magick | external | partial | 4 | 4 | 125.3 | 3.08 | 1.00 | - |
| imgalifier | own | partial | 24 | 4 | 41.3 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 24 | 4 | 53.1 | 1.31 | 1.08 | - |
| magick | external | partial | 24 | 4 | 122.0 | 3.00 | 1.07 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | not ok |
|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 33.8 | 1.00 | 1.00 | - |
| ffmpeg | external | yes | 1 | 4 | 50.5 | 1.49 | 1.00 | - |
| magick | external | partial | 1 | 4 | 56.3 | 1.66 | 1.00 | - |
| xwdtopnm | external | no | 1 | 4 | 31.8 | 0.94 | 0.99 | mismatch 2 |
| imgalifier | own | partial | 4 | 4 | 34.2 | 1.01 | 1.00 | - |
| ffmpeg | external | yes | 4 | 4 | 48.6 | 1.44 | 1.02 | - |
| magick | external | partial | 4 | 4 | 58.6 | 1.73 | 1.00 | - |
| imgalifier | own | partial | 24 | 4 | 38.7 | 1.14 | 1.00 | - |
| ffmpeg | external | yes | 24 | 4 | 48.8 | 1.44 | 1.06 | - |
| magick | external | partial | 24 | 4 | 54.8 | 1.62 | 1.15 | - |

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

390 rows with status error, limit_hit, timeout or mismatch.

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
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier-j2k-own [decode] | 1 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier-j2k-own [decode] | 24 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier-j2k-own [decode] | 4 | psnr 9.2 |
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

