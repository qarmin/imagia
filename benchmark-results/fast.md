# Benchmark report

Source: fast.csv, 3528 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (46): pnm encode 0.06 (magick), bmp encode 0.07 (ppmtobmp), tga encode 0.08 (magick), dds encode 0.09 (magick), miff encode 0.12 (magick), psd encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), xwd decode 0.15 (xwdtopnm), viff decode 0.16 (magick), avs decode 0.17 (magick), jxl-lossless encode 0.17 (jxl-encoder), webp-lossy encode-lossy 0.21 (magick), sun encode 0.24 (pnmtorast), jpeg-ls-lossless encode 0.29 (ffmpeg), tga decode 0.29 (ffmpeg), pix decode 0.32 (magick), webp-lossless encode 0.33 (magick), dpx decode 0.36 (magick), ico decode 0.37 (image), pcx encode 0.38 (ppmtopcx), jpeg-baseline encode-lossy 0.40 (cjpeg), miff decode 0.41 (magick), fits decode 0.42 (magick), farbfeld encode 0.47 (magick), dcx decode 0.47 (pillow), farbfeld decode 0.47 (image), sun decode 0.47 (rasttopnm), xpm decode 0.48 (xpmtoppm), psd decode 0.53 (magick), pnm decode 0.64 (image), sgi encode 0.65 (pnmtosgi), jpeg-optimized encode-lossy 0.71 (cjpeg -optimize), jpeg-lossless decode 0.73 (djpeg (libjpeg-turbo 3)), png-optimized encode 0.75 (oxipng), pcx decode 0.75 (pcxtoppm), tiff-deflate encode 0.76 (tiff), qoi encode 0.78 (pamtoqoi), wbmp decode 0.80 (wbmptopbm), heif decode 0.86 (magick), jpeg2000-lossless encode 0.88 (magick), avif decode 0.89 (magick), exr decode 0.89 (magick), xbm decode 0.89 (xbmtopbm), png encode 0.89 (png), bmp decode 0.92 (image), gif decode 0.95 (image)
- **On par** (6): hdr decode 0.96 (image), webp-lossless-fast encode 0.96 (image-webp), png decode 0.97 (png), webp decode 0.97 (image-webp), sgi decode 0.98 (sgitopnm), dds decode 1.03 (image)
- **Slower** (7): qoi decode 1.07 (image), tiff decode 1.15 (tiff), jpeg decode 1.20 (zune-jpeg), jpeg-ls decode 1.22 (dcmnorm-jpegls), jpeg-progressive encode-lossy 1.32 (cjpeg -progressive), jpeg2000 decode 1.33 (hayro-jpeg2000), jxl decode 2.42 (djxl)

### imgalifier, 4 threads

