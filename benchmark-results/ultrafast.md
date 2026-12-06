# Benchmark report

Source: ultrafast.csv, 2038 rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end.

## Summary, mode ultrafast

Ratio = time of imgalifier divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count (an implementation without threads counts with its one-thread row). Below 1 imgalifier is faster, above 1 slower; the name is the usual fastest other. On par means 0.95 to 1.05. Other implementations with a mismatching output are not counted.

### imgalifier, 1 thread

- **Faster** (38): pnm encode 0.06 (magick), bmp encode 0.07 (ppmtobmp), dds encode 0.09 (magick), tga encode 0.10 (magick), miff encode 0.11 (magick), psd encode 0.12 (magick), mtv decode 0.13 (mtvtoppm), viff decode 0.14 (magick), jxl-lossless encode 0.17 (jxl-encoder), avs decode 0.17 (magick), webp-lossy encode-lossy 0.22 (magick), sun encode 0.25 (pnmtorast), tga decode 0.30 (magick), psd decode 0.33 (magick), dpx decode 0.36 (magick), pcx encode 0.39 (ppmtopcx), fits decode 0.43 (magick), farbfeld encode 0.44 (magick), dcx decode 0.47 (pillow), miff decode 0.47 (magick), farbfeld decode 0.52 (image), ico decode 0.57 (image), pnm decode 0.58 (image), jpeg-baseline encode-lossy 0.63 (cjpeg), sgi encode 0.66 (pnmtosgi), jpeg-ls-lossless encode 0.69 (ffmpeg), pcx decode 0.73 (pcxtoppm), png-optimized encode 0.75 (oxipng), qoi encode 0.77 (pamtoqoi), jpeg-optimized encode-lossy 0.77 (cjpeg -optimize), hdr decode 0.83 (image), heif decode 0.88 (magick), avif decode 0.89 (magick), xbm decode 0.89 (xbmtopbm), xwd decode 0.92 (xwdtopnm), wbmp decode 0.92 (wbmptopbm), gif decode 0.93 (image), sgi decode 0.95 (sgitopnm)
- **On par** (2): png encode 0.96 (png), dds decode 0.98 (image)
- **Slower** (18): bmp decode 1.10 (image), pix decode 1.15 (magick), jpeg-lossless decode 1.16 (djpeg (libjpeg-turbo 3)), xpm decode 1.19 (xpmtoppm), jpeg decode 1.21 (zune-jpeg), qoi decode 1.23 (image), webp decode 1.25 (image-webp), sun decode 1.32 (rasttopnm), exr decode 1.41 (magick), jpeg-progressive encode-lossy 1.52 (cjpeg -progressive), jpeg2000-lossless encode 1.77 (magick), tiff decode 1.99 (tiff), jpeg2000 decode 2.14 (hayro-jpeg2000), jpeg-ls decode 2.22 (dcmnorm-jpegls), png decode 2.48 (png), jxl decode 3.15 (djxl), tiff-deflate encode 5.21 (tiff), webp-lossless encode 38.99 (image-webp)

Without any other implementation with a result: cineon decode, htj2k decode, htj2k-lossless encode.

## Mode ultrafast

### avif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 27 | 95.2 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 27 | 107.1 | 1.12 | 1.00 | - | exact 11, psnr>=12.7 16 | mismatch 1 |

### avs decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 6.4 | 1.00 | 0.99 | - | - | - |
| avstopam | external | no | 1 | 2 | 56.7 | 8.90 | 1.00 | - | exact 2 | - |
| magick | external | partial | 1 | 2 | 37.8 | 5.92 | 0.98 | - | exact 2 | - |

### bmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 14.9 | 1.00 | 1.00 | - | exact 22, psnr>=51.2 2 | - |
| bmptopnm | external | no | 1 | 24 | 17.1 | 1.20 | 0.98 | - | exact 22, psnr>=51.2 2 | error 2 |
| ffmpeg | external | yes | 1 | 24 | 60.0 | 4.20 | 1.00 | - | exact 21, psnr>=31.7 3 | error 2, mismatch 1 |
| image | external | no | 1 | 24 | 12.8 | 0.90 | 0.99 | - | - | error 2 |
| magick | external | partial | 1 | 26 | 45.3 | 3.05 | 0.99 | - | exact 21, psnr>=31.7 3 | mismatch 1 |

