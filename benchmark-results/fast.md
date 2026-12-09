# Benchmark report

Source: fast.csv, 3528 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (39): pnm encode 0.06 (magick), bmp encode 0.07 (ppmtobmp), tga encode 0.08 (magick), dds encode 0.09 (magick), miff encode 0.12 (magick), psd encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), viff decode 0.16 (magick), avs decode 0.16 (magick), jxl-lossless encode 0.17 (jxl-encoder), webp-lossy encode-lossy 0.22 (magick), sun encode 0.23 (pnmtorast), jpeg-ls-lossless encode 0.28 (ffmpeg), tga decode 0.29 (magick), pix decode 0.31 (magick), webp-lossless encode 0.34 (magick), dcx decode 0.37 (magick), dpx decode 0.39 (magick), pcx encode 0.39 (ppmtopcx), miff decode 0.41 (magick), fits decode 0.43 (magick), ico decode 0.46 (image), jpeg-baseline encode-lossy 0.46 (cjpeg), farbfeld encode 0.47 (magick), farbfeld decode 0.50 (image), sun decode 0.50 (rasttopnm), psd decode 0.55 (magick), sgi encode 0.64 (pnmtosgi), pnm decode 0.67 (image), jpeg-optimized encode-lossy 0.71 (cjpeg -optimize), pcx decode 0.73 (pcxtoppm), png-optimized encode 0.75 (oxipng), wbmp decode 0.79 (wbmptopbm), qoi encode 0.81 (pamtoqoi), heif decode 0.85 (magick), avif decode 0.88 (magick), png encode 0.91 (png), bmp decode 0.91 (image), xbm decode 0.93 (xbmtopbm)
- **On par** (6): gif decode 0.95 (image), png decode 0.96 (png), sgi decode 0.98 (magick), webp decode 0.99 (image-webp), exr decode 0.99 (magick), dds decode 1.03 (image)
- **Slower** (14): xwd decode 1.07 (xwdtopnm), jpeg-lossless decode 1.12 (djpeg (libjpeg-turbo 3)), tiff decode 1.16 (tiff), jpeg2000-lossless encode 1.17 (magick), qoi decode 1.19 (image), xpm decode 1.19 (xpmtoppm), jpeg-ls decode 1.22 (dcmnorm-jpegls), jpeg decode 1.31 (zune-jpeg), hdr decode 1.32 (image), tiff-deflate encode 1.43 (tiff), jpeg2000 decode 1.47 (hayro-jpeg2000), jpeg-progressive encode-lossy 1.52 (cjpeg -progressive), jxl decode 2.41 (djxl), webp-lossless-fast encode 2.52 (image-webp)

### imgalifier, 4 threads