- **Faster** (37): jxl-lossless encode 0.11 (cjxl -e 3), mtv decode 0.11 (mtvtoppm), xwd decode 0.15 (xwdtopnm), viff decode 0.16 (magick), avs decode 0.17 (magick), tiff-deflate encode 0.25 (tiff), webp-lossless encode 0.28 (magick), png encode 0.30 (png), tga decode 0.31 (ffmpeg), png-optimized encode 0.32 (oxipng), dpx decode 0.36 (magick), pix decode 0.36 (magick), jpeg-baseline encode-lossy 0.41 (cjpeg), miff decode 0.42 (magick), ico decode 0.43 (image), fits decode 0.45 (magick), dcx decode 0.46 (pillow), sun decode 0.48 (rasttopnm), farbfeld decode 0.49 (image), jpeg2000-lossless encode 0.49 (magick), xpm decode 0.50 (xpmtoppm), psd decode 0.54 (magick), avif decode 0.60 (magick), pnm decode 0.62 (image), dds decode 0.73 (image), exr decode 0.73 (magick), jpeg2000 decode 0.74 (hayro-jpeg2000), jpeg-lossless decode 0.77 (djpeg (libjpeg-turbo 3)), pcx decode 0.77 (pcxtoppm), jpeg-optimized encode-lossy 0.77 (cjpeg -optimize), wbmp decode 0.79 (wbmptopbm), webp-lossless-fast encode 0.86 (image-webp), heif decode 0.87 (magick), xbm decode 0.90 (xbmtopbm), tiff decode 0.91 (tiff), bmp decode 0.94 (image), png decode 0.95 (png)
- **On par** (4): gif decode 0.96 (image), sgi decode 0.96 (sgitopnm), hdr decode 0.98 (image), webp decode 0.99 (image-webp)
- **Slower** (5): qoi decode 1.09 (image), jpeg decode 1.19 (zune-jpeg), jpeg-ls decode 1.22 (dcmnorm-jpegls), jpeg-progressive encode-lossy 1.33 (cjpeg -progressive), jxl decode 2.45 (djxl)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 88.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 100.1 | 1.13 | 1.00 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |
| imgalifier | wrapper | partial | 4 | 27 | 58.8 | 0.66 | 1.87 | - | - | - | - |
| magick | external | partial | 4 | 27 | 99.0 | 1.12 | 1.00 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 5.9 | 1.00 | 1.00 | - | - | - | - |
| avstopam | external | no | 1 | 2 | 55.2 | 9.34 | 0.99 | - | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 35.3 | 5.98 | 0.98 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 5.9 | 1.01 | 0.99 | - | - | - | - |
| magick | external | partial | 4 | 2 | 35.4 | 5.99 | 1.00 | - | - | exact 2 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 11.1 | 1.00 | 1.00 | - | - | exact 24 | - |
| bmptopnm | external | no | 1 | 24 | 15.6 | 1.42 | 0.99 | - | - | exact 22, psnr>=51.2 2 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 51.5 | 4.67 | 1.00 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 11.3 | 1.02 | 0.99 | - | - | - | error 2 |
| magick | external | partial | 1 | 26 | 42.4 | 3.81 | 1.00 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |
| imgalifier | own | partial | 4 | 26 | 11.3 | 1.02 | 1.01 | - | - | exact 24 | - |
| ffmpeg | external | yes | 4 | 24 | 48.1 | 4.36 | 1.05 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| magick | external | partial | 4 | 26 | 43.3 | 3.88 | 1.00 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.5 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 123.5 | 27.32 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 75.5 | 16.71 | 1.00 | 11888 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 69.4 | 15.37 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 125.0 | 27.67 | 1.06 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 75.7 | 16.75 | 0.99 | 11888 | 1.173 | exact 3 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 16.2 | 1.00 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 7 | 168.2 | 10.38 | 1.00 | - | - | psnr>=21.8 7 | mismatch 7 |
| imgalifier | own | partial | 4 | 7 | 17.0 | 1.05 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 166.4 | 10.27 | 1.00 | - | - | psnr>=21.8 7 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 41.0 | 1.00 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 1 | 104.5 | 2.55 | 0.99 | - | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 87.5 | 2.13 | 0.95 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 40.3 | 0.98 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 88.9 | 2.17 | 1.00 | - | - | exact 1 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 20.8 | 1.00 | 1.00 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 53.8 | 2.59 | 0.98 | - | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 11.6 | 0.69 | 0.98 | - | - | - | error 3 |
| magick | external | partial | 1 | 8 | 54.7 | 2.63 | 1.00 | - | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 264.5 | 12.73 | 1.00 | - | - | psnr>=52.3 5 | - |
| imgalifier | own | partial | 4 | 8 | 14.6 | 0.70 | 1.24 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 4 | 8 | 50.0 | 2.41 | 1.07 | - | - | psnr>=52.4 5 | - |
| magick | external | partial | 4 | 8 | 58.4 | 2.81 | 1.00 | - | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 17.2 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 194.0 | 11.25 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 4 | 3 | 196.1 | 11.37 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 15.2 | 1.00 | 0.98 | - | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 69.4 | 5.01 | 0.99 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 1 | 10 | 41.8 | 2.75 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |
| imgalifier | own | partial | 4 | 10 | 15.1 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 9 | 64.2 | 4.63 | 1.09 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 4 | 10 | 42.5 | 2.80 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 70.7 | 1.00 | 1.00 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 114.6 | 1.62 | 1.00 | - | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 104.0 | 1.37 | 1.00 | - | - | - | error 2 |
| magick | external | partial | 1 | 27 | 82.5 | 1.14 | 0.99 | - | - | exact 6, psnr>=50.1 20 | error 1 |
| imgalifier | own | partial | 4 | 28 | 57.3 | 0.81 | 1.39 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 4 | 28 | 97.1 | 1.37 | 1.20 | - | - | psnr>=51.9 26 | - |
| magick | external | partial | 4 | 27 | 81.6 | 1.13 | 1.00 | - | - | exact 6, psnr>=50.1 20 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 10.3 | 1.00 | 0.94 | - | - | exact 2 | - |
| image | external | no | 1 | 2 | 22.0 | 2.13 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 2 | 36.3 | 3.51 | 0.98 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 10.8 | 1.04 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 4 | 2 | 36.9 | 3.57 | 1.00 | - | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 41.1 | 1.00 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 88.3 | 2.15 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 89.8 | 2.18 | 1.00 | 38961 | 1.000 | exact 3 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 17.5 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 54.0 | 3.00 | 0.99 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 51.7 | 2.95 | 1.00 | - | - | psnr>=5.6 6 | mismatch 6 |
| magick | external | partial | 1 | 6 | 48.7 | 2.77 | 1.00 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |
| imgalifier | own | partial | 4 | 6 | 17.9 | 1.02 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 48.5 | 2.70 | 1.07 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| magick | external | partial | 4 | 6 | 50.0 | 2.85 | 1.00 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 17.6 | 1.00 | 0.99 | - | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 55.0 | 3.12 | 1.00 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| image | external | no | 1 | 15 | 18.6 | 1.05 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 15 | 55.3 | 3.14 | 1.00 | - | - | exact 15 | - |
| imgalifier | own | partial | 4 | 15 | 17.8 | 1.01 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 4 | 15 | 52.3 | 2.97 | 1.08 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| magick | external | partial | 4 | 15 | 55.5 | 3.15 | 1.00 | - | - | exact 15 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 38.8 | 1.00 | 0.98 | - | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 40.6 | 1.04 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 72.9 | 1.88 | 1.00 | - | - | psnr>=51.4 3 | - |
| imgalifier | own | partial | 4 | 3 | 39.8 | 1.03 | 1.00 | - | - | psnr>=55.1 3 | - |
| magick | external | partial | 4 | 3 | 71.6 | 1.84 | 1.00 | - | - | psnr>=51.4 3 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 161.2 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 184.9 | 1.15 | 1.00 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |
| imgalifier | own | partial | 4 | 12 | 162.2 | 1.01 | 1.02 | - | - | - | - |
| magick | external | partial | 4 | 12 | 183.8 | 1.14 | 1.01 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 135.8 | 1.00 | 0.99 | - | - | - | - |
| imgalifier | wrapper | partial | 4 | 8 | 95.6 | 0.70 | 1.73 | - | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 166.1 | 1.00 | 1.00 | 2691 | 1.000 | exact 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 118.6 | 0.71 | 2.03 | 2691 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.92 | - | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.76 | 0.95 | - | - | - | error 1 |
| magick | external | partial | 1 | 4 | 4.8 | 30.78 | 0.89 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 4 | 0.2 | 1.02 | 0.95 | - | - | exact 3 | - |
| magick | external | partial | 4 | 4 | 3.6 | 23.40 | 0.97 | - | - | exact 3 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 14.7 | 1.00 | 0.99 | - | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 18.6 | 1.27 | 0.99 | - | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 58.0 | 3.95 | 0.99 | - | - | psnr>=11.4 20 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 21.7 | 1.47 | 1.00 | - | - | psnr>=7.1 24 | mismatch 3 |
| magick | external | partial | 1 | 24 | 54.1 | 3.68 | 1.00 | - | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 12.7 | 0.86 | 0.99 | - | - | - | - |
| imgalifier | own | partial | 4 | 24 | 14.6 | 1.00 | 1.03 | - | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 4 | 24 | 54.5 | 3.71 | 1.05 | - | - | psnr>=11.4 20 | mismatch 7 |
| magick | external | partial | 4 | 24 | 54.3 | 3.69 | 1.00 | - | - | exact 24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.4 | 1.00 | 0.99 | 731 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 19.8 | 2.69 | 0.65 | 731 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 24.5 | 3.32 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 96.6 | 13.10 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 125.8 | 17.07 | 1.00 | 485 | 0.664 | psnr>=42.2 3 | - |
| imgalifier | own | partial | 4 | 3 | 7.4 | 1.00 | 1.13 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 4 | 3 | 95.4 | 12.93 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 18.2 | 1.00 | 1.00 | 703 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 25.5 | 1.40 | 0.99 | 703 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 19.7 | 1.09 | 1.12 | 703 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 69.1 | 1.00 | 1.00 | 676 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 52.4 | 0.76 | 1.00 | 676 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 69.5 | 1.01 | 1.16 | 676 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 40.4 | 1.00 | 0.97 | - | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 55.3 | 1.37 | 0.92 | - | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 98.0 | 2.43 | 1.00 | - | - | psnr>=13.1 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 1 | 42.4 | 1.05 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 98.8 | 2.45 | 1.01 | - | - | psnr>=13.1 1 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 56.0 | 1.00 | 0.99 | - | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 52.9 | 0.94 | 1.00 | - | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 46.1 | 0.82 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 215.2 | 3.84 | 1.00 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 56.3 | 1.00 | 0.99 | - | - | exact 2 | - |
| ffmpeg | external | yes | 4 | 2 | 213.6 | 3.81 | 1.01 | - | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 113.2 | 1.00 | 1.00 | 4063 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 396.9 | 3.51 | 1.00 | 5852 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 400.4 | 3.54 | 1.01 | 5852 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 30 | 334.6 | 1.00 | 1.00 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 486.1 | 1.45 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 256.3 | 0.77 | 1.00 | - | - | exact 25, psnr>=4.3 5 | mismatch 2 |
| magick | external | partial | 1 | 30 | 275.0 | 0.82 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 367.2 | 1.10 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 30 | 186.5 | 0.56 | 1.49 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 4 | 30 | 477.9 | 1.43 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| magick | external | partial | 4 | 30 | 271.5 | 0.81 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 4 | 30 | 367.1 | 1.10 | 1.00 | - | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 380.2 | 1.00 | 1.00 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1027 | 2.70 | 1.00 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 433.6 | 1.14 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 210.4 | 0.55 | 2.54 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 2144 | 5.64 | 5.83 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 4 | 3 | 428.5 | 1.13 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 403.5 | 1.00 | 1.00 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 25 | 167.3 | 0.39 | 0.99 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 304.4 | 0.75 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 28 | 168.1 | 0.42 | 3.25 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 4 | 25 | 69.0 | 0.16 | 2.78 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 4 | 28 | 148.0 | 0.37 | 3.65 | - | - | - | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 55.5 | 1.00 | 1.00 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 458.6 | 8.26 | 0.98 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 331.1 | 5.97 | 1.00 | 2870 | 1.107 | - | - |
| imgalifier | own | yes | 4 | 3 | 20.2 | 0.36 | 3.79 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 191.0 | 3.44 | 2.51 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 4 | 3 | 326.3 | 5.88 | 1.02 | 2870 | 1.107 | - | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 19.7 | 1.00 | 0.98 | - | - | - | - |
| magick | external | partial | 1 | 8 | 47.9 | 2.44 | 0.99 | - | - | exact 8 | - |
| imgalifier | own | partial | 4 | 8 | 20.2 | 1.03 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 8 | 48.4 | 2.46 | 1.00 | - | - | exact 8 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 8.5 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 71.6 | 8.43 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 73.4 | 8.64 | 1.00 | 10132 | 1.000 | exact 3 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 3.6 | 1.00 | 0.93 | - | - | - | - |
| magick | external | partial | 1 | 1 | 30.7 | 8.40 | 0.96 | - | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 28.4 | 7.78 | 1.00 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 3.2 | 0.88 | 0.99 | - | - | - | - |
| magick | external | partial | 4 | 1 | 31.3 | 8.57 | 0.99 | - | - | exact 1 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.9 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 54.4 | 3.26 | 0.99 | - | - | exact 5 | error 1 |
| magick | external | partial | 1 | 6 | 82.4 | 4.15 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 22.0 | 1.11 | 0.99 | - | - | exact 5, psnr>=12.6 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 6 | 19.9 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 50.9 | 3.05 | 1.04 | - | - | exact 5 | error 1 |
| magick | external | partial | 4 | 6 | 78.9 | 3.98 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 30.6 | 1.00 | 1.00 | 9778 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 141.6 | 4.63 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 132.8 | 4.34 | 0.98 | 9778 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 80.4 | 2.63 | 1.00 | 9879 | 1.010 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 144.9 | 4.74 | 1.01 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 125.0 | 4.09 | 0.99 | 9778 | 1.000 | exact 3 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 18.0 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 93.4 | 5.19 | 0.99 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 57.0 | 3.17 | 0.98 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 19.7 | 1.09 | 1.12 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 91.0 | 5.06 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 55.1 | 3.06 | 1.00 | - | - | exact 1 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 15.1 | 1.00 | 0.99 | - | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 92.9 | 6.16 | 1.00 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 59.3 | 3.93 | 1.00 | - | - | exact 42 | - |
| png | external | no | 1 | 42 | 15.6 | 1.03 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 42 | 14.7 | 0.98 | 1.15 | - | - | exact 42 | - |
| ffmpeg | external | yes | 4 | 42 | 88.7 | 5.89 | 1.06 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 4 | 42 | 59.4 | 3.94 | 1.00 | - | - | exact 42 | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 196.1 | 1.00 | 1.00 | 3686 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 675.3 | 3.44 | 1.00 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1401 | 7.14 | 1.00 | 3293 | 0.893 | exact 3 | - |
| png | external | no | 1 | 3 | 220.1 | 1.12 | 1.00 | 3304 | 0.896 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 66.8 | 0.34 | 2.36 | 3689 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 670.8 | 3.42 | 1.00 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1361 | 6.94 | 1.00 | 3293 | 0.893 | exact 3 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 1956 | 1.00 | 1.00 | 3278 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8148 | 4.17 | 1.00 | 3114 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2623 | 1.34 | 1.00 | 2995 | 0.914 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 531.9 | 0.27 | 3.45 | 3288 | 1.003 | exact 3 | - |
| oxipng | external | yes | 4 | 3 | 1647 | 0.84 | 1.50 | 2995 | 0.914 | exact 3 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 10.6 | 1.00 | 0.97 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 64.0 | 6.06 | 1.00 | - | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 11.4 | 1.41 | 0.99 | - | - | - | error 7 |
| magick | external | partial | 1 | 26 | 44.6 | 4.21 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| imgalifier | own | partial | 4 | 26 | 10.2 | 0.97 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 4 | 26 | 59.2 | 5.60 | 1.09 | - | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 4 | 26 | 44.0 | 4.16 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 124.3 | 27.98 | 1.00 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 75.7 | 17.03 | 1.00 | 14610 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 123.2 | 27.73 | 1.03 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 4 | 3 | 75.3 | 16.95 | 1.00 | 14610 | 1.442 | exact 3 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 31.6 | 1.00 | 0.98 | - | - | - | - |
| magick | external | partial | 1 | 7 | 62.2 | 1.97 | 1.00 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| pillow | external | no | 1 | 6 | 80.3 | 2.74 | 0.99 | - | - | exact 5, psnr>=53.1 1 | error 1 |
| imgalifier | own | partial | 4 | 7 | 31.9 | 1.01 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 62.0 | 1.96 | 1.00 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 57.0 | 1.00 | 1.00 | 10727 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 478.9 | 8.41 | 0.99 | 16632 | 1.550 | exact 3 | - |
| magick | external | partial | 4 | 3 | 475.5 | 8.35 | 0.99 | 16632 | 1.550 | exact 3 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 21.8 | 1.00 | 0.99 | - | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 62.7 | 2.87 | 0.99 | - | - | exact 4 | - |
| image | external | no | 1 | 4 | 20.5 | 0.94 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 4 | 68.9 | 3.16 | 1.00 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 22.2 | 1.02 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 4 | 4 | 61.1 | 2.80 | 1.02 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 69.1 | 3.17 | 1.00 | - | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.6 | 1.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 168.2 | 4.47 | 1.00 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 113.0 | 3.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 48.1 | 1.28 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 169.2 | 4.49 | 1.04 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 112.5 | 2.99 | 1.00 | 5551 | 1.000 | exact 3 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 33.6 | 1.00 | 0.98 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 56.1 | 1.67 | 0.99 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 46.2 | 1.37 | 1.00 | - | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 35.6 | 1.12 | 0.98 | - | - | exact 5 | error 1 |
| imgalifier | own | partial | 4 | 6 | 33.4 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 51.6 | 1.53 | 1.07 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 4 | 6 | 47.5 | 1.41 | 1.03 | - | - | exact 6 | - |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 46.7 | 1.00 | 1.00 | 9957 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 169.7 | 3.63 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 99.6 | 2.13 | 1.00 | 9965 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 71.8 | 1.54 | 0.99 | 9948 | 0.999 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 174.0 | 3.72 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 4 | 3 | 99.2 | 2.12 | 1.00 | 9965 | 1.001 | exact 3 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 5.3 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 44.4 | 8.38 | 0.99 | - | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 39.7 | 7.48 | 1.00 | - | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 11.2 | 2.12 | 0.98 | - | - | exact 6 | - |
| imgalifier | own | partial | 4 | 6 | 5.4 | 1.02 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 40.7 | 7.68 | 1.06 | - | - | exact 6 | - |
| magick | external | partial | 4 | 6 | 39.5 | 7.45 | 1.00 | - | - | exact 6 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 11.2 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 146.4 | 13.05 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 78.9 | 7.03 | 1.00 | 10131 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 46.2 | 4.12 | 1.00 | 10090 | 0.996 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 151.6 | 13.50 | 1.03 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 80.0 | 7.12 | 1.00 | 10131 | 1.000 | exact 3 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 13.8 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 12 | 47.8 | 3.46 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 52.4 | 3.79 | 0.99 | - | - | - | - |
| tgatoppm | external | no | 1 | 12 | 70.8 | 5.12 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 12 | 13.7 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 12 | 44.6 | 3.23 | 1.05 | - | - | - | - |
| magick | external | partial | 4 | 12 | 50.7 | 3.67 | 1.00 | - | - | - | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 9.5 | 1.00 | 0.99 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 142.6 | 15.00 | 0.99 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 116.6 | 12.26 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 123.8 | 13.02 | 0.99 | 9638 | 0.951 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 145.7 | 15.33 | 1.03 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 4 | 3 | 116.4 | 12.24 | 1.00 | 10130 | 1.000 | exact 3 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 17.6 | 1.00 | 0.96 | - | - | exact 26, psnr>=5.2 5 | mismatch 7 |
| ffmpeg | external | yes | 1 | 37 | 57.1 | 3.27 | 1.00 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 43.9 | 2.49 | 0.99 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| tiff | external | no | 1 | 35 | 11.7 | 0.70 | 0.99 | - | - | - | error 9 |
| imgalifier | own | partial | 4 | 44 | 13.9 | 0.79 | 1.25 | - | - | exact 26, psnr>=5.2 5 | mismatch 7 |
| ffmpeg | external | yes | 4 | 37 | 54.1 | 3.10 | 1.06 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 4 | 44 | 43.9 | 2.49 | 1.00 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 80.8 | 1.00 | 1.00 | 3979 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 353.7 | 4.38 | 1.00 | 5234 | 1.315 | exact 3 | - |
| magick | external | partial | 1 | 3 | 843.3 | 10.44 | 1.00 | 3531 | 0.887 | exact 3 | - |
| tiff | external | no | 1 | 3 | 106.3 | 1.32 | 1.00 | 5561 | 1.398 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 26.2 | 0.32 | 2.24 | 3979 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 353.5 | 4.38 | 1.01 | 5234 | 1.315 | exact 3 | - |
| magick | external | partial | 4 | 3 | 835.4 | 10.34 | 1.00 | 3531 | 0.887 | exact 3 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 9.6 | 1.00 | 0.96 | - | - | - | - |
| magick | external | partial | 1 | 3 | 59.4 | 6.16 | 0.99 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 9.4 | 0.97 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 3 | 59.6 | 6.18 | 1.00 | - | - | exact 3 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.7 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 48.8 | 10.44 | 0.96 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 61.4 | 13.13 | 0.98 | - | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 5.8 | 1.25 | 0.98 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 4.7 | 0.99 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 39.2 | 8.38 | 1.21 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 61.8 | 13.20 | 1.00 | - | - | exact 1 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 30.5 | 1.00 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 34 | 90.4 | 3.16 | 1.00 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| image-webp | dependency | no | 1 | 38 | 31.5 | 1.03 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 38 | 54.5 | 1.78 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |
| imgalifier | own | partial | 4 | 38 | 31.0 | 1.01 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 4 | 34 | 91.6 | 3.20 | 1.01 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| magick | external | partial | 4 | 38 | 55.3 | 1.81 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 523.8 | 1.00 | 1.00 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1615 | 3.08 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1574 | 3.01 | 1.00 | 2356 | 0.911 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 441.8 | 0.84 | 1.22 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 1599 | 3.05 | 1.01 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1560 | 2.98 | 1.00 | 2356 | 0.911 | exact 3 | - |

