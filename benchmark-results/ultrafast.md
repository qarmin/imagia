# Benchmark report

Source: ultrafast.csv, 1958 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode ultrafast

Ratio = time of imagia divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imagia is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imagia, 1 thread

- **Faster** (48): bmp encode 0.07 (magick), pnm encode 0.07 (magick), tga encode 0.09 (ppmtotga), dds encode 0.09 (magick), psd encode 0.12 (magick), miff encode 0.13 (magick), mtv decode 0.13 (mtvtoppm), xwd decode 0.14 (xwdtopnm), viff decode 0.14 (magick), avs decode 0.16 (magick), jxl-lossless encode 0.18 (jxl-encoder), webp-lossy encode-lossy 0.22 (magick), jpeg-ls-lossless encode 0.28 (ffmpeg), sun encode 0.29 (pnmtorast), pix decode 0.32 (magick), dpx decode 0.37 (magick), pcx encode 0.39 (ppmtopcx), webp-lossless encode 0.39 (magick), xpm decode 0.40 (ffmpeg), ico decode 0.40 (image), miff decode 0.41 (magick), fits decode 0.42 (magick), png encode 0.42 (png), farbfeld encode 0.43 (magick), dcx decode 0.46 (pillow), sun decode 0.48 (rasttopnm), farbfeld decode 0.51 (image), psd decode 0.51 (magick), sgi encode 0.63 (pnmtosgi), pnm decode 0.64 (image), jpeg-baseline encode-lossy 0.66 (cjpeg), pcx decode 0.72 (pcxtoppm), png-optimized encode 0.76 (oxipng), tiff-deflate encode 0.77 (tiff), tiff decode 0.80 (tiff), jpeg-lossless decode 0.82 (djpeg (libjpeg-turbo 3)), dds decode 0.82 (image), qoi encode 0.83 (pamtoqoi), jpeg-optimized encode-lossy 0.85 (cjpeg -optimize), bmp decode 0.86 (image), wbmp decode 0.86 (wbmptopbm), avif decode 0.86 (magick), heif decode 0.88 (magick), gif decode 0.90 (image), exr decode 0.90 (magick), jpeg2000-lossless encode 0.91 (magick), sgi decode 0.95 (sgitopnm), webp-lossless-fast encode 0.95 (image-webp)
- **On par** (3): png decode 0.96 (png), webp decode 0.99 (image-webp), hdr decode 1.01 (image)
- **Slower** (8): qoi decode 1.09 (image), xbm decode 1.12 (xbmtopbm), jpeg decode 1.20 (zune-jpeg), jpeg-ls decode 1.25 (dcmnorm-jpegls), jpeg2000 decode 1.33 (hayro-jpeg2000), tga decode 1.36 (image), jpeg-progressive encode-lossy 1.52 (cjpeg -progressive), jxl decode 2.38 (djxl)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode ultrafast

### avif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 27 | 98.2 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 113.6 | 1.16 | 1.00 | - | - | exact 11, psnr>=12.7 16 | known_diff 1 |

### avs decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 6.5 | 1.00 | 0.99 | - | - | - | - |
| avstopam | external | no | 1 | 2 | 57.6 | 8.82 | 1.00 | - | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 39.6 | 6.06 | 0.99 | - | - | exact 2 | - |

### bmp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 26 | 12.9 | 1.00 | 1.00 | - | - | exact 24 | - |
| bmptopnm | external | no | 1 | 24 | 18.1 | 1.41 | 0.99 | - | - | exact 22, psnr>=51.2 2 | - |
| ffmpeg | external | yes | 1 | 24 | 65.5 | 5.11 | 1.00 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |
| image | external | no | 1 | 24 | 14.4 | 1.13 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 26 | 49.1 | 3.81 | 0.99 | - | - | exact 21, psnr>=31.7 3 | known_diff 1 |

### bmp encode (bmp-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 5.2 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 129.4 | 24.93 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 77.8 | 14.99 | 1.00 | 11888 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 91.4 | 17.60 | 0.87 | 10131 | 1.000 | exact 3 | - |