- **Faster** (34): jxl-lossless encode 0.11 (cjxl -e 3), mtv decode 0.13 (mtvtoppm), avs decode 0.17 (magick), viff decode 0.18 (magick), webp-lossless encode 0.29 (magick), tga decode 0.30 (ffmpeg), png encode 0.31 (png), png-optimized encode 0.32 (oxipng), pix decode 0.36 (magick), dpx decode 0.37 (magick), tiff-deflate encode 0.41 (tiff), miff decode 0.41 (magick), dcx decode 0.42 (magick), jpeg-baseline encode-lossy 0.45 (cjpeg), fits decode 0.46 (magick), sun decode 0.47 (rasttopnm), ico decode 0.47 (image), farbfeld decode 0.48 (image), psd decode 0.53 (magick), avif decode 0.59 (magick), jpeg2000-lossless encode 0.63 (magick), pnm decode 0.64 (image), dds decode 0.74 (image), wbmp decode 0.75 (wbmptopbm), jpeg-optimized encode-lossy 0.76 (cjpeg -optimize), pcx decode 0.76 (pcxtoppm), exr decode 0.81 (magick), jpeg2000 decode 0.83 (hayro-jpeg2000), heif decode 0.86 (magick), bmp decode 0.91 (image), xbm decode 0.93 (xbmtopbm), tiff decode 0.93 (tiff), gif decode 0.94 (image), sgi decode 0.95 (sgitopnm)
- **On par** (2): png decode 0.98 (png), webp decode 1.00 (image-webp)
- **Slower** (10): xwd decode 1.08 (xwdtopnm), jpeg-lossless decode 1.09 (djpeg (libjpeg-turbo 3)), xpm decode 1.17 (xpmtoppm), qoi decode 1.19 (image), jpeg-ls decode 1.21 (dcmnorm-jpegls), jpeg decode 1.28 (zune-jpeg), hdr decode 1.28 (image), jpeg-progressive encode-lossy 1.59 (cjpeg -progressive), webp-lossless-fast encode 1.96 (image-webp), jxl decode 2.45 (djxl)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 88.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 100.9 | 1.14 | 0.99 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |
| imgalifier | wrapper | partial | 4 | 27 | 59.2 | 0.67 | 1.86 | - | - | - | - |
| magick | external | partial | 4 | 27 | 99.9 | 1.13 | 1.00 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 5.7 | 1.00 | 0.81 | - | - | - | - |
| avstopam | external | no | 1 | 2 | 55.0 | 9.58 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 35.0 | 6.09 | 0.97 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 5.8 | 1.01 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 2 | 34.4 | 5.99 | 0.99 | - | - | exact 2 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 11.1 | 1.00 | 0.93 | - | - | exact 24 | - |
| bmptopnm | external | no | 1 | 24 | 15.8 | 1.45 | 0.99 | - | - | exact 22, psnr>=51.2 2 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 52.5 | 4.82 | 0.99 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 11.3 | 1.04 | 0.99 | - | - | - | error 2 |
| magick | external | partial | 1 | 26 | 43.3 | 3.91 | 0.99 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |
| imgalifier | own | partial | 4 | 26 | 11.0 | 0.99 | 1.01 | - | - | exact 24 | - |
| ffmpeg | external | yes | 4 | 24 | 48.3 | 4.43 | 1.05 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| magick | external | partial | 4 | 26 | 43.0 | 3.88 | 1.00 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.5 | 1.00 | 0.99 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 129.8 | 29.06 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.1 | 17.03 | 1.00 | 11888 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 65.8 | 14.72 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 123.5 | 27.65 | 1.03 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 76.4 | 17.12 | 1.00 | 11888 | 1.173 | exact 3 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 17.1 | 1.00 | 0.85 | - | - | - | - |
| magick | external | partial | 1 | 7 | 165.8 | 9.68 | 1.00 | - | - | psnr>=21.8 7 | mismatch 7 |
| imgalifier | own | partial | 4 | 7 | 17.1 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 166.0 | 9.69 | 1.00 | - | - | psnr>=21.8 7 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 38.4 | 1.00 | 0.94 | - | - | - | - |
| magick | external | partial | 1 | 1 | 104.3 | 2.72 | 0.99 | - | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 122.9 | 3.20 | 0.69 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 38.2 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 91.0 | 2.37 | 1.00 | - | - | exact 1 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 20.5 | 1.00 | 0.94 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 53.1 | 2.59 | 1.00 | - | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 11.4 | 0.70 | 0.99 | - | - | - | error 3 |
| magick | external | partial | 1 | 8 | 55.2 | 2.70 | 0.99 | - | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 265.7 | 12.96 | 1.00 | - | - | psnr>=52.3 5 | - |
| imgalifier | own | partial | 4 | 8 | 14.5 | 0.71 | 1.25 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 4 | 8 | 49.3 | 2.41 | 1.07 | - | - | psnr>=52.4 5 | - |
| magick | external | partial | 4 | 8 | 54.9 | 2.68 | 1.00 | - | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 17.0 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 194.0 | 11.39 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 4 | 3 | 192.0 | 11.27 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 16.0 | 1.00 | 0.85 | - | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 71.8 | 4.94 | 0.99 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 1 | 10 | 41.4 | 2.59 | 0.99 | - | - | exact 5, psnr>=48.1 5 | - |
| imgalifier | own | partial | 4 | 10 | 15.6 | 0.97 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 9 | 64.1 | 4.41 | 1.09 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 4 | 10 | 42.1 | 2.63 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 78.4 | 1.00 | 0.96 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 113.0 | 1.44 | 1.00 | - | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 104.4 | 1.24 | 1.00 | - | - | - | error 2 |
| magick | external | partial | 1 | 27 | 81.6 | 1.02 | 0.99 | - | - | exact 6, psnr>=50.1 20 | error 1 |
| imgalifier | own | partial | 4 | 28 | 63.4 | 0.81 | 1.38 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 4 | 28 | 96.9 | 1.24 | 1.20 | - | - | psnr>=51.9 26 | - |
| magick | external | partial | 4 | 27 | 81.2 | 1.01 | 1.00 | - | - | exact 6, psnr>=50.1 20 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 10.8 | 1.00 | 0.83 | - | - | exact 2 | - |
| image | external | no | 1 | 2 | 21.6 | 2.01 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 2 | 34.3 | 3.19 | 0.98 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 10.3 | 0.96 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 4 | 2 | 34.5 | 3.21 | 1.00 | - | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 41.2 | 1.00 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 88.4 | 2.15 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 89.3 | 2.17 | 1.00 | 38961 | 1.000 | exact 3 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 18.2 | 1.00 | 0.87 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 52.1 | 2.82 | 0.99 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 48.6 | 2.68 | 1.00 | - | - | psnr>=5.6 6 | mismatch 6 |
| magick | external | partial | 1 | 6 | 47.5 | 2.62 | 0.99 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |
| imgalifier | own | partial | 4 | 6 | 17.9 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 46.6 | 2.53 | 1.08 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| magick | external | partial | 4 | 6 | 47.6 | 2.62 | 1.00 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 17.4 | 1.00 | 0.99 | - | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 55.4 | 3.18 | 1.00 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| image | external | no | 1 | 15 | 18.3 | 1.05 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 15 | 55.6 | 3.20 | 1.00 | - | - | exact 15 | - |
| imgalifier | own | partial | 4 | 15 | 17.1 | 0.99 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 4 | 15 | 50.6 | 2.91 | 1.09 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| magick | external | partial | 4 | 15 | 54.9 | 3.16 | 1.00 | - | - | exact 15 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 52.4 | 1.00 | 0.96 | - | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 39.8 | 0.76 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 71.5 | 1.36 | 0.99 | - | - | psnr>=51.4 3 | - |
| imgalifier | own | partial | 4 | 3 | 50.8 | 0.97 | 1.00 | - | - | psnr>=55.1 3 | - |
| magick | external | partial | 4 | 3 | 70.9 | 1.35 | 1.00 | - | - | psnr>=51.4 3 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 159.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 184.7 | 1.16 | 1.00 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |
| imgalifier | own | partial | 4 | 12 | 159.0 | 1.00 | 1.02 | - | - | - | - |
| magick | external | partial | 4 | 12 | 182.1 | 1.14 | 1.01 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 144.7 | 1.00 | 0.99 | - | - | - | - |
| imgalifier | wrapper | partial | 4 | 8 | 105.4 | 0.73 | 1.68 | - | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 164.9 | 1.00 | 1.00 | 2691 | 1.000 | exact 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 138.9 | 0.84 | 1.88 | 2691 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.85 | - | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.57 | 0.94 | - | - | - | error 1 |
| magick | external | partial | 1 | 4 | 4.4 | 25.09 | 0.91 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 4 | 0.2 | 0.89 | 0.94 | - | - | exact 3 | - |
| magick | external | partial | 4 | 4 | 3.7 | 21.41 | 0.97 | - | - | exact 3 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 15.7 | 1.00 | 0.99 | - | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 18.4 | 1.17 | 0.99 | - | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 57.1 | 3.64 | 0.99 | - | - | psnr>=11.4 20 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 21.3 | 1.35 | 1.00 | - | - | psnr>=7.1 24 | mismatch 3 |
| magick | external | partial | 1 | 24 | 53.2 | 3.39 | 1.00 | - | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 12.4 | 0.79 | 0.99 | - | - | - | - |
| imgalifier | own | partial | 4 | 24 | 15.3 | 0.97 | 1.03 | - | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 4 | 24 | 53.7 | 3.42 | 1.05 | - | - | psnr>=11.4 20 | mismatch 7 |
| magick | external | partial | 4 | 24 | 53.3 | 3.39 | 1.00 | - | - | exact 24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.3 | 1.00 | 0.99 | 731 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 15.9 | 2.19 | 0.81 | 731 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 23.9 | 3.29 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 93.7 | 12.88 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 125.6 | 17.27 | 1.00 | 485 | 0.664 | psnr>=42.2 3 | - |
| imgalifier | own | partial | 4 | 3 | 7.2 | 0.99 | 1.14 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 4 | 3 | 93.4 | 12.84 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 18.3 | 1.00 | 1.00 | 703 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 25.8 | 1.40 | 0.99 | 703 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 19.7 | 1.07 | 1.12 | 703 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 80.4 | 1.00 | 1.00 | 676 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 52.8 | 0.66 | 0.99 | 676 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 84.0 | 1.04 | 1.16 | 676 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 57.1 | 1.00 | 0.98 | - | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 50.9 | 0.89 | 0.99 | - | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 98.7 | 1.73 | 0.99 | - | - | psnr>=13.1 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 1 | 55.4 | 0.97 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 98.1 | 1.72 | 1.02 | - | - | psnr>=13.1 1 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 56.1 | 1.00 | 0.99 | - | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 52.6 | 0.94 | 1.00 | - | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 45.9 | 0.82 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 213.8 | 3.81 | 1.00 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 55.7 | 0.99 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 4 | 2 | 208.1 | 3.71 | 1.01 | - | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 112.1 | 1.00 | 1.00 | 4063 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 394.6 | 3.52 | 1.00 | 5852 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 395.1 | 3.52 | 1.01 | 5852 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 30 | 373.2 | 1.00 | 1.00 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 484.4 | 1.30 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 257.2 | 0.69 | 1.00 | - | - | exact 25, psnr>=4.3 5 | mismatch 2 |
| magick | external | partial | 1 | 30 | 274.2 | 0.73 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 370.0 | 0.99 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 30 | 209.4 | 0.56 | 1.50 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 4 | 30 | 478.6 | 1.28 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| magick | external | partial | 4 | 30 | 271.0 | 0.73 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 4 | 30 | 366.1 | 0.98 | 1.00 | - | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 507.7 | 1.00 | 1.00 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1021 | 2.01 | 1.00 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 435.1 | 0.86 | 0.98 | 2474 | 1.000 | psnr>=91.7 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 269.7 | 0.53 | 2.51 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 2124 | 4.18 | 5.74 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 4 | 3 | 429.6 | 0.85 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 409.5 | 1.00 | 1.00 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 25 | 171.0 | 0.39 | 0.99 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 303.3 | 0.74 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 28 | 168.8 | 0.41 | 3.28 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 4 | 25 | 69.3 | 0.16 | 2.77 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 4 | 28 | 146.5 | 0.36 | 3.64 | - | - | - | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 55.1 | 1.00 | 1.00 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 447.8 | 8.13 | 0.99 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 324.1 | 5.89 | 1.00 | 2870 | 1.107 | - | - |
| imgalifier | own | yes | 4 | 3 | 20.2 | 0.37 | 4.01 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 190.5 | 3.46 | 2.52 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 4 | 3 | 323.7 | 5.88 | 1.02 | 2870 | 1.107 | - | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 19.5 | 1.00 | 0.91 | - | - | - | - |
| magick | external | partial | 1 | 8 | 47.5 | 2.44 | 0.99 | - | - | exact 8 | - |
| imgalifier | own | partial | 4 | 8 | 20.3 | 1.04 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 8 | 49.1 | 2.52 | 1.00 | - | - | exact 8 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 8.3 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 72.2 | 8.64 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 71.6 | 8.58 | 1.00 | 10132 | 1.000 | exact 3 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 3.6 | 1.00 | 0.82 | - | - | - | - |
| magick | external | partial | 1 | 1 | 31.3 | 8.61 | 0.96 | - | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 28.3 | 7.80 | 0.99 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 3.6 | 0.99 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 28.4 | 7.82 | 1.00 | - | - | exact 1 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.2 | 1.00 | 0.95 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 53.3 | 3.29 | 1.00 | - | - | exact 5 | error 1 |
| magick | external | partial | 1 | 6 | 81.8 | 4.26 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 22.1 | 1.15 | 0.99 | - | - | exact 5, psnr>=12.6 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 6 | 19.9 | 1.04 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 51.7 | 3.19 | 1.04 | - | - | exact 5 | error 1 |
| magick | external | partial | 4 | 6 | 80.6 | 4.20 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 30.4 | 1.00 | 1.00 | 9778 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 141.5 | 4.65 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 132.7 | 4.36 | 0.99 | 9778 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 78.7 | 2.59 | 1.00 | 9879 | 1.010 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 143.9 | 4.73 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 123.8 | 4.07 | 0.98 | 9778 | 1.000 | exact 3 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 17.8 | 1.00 | 0.83 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 98.6 | 5.54 | 0.94 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 56.8 | 3.19 | 0.98 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 20.0 | 1.12 | 1.14 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 89.8 | 5.05 | 1.01 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 55.1 | 3.10 | 1.00 | - | - | exact 1 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 15.0 | 1.00 | 0.97 | - | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 92.2 | 6.15 | 1.00 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 58.4 | 3.90 | 1.00 | - | - | exact 42 | - |
| png | external | no | 1 | 42 | 15.6 | 1.04 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 42 | 15.3 | 1.02 | 1.14 | - | - | exact 42 | - |
| ffmpeg | external | yes | 4 | 42 | 88.4 | 5.89 | 1.06 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 4 | 42 | 58.6 | 3.90 | 1.00 | - | - | exact 42 | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 201.0 | 1.00 | 1.00 | 3686 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 672.9 | 3.35 | 1.00 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1377 | 6.85 | 1.00 | 3293 | 0.893 | exact 3 | - |
| png | external | no | 1 | 3 | 220.4 | 1.10 | 1.00 | 3304 | 0.896 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 68.3 | 0.34 | 2.35 | 3689 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 663.9 | 3.30 | 1.01 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1373 | 6.83 | 1.00 | 3293 | 0.893 | exact 3 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 1971 | 1.00 | 1.00 | 3278 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8171 | 4.14 | 1.00 | 3114 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2624 | 1.33 | 1.00 | 2995 | 0.914 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 532.9 | 0.27 | 3.45 | 3288 | 1.003 | exact 3 | - |
| oxipng | external | yes | 4 | 3 | 1642 | 0.83 | 1.50 | 2995 | 0.914 | exact 3 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 11.2 | 1.00 | 0.86 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 63.2 | 5.66 | 1.00 | - | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 11.8 | 1.46 | 0.99 | - | - | - | error 7 |
| magick | external | partial | 1 | 26 | 43.5 | 3.90 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| imgalifier | own | partial | 4 | 26 | 10.9 | 0.97 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 4 | 26 | 58.4 | 5.23 | 1.09 | - | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 4 | 26 | 43.6 | 3.91 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 123.7 | 28.30 | 1.00 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 75.5 | 17.27 | 0.99 | 14610 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 127.5 | 29.18 | 1.03 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 4 | 3 | 76.0 | 17.39 | 1.00 | 14610 | 1.442 | exact 3 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 32.4 | 1.00 | 0.91 | - | - | - | - |
| magick | external | partial | 1 | 7 | 61.5 | 1.90 | 0.99 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| pillow | external | no | 1 | 6 | 79.5 | 2.62 | 0.99 | - | - | exact 5, psnr>=53.1 1 | error 1 |
| imgalifier | own | partial | 4 | 7 | 31.2 | 0.96 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 61.5 | 1.90 | 1.00 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 56.0 | 1.00 | 1.00 | 10727 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 478.8 | 8.55 | 0.99 | 16632 | 1.550 | exact 3 | - |
| magick | external | partial | 4 | 3 | 473.1 | 8.45 | 0.99 | 16632 | 1.550 | exact 3 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 23.9 | 1.00 | 0.95 | - | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 62.3 | 2.61 | 1.00 | - | - | exact 4 | - |
| image | external | no | 1 | 4 | 20.1 | 0.84 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 4 | 69.1 | 2.89 | 0.99 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 23.9 | 1.00 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 4 | 4 | 61.4 | 2.57 | 1.02 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 67.6 | 2.83 | 1.00 | - | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.6 | 1.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 167.8 | 4.46 | 1.00 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 112.5 | 2.99 | 1.00 | 5551 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 46.5 | 1.24 | 0.99 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 179.1 | 4.76 | 1.02 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 113.4 | 3.01 | 1.00 | 5551 | 1.000 | exact 3 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 36.2 | 1.00 | 0.93 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 63.6 | 1.76 | 0.98 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 49.7 | 1.37 | 0.99 | - | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 39.9 | 1.15 | 0.97 | - | - | exact 5 | error 1 |
| imgalifier | own | partial | 4 | 6 | 36.1 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 57.9 | 1.60 | 1.07 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 4 | 6 | 52.0 | 1.44 | 1.03 | - | - | exact 6 | - |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 45.1 | 1.00 | 1.00 | 9957 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 167.7 | 3.72 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 98.7 | 2.19 | 1.00 | 9965 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 70.9 | 1.57 | 1.00 | 9948 | 0.999 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 168.7 | 3.74 | 1.01 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 4 | 3 | 99.0 | 2.20 | 1.00 | 9965 | 1.001 | exact 3 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 6.8 | 1.00 | 0.85 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 58.2 | 8.53 | 0.99 | - | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 44.9 | 6.58 | 0.99 | - | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 13.7 | 2.00 | 0.97 | - | - | exact 6 | - |
| imgalifier | own | partial | 4 | 6 | 6.4 | 0.94 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 47.3 | 6.93 | 1.04 | - | - | exact 6 | - |
| magick | external | partial | 4 | 6 | 46.1 | 6.76 | 0.99 | - | - | exact 6 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 10.8 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 147.3 | 13.64 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 78.0 | 7.23 | 1.00 | 10131 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 47.5 | 4.40 | 0.99 | 10090 | 0.996 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 147.5 | 13.66 | 1.03 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 78.9 | 7.30 | 1.00 | 10131 | 1.000 | exact 3 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 15.0 | 1.00 | 0.75 | - | - | - | - |
| ffmpeg | external | yes | 1 | 12 | 58.2 | 3.89 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 12 | 61.2 | 4.08 | 0.98 | - | - | - | - |
| tgatoppm | external | no | 1 | 12 | 79.9 | 5.34 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 12 | 16.0 | 1.07 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 12 | 55.7 | 3.72 | 1.03 | - | - | - | - |
| magick | external | partial | 4 | 12 | 59.3 | 3.96 | 1.00 | - | - | - | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 9.0 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 143.1 | 15.85 | 0.99 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 115.6 | 12.81 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 115.7 | 12.81 | 0.99 | 9638 | 0.951 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 146.7 | 16.25 | 1.03 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 4 | 3 | 115.4 | 12.79 | 1.00 | 10130 | 1.000 | exact 3 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 17.7 | 1.00 | 0.91 | - | - | exact 26, psnr>=5.2 5 | mismatch 7 |
| ffmpeg | external | yes | 1 | 37 | 56.6 | 3.25 | 1.00 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 43.4 | 2.45 | 0.99 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| tiff | external | no | 1 | 35 | 11.6 | 0.70 | 0.99 | - | - | - | error 9 |
| imgalifier | own | partial | 4 | 44 | 14.1 | 0.80 | 1.26 | - | - | exact 26, psnr>=5.2 5 | mismatch 7 |
| ffmpeg | external | yes | 4 | 37 | 54.4 | 3.13 | 1.06 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 4 | 44 | 43.5 | 2.45 | 1.00 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 149.9 | 1.00 | 1.00 | 3739 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 349.5 | 2.33 | 1.00 | 5234 | 1.400 | exact 3 | - |
| magick | external | partial | 1 | 3 | 841.6 | 5.62 | 1.00 | 3531 | 0.944 | exact 3 | - |
| tiff | external | no | 1 | 3 | 104.8 | 0.70 | 1.00 | 5561 | 1.487 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 42.8 | 0.29 | 2.63 | 3739 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 351.3 | 2.34 | 1.01 | 5234 | 1.400 | exact 3 | - |
| magick | external | partial | 4 | 3 | 832.1 | 5.55 | 1.00 | 3531 | 0.944 | exact 3 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 9.4 | 1.00 | 0.87 | - | - | - | - |
| magick | external | partial | 1 | 3 | 58.3 | 6.17 | 0.99 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 10.3 | 1.09 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 3 | 58.5 | 6.19 | 1.00 | - | - | exact 3 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.7 | 1.00 | 0.95 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 48.9 | 10.33 | 0.97 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 62.6 | 13.22 | 0.98 | - | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 6.0 | 1.27 | 0.97 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 4.5 | 0.95 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 39.7 | 8.40 | 1.21 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 61.5 | 13.00 | 1.00 | - | - | exact 1 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 30.4 | 1.00 | 0.99 | - | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 34 | 89.0 | 3.13 | 1.00 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| image-webp | dependency | no | 1 | 38 | 30.7 | 1.01 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 38 | 53.7 | 1.77 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |
| imgalifier | own | partial | 4 | 38 | 30.7 | 1.01 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 4 | 34 | 88.3 | 3.10 | 1.02 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| magick | external | partial | 4 | 38 | 53.4 | 1.76 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 528.9 | 1.00 | 1.00 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1610 | 3.04 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1555 | 2.94 | 1.00 | 2356 | 0.911 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 436.0 | 0.82 | 1.23 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 1576 | 2.98 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1523 | 2.88 | 1.00 | 2356 | 0.911 | exact 3 | - |