### bmp encode (bmp-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.8 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 125.4 | 26.13 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 77.2 | 16.10 | 1.00 | 1.173 | exact 3 | - |
| ppmtobmp | external | no | 1 | 3 | 67.9 | 14.16 | 1.00 | 1.000 | exact 3 | - |

### cineon decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 17.0 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 7 | 171.6 | 10.10 | 1.00 | - | psnr>=21.8 7 | mismatch 7 |

### dcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 39.8 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 1 | 92.1 | 2.31 | 1.00 | - | exact 1 | - |
| pillow | external | no | 1 | 1 | 85.2 | 2.14 | 1.00 | - | exact 1 | - |

### dds decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 22.1 | 1.00 | 1.00 | - | psnr>=52.3 5 | - |
| ffmpeg | external | yes | 1 | 8 | 57.8 | 2.62 | 1.00 | - | psnr>=52.4 5 | - |
| image | external | no | 1 | 5 | 13.1 | 0.73 | 0.99 | - | - | error 3 |
| magick | external | partial | 1 | 8 | 56.9 | 2.57 | 1.00 | - | psnr>=52.3 5 | - |
| pillow | external | no | 1 | 8 | 295.1 | 13.35 | 1.00 | - | psnr>=52.3 5 | - |

### dds encode (dds-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 18.1 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 199.4 | 11.01 | 1.00 | 0.240 | psnr>=42.7 3 | - |

### dpx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 10 | 15.7 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 9 | 72.7 | 5.05 | 1.00 | - | exact 4, psnr>=52.2 5 | error 1 |
| magick | external | partial | 1 | 10 | 43.4 | 2.76 | 1.00 | - | exact 5, psnr>=48.1 5 | - |

### exr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 114.8 | 1.00 | 1.00 | - | exact 14, psnr>=51.6 12 | - |
| ffmpeg | external | yes | 1 | 28 | 118.7 | 1.03 | 1.00 | - | psnr>=51.9 26 | - |
| image | external | no | 1 | 26 | 105.3 | 0.85 | 1.00 | - | - | error 2 |
| magick | external | partial | 1 | 27 | 84.4 | 0.71 | 1.00 | - | exact 6, psnr>=50.1 20 | error 1 |

### farbfeld decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 12.5 | 1.00 | 1.00 | - | exact 2 | - |
| image | external | no | 1 | 2 | 24.2 | 1.94 | 1.00 | - | - | - |
| magick | external | partial | 1 | 2 | 37.6 | 3.01 | 0.99 | - | exact 2 | - |

### farbfeld encode (farbfeld-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 41.4 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 94.8 | 2.29 | 1.00 | 1.000 | exact 3 | - |

### fits decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 19.0 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 55.8 | 2.91 | 1.00 | - | exact 2, psnr>=6.1 3 | error 1, mismatch 1 |
| fitstopnm | external | no | 1 | 6 | 52.3 | 2.75 | 1.00 | - | psnr>=5.6 6 | mismatch 6 |
| magick | external | partial | 1 | 6 | 49.0 | 2.58 | 1.00 | - | exact 4, psnr>=0.0 2 | mismatch 2 |

### gif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 15 | 18.9 | 1.00 | 0.99 | - | exact 15 | - |
| ffmpeg | external | yes | 1 | 15 | 61.3 | 3.24 | 1.00 | - | exact 14, psnr>=18.2 1 | mismatch 1 |
| image | external | no | 1 | 15 | 20.5 | 1.08 | 1.00 | - | - | - |
| magick | external | partial | 1 | 15 | 57.8 | 3.05 | 1.00 | - | exact 15 | - |

### hdr decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 55.1 | 1.00 | 1.00 | - | psnr>=55.1 3 | - |
| image | external | no | 1 | 3 | 66.1 | 1.20 | 1.00 | - | - | - |
| magick | external | partial | 1 | 3 | 74.1 | 1.34 | 1.00 | - | psnr>=51.4 3 | - |

