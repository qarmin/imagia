# Test data: origin and licence of every file

Everything under `tests/`, `corpuss/` and `cli/assets/` that is not Rust code, with where it came from and under which licence. Files not named as third party here were produced for this repository and are licensed CC BY 4.0, Copyright (c) 2026 Rafał Mikrut (`LICENSE_CC_BY_4_TEST_FILES`), the same way as the test files of czkawka; the Rust code is MIT (`LICENSE`). The output of an encoder or converter is not a derivative of the tool, so the licence of the tool (x265 is GPL-2.0, ffmpeg LGPL-2.1 or GPL, ImageMagick has its own licence) does not carry over to the files it wrote; several files keep the tool's version string in their metadata.

The Rust code of the tests is MIT and covered by `LICENSE`; the data written here is CC BY 4.0, the crate's `license` field names both. Code that was ported or adapted is listed in `THIRD_PARTY.md`, this file is about data only.

## Third-party files

These are the only files that were not made from the maintainer's photograph, synthetic patterns or random bytes. Every one has a known licence.

| files | origin | licence | in the published crate |
|---|---|---|---|
| `tests/data/nrrd/pynrrd_BallBinary30x30x30_bz2.nrrd`, `..._gz_byteskip_minus_one.nrrd`, `..._gz_lineskip.nrrd` | the `BallBinary30x30x30` volume of the test data of https://github.com/mhe/pynrrd, re-written with other encodings | MIT, Copyright (c) 2012 Maarten H. Everts and contributors (`licenses/pynrrd-LICENSE-MIT`) | yes |
| `tests/data/vtf/srctools_*.vtf` (a8, argb8888, bgr888_bluescreen, bgra4444, dxt1) and their `.png` references | the VTF samples of the tests of https://github.com/TeamSpen210/srctools; the `.png` is what srctools decodes them to | MIT, Copyright (c) 2021 Spencer Brown (`licenses/srctools-LICENSE-MIT`; the licence excludes only its `libsquish/` directory, which is not involved) | yes |
| `tests/avif_fixtures/empty_av1_item.avif` | `tests/data/color_nogrid_alpha_nogrid_gainmap_grid.avif` of https://github.com/AOMediaCodec/libavif, one byte changed | BSD-2-Clause, Copyright 2019 Joe Drago (`licenses/libavif-COPYING-BSD-2-Clause`) | no, excluded |
| `tests/avif_fixtures/hang_no_picture.avif` | most likely a fuzzer mutation of a `plum-blossom-small.*.avif` of https://github.com/link-u/avif-sample-images (same length as `...profile2.10bpc.yuv422.alpha-limited.avif`, 46% identical bytes); the seed was not recorded | CC-BY-4.0, Ryo Hirafuji ([@ledyba-z](https://github.com/ledyba-z)); changed by fuzzing | no, excluded |

The `.ref`, `.u8`, `.f32`, `.rgba`, `.t2d`, `.bcdec` and `expected.txt` files next to the files above are decoded pixels of other decoders (pynrrd, srctools, OpenImageIO, texture2ddecoder, bcdec, astcenc and others) or hashes of them; they are raw samples without creative content of the tool.

## Made from the maintainer's photograph

`corpuss/photo_01.jpg` is a photograph taken by the maintainer, with all metadata removed (`scripts/sanitize_corpus.py`, checked by `scripts/check_corpus_metadata.py`). It is CC BY 4.0. `cli/assets/bench_source.jpg` is the same photo shrunk and re-encoded by `imagia convert`, `tests/data/rgb-256x240.hrz` a 256x240 version of it.