### cineon decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 7 | 18.7 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 7 | 178.7 | 9.58 | 1.00 | - | - | psnr>=21.8 7 | known_diff 7 |

### dcx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 40.3 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 1 | 101.8 | 2.53 | 1.00 | - | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 87.1 | 2.16 | 1.00 | - | - | exact 1 | - |

### dds decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 8 | 20.2 | 1.00 | 1.00 | - | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 63.6 | 3.16 | 1.00 | - | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 13.9 | 0.71 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 8 | 59.4 | 2.95 | 1.00 | - | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 297.0 | 14.73 | 1.00 | - | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 19.0 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 202.5 | 10.67 | 1.00 | 2435 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 10 | 17.2 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 77.2 | 4.90 | 1.00 | - | - | exact 4, psnr>=52.2 5 | - |
| magick | external | partial | 1 | 10 | 46.6 | 2.71 | 1.00 | - | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 28 | 75.7 | 1.00 | 1.00 | - | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 124.1 | 1.64 | 1.00 | - | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 111.9 | 1.37 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 27 | 86.1 | 1.11 | 1.00 | - | - | exact 6, psnr>=50.1 20 | - |

### farbfeld decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 12.2 | 1.00 | 1.00 | - | - | exact 2 | - |
| image | external | no | 1 | 2 | 24.1 | 1.97 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 2 | 37.6 | 3.08 | 0.99 | - | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 44.0 | 1.00 | 1.00 | 38961 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 102.6 | 2.33 | 1.00 | 38961 | 1.000 | exact 3 | - |

### fits decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 18.2 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 59.3 | 3.17 | 1.00 | - | - | exact 2, psnr>=6.1 3 | known_diff 1 |
| fitstopnm | external | no | 1 | 6 | 54.1 | 2.97 | 1.00 | - | - | psnr>=5.6 6 | known_diff 6 |
| magick | external | partial | 1 | 6 | 50.5 | 2.77 | 1.00 | - | - | exact 4, psnr>=0.0 2 | known_diff 2 |

### gif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 15 | 19.2 | 1.00 | 1.00 | - | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 64.7 | 3.36 | 1.00 | - | - | exact 14, psnr>=18.2 1 | known_diff 1 |
| image | external | no | 1 | 15 | 21.4 | 1.11 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 15 | 59.6 | 3.10 | 1.00 | - | - | exact 15 | - |

### hdr decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 45.1 | 1.00 | 1.00 | - | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 44.8 | 0.99 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 79.9 | 1.77 | 1.00 | - | - | psnr>=51.4 3 | - |

### heif decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 12 | 171.3 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 12 | 192.5 | 1.12 | 1.00 | - | - | exact 4, psnr>=7.4 8 | known_diff 1 |

### htj2k decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 8 | 148.7 | 1.00 | 1.00 | - | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 3 | 202.7 | 1.00 | 1.00 | 2691 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 0.2 | 1.00 | 0.94 | - | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.68 | 0.94 | - | - | - | - |
| magick | external | partial | 1 | 4 | 6.2 | 30.52 | 0.97 | - | - | exact 3 | - |

### jpeg decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 24 | 16.8 | 1.00 | 1.00 | - | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 20.8 | 1.24 | 0.99 | - | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 68.2 | 4.07 | 1.00 | - | - | psnr>=11.4 20 | known_diff 7 |
| jpeg-decoder | external | no | 1 | 24 | 25.8 | 1.54 | 1.00 | - | - | psnr>=7.1 24 | known_diff 3 |
| magick | external | partial | 1 | 24 | 60.4 | 3.61 | 1.00 | - | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 15.1 | 0.90 | 0.98 | - | - | - | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 8.3 | 1.00 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 12.6 | 1.52 | 0.98 | 731 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 24.6 | 2.97 | 1.00 | 731 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 97.8 | 11.83 | 1.00 | 702 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 131.0 | 15.83 | 1.00 | 485 | 0.664 | psnr>=42.2 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 23.4 | 1.00 | 1.00 | 703 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 27.5 | 1.18 | 0.99 | 703 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 84.7 | 1.00 | 0.99 | 676 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 55.6 | 0.66 | 0.99 | 676 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 43.4 | 1.00 | 1.00 | - | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 53.1 | 1.22 | 1.00 | - | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 108.6 | 2.50 | 1.00 | - | - | psnr>=13.1 1 | known_diff 1 |

