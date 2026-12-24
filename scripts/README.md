# Scripts

Everything here is run from the repository root. Python scripts run with `python3 -I`. Generated files are committed unless noted.

## Test corpus

- `sanitize_corpus.py` - strips all metadata from `corpuss/` in place (`just sanitize-corpus`).
- `make_corpus.py` - writes `tests/corpus/<format>/` and `manifest.tsv` from `corpuss/`; deletes `tests/corpus` first, so run `make_icns_fixtures.py` right after it (`just corpus`, `just corpus-bench` for the big bench set in `tmp/bench_corpus`, not committed). Missing external tools are reported at the end.
- `make_icns_fixtures.py` - ICNS files from the PNG corpus files and their manifest rows.
- `check_corpus_metadata.py` - fails when a corpus file carries metadata that could identify the source photo (needs exiftool; `just check-corpus-metadata`).
- `build_libjpeg_turbo.sh` - libjpeg-turbo 3.x into `tmp/tools/ljt` for the 12-bit and lossless `cjpeg` variants.

## Hand-made fixtures (each test file names its script)

- `make_animation_fixtures.py` - `tests/animation/{keep,clear}.{gif,png,webp}`.
- `make_webp_anim_fixtures.sh` - animated WebP with every dispose/blend combination (cwebp, webpmux).
- `make_colr_fixtures.py` - fonts with colour glyphs (`COLR` versions 0 and 1) and their drawing by Skia (`tests/data/svg_colr`), needs `uv`.
- `make_jxl_libjxl_fixtures.sh` - JPEG XL files with rarely used cjxl options and their decoding by djxl (`tests/data/jxl_libjxl`).
- `make_bc_fixtures.py` - BC6H and BC7 blocks with Pillow's decoding (`tests/data/bc*.dds`).
- `make_exr_fixtures.sh`, `make_float_fixtures.sh` - EXR per compression and the same half-float picture as PFM, FITS and TIFF (oiiotool).
- `make_tiff_variants.sh` - corpus TIFFs re-encoded by tiffcp.
- `make_icc_lut_fixtures.py` - ICC profiles with every kind of lookup table and the colours lcms2 gives for them (`tests/data/icc_lut`).
- `make_psd_zip_fixtures.py` - PSD files with raw, ZIP and ZIP-with-prediction image data.
- `make_metadata_fixtures.py` - tiny images with EXIF, ICC and XMP in `tests/metadata`.
- `charls_jlsenc.cpp`, `charls_jlsdec.cpp` - CharLS encoder (near, interleave, HP transform, mapping table) and decoder on its C++ API, for `tests/data/jpegls/charls_*` and checking our JPEG-LS writer: build CharLS (github team-charls/charls, `cmake -DBUILD_SHARED_LIBS=OFF`) in `tmp/tools/src/charls`, then `g++ -O2 -std=c++17 -DCHARLS_STATIC -I tmp/tools/src/charls/include scripts/charls_jlsenc.cpp tmp/tools/src/charls/build/libcharls.a -o tmp/tools/bin/charls_jlsenc`. The `thorfdbg_*` JPEG-LS, `tests/data/jpeg_lossless/` and `tests/data/jpeg_hierarchical/` files come from Thomas Richter's libjpeg (github thorfdbg/libjpeg, `make final`; `-p` needs `Tables::QuantizationTableIndexOf` to return 0 or 1 instead of throwing when there is no DQT), commands in the test files.
- `make_test_sequences.py` (ffmpeg with libx265, avifenc) - the HEIF and AVIF sequences of `tests/all/image_sequences.rs`.
- `make_test_hevc.py` (ffmpeg with libx265), `make_test_avifs.py` (ffmpeg with libaom), `make_test_jpegs.py` - the HEIF/AVIF fixtures of `tests/all/heif_encoded_hevc.rs`, `tests/all/avif_encoded.rs` and `tests/all/heif_jpeg_items.rs`; synthetic content, rerun only to change them. They stay separate from `make_corpus.py` because their output is a few hand-picked items, not a per-format corpus with a manifest.

## Comparison and reports

- `format_matrix.py` - `docs/results/FORMATS_MATRIX.md` (`just matrix`).
- `verify_dicom_pydicom.py` - every encapsulated frame of the pydicom test files decoded by `dicom::decode_frame` and by pydicom (pylibjpeg plugins); see its docstring.
- `compare_with_pil.py`, `compare_frames.py` - pixels and animation frames against Pillow (use the `dump_raw` and `dump_frames` examples).
- `bench_run.py`, `bench_report.py`, `benchlib/` - the slow, fast and ultrafast benchmark of every format and implementation with resumable CSV results, status and report (`just bench-slow`, `bench-fast`, `bench-ultrafast`, `bench-status`, `bench-report`; `docs/results/BENCHMARKS.md`). `perf_own.sh` and `perf_own_corpus.sh` are the older preliminary table of the own JXL/J2K/JPEG decoders.
- `vendor_rav1d.sh` - refreshes `vendor/rav1d`.