### heif decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 167.9 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 12 | 189.3 | 1.13 | 1.00 | - | exact 4, psnr>=7.4 8 | mismatch 1 |

### htj2k decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 8 | 57.8 | 1.00 | 1.00 | - | - | - |

Only one implementation has results in this group, nothing to compare with.

### htj2k encode (htj2k-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 47.1 | 1.00 | 1.00 | 1.000 | exact 3 | - |

Only one implementation has results in this group, nothing to compare with.

### ico decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 0.2 | 1.00 | 0.95 | - | exact 3 | - |
| image | external | no | 1 | 3 | 0.2 | 0.45 | 0.93 | - | - | error 1 |
| magick | external | partial | 1 | 4 | 4.9 | 23.64 | 0.96 | - | exact 3 | - |

### jpeg decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 24 | 17.6 | 1.00 | 1.00 | - | exact 21, psnr>=52.3 3 | - |
| djpeg | external | no | 1 | 24 | 20.2 | 1.15 | 0.99 | - | exact 24 | - |
| ffmpeg | external | yes | 1 | 24 | 62.7 | 3.56 | 1.00 | - | psnr>=11.4 20 | mismatch 7 |
| jpeg-decoder | external | no | 1 | 24 | 24.8 | 1.41 | 1.00 | - | psnr>=7.1 24 | mismatch 3 |
| magick | external | partial | 1 | 24 | 57.1 | 3.24 | 1.00 | - | exact 24 | - |
| zune-jpeg | external | no | 1 | 24 | 14.8 | 0.84 | 0.99 | - | - | - |

### jpeg encode-lossy (jpeg-baseline)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 7.7 | 1.00 | 0.99 | 1.000 | psnr>=42.8 3 | - |
| cjpeg | external | no | 1 | 3 | 12.4 | 1.60 | 0.98 | 1.000 | psnr>=42.8 3 | - |
| jpeg-encoder | external | no | 1 | 3 | 24.7 | 3.19 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| magick | external | partial | 1 | 3 | 96.2 | 12.45 | 1.00 | 0.961 | psnr>=42.6 3 | - |
| mozjpeg-rs | external | no | 1 | 3 | 128.1 | 16.58 | 1.00 | 0.664 | psnr>=42.2 3 | - |

### jpeg encode-lossy (jpeg-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 20.6 | 1.00 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -optimize | external | no | 1 | 3 | 26.6 | 1.29 | 0.99 | 1.000 | psnr>=42.8 3 | - |

### jpeg encode-lossy (jpeg-progressive)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 83.2 | 1.00 | 1.00 | 1.000 | psnr>=42.8 3 | - |
| cjpeg -progressive | external | no | 1 | 3 | 54.6 | 0.66 | 0.99 | 1.000 | psnr>=42.8 3 | - |

### jpeg-lossless decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 60.9 | 1.00 | 1.00 | - | - | - |
| djpeg (libjpeg-turbo 3) | external | no | 1 | 1 | 52.7 | 0.87 | 1.00 | - | psnr>=51.3 1 | - |
| ffmpeg | external | yes | 1 | 1 | 104.8 | 1.72 | 1.00 | - | psnr>=13.1 1 | mismatch 1 |

### jpeg-ls decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 2 | 107.6 | 1.00 | 1.00 | - | exact 2 | - |
| codecsls | external | no | 1 | 2 | 55.1 | 0.51 | 1.00 | - | - | - |
| dcmnorm-jpegls | external | no | 1 | 2 | 48.5 | 0.45 | 1.00 | - | exact 2 | - |
| ffmpeg | external | yes | 1 | 2 | 220.0 | 2.05 | 1.00 | - | exact 2 | - |

### jpeg-ls encode (jpeg-ls-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 286.2 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 415.4 | 1.45 | 1.00 | 1.440 | exact 3 | - |

