# TODO

Only work that is not done yet (rules in `CLAUDE.md`, decisions in `DECISIONS.md`, format status in `FORMATS.md`, decoder comparison in `FORMATS_MATRIX.md`, other implementations in `OTHER_IMPLEMENTATIONS.md`). Corpus files come from `scripts/make_corpus.py`; items marked "(tool)" need a program the container lacks (`MP4Box`, `libultrahdr`, CharLS CLI, `dng_validate`, `img2sixel`), build it in `tmp/tools/`.

## Verify (code exists, never built or never compared with a real reader)

- Everything now builds and its own tests pass; still to compare with a reference: JPEG-LS restart intervals (counted in rows) and HP1-3 against CharLS or `dcmtk` (`tests/jpegls_extras.rs` only checks our own round trip), `Encode::JxlCicp` against `djxl`/`jxlinfo`, the 9/7 path of `j2k_own` against lossy files beyond the corpus (4 files differ by one step).
- Layouts written from memory, compare with real files or another reader: `scr`, `koala`, `macpaint`, `tim`, `degas` (STE palette, packed layout), `gem`, `sixel` (`img2sixel`), `pix` (`magick x.pix`), MIFF PseudoClass, TIFF old-style LZW (libtiff-written file in `tests/data/tiff`), HDR XYZE, `src/exif.rs` against real photos, MakerNote parsing against camera files.
- Our writers read by another program: `Encode::Dng` (`dng_validate`), `Encode::HeifJpeg`, 16-bit `Encode::HeifUncompressed`, DPX 12-bit (`magick`), tiled EXR and B44/PXR24 with tiles (`oiiotool`), BC6H mode 10 and BC7 mode 6 DDS writers (`texconv`), `embed_metadata` for TIFF/JXL/HEIF/AVIF, GIF/APNG/WebP encoder dispose modes (ffmpeg, `webpmux`).
- Readers checked only against hand-built files: TIFF planar JPEG (`tests/tiff_planar_jpeg.rs`), TIFF old-style JPEG (compression 6 with `JPEGInterchangeFormat`), TIFF ReferenceBlackWhite, TIFF planar YCbCr (libtiff), deep EXR flattening, `decode_gain_map`, `decode_thumbnails`, `decode_auxiliary_images`, `encode_ultra_hdr_with` gain map thumbnails, JXL float output.
- `resize_nearest`, `rotate`: the 90/180 degree equality with exact rotations relies on float rounding.
- `cargo package` (the zune git dev-dependencies are stripped, verify); CI workflow `.github/workflows/ci.yml` never ran (corpus files must be in the repository).

