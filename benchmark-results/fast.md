# Benchmark report

Source: fast.csv, 3385 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode fast

Ratio = time of imagia divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imagia is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imagia, 1 thread

- **Faster** (49): pnm encode 0.06 (magick), bmp encode 0.06 (ppmtobmp), tga encode 0.08 (ppmtotga), dds encode 0.09 (magick), psd encode 0.11 (magick), miff encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), viff decode 0.14 (magick), xwd decode 0.15 (xwdtopnm), avs decode 0.16 (magick), jxl-lossless encode 0.17 (jxl-encoder), webp-lossy encode-lossy 0.22 (magick), sun encode 0.26 (pnmtorast), jpeg-ls-lossless encode 0.29 (ffmpeg), pix decode 0.32 (magick), webp-lossless encode 0.34 (magick), dpx decode 0.36 (magick), pcx encode 0.40 (ppmtopcx), miff decode 0.41 (magick), png encode 0.41 (png), fits decode 0.43 (magick), farbfeld encode 0.45 (magick), dcx decode 0.46 (pillow), sun decode 0.49 (rasttopnm), xpm decode 0.49 (xpmtoppm), farbfeld decode 0.49 (image), ico decode 0.51 (image), psd decode 0.53 (magick), jpeg-baseline encode-lossy 0.60 (cjpeg), sgi encode 0.62 (pnmtosgi), pnm decode 0.64 (image), pcx decode 0.73 (pcxtoppm), png-optimized encode 0.75 (oxipng), jpeg-optimized encode-lossy 0.75 (cjpeg -optimize), tiff-deflate encode 0.77 (tiff), tiff decode 0.79 (tiff), jpeg-lossless decode 0.80 (djpeg (libjpeg-turbo 3)), qoi encode 0.81 (pamtoqoi), heif decode 0.86 (magick), dds decode 0.88 (image), exr decode 0.89 (magick), wbmp decode 0.90 (wbmptopbm), jpeg2000-lossless encode 0.90 (magick), avif decode 0.90 (magick), bmp decode 0.91 (image), webp-lossless-fast encode 0.92 (image-webp), xbm decode 0.93 (xbmtopbm), hdr decode 0.94 (image), gif decode 0.95 (image)
- **On par** (3): png decode 0.96 (png), webp decode 0.99 (image-webp), sgi decode 1.01 (sgitopnm)
- **Slower** (7): qoi decode 1.11 (image), jpeg decode 1.20 (zune-jpeg), jpeg-ls decode 1.24 (dcmnorm-jpegls), jpeg-progressive encode-lossy 1.32 (cjpeg -progressive), jpeg2000 decode 1.33 (hayro-jpeg2000), tga decode 1.49 (image), jxl decode 2.48 (djxl)

### imagia, 4 threads

- **Faster** (34): jxl-lossless encode 0.10 (cjxl -e 3), mtv decode 0.12 (mtvtoppm), viff decode 0.14 (magick), xwd decode 0.15 (xwdtopnm), avs decode 0.16 (magick), png encode 0.17 (png), tiff-deflate encode 0.25 (tiff), webp-lossless encode 0.29 (magick), png-optimized encode 0.32 (oxipng), dpx decode 0.36 (magick), pix decode 0.37 (magick), miff decode 0.41 (magick), fits decode 0.46 (magick), dcx decode 0.47 (pillow), xpm decode 0.47 (xpmtoppm), farbfeld decode 0.48 (image), ico decode 0.49 (image), jpeg2000-lossless encode 0.50 (magick), sun decode 0.53 (rasttopnm), psd decode 0.54 (magick), avif decode 0.60 (magick), jpeg-baseline encode-lossy 0.60 (cjpeg), tiff decode 0.62 (tiff), pnm decode 0.65 (image), dds decode 0.65 (image), exr decode 0.73 (magick), pcx decode 0.75 (pcxtoppm), jpeg2000 decode 0.75 (hayro-jpeg2000), jpeg-lossless decode 0.80 (djpeg (libjpeg-turbo 3)), jpeg-optimized encode-lossy 0.80 (cjpeg -optimize), webp-lossless-fast encode 0.83 (image-webp), heif decode 0.88 (magick), bmp decode 0.93 (image), wbmp decode 0.94 (wbmptopbm)
- **On par** (6): png decode 0.96 (png), xbm decode 0.96 (xbmtopbm), gif decode 0.97 (image), hdr decode 0.99 (image), sgi decode 1.00 (sgitopnm), webp decode 1.01 (image-webp)
- **Slower** (6): qoi decode 1.14 (image), jpeg decode 1.22 (zune-jpeg), jpeg-ls decode 1.26 (dcmnorm-jpegls), jpeg-progressive encode-lossy 1.33 (cjpeg -progressive), tga decode 1.48 (image), jxl decode 2.49 (djxl)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode fast