### jpeg-ls decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 2 | 60.5 | 1.00 | 1.00 | - | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 55.8 | 0.92 | 1.00 | - | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 48.5 | 0.80 | 1.00 | - | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 230.2 | 3.81 | 1.00 | - | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 118.3 | 1.00 | 1.00 | 4063 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 424.1 | 3.59 | 1.00 | 5852 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 30 | 355.9 | 1.00 | 1.00 | - | - | exact 26, psnr>=9.0 4 | known_diff 1 |
| ffmpeg | external | yes | 1 | 30 | 511.9 | 1.44 | 1.00 | - | - | exact 24, psnr>=8.7 6 | known_diff 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 270.7 | 0.76 | 1.00 | - | - | exact 25, psnr>=4.3 5 | known_diff 2 |
| magick | external | partial | 1 | 30 | 292.5 | 0.82 | 1.00 | - | - | exact 29, psnr>=9.2 1 | known_diff 1 |
| openjp2 | dependency | partial | 1 | 30 | 388.1 | 1.09 | 1.00 | - | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | wrapper | partial | 1 | 3 | 409.4 | 1.00 | 1.00 | 2475 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1093 | 2.67 | 1.00 | 4368 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 451.3 | 1.10 | 1.00 | 2474 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 28 | 435.1 | 1.00 | 1.00 | - | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 28 | 186.3 | 0.43 | 1.00 | - | - | exact 14, psnr>=54.1 14 | - |
| jxl-oxide | dependency | yes | 1 | 28 | 329.1 | 0.76 | 1.00 | - | - | - | - |

### jxl encode (jxl-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 62.9 | 1.00 | 1.00 | 2593 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 471.3 | 7.49 | 1.00 | 2304 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 347.9 | 5.53 | 1.00 | 2870 | 1.107 | - | - |

### miff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 8 | 21.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 8 | 52.6 | 2.45 | 0.99 | - | - | exact 8 | - |

### miff encode (miff-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 10.0 | 1.00 | 1.00 | 10131 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.4 | 7.67 | 1.00 | 10132 | 1.000 | exact 3 | - |

### mtv decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 4.2 | 1.00 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 1 | 32.6 | 7.74 | 1.00 | - | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 31.5 | 7.48 | 0.96 | - | - | exact 1 | - |

### pcx decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 20.7 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 69.5 | 3.96 | 0.90 | - | - | exact 5 | - |
| magick | external | partial | 1 | 6 | 88.3 | 4.27 | 1.00 | - | - | exact 5, psnr>=0.0 1 | known_diff 1 |
| pcxtoppm | external | no | 1 | 6 | 24.0 | 1.16 | 0.99 | - | - | exact 5, psnr>=12.6 1 | known_diff 1 |

### pcx encode (pcx-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 32.4 | 1.00 | 1.00 | 9778 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 151.7 | 4.68 | 0.99 | 9778 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 135.1 | 4.17 | 0.99 | 9778 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 83.7 | 2.58 | 0.98 | 9879 | 1.010 | exact 3 | - |

### pix decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 18.8 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 101.5 | 5.39 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 58.6 | 3.11 | 1.00 | - | - | exact 1 | - |

### png decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 42 | 16.1 | 1.00 | 1.00 | - | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 103.2 | 6.41 | 1.00 | - | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 62.7 | 3.89 | 1.00 | - | - | exact 42 | - |
| png | external | no | 1 | 42 | 16.7 | 1.04 | 1.00 | - | - | - | - |

