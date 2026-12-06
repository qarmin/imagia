# Benchmark report

Source: fast.csv, 3510 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (36): pnm encode 0.06 (magick), bmp encode 0.07 (ppmtobmp), dds encode 0.09 (magick), tga encode 0.10 (ppmtotga), miff encode 0.11 (magick), psd encode 0.12 (magick), mtv decode 0.12 (mtvtoppm), viff decode 0.14 (magick), jxl-lossless encode 0.17 (jxl-encoder), avs decode 0.17 (magick), webp-lossy encode-lossy 0.21 (magick), sun encode 0.22 (pnmtorast), tga decode 0.28 (ffmpeg), psd decode 0.33 (magick), dpx decode 0.36 (magick), pcx encode 0.39 (ppmtopcx), dcx decode 0.40 (magick), jpeg-baseline encode-lossy 0.43 (cjpeg), fits decode 0.44 (magick), miff decode 0.45 (magick), farbfeld encode 0.47 (magick), farbfeld decode 0.49 (image), ico decode 0.56 (image), pnm decode 0.59 (image), sgi encode 0.64 (pnmtosgi), jpeg-ls-lossless encode 0.72 (ffmpeg), png-optimized encode 0.74 (oxipng), jpeg-optimized encode-lossy 0.75 (cjpeg -optimize), pcx decode 0.75 (pcxtoppm), wbmp decode 0.78 (wbmptopbm), qoi encode 0.81 (pamtoqoi), hdr decode 0.82 (image), heif decode 0.86 (magick), avif decode 0.88 (magick), png encode 0.89 (png), xbm decode 0.89 (xbmtopbm)
- **On par** (4): gif decode 0.95 (image), sgi decode 0.99 (sgitopnm), xwd decode 1.00 (xwdtopnm), dds decode 1.05 (image)
- **Slower** (18): pix decode 1.13 (magick), bmp decode 1.15 (image), jpeg-lossless decode 1.15 (djpeg (libjpeg-turbo 3)), jpeg decode 1.19 (zune-jpeg), xpm decode 1.19 (xpmtoppm), webp decode 1.26 (image-webp), sun decode 1.39 (rasttopnm), exr decode 1.42 (magick), qoi decode 1.44 (image), jpeg-progressive encode-lossy 1.47 (cjpeg -progressive), jpeg2000-lossless encode 1.79 (magick), tiff decode 2.04 (tiff), jpeg2000 decode 2.18 (hayro-jpeg2000), jpeg-ls decode 2.24 (codecsls), png decode 2.50 (png), jxl decode 3.13 (djxl), tiff-deflate encode 5.11 (tiff), webp-lossless encode 33.32 (image-webp)

### imgalifier, 4 threads