### avif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 27 | 89.6 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 99.8 | 1.11 | 1.00 | - | - | exact 11, psnr>=12.7 16 | known_diff 1 |
| imagia | wrapper | partial | 4 | 27 | 60.1 | 0.67 | 1.87 | - | - | - | - |
| magick | external | partial | 4 | 27 | 100.3 | 1.12 | 1.00 | - | - | exact 11, psnr>=12.7 16 | known_diff 1 |

### avs decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 5.7 | 1.00 | 1.00 | - | - | - | - |
| avstopam | external | no | 1 | 2 | 54.5 | 9.55 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 34.7 | 6.08 | 1.00 | - | - | exact 2 | - |
| imagia | own | partial | 4 | 2 | 5.9 | 1.03 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 2 | 36.5 | 6.40 | 0.99 | - | - | exact 2 | - |

### bmp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 26 | 11.0 | 1.00 | 1.00 | - | - | exact 24 | - |
| bmptopnm | external | no | 1 | 24 | 15.7 | 1.45 | 0.99 | - | - | exact 22, psnr>=51.2 2 | - |
| ffmpeg | external | yes | 1 | 24 | 51.6 | 4.77 | 1.00 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |
| image | external | no | 1 | 24 | 11.3 | 1.04 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 26 | 42.5 | 3.87 | 1.00 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |
| imagia | own | partial | 4 | 26 | 11.2 | 1.02 | 1.01 | - | - | exact 24 | - |
| ffmpeg | external | yes | 4 | 24 | 49.7 | 4.58 | 1.05 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |
| magick | external | partial | 4 | 26 | 43.3 | 3.94 | 1.00 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |

### bmp encode (bmp-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 4.5 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 124.8 | 27.46 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.5 | 16.83 | 0.99 | 11888 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 71.5 | 15.73 | 0.99 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 124.9 | 27.48 | 1.04 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 77.5 | 17.06 | 1.00 | 11888 | 1.173 | exact 3 | - |

### cineon decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 7 | 16.3 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 7 | 166.6 | 10.19 | 1.00 | - | - | psnr>=21.8 7 | known_diff 7 |
| imagia | own | partial | 4 | 7 | 16.4 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 167.9 | 10.28 | 1.00 | - | - | psnr>=21.8 7 | known_diff 7 |

### dcx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 37.7 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 1 | 102.4 | 2.72 | 1.00 | - | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 82.0 | 2.18 | 0.98 | - | - | exact 1 | - |
| imagia | own | partial | 4 | 1 | 38.4 | 1.02 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 87.3 | 2.32 | 1.00 | - | - | exact 1 | - |

### dds decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 8 | 17.6 | 1.00 | 1.00 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 53.0 | 3.02 | 1.00 | - | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 11.2 | 0.68 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 8 | 54.6 | 3.11 | 1.00 | - | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 262.8 | 14.95 | 1.00 | - | - | psnr>=52.3 5 | - |
| imagia | own | partial | 4 | 8 | 12.7 | 0.72 | 1.24 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 4 | 8 | 49.6 | 2.82 | 1.08 | - | - | psnr>=52.4 5 | - |
| magick | external | partial | 4 | 8 | 55.9 | 3.18 | 1.00 | - | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 17.3 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 195.9 | 11.34 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |
| magick | external | partial | 4 | 3 | 197.1 | 11.41 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 10 | 15.5 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 69.4 | 4.90 | 1.00 | - | - | exact 4, psnr>=52.2 5 | - |
| magick | external | partial | 1 | 10 | 42.9 | 2.77 | 0.98 | - | - | exact 5, psnr>=48.1 5 | - |
| imagia | own | partial | 4 | 10 | 15.7 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 9 | 62.7 | 4.42 | 1.09 | - | - | exact 4, psnr>=52.2 5 | - |
| magick | external | partial | 4 | 10 | 43.1 | 2.79 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 28 | 70.7 | 1.00 | 1.00 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 113.9 | 1.61 | 1.00 | - | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 104.5 | 1.37 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 82.0 | 1.13 | 1.00 | - | - | exact 6, psnr>=50.1 20 | - |
| imagia | own | partial | 4 | 28 | 58.5 | 0.83 | 1.39 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 4 | 28 | 98.5 | 1.39 | 1.20 | - | - | psnr>=51.9 26 | - |
| magick | external | partial | 4 | 27 | 82.8 | 1.14 | 1.00 | - | - | exact 6, psnr>=50.1 20 | - |