### png encode (png-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 96.2 | 1.00 | 1.00 | 3595 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 709.1 | 7.37 | 1.00 | 3551 | 0.988 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1435 | 14.92 | 1.00 | 3293 | 0.916 | exact 3 | - |
| png | external | no | 1 | 3 | 230.2 | 2.39 | 1.00 | 3304 | 0.919 | exact 3 | - |

### png encode (png-optimized)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 2078 | 1.00 | 1.00 | 3278 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8453 | 4.07 | 1.00 | 3114 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2733 | 1.32 | 1.00 | 2995 | 0.914 | exact 3 | - |

### pnm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 26 | 12.2 | 1.00 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 75.3 | 6.15 | 1.00 | - | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 13.3 | 1.43 | 0.99 | - | - | - | - |
| magick | external | partial | 1 | 26 | 48.8 | 3.99 | 1.00 | - | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 5.6 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 133.3 | 23.62 | 1.00 | 14610 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 81.0 | 14.35 | 1.00 | 14610 | 1.442 | exact 3 | - |

### psd decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 7 | 33.5 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 7 | 66.6 | 1.99 | 1.00 | - | - | exact 5, psnr>=10.1 2 | known_diff 1 |
| pillow | external | no | 1 | 6 | 93.3 | 2.97 | 0.99 | - | - | exact 5, psnr>=53.1 1 | - |

### psd encode (psd-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 59.6 | 1.00 | 1.00 | 10727 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 502.2 | 8.43 | 1.00 | 16632 | 1.550 | exact 3 | - |

### qoi decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 24.5 | 1.00 | 1.00 | - | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 70.2 | 2.87 | 1.00 | - | - | exact 4 | - |
| image | external | no | 1 | 4 | 22.4 | 0.91 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 4 | 74.4 | 3.04 | 1.00 | - | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 40.9 | 1.00 | 1.00 | 5551 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 176.5 | 4.32 | 1.00 | 5551 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 118.7 | 2.90 | 0.99 | 5551 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 49.4 | 1.21 | 0.99 | 5551 | 1.000 | exact 3 | - |

### sgi decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 35.6 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 67.1 | 1.88 | 1.00 | - | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 52.1 | 1.46 | 1.00 | - | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 38.6 | 1.14 | 1.00 | - | - | exact 5 | - |

### sgi encode (sgi-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 49.6 | 1.00 | 1.00 | 9957 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 181.3 | 3.65 | 1.00 | 9943 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 105.3 | 2.12 | 1.00 | 9965 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 79.4 | 1.60 | 1.00 | 9948 | 0.999 | exact 3 | - |

### sun decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 6 | 6.3 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 54.5 | 8.69 | 1.00 | - | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 45.3 | 7.23 | 1.00 | - | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 13.0 | 2.08 | 0.96 | - | - | exact 6 | - |

### sun encode (sun-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 13.0 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 177.0 | 13.60 | 0.88 | 10132 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 83.4 | 6.41 | 1.00 | 10131 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 45.4 | 3.49 | 0.99 | 10090 | 0.996 | exact 3 | - |

### tga decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 12 | 15.3 | 1.00 | 1.00 | - | - | exact 11, psnr>=57.8 1 | - |
| ffmpeg | external | yes | 1 | 12 | 58.6 | 3.83 | 1.00 | - | - | exact 11, psnr>=57.8 1 | - |
| image | external | no | 1 | 12 | 11.3 | 0.74 | 0.97 | - | - | - | - |
| magick | external | partial | 1 | 12 | 57.3 | 3.75 | 1.00 | - | - | exact 11, psnr>=51.3 1 | - |
| tgatoppm | external | no | 1 | 12 | 78.2 | 5.11 | 1.00 | - | - | exact 11, psnr>=7.7 1 | known_diff 1 |

### tga encode (tga-default)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 10.7 | 1.00 | 1.00 | 10130 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 150.3 | 14.09 | 1.00 | 9387 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 129.3 | 12.11 | 0.99 | 10130 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 127.1 | 11.91 | 1.00 | 9638 | 0.951 | exact 3 | - |