- **Faster** (24): jxl-lossless encode 0.11 (cjxl -e 3), mtv decode 0.12 (mtvtoppm), viff decode 0.14 (magick), avs decode 0.18 (magick), tga decode 0.30 (ffmpeg), psd decode 0.32 (magick), png-optimized encode 0.33 (oxipng), png encode 0.33 (png), dpx decode 0.37 (magick), dcx decode 0.41 (magick), jpeg-baseline encode-lossy 0.42 (cjpeg), fits decode 0.45 (magick), miff decode 0.46 (magick), farbfeld decode 0.49 (image), pnm decode 0.59 (image), avif decode 0.60 (magick), ico decode 0.67 (image), dds decode 0.74 (image), jpeg-optimized encode-lossy 0.75 (cjpeg -optimize), pcx decode 0.77 (pcxtoppm), wbmp decode 0.79 (wbmptopbm), hdr decode 0.84 (image), heif decode 0.87 (magick), xbm decode 0.88 (xbmtopbm)
- **On par** (3): gif decode 0.96 (image), xwd decode 0.97 (xwdtopnm), sgi decode 0.99 (sgitopnm)
- **Slower** (18): exr decode 1.08 (magick), pix decode 1.10 (magick), jpeg2000-lossless encode 1.12 (magick), bmp decode 1.16 (image), jpeg-lossless decode 1.17 (djpeg (libjpeg-turbo 3)), jpeg2000 decode 1.19 (hayro-jpeg2000), xpm decode 1.20 (xpmtoppm), jpeg decode 1.23 (zune-jpeg), webp decode 1.24 (image-webp), tiff-deflate encode 1.34 (tiff), sun decode 1.39 (rasttopnm), jpeg-progressive encode-lossy 1.44 (cjpeg -progressive), qoi decode 1.46 (image), tiff decode 1.58 (tiff), png decode 2.00 (png), jpeg-ls decode 2.20 (codecsls), jxl decode 3.23 (djxl), webp-lossless encode 21.15 (image-webp)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 85.6 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 97.7 | 1.14 | 0.99 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |
| imgalifier | wrapper | partial | 4 | 27 | 57.5 | 0.67 | 1.86 | - | - | - | - |
| magick | external | partial | 4 | 27 | 95.9 | 1.12 | 1.00 | - | - | exact 11, psnr>=12.7 16 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 6.0 | 1.00 | 0.82 | - | - | - | - |
| avstopam | external | no | 1 | 2 | 53.6 | 8.98 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 34.2 | 5.73 | 0.98 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 6.0 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 2 | 33.5 | 5.62 | 0.99 | - | - | exact 2 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 13.7 | 1.00 | 0.93 | - | - | exact 22, psnr>=51.2 2 | - |
| bmptopnm | external | no | 1 | 24 | 15.6 | 1.18 | 0.98 | - | - | exact 22, psnr>=51.2 2 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 50.5 | 3.84 | 0.99 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 11.0 | 0.84 | 0.99 | - | - | - | error 2 |
| magick | external | partial | 1 | 26 | 42.1 | 3.08 | 0.99 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |
| imgalifier | own | partial | 4 | 26 | 13.6 | 1.00 | 1.01 | - | - | exact 22, psnr>=51.2 2 | - |
| ffmpeg | external | yes | 4 | 24 | 47.5 | 3.61 | 1.05 | - | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| magick | external | partial | 4 | 26 | 41.3 | 3.02 | 1.00 | - | - | exact 21, psnr>=31.7 3 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 119.2 | 27.24 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 72.9 | 16.66 | 1.00 | 11888 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 65.8 | 15.04 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 121.0 | 27.65 | 1.04 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 73.2 | 16.73 | 0.99 | 11888 | 1.173 | exact 3 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 16.0 | 1.00 | 0.84 | - | - | - | - |
| magick | external | partial | 1 | 7 | 163.5 | 10.23 | 0.99 | - | - | psnr>=21.8 7 | mismatch 7 |
| imgalifier | own | partial | 4 | 7 | 16.4 | 1.02 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 163.2 | 10.21 | 1.00 | - | - | psnr>=21.8 7 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 38.7 | 1.00 | 0.94 | - | - | - | - |
| magick | external | partial | 1 | 1 | 96.8 | 2.50 | 0.91 | - | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 415.0 | 10.73 | 0.21 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 39.4 | 1.02 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 97.2 | 2.51 | 1.00 | - | - | exact 1 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 20.5 | 1.00 | 0.95 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 52.4 | 2.55 | 0.98 | - | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 11.2 | 0.69 | 0.99 | - | - | - | error 3 |
| magick | external | partial | 1 | 8 | 56.8 | 2.77 | 0.95 | - | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 265.4 | 12.94 | 1.00 | - | - | psnr>=52.3 5 | - |
| imgalifier | own | partial | 4 | 8 | 14.4 | 0.70 | 1.25 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 4 | 8 | 48.4 | 2.36 | 1.07 | - | - | psnr>=52.4 5 | - |
| magick | external | partial | 4 | 8 | 53.9 | 2.63 | 1.00 | - | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 17.1 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 191.4 | 11.22 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 4 | 3 | 186.6 | 10.94 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 15.0 | 1.00 | 0.84 | - | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 67.3 | 4.88 | 0.99 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 1 | 10 | 41.7 | 2.78 | 0.98 | - | - | exact 5, psnr>=48.1 5 | - |
| imgalifier | own | partial | 4 | 10 | 15.0 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 9 | 59.7 | 4.34 | 1.09 | - | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 4 | 10 | 40.9 | 2.72 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 109.0 | 1.00 | 0.97 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 110.1 | 1.01 | 1.00 | - | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 100.1 | 0.85 | 1.00 | - | - | - | error 2 |
| magick | external | partial | 1 | 27 | 80.6 | 0.72 | 0.98 | - | - | exact 6, psnr>=50.1 20 | error 1 |
| imgalifier | own | partial | 4 | 28 | 82.3 | 0.75 | 1.46 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 4 | 28 | 93.6 | 0.86 | 1.21 | - | - | psnr>=51.9 26 | - |
| magick | external | partial | 4 | 27 | 79.4 | 0.71 | 1.00 | - | - | exact 6, psnr>=50.1 20 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 9.9 | 1.00 | 0.81 | - | - | exact 2 | - |
| image | external | no | 1 | 2 | 20.4 | 2.05 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 2 | 32.9 | 3.31 | 0.98 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 10.0 | 1.00 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 4 | 2 | 33.9 | 3.41 | 0.99 | - | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 41.0 | 1.00 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 86.4 | 2.11 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 86.9 | 2.12 | 1.00 | 38961 | 1.000 | exact 3 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 18.0 | 1.00 | 0.86 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 49.8 | 2.72 | 0.99 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 49.5 | 2.75 | 1.00 | - | - | psnr>=5.6 6 | mismatch 6 |
| magick | external | partial | 1 | 6 | 46.7 | 2.59 | 0.99 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |
| imgalifier | own | partial | 4 | 6 | 18.0 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 46.5 | 2.54 | 1.08 | - | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| magick | external | partial | 4 | 6 | 48.2 | 2.67 | 1.00 | - | - | exact 4, psnr>=0.0 2 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 17.3 | 1.00 | 0.98 | - | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 53.1 | 3.07 | 1.00 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| image | external | no | 1 | 15 | 18.1 | 1.05 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 15 | 54.2 | 3.13 | 1.00 | - | - | exact 15 | - |
| imgalifier | own | partial | 4 | 15 | 17.4 | 1.00 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 4 | 15 | 51.1 | 2.96 | 1.08 | - | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| magick | external | partial | 4 | 15 | 54.6 | 3.16 | 1.00 | - | - | exact 15 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 50.4 | 1.00 | 0.96 | - | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 61.2 | 1.21 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 69.9 | 1.39 | 0.99 | - | - | psnr>=51.4 3 | - |
| imgalifier | own | partial | 4 | 3 | 51.6 | 1.02 | 1.00 | - | - | psnr>=55.1 3 | - |
| magick | external | partial | 4 | 3 | 69.9 | 1.39 | 1.00 | - | - | psnr>=51.4 3 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 157.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 181.2 | 1.15 | 1.00 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |
| imgalifier | own | partial | 4 | 12 | 157.6 | 1.00 | 1.02 | - | - | - | - |
| magick | external | partial | 4 | 12 | 179.6 | 1.14 | 1.01 | - | - | exact 4, psnr>=7.4 8 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 53.9 | 1.00 | 0.97 | - | - | - | - |
| imgalifier | wrapper | partial | 4 | 8 | 51.5 | 0.96 | 1.08 | - | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 45.4 | 1.00 | 1.00 | 2691 | 1.000 | exact 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 45.0 | 0.99 | 1.06 | 2691 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.84 | - | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.46 | 0.94 | - | - | - | error 1 |
| magick | external | partial | 1 | 4 | 4.6 | 21.34 | 0.92 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 4 | 0.2 | 1.08 | 0.96 | - | - | exact 3 | - |
| magick | external | partial | 4 | 4 | 4.2 | 19.75 | 0.98 | - | - | exact 3 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 15.8 | 1.00 | 0.98 | - | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 18.3 | 1.16 | 0.99 | - | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 55.2 | 3.49 | 0.99 | - | - | psnr>=11.4 20 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 21.2 | 1.34 | 1.00 | - | - | psnr>=7.1 24 | mismatch 3 |
| magick | external | partial | 1 | 24 | 52.7 | 3.34 | 1.00 | - | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 13.5 | 0.85 | 0.99 | - | - | - | - |
| imgalifier | own | partial | 4 | 24 | 16.4 | 1.04 | 1.03 | - | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 4 | 24 | 52.4 | 3.32 | 1.05 | - | - | psnr>=11.4 20 | mismatch 7 |
| magick | external | partial | 4 | 24 | 53.0 | 3.35 | 1.00 | - | - | exact 24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.2 | 1.00 | 0.99 | 731 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 16.9 | 2.33 | 0.76 | 731 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 24.2 | 3.34 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 92.2 | 12.73 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 122.6 | 16.92 | 1.00 | 485 | 0.664 | psnr>=42.2 3 | - |
| imgalifier | own | partial | 4 | 3 | 7.2 | 0.99 | 1.09 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 4 | 3 | 92.5 | 12.77 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 18.6 | 1.00 | 1.00 | 703 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 24.8 | 1.33 | 0.99 | 703 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 18.7 | 1.00 | 1.09 | 703 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 75.8 | 1.00 | 1.00 | 676 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 51.7 | 0.68 | 0.99 | 676 | 1.000 | psnr>=42.8 3 | - |
| imgalifier | own | partial | 4 | 3 | 74.4 | 0.98 | 1.14 | 676 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 57.7 | 1.00 | 0.98 | - | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 50.0 | 0.87 | 0.99 | - | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 95.1 | 1.65 | 1.00 | - | - | psnr>=13.1 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 1 | 58.7 | 1.02 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 94.6 | 1.64 | 1.01 | - | - | psnr>=13.1 1 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 101.6 | 1.00 | 0.99 | - | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 51.4 | 0.51 | 1.00 | - | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 47.1 | 0.46 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 211.5 | 2.08 | 1.00 | - | - | exact 2 | - |
| imgalifier | own | partial | 4 | 2 | 99.9 | 0.98 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 4 | 2 | 206.8 | 2.03 | 1.01 | - | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 281.3 | 1.00 | 1.00 | 4063 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 388.6 | 1.38 | 1.00 | 5852 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 384.8 | 1.37 | 1.01 | 5852 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 30 | 537.8 | 1.00 | 1.00 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 473.6 | 0.88 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 250.8 | 0.47 | 1.00 | - | - | exact 25, psnr>=4.3 5 | mismatch 2 |
| magick | external | partial | 1 | 30 | 269.1 | 0.50 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 361.0 | 0.67 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 30 | 293.9 | 0.55 | 1.60 | - | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 4 | 30 | 469.3 | 0.87 | 1.00 | - | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| magick | external | partial | 4 | 30 | 267.3 | 0.50 | 1.00 | - | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 4 | 30 | 360.1 | 0.67 | 1.00 | - | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 759.4 | 1.00 | 1.00 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1006 | 1.32 | 1.00 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 423.8 | 0.56 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |
| imgalifier | wrapper | partial | 4 | 3 | 469.1 | 0.62 | 2.20 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 2027 | 2.67 | 6.09 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 4 | 3 | 418.8 | 0.55 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 513.6 | 1.00 | 1.00 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 25 | 164.5 | 0.29 | 0.99 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 298.5 | 0.58 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 28 | 217.6 | 0.42 | 3.14 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 4 | 25 | 67.9 | 0.12 | 2.79 | - | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 4 | 28 | 142.3 | 0.28 | 3.71 | - | - | - | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 54.1 | 1.00 | 1.00 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 440.5 | 8.15 | 1.00 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 324.5 | 6.00 | 1.00 | 2870 | 1.107 | - | - |
| imgalifier | own | yes | 4 | 3 | 20.1 | 0.37 | 3.45 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 185.1 | 3.42 | 2.54 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 4 | 3 | 319.2 | 5.90 | 1.02 | 2870 | 1.107 | - | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 21.2 | 1.00 | 0.90 | - | - | - | - |
| magick | external | partial | 1 | 8 | 47.2 | 2.23 | 0.99 | - | - | exact 8 | - |
| imgalifier | own | partial | 4 | 8 | 21.5 | 1.02 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 8 | 47.1 | 2.22 | 1.00 | - | - | exact 8 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 7.9 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 70.8 | 9.01 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 71.0 | 9.03 | 1.00 | 10132 | 1.000 | exact 3 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 3.4 | 1.00 | 0.80 | - | - | - | - |
| magick | external | partial | 1 | 1 | 30.4 | 8.98 | 0.96 | - | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 27.9 | 8.24 | 1.00 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 3.2 | 0.95 | 0.99 | - | - | - | - |
| magick | external | partial | 4 | 1 | 29.6 | 8.73 | 1.00 | - | - | exact 1 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.6 | 1.00 | 0.95 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 52.4 | 3.17 | 1.00 | - | - | exact 5 | error 1 |
| magick | external | partial | 1 | 6 | 81.1 | 4.14 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 21.9 | 1.12 | 0.99 | - | - | exact 5, psnr>=12.6 1 | mismatch 1 |
| imgalifier | own | partial | 4 | 6 | 19.8 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 50.8 | 3.07 | 1.03 | - | - | exact 5 | error 1 |
| magick | external | partial | 4 | 6 | 78.2 | 3.99 | 1.00 | - | - | exact 5, psnr>=0.0 1 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 30.0 | 1.00 | 1.00 | 9778 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 138.1 | 4.60 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 127.8 | 4.25 | 0.99 | 9778 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 76.2 | 2.54 | 1.00 | 9879 | 1.010 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 140.2 | 4.67 | 1.01 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 121.2 | 4.03 | 0.99 | 9778 | 1.000 | exact 3 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 63.1 | 1.00 | 0.98 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 90.4 | 1.43 | 0.99 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 56.1 | 0.89 | 0.98 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 62.0 | 0.98 | 1.05 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 88.7 | 1.41 | 1.01 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 56.4 | 0.89 | 1.00 | - | - | exact 1 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 38.4 | 1.00 | 0.98 | - | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 90.2 | 2.35 | 1.00 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 57.7 | 1.50 | 1.00 | - | - | exact 42 | - |
| png | external | no | 1 | 42 | 15.3 | 0.40 | 0.99 | - | - | - | - |
| imgalifier | own | partial | 4 | 42 | 30.7 | 0.80 | 1.15 | - | - | exact 42 | - |
| ffmpeg | external | yes | 4 | 42 | 86.6 | 2.26 | 1.06 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 4 | 42 | 57.7 | 1.50 | 1.00 | - | - | exact 42 | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 191.9 | 1.00 | 1.00 | 3686 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 663.4 | 3.46 | 1.00 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1373 | 7.16 | 1.00 | 3293 | 0.893 | exact 3 | - |
| png | external | no | 1 | 3 | 216.3 | 1.13 | 1.00 | 3304 | 0.896 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 71.0 | 0.37 | 1.93 | 3689 | 1.001 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 658.6 | 3.43 | 1.00 | 3551 | 0.963 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1325 | 6.91 | 1.00 | 3293 | 0.893 | exact 3 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 1916 | 1.00 | 1.00 | 3278 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 7990 | 4.17 | 1.00 | 3114 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2585 | 1.35 | 1.00 | 2995 | 0.914 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 525.4 | 0.27 | 3.27 | 3288 | 1.003 | exact 3 | - |
| oxipng | external | yes | 4 | 3 | 1606 | 0.84 | 1.50 | 2995 | 0.914 | exact 3 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 11.2 | 1.00 | 0.84 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 60.9 | 5.43 | 1.00 | - | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 14.2 | 1.70 | 0.99 | - | - | - | error 7 |
| magick | external | partial | 1 | 26 | 42.8 | 3.82 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| imgalifier | own | partial | 4 | 26 | 11.4 | 1.02 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 4 | 26 | 57.8 | 5.16 | 1.09 | - | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 4 | 26 | 43.2 | 3.85 | 0.99 | - | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.2 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 122.0 | 29.04 | 1.00 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 73.0 | 17.39 | 1.00 | 14610 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 122.3 | 29.11 | 1.03 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 4 | 3 | 74.6 | 17.76 | 0.99 | 14610 | 1.442 | exact 3 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 19.0 | 1.00 | 0.85 | - | - | - | - |
| magick | external | partial | 1 | 7 | 59.3 | 3.13 | 0.99 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| pillow | external | no | 1 | 6 | 78.4 | 4.43 | 0.99 | - | - | exact 5, psnr>=53.1 1 | error 1 |
| imgalifier | own | partial | 4 | 7 | 18.8 | 0.99 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 60.8 | 3.20 | 1.00 | - | - | exact 5, psnr>=10.1 2 | mismatch 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 56.1 | 1.00 | 1.00 | 10727 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 469.3 | 8.37 | 1.00 | 16632 | 1.550 | exact 3 | - |
| magick | external | partial | 4 | 3 | 458.8 | 8.18 | 0.99 | 16632 | 1.550 | exact 3 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 29.0 | 1.00 | 0.95 | - | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 60.8 | 2.10 | 1.00 | - | - | exact 4 | - |
| image | external | no | 1 | 4 | 20.2 | 0.70 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 4 | 67.7 | 2.33 | 0.99 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 29.4 | 1.01 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 4 | 4 | 62.7 | 2.16 | 1.01 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 66.5 | 2.29 | 1.00 | - | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.1 | 1.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 163.6 | 4.41 | 1.00 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 110.7 | 2.99 | 1.00 | 5551 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 46.0 | 1.24 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 166.0 | 4.48 | 1.04 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 110.3 | 2.97 | 1.00 | 5551 | 1.000 | exact 3 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 33.0 | 1.00 | 0.92 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 53.5 | 1.62 | 0.99 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 44.8 | 1.36 | 0.99 | - | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 34.9 | 1.12 | 0.98 | - | - | exact 5 | error 1 |
| imgalifier | own | partial | 4 | 6 | 32.6 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 50.9 | 1.54 | 1.07 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 4 | 6 | 45.4 | 1.38 | 1.04 | - | - | exact 6 | - |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 44.2 | 1.00 | 1.00 | 9957 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 165.3 | 3.74 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 96.8 | 2.19 | 1.00 | 9965 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 68.9 | 1.56 | 1.00 | 9948 | 0.999 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 164.5 | 3.72 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 4 | 3 | 96.1 | 2.17 | 0.99 | 9965 | 1.001 | exact 3 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 15.2 | 1.00 | 0.92 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 42.8 | 2.81 | 0.99 | - | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 39.1 | 2.57 | 0.99 | - | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 10.9 | 0.72 | 0.99 | - | - | exact 6 | - |
| imgalifier | own | partial | 4 | 6 | 15.2 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 40.8 | 2.68 | 1.06 | - | - | exact 6 | - |
| magick | external | partial | 4 | 6 | 39.8 | 2.61 | 1.00 | - | - | exact 6 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 9.3 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 141.7 | 15.20 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.5 | 8.21 | 1.00 | 10131 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 42.2 | 4.53 | 1.00 | 10090 | 0.996 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 141.8 | 15.21 | 1.03 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 77.9 | 8.36 | 1.00 | 10131 | 1.000 | exact 3 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 13.1 | 1.00 | 0.89 | - | - | - | - |
| ffmpeg | external | yes | 1 | 12 | 46.0 | 3.52 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 50.9 | 3.90 | 1.00 | - | - | - | - |
| tgatoppm | external | no | 1 | 12 | 70.7 | 5.41 | 1.00 | - | - | - | - |
| imgalifier | own | partial | 4 | 12 | 13.2 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 12 | 43.7 | 3.34 | 1.05 | - | - | - | - |
| magick | external | partial | 4 | 12 | 50.1 | 3.84 | 1.00 | - | - | - | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 11.7 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 139.5 | 11.97 | 0.99 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 114.1 | 9.79 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 114.2 | 9.79 | 1.00 | 9638 | 0.951 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 143.0 | 12.27 | 1.03 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 4 | 3 | 109.1 | 9.36 | 1.00 | 10130 | 1.000 | exact 3 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 30.7 | 1.00 | 0.94 | - | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 1 | 37 | 55.0 | 1.78 | 1.00 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 42.7 | 1.39 | 0.99 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| tiff | external | no | 1 | 35 | 11.7 | 0.38 | 0.99 | - | - | - | error 9 |
| imgalifier | own | partial | 4 | 44 | 23.9 | 0.78 | 1.39 | - | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 4 | 37 | 52.7 | 1.71 | 1.06 | - | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 4 | 44 | 43.1 | 1.40 | 1.00 | - | - | exact 26, psnr>=3.9 5 | mismatch 7 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 523.5 | 1.00 | 1.00 | 3672 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 345.3 | 0.66 | 1.00 | 5234 | 1.426 | exact 3 | - |
| magick | external | partial | 1 | 3 | 825.9 | 1.58 | 1.00 | 3531 | 0.962 | exact 3 | - |
| tiff | external | no | 1 | 3 | 102.5 | 0.20 | 1.00 | 5561 | 1.514 | exact 3 | - |
| imgalifier | own | yes | 4 | 3 | 137.3 | 0.26 | 3.15 | 3672 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 345.4 | 0.66 | 1.01 | 5234 | 1.426 | exact 3 | - |
| magick | external | partial | 4 | 3 | 813.7 | 1.55 | 1.00 | 3531 | 0.962 | exact 3 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 8.4 | 1.00 | 0.87 | - | - | - | - |
| magick | external | partial | 1 | 3 | 57.9 | 6.92 | 0.99 | - | - | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 8.1 | 0.97 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 3 | 57.7 | 6.89 | 1.00 | - | - | exact 3 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.6 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 47.9 | 10.42 | 0.96 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 61.2 | 13.31 | 0.98 | - | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 5.9 | 1.28 | 0.98 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 4.6 | 1.01 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 39.3 | 8.54 | 1.21 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 59.0 | 12.82 | 1.00 | - | - | exact 1 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 38.6 | 1.00 | 0.99 | - | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 34 | 88.0 | 2.41 | 1.00 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| image-webp | dependency | no | 1 | 38 | 30.8 | 0.80 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 38 | 53.6 | 1.39 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |
| imgalifier | own | partial | 4 | 38 | 38.2 | 0.99 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 4 | 34 | 88.8 | 2.43 | 1.01 | - | - | exact 17, psnr>=45.2 17 | error 4 |
| magick | external | partial | 4 | 38 | 53.2 | 1.38 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 1202 | 1.00 | 1.00 | 2843 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1596 | 1.33 | 1.00 | 2356 | 0.829 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 36.1 | 0.03 | 1.00 | 3103 | 1.092 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1532 | 1.27 | 1.00 | 2356 | 0.829 | exact 3 | - |
| imgalifier | own | partial | 4 | 3 | 763.2 | 0.63 | 1.69 | 2843 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 1553 | 1.29 | 1.01 | 2356 | 0.829 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1494 | 1.24 | 1.00 | 2356 | 0.829 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 61.1 | 1.00 | 1.00 | 61 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 333.1 | 5.45 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 285.0 | 4.66 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 4 | 3 | 330.1 | 5.40 | 1.03 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 4 | 3 | 280.1 | 4.58 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.4 | 1.00 | 0.92 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 50.8 | 5.38 | 0.97 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 48.1 | 5.10 | 0.98 | - | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.6 | 1.12 | 0.99 | - | - | exact 1 | - |
| imgalifier | own | partial | 4 | 1 | 9.3 | 0.99 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 43.1 | 4.57 | 1.18 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 45.4 | 4.81 | 1.00 | - | - | exact 1 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 43.0 | 1.00 | 0.97 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 50.9 | 1.18 | 1.00 | - | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 124.4 | 2.89 | 0.99 | - | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 45.5 | 1.06 | 1.00 | - | - | exact 4 | - |
| imgalifier | own | partial | 4 | 4 | 42.8 | 0.99 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 48.6 | 1.13 | 1.04 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 120.8 | 2.81 | 1.00 | - | - | exact 4 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 33.6 | 1.00 | 0.94 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 47.4 | 1.41 | 1.00 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 55.7 | 1.66 | 0.99 | - | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 31.9 | 0.95 | 0.99 | - | - | exact 1, psnr>=9.4 3 | mismatch 2 |
| imgalifier | own | partial | 4 | 4 | 32.3 | 0.96 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 44.8 | 1.33 | 1.03 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 4 | 4 | 55.7 | 1.66 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |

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