### farbfeld decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 10.6 | 1.00 | 1.00 | - | - | exact 2 | - |
| image | external | no | 1 | 2 | 21.5 | 2.03 | 0.98 | - | - | - | - |
| magick | external | partial | 1 | 2 | 34.9 | 3.29 | 0.99 | - | - | exact 2 | - |
| imagia | own | partial | 4 | 2 | 10.3 | 0.97 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 4 | 2 | 36.8 | 3.47 | 0.99 | - | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 41.0 | 1.00 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 90.7 | 2.21 | 0.99 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 91.4 | 2.23 | 1.00 | 38961 | 1.000 | exact 3 | - |

### fits decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 17.2 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 52.6 | 2.95 | 1.00 | - | - | exact 2, psnr>=6.1 3 | known_diff 1 |
| fitstopnm | external | no | 1 | 6 | 51.0 | 2.97 | 1.00 | - | - | psnr>=5.6 6 | known_diff 6 |
| magick | external | partial | 1 | 6 | 48.0 | 2.79 | 1.00 | - | - | exact 4, psnr>=0.0 2 | known_diff 2 |
| imagia | own | partial | 4 | 6 | 17.9 | 1.04 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 49.7 | 2.78 | 1.10 | - | - | exact 2, psnr>=6.1 3 | known_diff 1 |
| magick | external | partial | 4 | 6 | 50.7 | 2.95 | 1.00 | - | - | exact 4, psnr>=0.0 2 | known_diff 2 |

### gif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 15 | 18.2 | 1.00 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 55.9 | 3.07 | 1.00 | - | - | exact 14, psnr>=18.2 1 | known_diff 1 |
| image | external | no | 1 | 15 | 19.2 | 1.05 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 15 | 55.7 | 3.06 | 1.00 | - | - | exact 15 | - |
| imagia | own | partial | 4 | 15 | 18.5 | 1.02 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 4 | 15 | 52.4 | 2.87 | 1.08 | - | - | exact 14, psnr>=18.2 1 | known_diff 1 |
| magick | external | partial | 4 | 15 | 56.6 | 3.11 | 1.00 | - | - | exact 15 | - |

### hdr decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 38.4 | 1.00 | 1.00 | - | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 40.8 | 1.06 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 72.0 | 1.87 | 1.00 | - | - | psnr>=51.4 3 | - |
| imagia | own | partial | 4 | 3 | 40.5 | 1.05 | 1.00 | - | - | psnr>=55.1 3 | - |
| magick | external | partial | 4 | 3 | 72.8 | 1.89 | 1.00 | - | - | psnr>=51.4 3 | - |

### heif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 12 | 161.8 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 185.7 | 1.15 | 1.00 | - | - | exact 4, psnr>=7.4 8 | known_diff 1 |
| imagia | own | partial | 4 | 12 | 167.6 | 1.04 | 1.02 | - | - | - | - |
| magick | external | partial | 4 | 12 | 187.7 | 1.16 | 1.01 | - | - | exact 4, psnr>=7.4 8 | known_diff 1 |

### htj2k decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 8 | 135.9 | 1.00 | 1.00 | - | - | - | - |
| imagia | wrapper | partial | 4 | 8 | 96.5 | 0.71 | 1.73 | - | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 3 | 188.1 | 1.00 | 1.00 | 2691 | 1.000 | exact 3 | - |
| imagia | wrapper | partial | 4 | 3 | 134.2 | 0.71 | 1.98 | 2691 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 0.2 | 1.00 | 0.92 | - | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.58 | 0.93 | - | - | - | - |
| magick | external | partial | 1 | 4 | 4.2 | 22.91 | 0.97 | - | - | exact 3 | - |
| imagia | own | partial | 4 | 4 | 0.2 | 0.97 | 0.94 | - | - | exact 3 | - |
| magick | external | partial | 4 | 4 | 4.1 | 22.14 | 0.97 | - | - | exact 3 | - |