### tiff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 44 | 19.8 | 1.00 | 0.99 | - | - | exact 26, psnr>=5.2 3 | known_diff 1 |
| ffmpeg | external | yes | 1 | 36 | 64.5 | 3.33 | 1.00 | - | - | exact 18, psnr>=6.6 9 | known_diff 4 |
| magick | external | partial | 1 | 44 | 47.2 | 2.38 | 0.99 | - | - | exact 26, psnr>=3.9 3 | known_diff 1 |
| tiff | external | no | 1 | 28 | 17.9 | 1.05 | 0.98 | - | - | - | - |

### tiff encode (tiff-deflate)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | yes | 1 | 3 | 84.5 | 1.00 | 1.00 | 3979 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 368.3 | 4.36 | 1.00 | 5234 | 1.315 | exact 3 | - |
| magick | external | partial | 1 | 3 | 875.9 | 10.36 | 1.00 | 3531 | 0.887 | exact 3 | - |
| tiff | external | no | 1 | 3 | 110.3 | 1.30 | 1.00 | 5561 | 1.398 | exact 3 | - |

### viff decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 9.2 | 1.00 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 3 | 64.5 | 7.03 | 1.00 | - | - | exact 3 | - |

### wbmp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 5.6 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 58.8 | 10.56 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 65.8 | 11.82 | 1.00 | - | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 6.5 | 1.16 | 0.98 | - | - | exact 1 | - |

### webp decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 38 | 33.5 | 1.00 | 1.00 | - | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 33 | 97.8 | 3.16 | 1.00 | - | - | exact 16, psnr>=45.2 17 | - |
| image-webp | dependency | no | 1 | 38 | 33.8 | 1.01 | 1.00 | - | - | - | - |
| magick | external | partial | 1 | 38 | 59.4 | 1.77 | 1.00 | - | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 633.5 | 1.00 | 1.00 | 2586 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1696 | 2.68 | 1.00 | 2356 | 0.911 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1616 | 2.55 | 1.00 | 2356 | 0.911 | exact 3 | - |

### webp encode (webp-lossless-fast)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 3 | 38.2 | 1.00 | 1.00 | 3041 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1034 | 27.03 | 1.00 | 3281 | 1.079 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 40.4 | 1.06 | 1.00 | 3103 | 1.020 | exact 3 | - |
| magick | external | partial | 1 | 3 | 967.9 | 25.31 | 1.00 | 3281 | 1.079 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | no | 1 | 3 | 66.2 | 1.00 | 1.00 | 61 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 353.2 | 5.34 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 297.1 | 4.49 | 1.00 | 115 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 1 | 12.2 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 63.6 | 5.21 | 1.00 | - | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 57.1 | 4.68 | 0.96 | - | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.9 | 0.89 | 0.98 | - | - | exact 1 | - |

### xpm decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 18.5 | 1.00 | 1.00 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 61.4 | 3.32 | 1.00 | - | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 140.1 | 7.57 | 1.00 | - | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 62.5 | 3.38 | 0.83 | - | - | exact 4 | - |

### xwd decode

Scale: imagia with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| imagia | own | partial | 1 | 4 | 5.6 | 1.00 | 0.99 | - | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 57.7 | 10.37 | 1.00 | - | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 61.6 | 11.07 | 1.00 | - | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 36.2 | 6.51 | 0.99 | - | - | exact 1, psnr>=9.4 3 | known_diff 2 |

Ultrafast timings were taken with several jobs running at once (shared caches, memory bandwidth, turbo clocks): use them to find crashes, mismatches and large gaps, not for exact ratios.

## No results

Rows without a timing (tool not installed, error, timeout), kept out of the tables above.