### jpeg2000 decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 30 | 566.3 | 1.00 | 1.00 | - | exact 26, psnr>=9.2 4 | mismatch 1 |
| ffmpeg | external | yes | 1 | 30 | 506.6 | 0.89 | 1.00 | - | exact 24, psnr>=8.7 6 | mismatch 2 |
| hayro-jpeg2000 | external | no | 1 | 30 | 268.1 | 0.47 | 1.00 | - | exact 25, psnr>=4.3 5 | mismatch 2 |
| magick | external | partial | 1 | 30 | 287.8 | 0.51 | 1.00 | - | exact 29, psnr>=9.2 1 | mismatch 1 |
| openjp2 | dependency | partial | 1 | 30 | 385.8 | 0.68 | 1.00 | - | - | - |

### jpeg2000 encode (jpeg2000-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | wrapper | partial | 1 | 3 | 782.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1051 | 1.34 | 1.00 | 1.765 | exact 3 | - |
| magick | external | partial | 1 | 3 | 442.6 | 0.57 | 1.00 | 1.000 | psnr>=91.7 3 | - |

### jxl decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 28 | 554.3 | 1.00 | 1.00 | - | exact 14, psnr>=70.2 14 | - |
| djxl | external | yes | 1 | 25 | 177.4 | 0.29 | 1.00 | - | exact 11, psnr>=54.1 14 | error 3 |
| jxl-oxide | dependency | yes | 1 | 28 | 323.5 | 0.58 | 1.00 | - | - | - |

### jxl encode (jxl-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 56.5 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| cjxl -e 3 | external | yes | 1 | 3 | 458.1 | 8.11 | 1.00 | 0.888 | exact 3 | - |
| jxl-encoder | external | yes | 1 | 3 | 342.3 | 6.06 | 1.00 | 1.107 | - | - |

### miff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 8 | 25.2 | 1.00 | 0.99 | - | - | - |
| magick | external | partial | 1 | 8 | 53.7 | 2.13 | 1.00 | - | exact 8 | - |

### miff encode (miff-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 8.4 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 73.9 | 8.81 | 1.00 | 1.000 | exact 3 | - |

### mtv decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 4.0 | 1.00 | 0.99 | - | - | - |
| magick | external | partial | 1 | 1 | 32.0 | 7.97 | 1.00 | - | exact 1 | - |
| mtvtoppm | external | no | 1 | 1 | 30.3 | 7.54 | 0.99 | - | exact 1 | - |

### pcx decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 20.8 | 1.00 | 0.99 | - | - | - |
| ffmpeg | external | yes | 1 | 5 | 65.1 | 3.69 | 1.00 | - | exact 5 | error 1 |
| magick | external | partial | 1 | 6 | 87.8 | 4.22 | 1.00 | - | exact 5, psnr>=0.0 1 | mismatch 1 |
| pcxtoppm | external | no | 1 | 6 | 23.8 | 1.14 | 0.99 | - | exact 5, psnr>=12.6 1 | mismatch 1 |

### pcx encode (pcx-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 31.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 147.9 | 4.69 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 133.7 | 4.24 | 0.99 | 1.000 | exact 3 | - |
| ppmtopcx | external | no | 1 | 3 | 80.6 | 2.55 | 1.00 | 1.010 | exact 3 | - |

### pix decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 66.9 | 1.00 | 0.98 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 99.6 | 1.49 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 58.3 | 0.87 | 1.00 | - | exact 1 | - |

### png decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 42 | 41.9 | 1.00 | 1.00 | - | exact 42 | - |
| ffmpeg | external | yes | 1 | 42 | 106.0 | 2.53 | 1.00 | - | exact 30, psnr>=52.2 12 | - |
| magick | external | partial | 1 | 42 | 63.7 | 1.52 | 1.00 | - | exact 42 | - |
| png | external | no | 1 | 42 | 16.9 | 0.40 | 0.99 | - | - | - |

### png encode (png-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 216.2 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 695.8 | 3.22 | 1.00 | 0.963 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1410 | 6.52 | 1.00 | 0.893 | exact 3 | - |
| png | external | no | 1 | 3 | 226.2 | 1.05 | 1.00 | 0.896 | exact 3 | - |

### png encode (png-optimized)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 2022 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| optipng -o2 | external | no | 1 | 3 | 8343 | 4.13 | 1.00 | 0.950 | exact 3 | - |
| oxipng | external | yes | 1 | 3 | 2688 | 1.33 | 1.00 | 0.914 | exact 3 | - |