### jpeg decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 24 | 14.8 | 1.00 | 1.00 | - | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 18.8 | 1.26 | 0.99 | - | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 57.6 | 3.88 | 1.00 | - | - | psnr>=11.4 20 | known_diff 7 |
| jpeg-decoder | external | no | 1 | 24 | 21.9 | 1.47 | 1.00 | - | - | psnr>=7.1 24 | known_diff 3 |
| magick | external | partial | 1 | 24 | 54.0 | 3.63 | 1.00 | - | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 12.8 | 0.86 | 0.99 | - | - | - | - |
| imagia | own | partial | 4 | 24 | 15.1 | 1.02 | 1.03 | - | - | exact 21, psnr>=52.3 3 | - |
| ffmpeg | external | yes | 4 | 24 | 55.0 | 3.70 | 1.05 | - | - | psnr>=11.4 20 | known_diff 7 |
| magick | external | partial | 4 | 24 | 55.4 | 3.73 | 1.00 | - | - | exact 24 | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 7.3 | 1.00 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 12.1 | 1.67 | 0.97 | 731 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 23.8 | 3.27 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 94.0 | 12.93 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 125.0 | 17.20 | 1.00 | 485 | 0.664 | psnr>=42.2 3 | - |
| imagia | own | partial | 4 | 3 | 7.3 | 1.01 | 1.13 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 4 | 3 | 96.5 | 13.29 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 19.0 | 1.00 | 1.00 | 703 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 25.4 | 1.33 | 0.99 | 703 | 1.000 | psnr>=42.8 3 | - |
| imagia | own | partial | 4 | 3 | 20.4 | 1.07 | 1.11 | 703 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 68.8 | 1.00 | 1.00 | 676 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 52.0 | 0.76 | 0.99 | 676 | 1.000 | psnr>=42.8 3 | - |
| imagia | own | partial | 4 | 3 | 69.4 | 1.01 | 1.17 | 676 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 40.4 | 1.00 | 1.00 | - | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 50.6 | 1.26 | 0.99 | - | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 99.6 | 2.47 | 0.99 | - | - | psnr>=13.1 1 | known_diff 1 |
| imagia | own | partial | 4 | 1 | 40.6 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 103.4 | 2.56 | 1.01 | - | - | psnr>=13.1 1 | known_diff 1 |

### jpeg-ls decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 57.2 | 1.00 | 1.00 | - | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 53.5 | 0.94 | 1.00 | - | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 46.3 | 0.81 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 214.7 | 3.75 | 1.00 | - | - | exact 2 | - |
| imagia | own | partial | 4 | 2 | 58.5 | 1.02 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 4 | 2 | 216.4 | 3.79 | 1.01 | - | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 113.0 | 1.00 | 1.00 | 4063 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 395.8 | 3.50 | 1.00 | 5852 | 1.440 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 399.5 | 3.54 | 1.01 | 5852 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 30 | 338.8 | 1.00 | 1.00 | - | - | exact 26, psnr>=9.0 4 | known_diff 1 |
| ffmpeg | external | yes | 1 | 30 | 485.5 | 1.43 | 1.00 | - | - | exact 24, psnr>=8.7 6 | known_diff 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 257.8 | 0.76 | 1.00 | - | - | exact 25, psnr>=4.3 5 | known_diff 2 |
| magick | external | partial | 1 | 30 | 277.9 | 0.82 | 1.00 | - | - | exact 29, psnr>=9.2 1 | known_diff 1 |
| openjp2 | dependency | partial | 1 | 30 | 371.1 | 1.10 | 1.00 | - | - | - | - |
| imagia | own | partial | 4 | 30 | 191.4 | 0.57 | 1.49 | - | - | exact 26, psnr>=9.0 4 | known_diff 1 |
| ffmpeg | external | yes | 4 | 30 | 489.9 | 1.45 | 1.00 | - | - | exact 24, psnr>=8.7 6 | known_diff 2 |
| magick | external | partial | 4 | 30 | 278.9 | 0.82 | 1.00 | - | - | exact 29, psnr>=9.2 1 | known_diff 1 |
| openjp2 | dependency | partial | 4 | 30 | 374.9 | 1.11 | 1.00 | - | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 3 | 389.6 | 1.00 | 1.00 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1033 | 2.65 | 1.00 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 434.3 | 1.11 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |
| imagia | wrapper | partial | 4 | 3 | 219.5 | 0.56 | 2.45 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 2126 | 5.46 | 5.76 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 4 | 3 | 441.2 | 1.13 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 28 | 409.2 | 1.00 | 1.00 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 28 | 167.8 | 0.41 | 1.00 | - | - | exact 14, psnr>=54.1 14 | - |
| jxl-oxide | dependency | yes | 1 | 28 | 306.7 | 0.75 | 1.00 | - | - | - | - |
| imagia | own | partial | 4 | 28 | 170.8 | 0.42 | 3.25 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 4 | 28 | 68.8 | 0.17 | 3.04 | - | - | exact 14, psnr>=54.1 14 | - |
| jxl-oxide | dependency | yes | 4 | 28 | 150.1 | 0.37 | 3.63 | - | - | - | - |

### jxl encode (jxl-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 55.7 | 1.00 | 1.00 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 447.5 | 8.03 | 1.00 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 325.3 | 5.84 | 1.00 | 2870 | 1.107 | - | - |
| imagia | own | yes | 4 | 3 | 20.2 | 0.36 | 3.96 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 4 | 3 | 195.3 | 3.51 | 2.53 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 4 | 3 | 331.6 | 5.95 | 1.02 | 2870 | 1.107 | - | - |