| mode | format | operation | implementation | threads | statuses |
|---|---|---|---|---|---|
| ultrafast | avif | decode | avifdec [decode] | 1 | tool_missing 1 |
| ultrafast | avif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | bmp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | cineon | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | dds | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | dpx | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | exr | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | fits | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | gif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | hdr | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | heif | decode | heif-dec [decode] | 1 | tool_missing 1 |
| ultrafast | heif | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | htj2k | decode | ojph_expand [decode] | 1 | tool_missing 1 |
| ultrafast | htj2k | decode | opj_decompress [decode] | 1 | tool_missing 1 |
| ultrafast | htj2k | encode | ojph_compress [htj2k-lossless] | 1 | tool_missing 1 |
| ultrafast | ico | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | jpeg | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | jpeg | encode-lossy | cjpegli [jpeg-baseline] | 1 | tool_missing 1 |
| ultrafast | jpeg2000 | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | jpeg2000 | decode | opj_decompress [decode] | 1 | tool_missing 1 |
| ultrafast | jpeg2000 | encode | opj_compress [jpeg2000-lossless] | 1 | tool_missing 1 |
| ultrafast | png | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | png | encode | pngcrush [png-optimized] | 1 | tool_missing 1 |
| ultrafast | pnm | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | psd | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | sgi | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | tga | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | tiff | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | webp | decode | dwebp [decode] | 1 | tool_missing 1 |
| ultrafast | webp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | webp | encode | cwebp -lossless [webp-lossless] | 1 | tool_missing 1 |
| ultrafast | webp | encode-lossy | cwebp -q 75 [webp-lossy] | 1 | tool_missing 1 |

## Known differences and limits

Outputs that differ from the in-process reference for a known reason (`known_diff`, timed but not used as a speed reference) and files a tool reports as unsupported (`unsupported`, no timing); rules in `scripts/benchlib/known.py`. Cases known to fail are not run; `--no-known` runs everything.

| implementation | format | rows | reason |
|---|---|---|---|
| ffmpeg | bmp | 1 | unverified: alpha channel of a 4-bit ARGB BMP |
| ffmpeg | fits | 1 | float FITS samples are scaled differently |
| ffmpeg | gif | 1 | unverified: transparent pixels are composed onto a background |
| ffmpeg | jpeg | 7 | ffmpeg applies the EXIF orientation, the reference does not |
| ffmpeg | jpeg-lossless | 1 | open question which side is right, see docs/TODO.md |
| ffmpeg | jpeg2000 | 1 | ffmpeg ignores the ROI shift |
| ffmpeg | jpeg2000 | 1 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| ffmpeg | tiff | 1 | ffmpeg decodes YCbCr JPEG in TIFF differently; imagia equals ImageMagick |
| ffmpeg | tiff | 3 | unverified: ffmpeg decodes these tiled or JPEG-compressed TIFFs differently |
| fitstopnm | fits | 6 | unverified: fitstopnm scales the samples to the data range |
| hayro-jpeg2000 | jpeg2000 | 1 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| hayro-jpeg2000 | jpeg2000 | 1 | unverified: 16-bit gray is reduced to 8 bit differently |
| imagia | jpeg2000 | 1 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| imagia | tiff | 1 | unverified: imagia returns straight alpha, the tiff crate returns the stored premultiplied samples |
| jpeg-decoder | jpeg | 3 | the crate returns CMYK samples, the reference converts to RGB |
| magick | avif | 1 | unverified: premultiplied alpha is handled differently |
| magick | bmp | 1 | unverified: alpha channel of a 4-bit ARGB BMP |
| magick | cineon | 7 | unverified: ImageMagick reads Cineon as logarithmic data |
| magick | fits | 2 | float FITS samples are scaled differently |
| magick | heif | 1 | unverified: premultiplied alpha is handled differently |
| magick | jpeg2000 | 1 | the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs) |
| magick | pcx | 1 | unverified: polarity of 1-bit PCX |
| magick | psd | 1 | unverified: alpha of PSD |
| magick | tiff | 1 | unverified: ImageMagick keeps the stored premultiplied samples, imagia returns straight alpha |
| pcxtoppm | pcx | 1 | unverified: alpha plane of RGBA PCX |
| tgatoppm | tga | 1 | unverified: scaling of 15-bit TGA samples |
| xwdtopnm | xwd | 2 | xwdtopnm differs on some files; on rgb-magick.xwd imagia equals ImageMagick exactly |