- Own camera raw decoder (`src/codecs/raw_own/`, `doc/raw_own.md`): `scripts/verify_raw_libraw.py` was run by hand over 40 DNG files only (`scripts/fetch_raw_samples.py`), not in CI, and the 12-bit DCT JPEG files of two Blackmagic cameras differ from LibRaw in a few hundred samples by up to 77 (16-bit scale; find out whether our DCT decoder or LibRaw's differs from libjpeg-turbo); the colour pipeline is only checked against a neutral synthetic scene and by PSNR against LibRaw and rawler (no colour error metric against real chart shots); the `fuzz/fuzz_targets/raw_own.rs` target has not been run for a meaningful time; `tests/raw_own.rs` and the CFA `CFARepeatPatternDim` order (rows then columns, only 2x2 and 6x6 seen) are checked on square patterns only.

- Threading helper `src/threading.rs` (`map_parallel`, `for_each_chunk_mut`, `rows_per_band`, `split_budget`, `Batch`), `Image::encode_threaded`, `tests/threading.rs`; the TIFF chunk decoder and encoder, PNG filter bands, HEIF tiles and YUV conversion moved from the `threads` feature to it, `src/codecs/png/deflate.rs` (parallel deflate in independent blocks: inflate it with `miniz_oxide` and `zlib`/`pngcheck`, check the `miniz_oxide::deflate::core` calls and the sync-flush loop), `Encode::DdsBlock` rows through `map_parallel` (output must equal the 1-thread file), rav1d `set_n_threads` from `Decode::threads`, tiles of `j2k_own::decoder::decode` decoded in batches through `map_parallel` (compare with the serial output); benches lost their `cfg!(feature = "threads")` filters.
- `FloatImage::encode_threaded`: EXR blocks/tiles and BC6H block rows through `map_parallel` (`tests/threading_float.rs`, output must equal the 1-thread file; never built), EXR decoding: block offsets parsed first into `BlockJob`s, then unpacked in batches through `map_parallel`, scattering stays serial (compare with the old serial result and `oiiotool` files).
- `j2k_own::encoder::encode_band` code-blocks through `map_parallel` and the `code_block_threads_do_not_change_the_stream` unit test (the encoder itself is not wired to `Encode::Jpeg2000` yet).
- `j2k_own::tile::reconstruct` decodes the code-blocks of a resolution through `map_parallel` (`decode_tile` takes the inner thread count `workers / tiles` from `decoder::decode`): output must equal the 1-thread decode, check with `tests/j2k_own_differential.rs`.
- Fuzz target `fuzz/fuzz_targets/jpeg_avx2.rs` (`fuzz_jpeg_avx2` in `src/lib.rs`, `fuzz_avx2_matches_portable` in `jpeg/enc.rs`): vector against portable encoder.
- Fuzz target `fuzz/fuzz_targets/j2k_own.rs` (`fuzz_j2k_own` in `src/lib.rs`, `fuzz_own_roundtrip` in `codecs/j2k.rs`: own encoder lossless round trip through the own decoder, 1 and 3 threads must write equal bytes; never built, check the `fuzz/Cargo.toml` features enable `jpeg2000`, the `if` filters in CI and that the 4..64 block sizes and 1..6 levels are accepted).
- Fuzz target `fuzz/fuzz_targets/jpeg_fdct_avx2.rs` (`fuzz_jpeg_fdct_avx2` in `src/lib.rs`, `fuzz_avx2_fdct_matches_portable` in `jpeg/enc.rs`: AVX2 forward DCT, quantiser and zigzag against the portable kernel; never built, added to the CI matrix; the `#[cfg(not(x86_64))] let _ = data;` tail is only there for non-x86 builds).
- Fuzz target `fuzz/fuzz_targets/jpeg_ycc_avx2.rs` (`fuzz_jpeg_ycc_avx2` in `src/lib.rs`, `fuzz_avx2_ycc_matches_portable` in `jpeg/enc.rs`: AVX2 `rgb_to_ycc` for 3 and 4 channels against the portable one over the converted prefix; never built, added to the CI matrix).
- Fuzz target `fuzz/fuzz_targets/jpeg_idct_avx2.rs` (`fuzz_jpeg_idct_avx2` in `src/lib.rs`, `fuzz_avx2_kernels_match_scalar` in `jpeg/dec.rs`): AVX2 8x8/4x4 IDCT and YCbCr conversion against scalar, never built; `idct_islow_madd` may legitimately differ outside the coefficient range chosen, widen only if it claims support.
- `avx2_forward_dct_and_zigzag_match_the_portable_kernels` and `avx2_downsampling_matches_the_scalar_formulas` in `src/codecs/jpeg/enc.rs`.
- `png::convert_banded` (non-interlaced decode: serial unfiltering, output conversion in bands; `png_decode_bands_match_the_serial_decode` in `tests/threading.rs`).
- VP8L encoder threads (`vp8l_enc::predictor_transform` tile rows and residual bands, the four cache/cross-colour trials of `encode_transformed` through `map_parallel`; `Encode::Webp` and the alpha plane of `WebpLossy`, `tests/threading_webp.rs`: output must equal the 1-thread file; animation frames still use 1 thread).
- `jxl_enc` groups encoded through `map_parallel` (`JxlSimpleEncoder::threads`, each group starts from a clone of the prepared writers; `tests/threading_jxl.rs`, output must equal the 1-thread file).
- CI jobs `miri` and `fuzz-smoke` in `.github/workflows/ci.yml` and `just miri` (never run; check the filters match unit tests, Miri may reject some intrinsics).
- JPEG `emit_buffered`/`emit_band` (progressive and multi-scan decode): MCU-row bands through `map_parallel` with cloned component rings and `Output::band` (`tests/threading_jpeg.rs`: output must equal the 1-thread decode; `decode_with` got a `threads` argument).
- JPEG `decode_sequential_banded` (sequential scan with restart markers split in MCU-row bands, each band decodes from the restart boundary above its first row and one MCU row past its end; `restart_jpeg_decode_bands_match_the_serial_decode`, output must equal the 1-thread decode; `decode_mcu` now takes the component slice).
- HEVC in-loop filters in bands (`filters::deblock`/`sao` with a `threads` argument, `for_each_edge_band`, `HevcBackend::threads`, `hevc::DecodeOptions::threads`): deblocking edge bands (vertical: rows, horizontal: 8-row groups shifted by 4) and SAO per CTB-row band; `tests/threading_heif.rs` needs `IMGALIFIER_BIG_HEIC` (a HEIC of 4 megapixels or more) and compares with the serial decode.
- DDS block decoding (BC1-5, BC7, BC6H integer and float) per block row through `for_each_chunk_mut` in `dds.rs` (`dds_block_decode_does_not_depend_on_threads`; the loop bodies are indented by hand, run `cargo fmt`).
- `Batch::run`, `Batch::decode_float`, `Batch::encode_float` and their tests (`batch_run_hands_out_the_inner_share` in `src/threading.rs`, `float_batch_matches_single_calls`).
- `examples/thread_scaling.rs` (decode time per thread count and `Batch` budgets; run it on large files of each format to check the speed-ups and that results agree).
- `jpeg::enc::encode_restart_threaded` (`Encode::JpegRestart` without `optimize`: restart-aligned MCU-row bands encoded as separate JPEGs and stitched with renumbered RSTn markers and the full height patched into the SOF; `threaded_restart_encoder_writes_the_serial_bytes` must see identical bytes).
- `scripts/seed_by_format.sh` (selector byte per `tests/corpus/<format>` directory for `just fuzz-seeds`; check the directory names match `tests/corpus` and the indices match `FORMATS` in `by_format.rs`).
- Fuzz targets `fuzz/fuzz_targets/threads.rs` (decode with 1 and 4 threads, whole and partial, must give equal images or both fail; a failure here is a threading bug or a decoder that depends on thread count) and `by_format.rs` (first byte selects a forced `Decode::format`); both added to the CI `fuzz-smoke` matrix, never built.
- Fuzz target `fuzz/fuzz_targets/encode_threads.rs` (PNG, interlaced PNG, TIFF, WebP, JXL, JPEG, JPEG restart, DDS encoded with 1 and 4 threads must give identical bytes; uses only the public API, never built; added to the CI `fuzz-smoke` matrix; a mismatch is a threading bug).
- `avx2_idct_kernels_match_the_scalar_ones` and `avx2_colour_conversion_matches_the_scalar_one` in `src/codecs/jpeg/dec.rs` (the coefficient range is chosen so `coef * q` fits 16 bits, widen it only if the kernel claims to handle it).
- `scripts/format_matrix.py` writes `FORMATS_MATRIX.tsv` and exits 1 on regressions (lossless folder with `diffN`, a `yes` cell turned `no`) unless `--accept`: never run; the first run has no old TSV, so check the lossless folder list and that the existing `diffN` of `LOSSLESS_FOLDERS` formats are real, then commit the generated TSV.
- `bench/src/resize_suite.rs` (`imgalifier-bench resize`, `just bench-resize`, now with a `Kernel` table of three filters; `pic-scale-safe` 0.1 added to `bench/Cargo.toml`, check `ResamplingFunction::{CatmullRom, Bilinear}` exist, the `resize_plane8`/`resize_rgb8` signatures and that `Filter` is exported at the crate root; our resize wraps `fast_image_resize`, so expect PSNR 99 against that column).
- `bench/src/encode_suite.rs` (`imgalifier-bench encoders`, `just bench-encoders`: PNG, TIFF Deflate, WebP lossless, JPEG XL lossless, QOI, plus imgalifier-only JPEG-LS, JPEG 2000 and HTJ2K rows (check they are lossless for 8-bit RGB, else the decode column shows it); check the `png::Compression::{Fast, High}` names, `tiff::encoder::TiffEncoder::write_image_with_compression` and `image_webp::WebPEncoder::encode` signatures, and that the "imgalifier decodes it" column is bit-exact everywhere).
- `png::unfilter_passes_parallel` and `png::scatter_band` (interlaced decode: Adam7 passes unfiltered side by side through `map_parallel` with a `Mutex` per pass slice, then scattered into the picture in output row bands through `for_each_chunk_mut`; `interlaced_png_decode_passes_match_the_serial_decode` in `tests/threading.rs`).
- `png::filter::sse2` (inverse Sub/Average/Paeth for 3, 4, 6 and 8 bytes per pixel via 64-bit loads and stores, always on for x86_64; `dispatched_unfilter_matches_the_scalar_one`; check `_mm_cvtsi64_si128`/`_mm_cvtsi128_si64` and the intrinsics compile without `unsafe` warnings and measure against the scalar loop on a large RGB PNG).
- `png::filter::sse2::sub_narrow` (inverse Sub for 1 and 2 bytes per pixel via a 16-byte in-register prefix sum with carry; covered by the extended `dispatched_unfilter_matches_the_scalar_one`, check `_mm_slli_si128::<N>` and `.cast()` compile and measure on grayscale PNGs).
- `png::filter::sse2::paeth_forward` (encoder Paeth filter, eight bytes per step for any bpp, scalar tail; covered by `filters_match_the_straightforward_definition_for_short_rows`, which has rows up to 67 bytes; check `_mm_cvtsi64_si128` compiles and measure the encoder).
- `jxl_enc` sample collection per group through `map_parallel` (per-group count arrays summed afterwards; the existing `tests/threading_jxl.rs` must still see identical bytes).
- Fuzz target `fuzz/fuzz_targets/png_filters.rs` (`fuzz_png_filters` in `src/lib.rs`, `fuzz_filters_match_scalar` in `png/filter.rs`: dispatched inverse filters against scalar, forward/inverse round trip; never built, check `codecs::png` is reachable as `codecs::png::fuzz_filters_match_scalar` and that `pub use` of a `pub fn` from a private module compiles without dead-code warnings; added to the CI matrix).
- Fuzz target `fuzz/fuzz_targets/png_deflate.rs` (`fuzz_png_deflate` in `src/lib.rs`, `fuzz_parallel_deflate_roundtrip` in `png/deflate.rs`: parallel deflate blocks inflate to the input for 2..5 threads and levels 0..9; never built, added to the CI matrix; check `deflate_block` accepts level 0 and 9 and the `pub use` of a `pub fn` from a private module compiles).
- `tests/threading_j2k.rs` (J2K and HTJ2K decode and J2K encode for different thread counts, mixed-format `Batch::decode`; the picture formula is noisy, so the lossless equality `single == image` assumes the encoder is lossless for `Jpeg2000_DEFAULT`, drop that assert if it is not; never built).
- `tests/threading_batch.rs` (`Batch::encode` with per-image encoder choice against 1-thread encodes, `Batch::run` ordering and shares, `configure` closure of `Batch::decode`; check `Image::width()` exists and that `Batch::threads(0)` is accepted; never built).
- `plan_handles_empty_input_and_explicit_oversized_shares` in `src/threading.rs` (an explicit `per_image` larger than the budget is honoured with one worker).
- `nested_levels_never_exceed_the_budget` in `src/threading.rs` (peak concurrent workers of a `Batch` with nested `map_parallel` stays within the budget; timing-based with 5 ms sleeps, uses `fetch_max`).
- `empty_inputs_and_zero_sized_chunks_are_fine`, `zero_threads_resolves_to_at_least_one` and `a_panic_in_a_worker_reaches_the_caller` in `src/threading.rs` (the panic test prints the panic message to stderr, that is expected).

- `tests/corpus_threads.rs` (every manifest file up to 4 MiB decoded with 1, 2 and 4 threads must be equal or fail for all; never built, check `tests/corpus/manifest.tsv` first column is a path relative to `tests/corpus`; a failure is a threading bug in that format).
- `batch_decode_keeps_failures_local_to_their_image` in `tests/threading_batch.rs` (damaged and truncated inputs yield `Err` at their own index only; assumes a half-cut PNG fails strict decode, drop that assert if `Decode` returns partial pictures by default; never built).
- `tests/frame_limits.rs` (`Limits::max_bytes` bounds the sum over frames of GIF, APNG, TIFF pages, DCX and `frame_iter`; assumes the encoders accept 16x16 frames of a few colours and that the APNG iterator errors before its last frame; never built).

## Damaged files (recovery for tools like czkawka)

Goal: a file checker and recovery path for czkawka (PR qarmin/czkawka#2130 repairs broken files with an internal project) that uses this crate instead of the `image` crate's PNG/JPEG decoders, so one API reads as much of a damaged file as possible.
- Recovery report: `Decode::partial` returns only the image, with the missing part as zeros or mid gray and no way to tell which part is real. Add a result with the decoded extent (rows or MCU rows that are valid, a per-block or per-row validity mask, the first error offset and kind, count of skipped chunks/segments), e.g. `Decode::run_report` returning `(Image, DecodeReport)`, so a caller can crop, mark or reject the damaged area instead of guessing from gray pixels.
- Resynchronise instead of stopping: skip a bad unit and continue with the next one. JPEG: scan for the next RSTn marker after a Huffman error and keep decoding (restart intervals bound the damage), skip a bad APPn/COM segment, continue past a bad SOS of a progressive file with the scans decoded so far. PNG: skip a chunk with a bad length or CRC and look for the next valid chunk signature (`IDAT`, `IEND`), keep the rows of an IDAT stream decoded before a deflate error and continue with the next filter row after an invalid filter type. GIF: skip a bad block, keep the frames before it. WebP: skip a bad chunk, VP8 partitions after a damaged one. TIFF: skip a bad strip/tile (already independent) and a bad IFD entry, follow the next IFD. BMP: damaged RLE runs. Currently each format either stops at the first error (zeros after it) or fails.
- Missing headers: decode pixel data without a usable header from caller hints or guessed values (PNG without IHDR or with a damaged one given width/height/colour type; JPEG without SOI, SOF or tables: reuse the tables of a sibling file or the standard Annex K ones; JFIF thumbnail or EXIF thumbnail as the fallback result when the main image is lost). Also: a file with the first bytes overwritten or a wrong extension, a Decode::format guess by scanning for a signature inside the data (PhotoRec style carving of an embedded image).
- More formats under `partial`: JPEG 2000 (packets and tiles are independent, keep the decoded tiles and resolutions), JPEG XL (groups and passes, truncated files are already listed under JPEG XL), HEIF/AVIF (tiles of a grid, one broken tile does not lose the rest), OpenEXR (damaged blocks of the scanline offset table, rebuild the table by scanning when it is missing), PSD, DDS, JPEG-LS, QOI, TGA and the other simple layouts.
- Options beyond `partial`: a limit on how much damage is accepted (maximum fraction of the picture missing, maximum number of skipped units) so a checker can sort files into intact, repairable and lost; a fill mode (zeros, gray, copy of the previous row, transparent alpha) instead of the fixed fill; an "intact" verdict API next to `Decode::strict` that lists every anomaly found rather than only failing at the first one (all bad CRCs, trailing data, missing EOI).
- Repair output: write the recovered picture back as a valid file of the same format (re-encode lossless; for JPEG rebuild by DCT-domain transform without recompression through `transform_jpeg`, keeping metadata), so a tool can replace the broken file.
- Tests and corpus: a damage generator (`scripts/damage_corpus.py`: truncate at every N bytes, flip bytes, zero a range, delete a chunk, swap the header) over `tests/corpus`, checking that `partial` never panics or hangs, that the report extent is correct (pixels inside the valid area equal the intact decode) and that the amount recovered does not drop below a recorded baseline per format; a fuzz target for `partial` and the report (valid area must match the intact decode).
- Integration notes for czkawka: it needs a cheap check-only mode (validate without allocating the full image, header and container walk plus decode into a discarded row buffer), thread-count control per call (exists: `Decode::threads`, `Batch`), and stable error kinds to group results (`Error` variants for truncated, bad checksum, bad header, unsupported).

## Format and extension lists for file finders (czkawka)
- `Format::ALL` (public `const` slice of every format, now a local `ALL` array in `Format::from_extension`, which should use it) and `Format::is_enabled()` / `Format::enabled()` (formats compiled in with the current features), so a tool derives its extension lists from `Format::ALL`, `extensions()` and the compiled features instead of keeping hand-written lists in sync (`extensions()` returns extensions regardless of features). A test must check every `Format` is in `ALL`, `ALL` has no duplicates, `from_extension` finds every extension of every format, and `enabled()` agrees with the feature flags.
- `Format::Raw::extensions()` lists 10 extensions (dng cr2 cr3 nef arw orf rw2 raf pef srw), `rawler` also reads 3fr, iiq, mos, mef, mrw, kdc, dcs, dcr, srf, sr2, erf, crw, ari, nrw and more: take the list from `rawler` (or check each against it with a sample file) and add the extensions that decode; `.jpg` is shared by `Jpeg` and `JpegLossless`, document which one `from_extension("jpg")` returns.
- Extension aliases to check against real files: `dib` (BMP), `cur` (ICO), `icb vda vst` (TGA), `ppm pgm pbm pnm pam pfm` (PNM), `psb` (PSD), `ico`/`cur` frame handling, and the extensions of the professional (jp2 j2k j2c jpc jpx jph jhc jls fits dpx cin psd miff nrrd mat), uncommon (pcx sgi ras xbm xpm xwd icns ktx vtf pkm) and retro groups, so the lists match what the decoders accept.
- A grouping on `Format` (common, professional, uncommon, retro, matching the Cargo feature groups) so a tool can offer "common formats only" without knowing the features.

## Camera RAW (own decoder, `doc/raw_own.md`)
- Switch `RawBackend::Auto` to the own decoder per format once `just verify-raw` agrees with LibRaw and rawler, then drop `rawler` and its LGPL note from `THIRD_PARTY.md` when every format in the README table is covered; until then `Decode` fuzz targets keep skipping `Format::Raw`.
- DNG gaps: JPEG XL compressed IFDs (DNG 1.7, needs the own JPEG XL decoder wired into `samples.rs`), floating point and 32-bit integer samples (the mosaic holds `u16`), CFA colours other than red, green and blue and layouts other than rectangular (`CFALayout` 2 to 9, `CFAPlaneColor`), four-colour `ColorMatrix`/`ReductionMatrix`, `DefaultScale` and `BestQualityScale` (non-square pixels), `OpcodeList1` to `3` (gain maps, bad pixel fixes, lens corrections), `MaskedAreas`, `BlackLevelDeltaH/V` against real files, three calibrations (DNG 1.6), `ProfileHueSatMap` and tone curves, enhanced, depth and semantic IFDs, `PredictorMode` floating point predictors, `Decode::partial` for damaged files, planar (`PlanarConfiguration` 2) data.
- Developing: bilinear demosaicing only (zipper artefacts, no edge-aware or AHD/RCD variants, no X-Trans specific one), no highlight reconstruction, no noise reduction, no `BaselineExposure`, no exposure/white balance/tone options, whole-image single plane in `f32` (memory), no SIMD, banded threads only in the final pass; compare sharpness and colour against LibRaw and `rawler` on a chart shot.
- Maker formats, each from its documents and sample files (list of documents to find in `doc/raw_own.md`): Canon CR2 (TIFF with lossless JPEG slices) and CR3 (ISOBMFF with the CRX codec) and CRW, Nikon NEF/NRW (Huffman with difference tables, lossless/lossy/compressed variants, quirks of the NEF curve), Sony ARW/SR2/SRF (several encodings, encryption of SR2), Olympus ORF, Panasonic RW2 (bit-packed and the newer compression), Fujifilm RAF (X-Trans), Pentax PEF, Samsung SRW, Minolta MRW, Kodak DCR/KDC, Hasselblad 3FR/FFF, Phase One IIQ, Epson ERF, Mamiya MEF, Leaf MOS, ARRI ARI; `raw::detect` already names them and the error says which one is missing. Needs per-maker CC0 samples in `tmp/raw_samples/<ext>/` and an own table of black/white levels and colour matrices where the file has none (from samples, no copying of other projects' tables).
- Metadata: EXIF, GPS and MakerNote directories from raw files through `metadata()` and the embedded JPEG previews and thumbnails of the maker formats (`Decode::raw_preview` works for DNG only).
- Performance: tile-parallel decoding is in; single-strip uncompressed and lossless streams are serial, the demosaic reads through a bounds-checked tap table (fast path for the interior and Bayer-specific SIMD), 12/14-bit unpacking per sample (word-at-a-time); benchmark against LibRaw and `rawler` in `bench/`.
- Samples: `scripts/fetch_raw_samples.py` reads only raw.pixls.us; add https://rawdb.dnglab.org/ as a second source (find its download API, record the licence per file) for cameras that are missing there.
- Documents still to collect for the maker formats (TIFF/EP, CIPA DC-008, whatever each maker or reverse-engineering write-up publishes) and per-format notes in `doc/raw_own.md`.
- `scripts/verify_raw_libraw.py`: more reference columns (libopenraw, `dcraw_emu`, Adobe DNG Converter output) and a developed-picture check by colour error (CIEDE2000 against a rendering of the as-shot neutral) rather than PSNR after a gain fit; a corpus of samples with a SHA-256 manifest so runs are comparable.

## Formats

### JPEG
- Fast own paths for odd sampling and CMYK in `dec.rs` (`check_layout` refuses them, the slow float `wide` decoder handles them); arithmetic 8-bit streams with supported layouts already go through `wide::coefficients` into the fast IDCT, a native arithmetic entropy decoder in `dec.rs` would remove the slow coefficient pass.
- CMYK output without RGB conversion for 12-bit streams and in `decode` (only `decode_jpeg_cmyk` returns ink amounts, 8-bit only, not compiled).
- Encoder: non-default arithmetic conditioning for progressive scans and per-table values, CMYK/YCCK.
- DCT-domain operations (`transform_jpeg`, scaling) for 12-bit, CMYK, other sampling, recompression, and the EXIF thumbnail that jpegtran also transforms.
- Partial decode: a cut inside a progressive scan keeps nothing of that scan; multi-scan and other modes beyond a single sequential Huffman scan.
- Corpus: Adobe marker variants (inverted Photoshop CMYK, no Adobe marker), Adobe RGB.

### JPEG 2000
- Own J2K decoder gaps against OpenJPEG: Part-2 multiple component transforms; the bypass and termination code-block styles, tiles, several quality layers, rate control to a target size and precincts in the encoder; the 9/7 path differs by one step from openjp2 in a few lossy files.

### HTJ2K
- Port of OpenJPH (BSD-2-Clause) replacing `htj2k`, sharing the codestream parts with JPEG 2000.

### JPEG XL
- Encoder: lossy alpha (a modular extra channel next to the VarDCT colour), adaptive quantisation (per block `hf_mul`), larger DCT sizes and other transforms, chroma from luma maps, Gaborish and EPF with matching encoder side compensation, a better quality to distance calibration, threads and speed, effort levels, float and extra-channel encoding, custom primaries and white points, an ICC profile written into the file (CICP primaries and transfer are written by `Encode::JxlCicp`, check it against `djxl`/`jxlinfo`).
- Own JPEG XL decoder gaps against libjxl: splines are verified only against hand-made files, extra channels other than alpha are decoded but not tested, YCbCr modular frames, noise on modular XYB frames, gamut mapping and tone mapping for HDR to SDR (libjxl does not tone map either, jxl-oxide does), decoding of truncated files (`Decode::partial`), speed (see Performance).
- Corpus: float lossy, layered animation with blending, extra channels, CICP.

### PNG
- PNG filters: inverse Average/Paeth for bpp 1 and 2 (serial dependency, scalar now), AVX2 and NEON variants (the inverse Sub/Average/Paeth have an SSE2 path for 3, 4, 6 and 8 bytes per pixel, Sub also for 1 and 2; forward Paeth has one for every bpp; the other forward filters auto-vectorise).
- Parallel decode of inflate and the unfiltering (serial now; the sample conversion of non-interlaced images is split in bands), a priming dictionary for the parallel deflate blocks (smaller files).

### TIFF
- Partial decode is missing for other cases not listed under Verify.
- Corpus: old-style LZW written by libtiff, truncated files.

### WebP
- Own VP8 port of libwebp (segments, RD optimisation, filter strength in the encoder), a better VP8L entropy image (tiles are clustered by residual size only), metadata chunks written by the encoder, SIMD.
- Lossy partial decode when the cut is in an earlier partition of a multi-partition file.
- Corpus: odd `ANMF` combinations of lossy animation with alpha.

### JPEG-LS
- Encoder: mapping tables, extended (type 3) LSE segments, restart intervals counted in units other than rows if T.87 says so.
- Corpus (tool): near-lossless with several NEAR values, interleave modes, 2-16 bits, restart markers, LSE, HP1-3.

### OpenEXR
- DWAA/DWAB encoder, DWA blocks with deflate coded AC data (`acCompression` 1, decoded but untested because `oiiotool` only writes Huffman), more than one run-length channel per block (layout assumed per channel), a bit identical inverse DCT (ours differs by up to four half float steps in 0.2% of the samples), deep tiles are read for level 0 only and mip/rip levels above 0 are ignored (the sample-count table layout of deep tiles is guessed from the data size, check with `oiiotool` files). Corpus: deep files from `oiiotool`.

### MIFF, DDS
- MIFF: LZMA compression, CMYK corpus files from `magick` (the reader exists, only hand-built tests), BZip corpus files (`magick -compress BZip`, needs bzlib in ImageMagick).
- DDS: BC4, BC6H and BC7 files from an independent encoder.
- DDS encoders: BC7 modes other than 6 (partitions; the sawtooth test picture reaches only 24 dB), BC6H modes other than 10 (mode 10 interpolates half-float bit patterns, gradients across octaves are coarse).

### AVIF / HEIF
- HEVC inter prediction (P/B slices), `tmap` gain map encoder, `mini`, grid/overlay produced by `MP4Box` (tool), chroma-derived matrices 11 and 13, AVC/VVC payloads, an AV1 encoder, an HEVC encoder for HEIC.
- Corpus: gain maps (tool), phone files (strip metadata first), `avif/svtav1-420` (needs height >= 64, bench set only), `avif/libaom-gray` (ffmpeg fails on the gray master).

### Other
- RAW: a few DNG and vendor files, only with a clean licence.
- Float output for integer-only paths (AVIF/HEIF HDR); `Decode::run` still clamps float images to 16 bit.
- Animation: HEIF (HEVC) sequences; AVIF sequences are decoded eagerly (`Decode::frame_iter` is not lazy for them), 8-bit only, without the repeat count (`elst`).
- Metadata: MakerNote sub-IFDs and binary arrays of Canon and Nikon (Pentax, Ricoh, Samsung and Leica headers are parsed but their offset bases come from memory, check against camera files), Samsung `STMN` type; ICC colour management: CMYK and gray LUT profiles, `B2A` tables, other output spaces, rendering intents (RGB `A2B0`/`A2B1` lut8, lut16 and lutAtoB are read by `src/icc/lut.rs`, never compiled or compared with lcms).
- DICOM: near-lossless JPEG-LS and every other lossless transfer syntax in the matrix.
- Gain maps: compare `decode_gain_map`/`encode_ultra_hdr` with libultrahdr and Adobe files (tool), Apple HEIC aux gain maps, PQ/HLG base renditions, ICC colour spaces other than sRGB.
- Corpus infrastructure: a 12-16 MP and a 100 MP bench set (`make_corpus.py --bench-sizes`, sizes depend on memory limits), 64x48 files in the hostile runs.

## Performance
- Own JPEG XL decoder speed (`scripts/perf_own.sh`, 12.5 MP photo, 24 cores): 1.6x (lossless e3), 1.2x (lossless e7), 2.2x (VarDCT d1) and 2.4x (lossy modular) slower than jxl-oxide on 1 thread, 1.2x to 1.8x on 24 threads, and 2x to 11x slower than `djxl`. Hot spots: the weighted predictor and `decode_channel` (per-sample property lookup), EPF (40% of VarDCT), the serial piece placement in `GlobalModular::apply` and `GlobalModular::finish` inverse transforms.
- Own JPEG 2000 decoder speed: 2.1x (lossless, 1 thread), 2.0x (lossy 9/7, 1 thread) and 1.3x to 1.8x (24 threads, single tile) slower than `opj_decompress`; tiled files are on par with 24 threads. Hot spots: `t1::decode_block_half` and `mq::Decoder::decode`, serial packet parsing, per-resolution barriers.
- SSE4.1 middle level and NEON (aarch64) behind the existing dispatch; kernels in order: YUV to RGB, IDCT, upsampling, forward DCT, CDEF, Wiener, PNG filters, inflate copy loops.
- AVX-512 where it pays off (VNNI for CDEF/Wiener, large copies).
- Huffman and arithmetic decoding: multi-symbol lookup tables, bit-reader refill tricks (JPEG, JPEG-LS, WebP, PNG inflate).
- HEVC: CABAC renormalising several bits at a time, zero-coefficient shortcuts in the inverse transform, SIMD for intra prediction and deblocking, WPP and tile threading.
- AV1 (rav1d): frame and tile threading for stills, replace `parking_lot` and `atomig` with std types, prune unused C-API wrappers, more kernels (inverse transforms, intra prediction, MC).
- Multi-threading with `src/threading.rs` still missing in: J2K (tiles and code-blocks of the own decoder and the code-blocks of the own encoder are done), HEVC WPP and tiles (the in-loop filters of pictures from 4 megapixels are banded), JPEG (decoding of files without restart markers and of `Decode::partial` is serial; encoding is parallel only for `Encode::JpegRestart` without optimised tables, every other mode streams through one bit writer), the lossy WebP encoder (macroblock rows depend on each other; only the alpha plane and VP8L use threads); each takes its count from `Decode::threads` / `Image::encode_threaded`.
- Memory: decode into caller buffers, 8-bit pictures stored as `u16` in HEVC, avoid copies at the `Image` boundary, streaming decode for huge PNG/TIFF.

## Benchmarks and comparison tables (`bench/`, `FORMATS_MATRIX.md`)
- `yuvutils-rs` against our AVX2 colour path; resize comparison only covers 8-bit images at Lanczos3, Catmull-Rom, box and bilinear (16-bit and `pic-scale` with its threaded scaler are missing).
- Encoder matrix: JPEG (see `jpeg_suite`) is covered and `imgalifier-bench encoders` has imgalifier-only JPEG-LS, J2K and HTJ2K rows; lossy WebP, other crates' J2K (`openjp2`), HTJ2K (`htj2k`), JPEG-LS (`codecsls`) and the C references are missing, which also has no 16-bit or RGBA `jxl-encoder` input and no PSNR column for lossy encoders.
- More decoder columns: libheif and libavif via bindings (needs bindgen and clang), `zune-heic`, `avif-parse` + rav1d, `zune-image` crates, `zenjpeg`, `jxl-oxide` per feature, `exr`, `gif`, `bmp`/`tga`/`qoi` crates, `rawler`, `turbojpeg`, CharLS, OpenJPEG, libjxl (`c-reference` feature), OpenJPH (`ext/OpenJPH`).
- Lossless formats: require bit-exact and flag any `diffN`; lossy formats: PSNR or SSIMULACRA2 against the original, plus decode time per decoder.
- Full runs of the benchmark system (`just bench-slow`, `bench-fast`, `bench-ultrafast`, see `doc/benchmarks.md`) on an idle machine; `benchmark-results/*.csv` hold only the header until then; put the interesting numbers into `README.md`.
- Benchmark system gaps: `cjpegli` is not installed (rows are `tool_missing`); ffmpeg decodes our JPEG lossless RGB file differently from imgalifier and libjpeg-turbo 3 (PSNR 13, find out which side is right); `oiiotool` rows of png, sgi, psd and dds report PSNR 11.8 (output handling of the harness or oiiotool, unexplained); fits float32 differs from every tool (PSNR 6, normalisation unclear); no direct `htj2k` crate, `codecsls` or `dcmnorm-jpegls` encoder rows, no direct multi-thread `openjp2` row (it supports threads, the harness leaves them off), no `zenjpeg`, `charls`, libheif/libavif bindings, no RAW (`rawler`) and resize items (`bench-resize` still has its own table); no 16-bit, RGBA or palette encode sources; `oiiotool` writes 8-bit values that differ from every other decoder for several formats (the check shows a low PSNR; find out whether a colour setting is needed).

## Decoder differences found by `scripts/compare_tree.py` (libheif with HEVC from `scripts/build_heif_reference.sh`)
- AVIF grids whose `dimg` list mixes colour and alpha tiles (`color_grid_alpha_grid_tile_shared_in_dimg.avif`, `..._shared_tiles.avif`).
- AVIF `color_grid_alpha_item_shared_in_auxl.avif`: one alpha item shared by two grid tiles; libavif drops the alpha, we apply it.
- No reference decoder for HEIC with JPEG 2000 payload, brotli/zlib-compressed `unci`, or the cgohlke sequence files.

## Tests, fuzzing, CI
- `tests/corpus.rs`: pixel-exact check against the source for lossless formats (needs the master saved or regenerated deterministically).
- Fuzz targets: `metadata.rs` never run; more than an hour per target in CI.
- Miri (only `threading` and `deflate` unit tests run in CI) and sanitizer runs for the `unsafe` blocks outside `vendor/`, the SIMD kernels first (`just miri jpeg <filter>`).
- CI: a matrix refresh job that needs the encoders image; the fuzz smoke job runs 60 seconds per target on an empty corpus (seed it with `just fuzz-seeds`).

## Docs and housekeeping
- `THIRD_PARTY.md`: keep checking that every port made later (anything adapted from another project) is in the summary table and in "Origin of every format".
- `THIRD_PARTY.md`: add each new port and vendored crate with commit, licence text under `licenses/` and patches under `patches/<name>/`.
- Public module layout: decide whether `codecs::heif::container` and `codecs::heif::hevc` become `pub(crate)` before 1.0, and what `codecs::jpeg` should expose.
- `cargo clippy --all-targets --all-features -- -D warnings` fails with 69 findings (rustc 1.100: `chunks_exact` with a constant size, `is_multiple_of`, `trivially_copy_pass_by_ref`, string indexing in `gain_map.rs`, unsafe blocks without a safety comment in `jxl_dec/vardct/transform.rs`, ...); the CI `quality` job stays red until they are fixed.
- Lossy JPEG XL decoding: 3.5x `djxl` and 1.6x `jxl-oxide` on one thread (2048x1536 d1: 246 ms, `djxl` 69 ms). Left: EPF still copies and pads whole planes per pass, `OutputColour::apply` calls `powf` per sample, Gaborish clones each plane, whole-plane clones and allocations cost about 20 percent (page faults, memmove); libjxl fuses these into one tiled pass.
- WebP lossless decoding is 1.8x `image-webp` (45 vs 24 ms on a q100 file): no single hot spot in `vp8l::decode_image`, look at table building for many prefix groups and the per-pixel loop. Lossy WebP shares the VP8 code with image-webp; the extra time is the RGBA intermediate and page faults.
- JPEG: CMYK/YCCK files take the slow float path (198 ms against 14 ms for zune-jpeg on a 3 MP file).
- `Decode::strict` covers PNG, JPEG, GIF and WebP only; add the container checks for TIFF (trailing data, IFD chain), BMP (file size field), HEIF/AVIF, JPEG XL and the rest, and checksum failures inside entropy data (JPEG restart markers, WebP VP8 partitions).
- Lossless metadata editing on bytes: `strip_metadata` (remove EXIF, XMP, ICC without re-encoding) and changing single EXIF tags, so callers do not need a separate EXIF crate; `embed_metadata` only adds.
- `Image::resize` is not threaded and not alpha-aware (no premultiplied resizing), the 16-bit path still copies the samples to bytes first.
- Camera RAW: the embedded-picture path (`Decode::raw_preview`) and the orientation of RAW files are only tested against files without an embedded picture; add a sample with a preview.


## Metadata

- Orientation stored in PNG `Raw profile type exif` text chunks (ImageMagick) and Brotli-compressed JXL `brob` boxes is lost when EXIF is stripped, as those blocks are not decoded.
- Adding EXIF to a WebP without VP8X chunk, to a bare JXL codestream and to GIF is refused (`Error::Unsupported`); WebP needs a VP8X chunk built from the VP8/VP8L header, JXL needs the codestream wrapped in a container.
- Setting tags, XMP and IPTC in BigTIFF files is refused (`Error::Unsupported`); only listing and stripping work there. Stripping a TIFF zeroes the removed values instead of shrinking the file (apart from values at its end).
- HEIF and AVIF: the ICC profile (`colr`) is not removed; image sequences (`moov`) are refused; items stored in `idat` are zeroed instead of cut out.
- Metadata of RAW, DNG, PSD, JPEG 2000, OpenEXR and FITS files is not listed or edited (`Error::Unsupported`); XMP editing is a property editor, not a full RDF model (structures cannot be written).
- Removing the ICC profile works for JPEG, PNG, WebP, GIF and TIFF only: in JPEG XL it is part of the codestream, in HEIF and AVIF a `colr` property referenced by index.