### miff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 8 | 19.7 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 8 | 48.3 | 2.45 | 1.00 | - | - | exact 8 | - |
| imagia | own | partial | 4 | 8 | 20.3 | 1.03 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 8 | 49.7 | 2.52 | 1.00 | - | - | exact 8 | - |

### miff encode (miff-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 8.5 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 72.6 | 8.54 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 74.9 | 8.82 | 1.00 | 10132 | 1.000 | exact 3 | - |

### mtv decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 3.6 | 1.00 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 1 | 30.9 | 8.48 | 0.99 | - | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 29.1 | 7.99 | 1.00 | - | - | exact 1 | - |
| imagia | own | partial | 4 | 1 | 3.5 | 0.98 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 1 | 30.0 | 8.23 | 0.99 | - | - | exact 1 | - |

### pcx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 19.5 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 54.1 | 3.28 | 1.00 | - | - | exact 5 | - |
| magick | external | partial | 1 | 6 | 84.1 | 4.30 | 1.00 | - | - | exact 5, psnr>=0.0 1 | known_diff 1 |
| pcxtoppm | external | no | 1 | 6 | 22.7 | 1.16 | 0.99 | - | - | exact 5, psnr>=12.6 1 | known_diff 1 |
| imagia | own | partial | 4 | 6 | 19.9 | 1.02 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 5 | 51.1 | 3.10 | 1.04 | - | - | exact 5 | - |
| magick | external | partial | 4 | 6 | 79.6 | 4.08 | 1.00 | - | - | exact 5, psnr>=0.0 1 | known_diff 1 |

### pcx encode (pcx-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 30.9 | 1.00 | 1.00 | 9778 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 143.0 | 4.63 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 136.6 | 4.42 | 0.96 | 9778 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 78.0 | 2.53 | 1.00 | 9879 | 1.010 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 145.0 | 4.69 | 1.00 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 128.3 | 4.15 | 0.99 | 9778 | 1.000 | exact 3 | - |

### pix decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 17.9 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 93.6 | 5.21 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 55.4 | 3.09 | 1.00 | - | - | exact 1 | - |
| imagia | own | partial | 4 | 1 | 20.5 | 1.14 | 1.12 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 89.3 | 4.98 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 56.0 | 3.12 | 1.00 | - | - | exact 1 | - |

### png decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 42 | 15.2 | 1.00 | 1.00 | - | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 94.7 | 6.23 | 1.00 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 59.7 | 3.93 | 1.00 | - | - | exact 42 | - |
| png | external | no | 1 | 42 | 15.8 | 1.04 | 1.00 | - | - | - | - |
| imagia | own | partial | 4 | 42 | 15.1 | 0.99 | 1.13 | - | - | exact 42 | - |
| ffmpeg | external | yes | 4 | 42 | 90.1 | 5.93 | 1.06 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 4 | 42 | 60.5 | 3.98 | 1.00 | - | - | exact 42 | - |

### png encode (png-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 90.8 | 1.00 | 1.00 | 3595 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 681.0 | 7.50 | 1.00 | 3551 | 0.988 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1376 | 15.15 | 1.00 | 3293 | 0.916 | exact 3 | - |
| png | external | no | 1 | 3 | 219.6 | 2.42 | 1.00 | 3304 | 0.919 | exact 3 | - |
| imagia | own | yes | 4 | 3 | 37.7 | 0.41 | 2.09 | 3596 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 679.1 | 7.48 | 1.00 | 3551 | 0.988 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1352 | 14.89 | 1.00 | 3293 | 0.916 | exact 3 | - |

### png encode (png-optimized)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 1954 | 1.00 | 1.00 | 3278 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8112 | 4.15 | 1.00 | 3114 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2620 | 1.34 | 1.00 | 2995 | 0.914 | exact 3 | - |
| imagia | own | yes | 4 | 3 | 533.7 | 0.27 | 3.45 | 3288 | 1.003 | exact 3 | - |
| oxipng | external | yes | 4 | 3 | 1665 | 0.85 | 1.49 | 2995 | 0.914 | exact 3 | - |

### pnm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 26 | 10.9 | 1.00 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 64.4 | 5.90 | 1.00 | - | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 12.0 | 1.43 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 26 | 44.7 | 4.10 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| imagia | own | partial | 4 | 26 | 11.2 | 1.02 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 4 | 26 | 60.0 | 5.50 | 1.09 | - | - | exact 15, psnr>=52.2 4 | - |
| magick | external | partial | 4 | 26 | 45.2 | 4.14 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 4.4 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 125.8 | 28.32 | 1.00 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.2 | 17.14 | 0.99 | 14610 | 1.442 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 126.3 | 28.43 | 1.02 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 4 | 3 | 76.6 | 17.25 | 1.00 | 14610 | 1.442 | exact 3 | - |