268 rows with status error, limit_hit, timeout or mismatch.

| status | mode | format | file | operation | implementation | threads | note |
|---|---|---|---|---|---|---|---|
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 4.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x62501151ff40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x60e8145f5f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 5.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a9801f5ff40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x61d21b745f40] Task finished with error code: -22 (Invalid argument) |
| error | fast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x64285fcff040] Task finished with error code: -22 (Invalid argument) |
| error | fast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5e4fbe3e8040] Task finished with error code: -22 (Invalid argument) |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 4 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5aea3c0d6800] Task finished with error code: -22 (Invalid argument) |
| error | fast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x61b956aec800] Task finished with error code: -22 (Invalid argument) |
| error | fast | ico | bench_corpus/ico/src00-2048x1536-cur-hotspot.cur | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-16bit-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-animation-from-gif.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-d1-e9.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort3-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-effort7-modular-lossy.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-faster-decoding.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray-alpha-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-gray.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless-jpeg-recompress.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-modular-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-noise-patches.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-progressive-dc.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-resampling2.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-rgba-vardct.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-squeeze-responsive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-cjxl-vardct-d2-progressive.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 1 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | djxl [decode] | 4 | exit 1: DecompressJxlToPackedPixelFile failed |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-gray-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-16bit.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless-alpha.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossless.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossless.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/jxl/src00-2048x1536-lossy-d3-effort3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e3.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e3.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/ll_e7.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/ll_e7.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/mod_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/mod_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 1 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | jxl | perf_corpus/vd_d1.jxl | decode | magick [decode] | 4 | exit 1: magick: no decode delegate for this image format `/home/rafal/Projekty/Rust/imgalifier/tmp/perf_corpus/vd_d1.jxl' @ error/constitute.c/ReadImage/752. |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x58ad75cf4b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5b40962edb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | fast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5e843651b980] [dec:psd @ 0x5e843651f100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x58649a215980] [dec:psd @ 0x58649a219100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5ae765f5b980] [dec:psd @ 0x5ae765f5f100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5b00ec288980] [dec:psd @ 0x5b00ec28c100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x6266b071d980] [dec:psd @ 0x6266b0721100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5f820d566980] [dec:psd @ 0x5f820d56a100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x64fb2aa6e980] [dec:psd @ 0x64fb2aa72100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x5f630d693980] [dec:psd @ 0x5f630d697100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5b4876ac8980] [dec:psd @ 0x5b4876acc100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x59a4227f4980] [dec:psd @ 0x59a4227f8100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5b9d72ad8980] [dec:psd @ 0x5b9d72adc100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x569e26637980] [dec:psd @ 0x569e2663b100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | pillow [decode] | 1 | exit 1: PIL.UnidentifiedImageError: cannot identify image file '/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/psd/src00-2048x1536-rgb16.psd' |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5a179ffd5980] [dec:psd @ 0x5a179ffd9100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/psd @ 0x59c8ad720980] [dec:psd @ 0x59c8ad724100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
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
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x611088bd1900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x58f16767c900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5be583cc7900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5bd3e6c14900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x597d8380e900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x616be70e1900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x603c880fd940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x61475c549940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x59d36f22a940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x560642088940] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5d3838456900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 4 | exit 69: [vist#0:0/tiff @ 0x5f50cd6a9440] [dec:tiff @ 0x5f50cd6a3540] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x56cf13e61900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x58af86a3f900] Task finished with error code: -22 (Invalid argument) |
| error | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5f009be96bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x6369fa78ebc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5c4dc9624bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x601db1bc0bc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x623103adcb40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5a27251e7b40] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ec66138abc0] Task finished with error code: -22 (Invalid argument) |
| error | fast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 4 | exit 69: [vost#0:0/ppm @ 0x5907e15eabc0] Task finished with error code: -22 (Invalid argument) |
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
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 1 | psnr 3.9 |
| mismatch | fast | tiff | bench_corpus/tiff/src00-2048x1536-rgba-associated.tif | decode | magick [decode] | 4 | psnr 3.9 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb-magick.xwd | decode | xwdtopnm [decode] | 1 | psnr 9.4 |
| mismatch | fast | xwd | bench_corpus/xwd/src00-2048x1536-rgb.xwd | decode | xwdtopnm [decode] | 1 | psnr 30.4 |