### webp encode (webp-lossless-fast)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 89.8 | 1.00 | 1.00 | 3023 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 959.6 | 10.69 | 1.00 | 3281 | 1.085 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 35.7 | 0.40 | 1.00 | 3103 | 1.026 | exact 3 | - |
| magick | external | partial | 1 | 3 | 916.8 | 10.21 | 1.00 | 3281 | 1.085 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 69.8 | 0.78 | 1.25 | 3023 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 939.8 | 10.46 | 1.01 | 3281 | 1.085 | exact 3 | - |
| magick | external | partial | 4 | 3 | 902.2 | 10.05 | 1.00 | 3281 | 1.085 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 61.9 | 1.00 | 1.00 | 61 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 336.2 | 5.43 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 287.8 | 4.65 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 4 | 3 | 336.6 | 5.44 | 1.03 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 4 | 3 | 286.2 | 4.63 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.7 | 1.00 | 0.93 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 51.8 | 5.34 | 0.97 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 48.8 | 5.04 | 0.97 | - | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.4 | 1.08 | 0.99 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 9.7 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 43.6 | 4.50 | 1.20 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 47.5 | 4.90 | 1.00 | - | - | exact 1 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 42.7 | 1.00 | 0.96 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 51.4 | 1.20 | 1.00 | - | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 123.2 | 2.88 | 0.99 | - | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 45.2 | 1.06 | 0.99 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 42.4 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 50.8 | 1.19 | 1.04 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 122.7 | 2.87 | 1.00 | - | - | exact 4 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 35.6 | 1.00 | 0.95 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 47.3 | 1.33 | 1.00 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 55.3 | 1.55 | 0.99 | - | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 31.2 | 0.88 | 0.99 | - | - | exact 1, psnr>=9.5 3 | mismatch 2 |
| imgalifier | own | partial | 4 | 4 | 35.5 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 45.0 | 1.26 | 1.03 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 4 | 4 | 55.8 | 1.57 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |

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
| fast | jxl | decode | magick [decode] | 4 | error 28 |
| fast | png | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | png | encode | pngcrush [png-optimized] | 1 | tool_missing 1 |
| fast | pnm | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | psd | decode | ffmpeg [decode] | 1 | error 7 |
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