### psd decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 7 | 31.4 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 7 | 61.9 | 1.97 | 1.00 | - | - | exact 5, psnr>=10.1 2 | known_diff 1 |
| pillow | external | no | 1 | 6 | 80.6 | 2.76 | 1.00 | - | - | exact 5, psnr>=53.1 1 | - |
| imagia | own | partial | 4 | 7 | 32.6 | 1.04 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 7 | 63.6 | 2.03 | 1.00 | - | - | exact 5, psnr>=10.1 2 | known_diff 1 |

### psd encode (psd-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 56.3 | 1.00 | 1.00 | 10727 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 491.3 | 8.73 | 0.98 | 16632 | 1.550 | exact 3 | - |
| magick | external | partial | 4 | 3 | 484.3 | 8.60 | 1.00 | 16632 | 1.550 | exact 3 | - |

### qoi decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 23.0 | 1.00 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 63.8 | 2.77 | 1.00 | - | - | exact 4 | - |
| image | external | no | 1 | 4 | 20.7 | 0.90 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 4 | 72.0 | 3.13 | 1.00 | - | - | exact 4 | - |
| imagia | own | partial | 4 | 4 | 23.6 | 1.03 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 4 | 4 | 62.6 | 2.72 | 1.02 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 69.8 | 3.03 | 1.00 | - | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 38.6 | 1.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 170.8 | 4.42 | 1.00 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 115.2 | 2.98 | 1.00 | 5551 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 47.5 | 1.23 | 0.99 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 174.7 | 4.52 | 1.03 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 116.2 | 3.01 | 1.00 | 5551 | 1.000 | exact 3 | - |

### sgi decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 35.5 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 65.1 | 1.83 | 0.94 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 49.1 | 1.38 | 0.99 | - | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 37.1 | 1.09 | 0.99 | - | - | exact 5 | - |
| imagia | own | partial | 4 | 6 | 36.0 | 1.01 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 57.8 | 1.63 | 1.07 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 4 | 6 | 48.4 | 1.36 | 1.03 | - | - | exact 6 | - |

### sgi encode (sgi-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 45.9 | 1.00 | 1.00 | 9957 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 170.3 | 3.71 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 100.3 | 2.18 | 1.00 | 9965 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 73.8 | 1.61 | 0.99 | 9948 | 0.999 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 176.5 | 3.85 | 1.01 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 4 | 3 | 100.2 | 2.18 | 1.00 | 9965 | 1.001 | exact 3 | - |

### sun decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 5.6 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 45.4 | 8.17 | 1.00 | - | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 40.5 | 7.28 | 0.99 | - | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 11.3 | 2.04 | 0.98 | - | - | exact 6 | - |
| imagia | own | partial | 4 | 6 | 6.0 | 1.08 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 6 | 44.1 | 7.93 | 1.05 | - | - | exact 6 | - |
| magick | external | partial | 4 | 6 | 42.1 | 7.58 | 1.00 | - | - | exact 6 | - |

### sun encode (sun-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 11.1 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 147.6 | 13.28 | 1.00 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 79.5 | 7.15 | 1.00 | 10131 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 42.5 | 3.82 | 0.98 | 10090 | 0.996 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 149.8 | 13.48 | 1.03 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 4 | 3 | 80.1 | 7.20 | 1.00 | 10131 | 1.000 | exact 3 | - |

### tga decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 12 | 13.8 | 1.00 | 1.00 | - | - | exact 11, psnr>=57.8 1 | - |
| ffmpeg | external | yes | 1 | 12 | 49.5 | 3.57 | 1.00 | - | - | exact 11, psnr>=57.8 1 | - |
| image | external | no | 1 | 12 | 9.3 | 0.67 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 12 | 52.4 | 3.79 | 1.00 | - | - | exact 11, psnr>=51.3 1 | - |
| tgatoppm | external | no | 1 | 12 | 73.4 | 5.30 | 1.00 | - | - | exact 11, psnr>=7.7 1 | known_diff 1 |
| imagia | own | partial | 4 | 12 | 13.7 | 0.99 | 1.00 | - | - | exact 11, psnr>=57.8 1 | - |
| ffmpeg | external | yes | 4 | 12 | 48.1 | 3.47 | 1.04 | - | - | exact 11, psnr>=57.8 1 | - |
| magick | external | partial | 4 | 12 | 53.5 | 3.86 | 1.00 | - | - | exact 11, psnr>=51.3 1 | - |

### tga encode (tga-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 9.4 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 144.9 | 15.35 | 1.00 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 120.0 | 12.71 | 0.99 | 10130 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 118.1 | 12.51 | 1.00 | 9638 | 0.951 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 148.2 | 15.70 | 1.03 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 4 | 3 | 118.4 | 12.55 | 1.00 | 10130 | 1.000 | exact 3 | - |