### pnm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 26 | 13.4 | 1.00 | 1.00 | - | exact 17, psnr>=52.5 2 | - |
| ffmpeg | external | yes | 1 | 26 | 75.1 | 5.61 | 1.00 | - | exact 15, psnr>=52.2 4 | - |
| image | external | no | 1 | 19 | 17.2 | 1.75 | 0.99 | - | - | error 7 |
| magick | external | partial | 1 | 26 | 47.7 | 3.57 | 1.00 | - | exact 17, psnr>=52.5 2 | - |

### pnm encode (pnm-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 4.5 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 127.2 | 28.34 | 1.00 | 1.442 | exact 3 | - |
| magick | external | partial | 1 | 3 | 76.9 | 17.14 | 1.00 | 1.442 | exact 3 | - |

### psd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 7 | 21.2 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 7 | 64.3 | 3.03 | 1.00 | - | exact 5, psnr>=10.1 2 | mismatch 1 |
| pillow | external | no | 1 | 6 | 92.8 | 4.68 | 0.98 | - | exact 5, psnr>=53.1 1 | error 1 |

### psd encode (psd-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 57.9 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 487.8 | 8.43 | 1.00 | 1.550 | exact 3 | - |

### qoi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 31.1 | 1.00 | 1.00 | - | exact 4 | - |
| ffmpeg | external | yes | 1 | 4 | 68.4 | 2.20 | 1.00 | - | exact 4 | - |
| image | external | no | 1 | 4 | 25.3 | 0.81 | 0.93 | - | - | - |
| magick | external | partial | 1 | 4 | 71.7 | 2.31 | 1.00 | - | exact 4 | - |

### qoi encode (qoi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 37.9 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 169.0 | 4.47 | 1.00 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 115.0 | 3.04 | 1.00 | 1.000 | exact 3 | - |
| pamtoqoi | external | no | 1 | 3 | 49.4 | 1.31 | 0.97 | 1.000 | exact 3 | - |

### sgi decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 34.6 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 63.4 | 1.83 | 0.99 | - | exact 4, psnr>=52.2 2 | - |
| magick | external | partial | 1 | 6 | 51.3 | 1.48 | 0.98 | - | exact 6 | - |
| sgitopnm | external | no | 1 | 5 | 37.5 | 1.15 | 0.99 | - | exact 5 | error 1 |

### sgi encode (sgi-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 47.7 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 171.5 | 3.59 | 1.00 | 0.999 | exact 3 | - |
| magick | external | partial | 1 | 3 | 100.1 | 2.10 | 1.00 | 1.001 | exact 3 | - |
| pnmtosgi | external | no | 1 | 3 | 72.2 | 1.51 | 1.00 | 0.999 | exact 3 | - |

### sun decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 6 | 16.2 | 1.00 | 0.98 | - | - | - |
| ffmpeg | external | yes | 1 | 6 | 50.0 | 3.08 | 1.00 | - | exact 6 | - |
| magick | external | partial | 1 | 6 | 42.3 | 2.61 | 1.00 | - | exact 6 | - |
| rasttopnm | external | no | 1 | 6 | 12.3 | 0.76 | 0.98 | - | exact 6 | - |

### sun encode (sun-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 10.8 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 155.7 | 14.39 | 0.97 | 1.000 | exact 3 | - |
| magick | external | partial | 1 | 3 | 81.0 | 7.48 | 1.00 | 1.000 | exact 3 | - |
| pnmtorast | external | no | 1 | 3 | 42.7 | 3.94 | 1.00 | 0.996 | exact 3 | - |

### tga decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 12 | 15.1 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 12 | 54.3 | 3.60 | 1.00 | - | - | - |
| magick | external | partial | 1 | 12 | 53.6 | 3.55 | 1.00 | - | - | - |
| tgatoppm | external | no | 1 | 12 | 74.2 | 4.92 | 1.00 | - | - | - |

### tga encode (tga-default)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 11.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 145.9 | 12.53 | 1.00 | 0.927 | exact 3 | - |
| magick | external | partial | 1 | 3 | 119.4 | 10.25 | 1.00 | 1.000 | exact 3 | - |
| ppmtotga | external | no | 1 | 3 | 128.9 | 11.07 | 0.95 | 0.951 | exact 3 | - |