270 rows with status error, limit_hit, timeout or mismatch.

| status | mode | format | file | operation | implementation | threads | note |
|---|---|---|---|---|---|---|---|
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 4.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x575104b53f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5a8fa85cdf40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 5.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x592265050f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x63e33cc3bf40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5f8066aad040] Task finished with error code: -22 (Invalid argument) |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x557e10d1a040] Task finished with error code: -22 (Invalid argument) |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 4 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ab6d7b74800] Task finished with error code: -22 (Invalid argument) |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x55fc66198800] Task finished with error code: -22 (Invalid argument) |
| error | fast | ico | bench_corpus/ico/src00-2048x1536-cur-hotspot.cur | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5986d441fb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5c8f47f99b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5f6ac7eca980] [dec:psd @ 0x5f6ac7ece100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x62f9ecb8a980] [dec:psd @ 0x62f9ecb8e100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5b7626b7b980] [dec:psd @ 0x5b7626b7f100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x57bf7bc63980] [dec:psd @ 0x57bf7bc67100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x59832b420980] [dec:psd @ 0x59832b424100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x62807d39a980] [dec:psd @ 0x62807d39e100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x594a04bfd980] [dec:psd @ 0x594a04c01100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x63e0c7dd6980] [dec:psd @ 0x63e0c7dda100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5a13a7f01980] [dec:psd @ 0x5a13a7f05100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5e4a503dc980] [dec:psd @ 0x5e4a503e0100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5e5114212980] [dec:psd @ 0x5e5114216100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x61db5e05c980] [dec:psd @ 0x61db5e060100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | pillow [decode] | 1 | exit 1: PIL.UnidentifiedImageError: cannot identify image file 'tmp/bench_corpus/psd/src00-2048x1536-rgb16.psd' |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x60924841e980] [dec:psd @ 0x609248422100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x565299ec6980] [dec:psd @ 0x565299eca100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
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
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x64cd7f7ed900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x559ce3a9c900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x57f8eb19f900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x62b9badbd900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x593a596dd900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x65274f051900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x571587a50940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x58c1c0689940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x566b63cb7940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x652d1c618940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5d3e1d5be900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x56b7fbd97900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ddf8fffd900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x6301f4c02900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ffa15ee6bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x57044b5dcbc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5d83d38d5bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5a8a2871abc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x610f15b38b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x62633f9e4b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x559a620a5bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x645477219bc0] Task finished with error code: -22 (Invalid argument) |
| mismatch | fast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 1 | psnr 12.7 |
| mismatch | fast | avif | bench_corpus/avif/src00-2048x1536-avifenc-alpha-premultiplied.avif | decode | magick [decode] | 4 | psnr 12.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 1 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | ffmpeg [decode] | 4 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 1 | psnr 31.7 |
| mismatch | fast | bmp | bench_corpus/bmp/src00-2048x1536-argb4444.bmp | decode | magick [decode] | 4 | psnr 31.7 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray10.cin | decode | magick [decode] | 4 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 1 | psnr 21.8 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-gray8.cin | decode | magick [decode] | 4 | psnr 21.8 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb10.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12-le.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb12.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 1 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb16.cin | decode | magick [decode] | 4 | psnr 22.1 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 1 | psnr 21.9 |
| mismatch | fast | cineon | bench_corpus/cineon/src00-2048x1536-rgb8.cin | decode | magick [decode] | 4 | psnr 21.9 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 1 | psnr 6.1 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | ffmpeg [decode] | 4 | psnr 6.1 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | fitstopnm [decode] | 1 | psnr 6.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 4 | psnr 0.0 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | fitstopnm [decode] | 1 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 1 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 4 | psnr 6.5 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray-ffmpeg.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray16.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray32.fits | decode | fitstopnm [decode] | 1 | psnr 5.6 |
| mismatch | fast | fits | bench_corpus/fits/src00-2048x1536-gray8.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | fast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 1 | psnr 18.2 |
| mismatch | fast | gif | bench_corpus/gif/src00-2048x1536-rgba-transparent.gif | decode | ffmpeg [decode] | 4 | psnr 18.2 |
| mismatch | fast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 1 | psnr 7.4 |
| mismatch | fast | heif | bench_corpus/heif/src00-2048x1536-heif-enc-alpha-premultiplied.heic | decode | magick [decode] | 4 | psnr 7.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-cmyk.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 1 | psnr 13.9 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation2.jpg | decode | ffmpeg [decode] | 4 | psnr 13.9 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 1 | psnr 11.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation3.jpg | decode | ffmpeg [decode] | 4 | psnr 11.4 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 1 | psnr 11.8 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation4.jpg | decode | ffmpeg [decode] | 4 | psnr 11.8 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation5.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation6.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation7.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 1 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-exif-orientation8.jpg | decode | ffmpeg [decode] | 4 | size mismatch 1536x2048 vs 2048x1536 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-magick-ycck.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.1 |
| mismatch | fast | jpeg | bench_corpus/jpeg/src00-2048x1536-pillow-cmyk-adobe.jpg | decode | jpeg-decoder [decode] | 1 | psnr 7.2 |
| mismatch | fast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 1 | psnr 13.1 |
| mismatch | fast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 4 | psnr 13.1 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-gray-16bit-lossless.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 4.3 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 1 | psnr 14.8 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 4 | psnr 14.8 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 1 | psnr 8.7 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 4 | psnr 8.7 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 8.9 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 1 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 4 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 1 | psnr 9.2 |
| mismatch | fast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 4 | psnr 9.2 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 4 | psnr 0.0 |
| mismatch | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | pcxtoppm [decode] | 1 | psnr 12.6 |
| mismatch | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 1 | psnr 10.1 |
| mismatch | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | magick [decode] | 4 | psnr 10.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 1 | psnr 7.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | ffmpeg [decode] | 4 | psnr 7.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 1 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | imgalifier [decode] | 4 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 1 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-cmyk-lzw.tif | decode | magick [decode] | 4 | psnr 7.1 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-1bit.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-4bit.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g4.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | ffmpeg [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | imgalifier [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 1 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray1bit-ccitt-g4.tif | decode | magick [decode] | 4 | sample count mismatch |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg-ycbcr.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-jpeg.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-odd-tiles.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | ffmpeg [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | imgalifier [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 1 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-planar.tif | decode | magick [decode] | 4 | psnr 32.4 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 1 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-tiled-deflate.tif | decode | ffmpeg [decode] | 4 | psnr 6.6 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | imgalifier [decode] | 1 | psnr 5.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | imgalifier [decode] | 4 | psnr 5.2 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 1 | psnr 3.9 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 4 | psnr 3.9 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb-magick.xwd | decode | xwdtopnm [decode] | 1 | psnr 9.5 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb.xwd | decode | xwdtopnm [decode] | 1 | psnr 30.4 |