### tiff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 44 | 18.0 | 1.00 | 1.00 | - | - | exact 26, psnr>=5.2 3 | known_diff 1 |
| ffmpeg | external | yes | 1 | 36 | 58.0 | 3.21 | 1.00 | - | - | exact 18, psnr>=6.6 9 | known_diff 4 |
| magick | external | partial | 1 | 44 | 44.0 | 2.44 | 1.00 | - | - | exact 26, psnr>=3.9 3 | known_diff 1 |
| tiff | external | no | 1 | 28 | 16.6 | 1.08 | 1.00 | - | - | - | - |
| imagia | own | partial | 4 | 44 | 14.2 | 0.79 | 1.26 | - | - | exact 26, psnr>=5.2 3 | known_diff 1 |
| ffmpeg | external | yes | 4 | 36 | 55.3 | 3.06 | 1.06 | - | - | exact 18, psnr>=6.6 9 | known_diff 4 |
| magick | external | partial | 4 | 44 | 44.5 | 2.46 | 1.00 | - | - | exact 26, psnr>=3.9 3 | known_diff 1 |

### tiff encode (tiff-deflate)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 80.5 | 1.00 | 1.00 | 3979 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 354.1 | 4.40 | 1.00 | 5234 | 1.315 | exact 3 | - |
| magick | external | partial | 1 | 3 | 841.1 | 10.44 | 1.00 | 3531 | 0.887 | exact 3 | - |
| tiff | external | no | 1 | 3 | 104.0 | 1.29 | 1.00 | 5561 | 1.398 | exact 3 | - |
| imagia | own | yes | 4 | 3 | 25.7 | 0.32 | 2.28 | 3979 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 359.6 | 4.46 | 1.01 | 5234 | 1.315 | exact 3 | - |
| magick | external | partial | 4 | 3 | 827.6 | 10.27 | 1.00 | 3531 | 0.887 | exact 3 | - |

### viff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 8.3 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 59.0 | 7.11 | 1.00 | - | - | exact 3 | - |
| imagia | own | partial | 4 | 3 | 8.6 | 1.03 | 1.00 | - | - | - | - |
| magick | external | partial | 4 | 3 | 61.3 | 7.38 | 1.00 | - | - | exact 3 | - |

### wbmp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 5.3 | 1.00 | 0.96 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 48.1 | 9.13 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 62.0 | 11.76 | 0.99 | - | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 5.9 | 1.12 | 0.97 | - | - | exact 1 | - |
| imagia | own | partial | 4 | 1 | 5.5 | 1.04 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 39.5 | 7.50 | 1.20 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 61.1 | 11.59 | 1.00 | - | - | exact 1 | - |

### webp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 38 | 31.3 | 1.00 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 33 | 90.0 | 3.08 | 1.00 | - | - | exact 16, psnr>=45.2 17 | - |
| image-webp | dependency | no | 1 | 38 | 31.7 | 1.01 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 38 | 55.4 | 1.77 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |
| imagia | own | partial | 4 | 38 | 32.0 | 1.02 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 4 | 33 | 93.0 | 3.19 | 1.01 | - | - | exact 16, psnr>=45.2 17 | - |
| magick | external | partial | 4 | 38 | 56.0 | 1.79 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 522.7 | 1.00 | 1.00 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1625 | 3.11 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1554 | 2.97 | 1.00 | 2356 | 0.911 | exact 3 | - |
| imagia | own | partial | 4 | 3 | 443.5 | 0.85 | 1.22 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 1597 | 3.05 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 4 | 3 | 1535 | 2.94 | 1.00 | 2356 | 0.911 | exact 3 | - |

### webp encode (webp-lossless-fast)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 34.2 | 1.00 | 1.00 | 3041 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 975.3 | 28.53 | 1.00 | 3281 | 1.079 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 37.2 | 1.09 | 1.00 | 3103 | 1.020 | exact 3 | - |
| magick | external | partial | 1 | 3 | 915.3 | 26.77 | 1.00 | 3281 | 1.079 | exact 3 | - |
| imagia | own | partial | 4 | 3 | 30.8 | 0.90 | 1.14 | 3041 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 4 | 3 | 967.2 | 28.29 | 1.01 | 3281 | 1.079 | exact 3 | - |
| magick | external | partial | 4 | 3 | 915.1 | 26.77 | 1.00 | 3281 | 1.079 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 62.8 | 1.00 | 1.00 | 61 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 343.6 | 5.47 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 288.9 | 4.60 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| ffmpeg | external | yes | 4 | 3 | 343.0 | 5.46 | 1.03 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 4 | 3 | 289.0 | 4.60 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 10.5 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 53.9 | 5.15 | 0.99 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 48.8 | 4.66 | 0.98 | - | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 11.3 | 1.08 | 0.94 | - | - | exact 1 | - |
| imagia | own | partial | 4 | 1 | 10.8 | 1.03 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 1 | 44.9 | 4.30 | 1.18 | - | - | exact 1 | - |
| magick | external | partial | 4 | 1 | 49.1 | 4.70 | 1.00 | - | - | exact 1 | - |