### tiff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 44 | 33.4 | 1.00 | 1.00 | - | exact 27, psnr>=7.1 4 | mismatch 6 |
| ffmpeg | external | yes | 1 | 37 | 63.3 | 1.88 | 1.00 | - | exact 18, psnr>=6.6 11 | error 7, mismatch 10 |
| magick | external | partial | 1 | 44 | 46.2 | 1.38 | 1.00 | - | exact 26, psnr>=3.9 5 | mismatch 7 |
| tiff | external | no | 1 | 35 | 13.1 | 0.38 | 0.99 | - | - | error 9 |

### tiff encode (tiff-deflate)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | yes | 1 | 3 | 546.6 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 355.9 | 0.65 | 1.00 | 1.426 | exact 3 | - |
| magick | external | partial | 1 | 3 | 864.7 | 1.58 | 1.00 | 0.962 | exact 3 | - |
| tiff | external | no | 1 | 3 | 105.0 | 0.19 | 1.00 | 1.514 | exact 3 | - |

### viff decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 9.0 | 1.00 | 1.00 | - | - | - |
| magick | external | partial | 1 | 3 | 63.6 | 7.10 | 1.00 | - | exact 3 | - |

### wbmp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 5.8 | 1.00 | 0.99 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 55.9 | 9.66 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 65.3 | 11.27 | 1.00 | - | exact 1 | - |
| wbmptopbm | external | no | 1 | 1 | 6.3 | 1.09 | 0.98 | - | exact 1 | - |

### webp decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 38 | 42.2 | 1.00 | 1.00 | - | exact 38 | - |
| ffmpeg | external | yes | 1 | 34 | 98.8 | 2.47 | 1.00 | - | exact 17, psnr>=45.2 17 | error 4 |
| image-webp | dependency | no | 1 | 38 | 33.9 | 0.80 | 0.99 | - | - | - |
| magick | external | partial | 1 | 38 | 58.2 | 1.38 | 1.00 | - | exact 36, psnr>=50.1 2 | - |

### webp encode (webp-lossless)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 3 | 1467 | 1.00 | 1.00 | 1.000 | exact 3 | - |
| ffmpeg | external | yes | 1 | 3 | 1666 | 1.14 | 1.00 | 0.829 | exact 3 | - |
| image-webp | dependency | no | 1 | 3 | 37.6 | 0.03 | 1.00 | 1.092 | exact 3 | - |
| magick | external | partial | 1 | 3 | 1600 | 1.09 | 1.00 | 0.829 | exact 3 | - |

### webp encode-lossy (webp-lossy)

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | no | 1 | 3 | 63.0 | 1.00 | 1.00 | 1.000 | psnr>=35.6 3 | - |
| ffmpeg | external | yes | 1 | 3 | 346.1 | 5.49 | 1.00 | 1.894 | psnr>=39.3 3 | - |
| magick | external | partial | 1 | 3 | 293.1 | 4.65 | 1.00 | 1.894 | psnr>=39.3 3 | - |

### xbm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 1 | 9.6 | 1.00 | 0.99 | - | - | - |
| ffmpeg | external | yes | 1 | 1 | 59.3 | 6.21 | 1.00 | - | exact 1 | - |
| magick | external | partial | 1 | 1 | 49.5 | 5.18 | 1.00 | - | exact 1 | - |
| xbmtopbm | external | no | 1 | 1 | 10.7 | 1.12 | 0.98 | - | exact 1 | - |

### xpm decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 44.9 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 54.2 | 1.21 | 1.00 | - | exact 4 | - |
| magick | external | partial | 1 | 4 | 127.3 | 2.84 | 1.00 | - | exact 4 | - |
| xpmtoppm | external | no | 1 | 4 | 47.4 | 1.06 | 0.99 | - | exact 4 | - |

### xwd decode

Scale: imgalifier with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files).

| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | size ratio | check | not ok |
|---|---|---|---|---|---|---|---|---|---|---|
| imgalifier | own | partial | 1 | 4 | 34.8 | 1.00 | 1.00 | - | - | - |
| ffmpeg | external | yes | 1 | 4 | 50.6 | 1.45 | 1.00 | - | exact 3, psnr>=55.5 1 | - |
| magick | external | partial | 1 | 4 | 58.4 | 1.68 | 0.99 | - | exact 3, psnr>=51.1 1 | - |
| xwdtopnm | external | no | 1 | 4 | 34.4 | 0.99 | 0.94 | - | exact 1, psnr>=9.6 3 | mismatch 2 |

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
| ultrafast | jxl | decode | magick [decode] | 1 | error 28 |
| ultrafast | png | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | png | encode | pngcrush [png-optimized] | 1 | tool_missing 1 |
| ultrafast | pnm | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | psd | decode | ffmpeg [decode] | 1 | error 7 |
| ultrafast | psd | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | sgi | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | tga | decode | image [decode] | 1 | error 12 |
| ultrafast | tga | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | tiff | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | webp | decode | dwebp [decode] | 1 | tool_missing 1 |
| ultrafast | webp | decode | oiiotool [decode] | 1 | tool_missing 1 |
| ultrafast | webp | encode | cwebp -lossless [webp-lossless] | 1 | tool_missing 1 |
| ultrafast | webp | encode-lossy | cwebp -q 75 [webp-lossy] | 1 | tool_missing 1 |

## Problems

161 rows with status error, limit_hit, timeout or mismatch.

