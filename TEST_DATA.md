# Test data: origin and licence of every file

Everything under `tests/`, `corpuss/` and `cli/assets/` that is not Rust code, with where it came from and under which licence. Files not named as third party here were produced for this repository and are MIT like the rest (`LICENSE`). The output of an encoder or converter is not a derivative of the tool, so the licence of the tool (x265 is GPL-2.0, ffmpeg LGPL-2.1 or GPL, ImageMagick has its own licence) does not carry over to the files it wrote; several files keep the tool's version string in their metadata.

The Rust code of the tests is MIT and covered by `LICENSE`. Code that was ported or adapted is listed in `THIRD_PARTY.md`, this file is about data only.

## Third-party files

These are the only files that were not made from the maintainer's photograph, synthetic patterns or random bytes.

| files | origin | licence | in the published crate |
|---|---|---|---|
| `tests/data/nrrd/pynrrd_BallBinary30x30x30_bz2.nrrd`, `..._gz_byteskip_minus_one.nrrd`, `..._gz_lineskip.nrrd` | the `BallBinary30x30x30` volume of the test data of https://github.com/mhe/pynrrd, re-written with other encodings | MIT, Copyright (c) 2012 Maarten H. Everts and contributors (`licenses/pynrrd-LICENSE-MIT`) | yes |
| `tests/data/vtf/srctools_*.vtf` (a8, argb8888, bgr888_bluescreen, bgra4444, dxt1) and their `.png` references | the VTF samples of the tests of https://github.com/TeamSpen210/srctools; the `.png` is what srctools decodes them to | MIT, Copyright (c) 2021 Spencer Brown (`licenses/srctools-LICENSE-MIT`; the licence excludes only its `libsquish/` directory, which is not involved) | yes |
| `tests/avif_fixtures/empty_av1_item.avif` | `tests/data/color_nogrid_alpha_nogrid_gainmap_grid.avif` of https://github.com/AOMediaCodec/libavif, one byte changed | BSD-2-Clause, Copyright 2019 Joe Drago (`licenses/libavif-COPYING-BSD-2-Clause`) | no, excluded |
| `tests/avif_fixtures/hang_no_picture.avif` | most likely a fuzzer mutation of a `plum-blossom-small.*.avif` of https://github.com/link-u/avif-sample-images (same length as `...profile2.10bpc.yuv422.alpha-limited.avif`, 46% identical bytes); the seed was not recorded | CC-BY-4.0, Ryo Hirafuji ([@ledyba-z](https://github.com/ledyba-z)); changed by fuzzing | no, excluded |
| `tests/data/psd_oiio/psd_123.psd`, `psd_bitmap.psd`, `psd_indexed_trans.psd` | the `psd/` directory of https://github.com/AcademySoftwareFoundation/OpenImageIO-images; two of them carry the name "Daniel Wyatt" and a 2007 date in their metadata | unknown: OpenImageIO-images lists the origin of `psd/` as "unknown" and says many of its images have separate licences | no, excluded; the tests skip them when missing |
| `tests/data/rla/A4.pic`, `tests/data/rla/astone64.pic` | the `softimage/` directory of OpenImageIO-images | unknown: listed there as "Origin unknown" | no, excluded; the test skips them when missing |

The `.ref`, `.u8`, `.f32`, `.rgba`, `.t2d`, `.bcdec` and `expected.txt` files next to the files above are decoded pixels of other decoders (pynrrd, srctools, OpenImageIO, texture2ddecoder, bcdec, astcenc and others) or hashes of them; they are raw samples without creative content of the tool.

The 5 files with an unknown licence cannot be shown to be free to redistribute. They are kept only in the git repository for the comparison tests; replace them with files written here to remove the question.

## Made from the maintainer's photograph

`corpuss/photo_01.jpg` is a photograph taken by the maintainer, with all metadata removed (`scripts/sanitize_corpus.py`, checked by `scripts/check_corpus_metadata.py`). It is MIT. `cli/assets/bench_source.jpg` is the same photo shrunk and re-encoded by `imagia convert`, `tests/data/rgb-256x240.hrz` a 256x240 version of it.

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
| `tests/data/astc/`, `ktx/`, `pkm_etc/`, `dds_encoders/`, `bc6h*`, `bc7*` | random blocks and generated pictures (noise and stripes, not photographs; the ASTC picture was looked at) encoded with astcenc 5.6 (Apache-2.0), etcpak, quicktex and bc7enc; references decoded by astcenc, texture2ddecoder, bcdec and Pillow | `scripts/make_bc_fixtures.py`, other scripts in `tmp/scratch/python/` named in the tests (not in the repository) |
| `tests/data/palm/`, `mat/`, `otb/`, `rla/*.rla`, `vtf/{cube,frames}_*`, `nrrd/` except the pynrrd files, `webp_anim/` | the photo or generated pictures written by ImageMagick, OpenImageIO, SimpleITK, pynrrd (the files are written by it, only the volume is pynrrd's) and srctools | `scripts/make_webp_anim_fixtures.sh` and the Python scripts named in the tests |
| `tests/animation/` | five 16x12 frames with a square | `scripts/make_animation_fixtures.py` |
| `tests/metadata/` | a tiny picture with EXIF, XMP, IPTC and ICC data invented for the test | `scripts/make_metadata_fixtures.py` |
| `tests/heif_fixtures/*.jpg`, `hevc/*.mp4` | colour blocks, gradients and flat fills | `scripts/make_test_jpegs.py` (Pillow), `scripts/make_test_hevc.py` (ffmpeg, libx265) |
| `tests/avif_fixtures/encoded/`, `sequence/` | colour blocks, gradients and a moving square | `scripts/make_test_avifs.py` (ffmpeg, libaom) |
| `tests/regressions/*.bin` | small inputs that once crashed a decoder; no foreign text in them, the seed of each was not recorded | written here or reduced from the fuzz targets |
| `tests/corpus_known_failures.tsv` | list of file names | written here |

## Not in the repository

The large sample sets used for comparisons (HEIC, HEIF and AVIF files from nokiatech/heif_conformance, strukturag/libheif, AOMediaCodec/libavif, AOMediaCodec/av1-avif, link-u/avif-sample-images, KDE/kimageformats, Exiv2, exiftool, Pillow and pillow_heif, the JPEG 2000 streams of hayro-jpeg2000, camera RAW samples) live in the git-ignored `tmp/` and are never copied into a commit. They stay under the licences of their projects.