### webp encode (webp-lossless-fast)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 34.4 | 1.00 | 1.00 | 3041 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 969.2 | 28.20 | 1.00 | 3281 | 1.079 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 35.8 | 1.04 | 1.00 | 3103 | 1.020 | exact 3 | - |
| magick | external | partial | 1 | 3 | 928.0 | 27.00 | 1.00 | 3281 | 1.079 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 30.7 | 0.89 | 1.16 | 3041 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 961.4 | 27.98 | 1.01 | 3281 | 1.079 | exact 3 | - |
| magick | external | partial | 4 | 3 | 899.4 | 26.17 | 1.00 | 3281 | 1.079 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 61.7 | 1.00 | 1.00 | 61 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 338.3 | 5.48 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 288.3 | 4.67 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 4 | 3 | 335.8 | 5.44 | 1.03 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 4 | 3 | 287.2 | 4.65 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.5 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 52.4 | 5.52 | 0.98 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 49.5 | 5.22 | 0.98 | - | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.7 | 1.12 | 0.99 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 9.6 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 43.4 | 4.57 | 1.18 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 47.7 | 5.03 | 1.00 | - | - | exact 1 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 17.5 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 52.9 | 3.02 | 1.00 | - | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 125.9 | 7.18 | 1.00 | - | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 45.6 | 2.60 | 1.00 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 17.8 | 1.02 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 50.4 | 2.87 | 1.04 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 124.2 | 7.08 | 1.00 | - | - | exact 4 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 5.2 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 49.1 | 9.47 | 1.00 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 56.0 | 10.81 | 0.99 | - | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 31.7 | 6.13 | 0.99 | - | - | exact 1, psnr>=9.4 3 | mismatch 2 |
| imgalifier | own | partial | 4 | 4 | 5.2 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 46.0 | 8.88 | 1.03 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 4 | 4 | 56.6 | 10.94 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |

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
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a7351976f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/bmp @ 0x5e721bd9a600] [dec:bmp @ 0x5e721bd9cdc0] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 5.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x6066091d8f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5f5e29f99f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ff9a305d040] Task finished with error code: -22 (Invalid argument) |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5b867eb39040] Task finished with error code: -22 (Invalid argument) |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 4 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x63a968cd2800] Task finished with error code: -22 (Invalid argument) |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5f24e398a800] Task finished with error code: -22 (Invalid argument) |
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
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x585c33d5cb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x565ae97e6b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x55c8a874a980] [dec:psd @ 0x55c8a874e100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5889b3a63980] [dec:psd @ 0x5889b3a67100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x62db0328a980] [dec:psd @ 0x62db0328e100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x59f6e248b980] [dec:psd @ 0x59f6e248f100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5b57d58a6980] [dec:psd @ 0x5b57d58aa100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x63dd55d3e980] [dec:psd @ 0x63dd55d42100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x632385bb8980] [dec:psd @ 0x632385bbc100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5cf31cfcb980] [dec:psd @ 0x5cf31cfcf100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x573f4ed52980] [dec:psd @ 0x573f4ed56100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5af36d86f980] [dec:psd @ 0x5af36d873100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x602a6bfa0980] [dec:psd @ 0x602a6bfa4100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x568986cd2980] [dec:psd @ 0x568986cd6100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | pillow [decode] | 1 | exit 1: PIL.UnidentifiedImageError: cannot identify image file 'tmp/bench_corpus/psd/src00-2048x1536-rgb16.psd' |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x64f39fdcd980] [dec:psd @ 0x64f39fdd1100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5a2112bdb980] [dec:psd @ 0x5a2112bdf100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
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
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a17a5601900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x57dce8778900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x58f439a63900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x59867a960900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5816ddc84900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x63c9f2675900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x57972408b940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x58919db3e940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5b0e256cc940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5a60b610e940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/tiff @ 0x5bb08aa98440] [dec:tiff @ 0x5bb08aa92540] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5f769a962900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5bf35a38f900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x6426cbf0b900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x56bd67745bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5612020bdbc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5674441b5bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x56a0dc8dabc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x61b8413e6b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5ab5fcdfbb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x591bbf4adbc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x611f063bfbc0] Task finished with error code: -22 (Invalid argument) |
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
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb-magick.xwd | decode | xwdtopnm [decode] | 1 | psnr 9.4 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb.xwd | decode | xwdtopnm [decode] | 1 | psnr 30.4 |