| status | mode | format | file | operation | implementation | threads | note |
|---|---|---|---|---|---|---|---|
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 4.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5e20706c3f40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-jpeg.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features JPEG compression |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | bmptopnm [decode] | 1 | exit 1: bmptopnm: Input has unknown encoding.  Compression type code = 5.  The only ones we know are RGB (0), BITFIELDS (3), RLE4 (2), and RLE8 (1) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x619df1fa6f40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | bmp | bench_corpus/bmp/src00-2048x1536-embedded-png.bmp | decode | image [decode] | 1 | The decoder for Bmp does not support the format features PNG compression |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-rgb-uncompressed.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-mipmaps.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dds | bench_corpus/dds/src00-2048x1536-uncompressed-rgb.dds | decode | image [decode] | 1 | The image format `DDS` is not supported |
| error | ultrafast | dpx | bench_corpus/dpx/src00-2048x1536-rgba-10bit.dpx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x631da10e8040] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-float-gray-tiled-b44.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | image [decode] | 1 | Format error decoding OpenExr: image does not contain non-deep rgb channels |
| error | ultrafast | exr | bench_corpus/exr/src00-2048x1536-oiio-uint32-gray.exr | decode | magick [decode] | 1 | exit 1: magick: Unsupported channel data type `0' @ error/exr.c/InitializeEXRChannels/249. |
| error | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x60199ab8f800] Task finished with error code: -22 (Invalid argument) |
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
| error | ultrafast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x59156cf44b40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-gray.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-bigendian.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-float.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-0p5-be.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pfm-rgb-scale-2p5-le.pfm | decode | image [decode] | 1 | The image format could not be determined |
| error | ultrafast | pnm | bench_corpus/pnm/src00-2048x1536-pgm-ascii-row-comments.pgm | decode | image [decode] | 1 | Format error decoding Pnm: Non-ASCII-digit character when parsing number in sample |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-cmyk.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x615c33db6980] [dec:psd @ 0x615c33dba100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-gray-rle.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5c731f6e3980] [dec:psd @ 0x5c731f6e7100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-gray.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5a7c00e26980] [dec:psd @ 0x5a7c00e2a100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-layers.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x57a207626980] [dec:psd @ 0x57a20762a100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-rgb.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x62e5a1a40980] [dec:psd @ 0x62e5a1a44100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x5fb68d388980] [dec:psd @ 0x5fb68d38c100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-rgb16.psd | decode | pillow [decode] | 1 | exit 1: PIL.UnidentifiedImageError: cannot identify image file '/home/rafal/Projekty/Rust/imgalifier/tmp/bench_corpus/psd/src00-2048x1536-rgb16.psd' |
| error | ultrafast | psd | bench_corpus/psd/src00-2048x1536-rgba.psd | decode | ffmpeg [decode] | 1 | exit 69: [vist#0:0/psd @ 0x55912ca87980] [dec:psd @ 0x55912ca8b100] Terminating thread with return code -1145393733 (Error number -1145393733 occurred) |
| error | ultrafast | sgi | bench_corpus/sgi/src00-2048x1536-rgb-ffmpeg.sgi | decode | sgitopnm [decode] | 1 | exit 1: sgitopnm: RLE error: no terminating 0-byte |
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
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x58b871409900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-32bit.tif | decode | tiff [decode] | 1 | sample type Discriminant(2) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float16.tif | decode | tiff [decode] | 1 | sample type Discriminant(4) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x64530ac0c900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32-predictor3.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x56c6dd5da900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-float32.tif | decode | tiff [decode] | 1 | sample type Discriminant(5) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-g3.tif | decode | tiff [decode] | 1 | unsupported error: compression method Fax3 is unsupported |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-gray-signed16.tif | decode | tiff [decode] | 1 | sample type Discriminant(8) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-palette.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation RGBPalette with bits per sample [8] is unsupported |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigendian-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x55f82f77a940] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-bigtiff.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5a105194b940] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x57a3c018e900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-float64.tif | decode | tiff [decode] | 1 | sample type Discriminant(6) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5605005d4900] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | tiff | bench_corpus/tiff/src00-2048x1536-rgb-lab.tif | decode | tiff [decode] | 1 | unsupported error: Photometric interpretation CIELab with bits per sample [8, 8, 8] is unsupported |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-img2webp-lossy-two-frames.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x59431fa28bc0] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-blend-dispose-none.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x588f27051bc0] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-mixed.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5e927f5b6b40] Task finished with error code: -22 (Invalid argument) |
| error | ultrafast | webp | bench_corpus/webp/src00-2048x1536-webpmux-anmf-noblend-dispose-bg.webp | decode | ffmpeg [decode] | 1 | exit 69: [vost#0:0/ppm @ 0x5ec704dc8bc0] Task finished with error code: -22 (Invalid argument) |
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
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | fitstopnm [decode] | 1 | psnr 6.0 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float32.fits | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | fitstopnm [decode] | 1 | psnr 6.5 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-float64.fits | decode | magick [decode] | 1 | psnr 6.5 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-gray-ffmpeg.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-gray16.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-gray32.fits | decode | fitstopnm [decode] | 1 | psnr 5.6 |
| mismatch | ultrafast | fits | bench_corpus/fits/src00-2048x1536-gray8.fits | decode | fitstopnm [decode] | 1 | psnr 11.8 |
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
| mismatch | ultrafast | jpeg-lossless | bench_corpus/jpeg-lossless/src00-2048x1536-ffmpeg-ljpeg-rgb.ljpg | decode | ffmpeg [decode] | 1 | psnr 13.1 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-gray-16bit-lossless.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 4.3 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-roi.j2k | decode | ffmpeg [decode] | 1 | psnr 14.8 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | ffmpeg [decode] | 1 | psnr 8.7 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | hayro-jpeg2000 [decode] | 1 | psnr 8.9 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | imgalifier [decode] | 1 | psnr 9.2 |
| mismatch | ultrafast | jpeg2000 | bench_corpus/jpeg2000/src00-2048x1536-opj-subsampled-420.j2k | decode | magick [decode] | 1 | psnr 9.2 |
| mismatch | ultrafast | pcx | bench_corpus/pcx/src00-2048x1536-mono.pcx | decode | magick [decode] | 1 | psnr 0.0 |
| mismatch | ultrafast | pcx | bench_corpus/pcx/src00-2048x1536-rgba.pcx | decode | pcxtoppm [decode] | 1 | psnr 12.6 |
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
| mismatch | ultrafast | xwd | bench_corpus/xwd/src00-2048x1536-rgb-magick.xwd | decode | xwdtopnm [decode] | 1 | psnr 9.6 |
| mismatch | ultrafast | xwd | bench_corpus/xwd/src00-2048x1536-rgb.xwd | decode | xwdtopnm [decode] | 1 | psnr 30.4 |