### xpm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 17.9 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 53.2 | 2.98 | 1.00 | - | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 125.3 | 7.02 | 0.99 | - | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 45.7 | 2.56 | 1.00 | - | - | exact 4 | - |
| imagia | own | partial | 4 | 4 | 17.2 | 0.96 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 53.0 | 2.97 | 1.04 | - | - | exact 4 | - |
| magick | external | partial | 4 | 4 | 128.5 | 7.19 | 1.00 | - | - | exact 4 | - |

### xwd decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 5.1 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 48.5 | 9.48 | 1.00 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 56.5 | 11.04 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 31.9 | 6.22 | 0.99 | - | - | exact 1, psnr>=9.4 3 | known_diff 2 |
| imagia | own | partial | 4 | 4 | 5.1 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 4 | 4 | 46.4 | 9.06 | 1.03 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 4 | 4 | 56.9 | 11.10 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |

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
| fast | png | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | png | encode | pngcrush [png-optimized] | 1 | tool_missing 1 |
| fast | pnm | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | psd | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | sgi | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | tga | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | tiff | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | webp | decode | dwebp [decode] | 1 | tool_missing 1 |
| fast | webp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| fast | webp | encode | cwebp -lossless [webp-lossless] | 1 | tool_missing 1 |
| fast | webp | encode-lossy | cwebp -q 75 [webp-lossy] | 1 | tool_missing 1 |

## Known differences and limits

Outputs that differ from the in-process reference for a known reason (`known_diff`, timed but not used as a speed reference) and files a tool reports as unsupported (`unsupported`, no timing); rules in `scripts/benchlib/known.py`. Cases known to fail are not run; `--no-known` runs everything.

| implementation | format | rows | reason |
|---|---|---|---|
| ffmpeg | bmp | 2 | unverified: alpha channel of a 4-bit ARGB BMP |
| ffmpeg | fits | 2 | float FITS samples are scaled differently |
| ffmpeg | gif | 2 | unverified: transparent pixels are composed onto a background |
| ffmpeg | jpeg | 14 | ffmpeg applies the EXIF orientation, the reference does not |
| ffmpeg | jpeg-lossless | 2 | open question which side is right, see docs/TODO.md |
| ffmpeg | jpeg2000 | 2 | ffmpeg ignores the ROI shift |
| ffmpeg | jpeg2000 | 2 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| ffmpeg | tiff | 2 | ffmpeg decodes YCbCr JPEG in TIFF differently; imagia equals ImageMagick |
| ffmpeg | tiff | 6 | unverified: ffmpeg decodes these tiled or JPEG-compressed TIFFs differently |
| fitstopnm | fits | 6 | unverified: fitstopnm scales the samples to the data range |
| hayro-jpeg2000 | jpeg2000 | 1 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| hayro-jpeg2000 | jpeg2000 | 1 | unverified: 16-bit gray is reduced to 8 bit differently |
| imagia | jpeg2000 | 2 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| imagia | tiff | 2 | unverified: imagia returns straight alpha, the tiff crate returns the stored premultiplied samples |
| jpeg-decoder | jpeg | 3 | the crate returns CMYK samples, the reference converts to RGB |
| magick | avif | 2 | unverified: premultiplied alpha is handled differently |
| magick | bmp | 2 | unverified: alpha channel of a 4-bit ARGB BMP |
| magick | cineon | 14 | unverified: ImageMagick reads Cineon as logarithmic data |
| magick | fits | 4 | float FITS samples are scaled differently |
| magick | heif | 2 | unverified: premultiplied alpha is handled differently |
| magick | jpeg2000 | 2 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| magick | pcx | 2 | unverified: polarity of 1-bit PCX |
| magick | psd | 2 | unverified: alpha of PSD |
| magick | tiff | 2 | unverified: ImageMagick keeps the stored premultiplied samples, imagia returns straight alpha |
| pcxtoppm | pcx | 1 | unverified: alpha plane of RGBA PCX |
| tgatoppm | tga | 1 | unverified: scaling of 15-bit TGA samples |
| xwdtopnm | xwd | 2 | xwdtopnm differs on some files; on rgb-magick.xwd imagia equals ImageMagick exactly |