| path | content | made by |
|---|---|---|
| `tests/corpus/<format>/` (42 formats, `manifest.tsv`, `bench.tsv`) | the photo shrunk to 61x37 or 64x48 with a box filter, with invented alpha channels and 10, 12 and 16 bit values widened from 8 bit, written in every format | `scripts/make_corpus.py` with Pillow, ImageMagick, ffmpeg, libaom, libjxl, OpenJPEG, OpenJPH, CharLS, libjpeg-turbo, libheif and other encoders, `scripts/make_icns_fixtures.py` for ICNS |
| `tests/corpus_broken/` | `*.truncated.*` and `*.damaged.*` copies of files of `tests/corpus/` | `scripts/make_corpus.py` (`write_broken_set`) |
| `tests/data/jpegls/charls_*`, `indices.pgm` | JPEG-LS streams of CharLS from `tests/data/jpeg_lossless/src.ppm` | `scripts/charls_jlsenc.cpp` (the source of the program is in the repository) |
| `tests/data/jpegls/thorfdbg_*` | JPEG-LS streams of Thomas Richter's libjpeg (`jpeg -ls`) from the same `src.ppm` | the `jpeg` tool; no code of it is included |
| `tests/data/jpeg_lossless/`, `jpeg_hierarchical/`, `progressive-*.jpg` | generated pictures written by libjpeg-turbo, DCMTK and Thomas Richter's libjpeg in the processes this crate has to read (`jpeg_hierarchical`: `jpeg -y ...`) | `scripts/build_libjpeg_turbo.sh`, `scripts/verify_jpeg_lossless_dcmtk.py`, the tools named in the tests |
| `tests/data/j2k_subsampled/` | raw reference samples of `opj_decompress` for files of `tests/corpus/jpeg2000/` | OpenJPEG |
| `tests/data/tiff/`, `compressed/`, `zstd/` | files of `tests/corpus/tiff/` re-encoded with the compressions of the file names (G3, G4, LZW, LZMA, Zstandard, WebP, JPEG 2000, JPEG XL, SGILog, planar, tiled, predictors), and MIFF with bzip, lzma and zip | `scripts/make_tiff_variants.sh` (tiffcp), tifffile/imagecodecs, ImageMagick |
| `tests/data/float/`, `exr/`, `exr_dwa/` | a corner gradient plus noise as float and half images; the `.ref.exr` files are the same pixels after oiiotool rewrote them with ZIP, `float/` the same picture as PFM, FITS and TIFF | `scripts/make_float_fixtures.sh`, `scripts/make_exr_fixtures.sh` (oiiotool, OpenEXR; the version string stays in the files) |
| `tests/data/psd_gray*.psd`, `psd_rgb*.psd`, `psd_oiio/imagemagick_*.psd` | one small picture as PSD with raw, zip and zip-with-prediction compression, 8 and 16 bit | `scripts/make_psd_zip_fixtures.py`, ImageMagick |
| `tests/data/psd_oiio/magick_*.psd`, `tests/data/rla/imagia_*.pic` (+ `.u8`) | the photo as a layered PSD, a 1-bit PSD, an indexed PSD with a transparent index, and two Softimage PIC files written by this crate; the reference is what OpenImageIO reads | `scripts/make_psd_oiio_fixtures.sh` |
| `tests/data/astc/`, `ktx/`, `pkm_etc/`, `dds_encoders/`, `bc6h*`, `bc7*` | random blocks and generated pictures (noise and stripes, not photographs; the ASTC picture was looked at) encoded with astcenc 5.6 (Apache-2.0), etcpak, quicktex and bc7enc; references decoded by astcenc, texture2ddecoder, bcdec and Pillow | `scripts/make_bc_fixtures.py`, other scripts in `tmp/scratch/python/` named in the tests (not in the repository) |
| `tests/data/palm/`, `mat/`, `otb/`, `rla/*.rla` (+ `.f32`), `vtf/{cube,frames}_*`, `nrrd/` except the pynrrd files, `webp_anim/` | the photo or generated pictures written by ImageMagick, OpenImageIO, SimpleITK, pynrrd (the files are written by it, only the volume is pynrrd's) and srctools | `scripts/make_webp_anim_fixtures.sh` and the Python scripts named in the tests |
| `tests/animation/` | five 16x12 frames with a square | `scripts/make_animation_fixtures.py` |
| `tests/metadata/` | a tiny picture with EXIF, XMP, IPTC and ICC data invented for the test | `scripts/make_metadata_fixtures.py` |
| `tests/heif_fixtures/*.jpg`, `hevc/*.mp4` | colour blocks, gradients and flat fills | `scripts/make_test_jpegs.py` (Pillow), `scripts/make_test_hevc.py` (ffmpeg, libx265) |
| `tests/avif_fixtures/encoded/`, `sequence/` | colour blocks, gradients and a moving square | `scripts/make_test_avifs.py` (ffmpeg, libaom) |
| `tests/regressions/*.bin` | small inputs that once crashed a decoder; no foreign text in them, the seed of each was not recorded | written here or reduced from the fuzz targets |
| `tests/corpus_known_failures.tsv` | list of file names | written here |

## Provenance not recorded

The licence of these files is CC BY 4.0 as above, but the script that wrote them was lost (it lived in the git-ignored `tmp/scratch/python/` and the tests still name it), so how each one was made is only known from the test that reads it and from looking at the pictures (all are the maintainer's photo or synthetic patterns, no third-party picture is recognisable):

- `tests/data/astc/` (26), `ktx/` (28), `pkm_etc/` (16), `dds_encoders/` (6): ASTC, KTX, PKM and DDS files and their reference samples; encoders named in the test headers (astcenc, etcpak, quicktex, texture2ddecoder, bcdec).
- `tests/data/nrrd/` (22 files, without the 3 pynrrd ones), `palm/` (22), `mat/` (4), `otb/` (2), `rla/*.rla` (8), `vtf/{cube,frames}_*` and the srctools references (11), `exr_dwa/` (19), `zstd/` (6), `jpeg_hierarchical/` (14), `jpeg_lossless/` (9), `jpegls/thorfdbg_*` and `charls_*` (8), `tiff/` and `compressed/` (44), `webp_anim/` (8).
- `tests/regressions/` (7), `tests/avif_fixtures/sequence/` (12), `tests/avif_fixtures/hang_no_picture.avif` (the fuzzer seed).

## Not in the repository

The large sample sets used for comparisons (HEIC, HEIF and AVIF files from nokiatech/heif_conformance, strukturag/libheif, AOMediaCodec/libavif, AOMediaCodec/av1-avif, link-u/avif-sample-images, KDE/kimageformats, Exiv2, exiftool, Pillow and pillow_heif, the JPEG 2000 streams of hayro-jpeg2000, camera RAW samples) live in the git-ignored `tmp/` and are never copied into a commit. They stay under the licences of their projects.
