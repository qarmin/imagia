# TODO

Only work that is not done yet (rules in `CLAUDE.md`, decisions in `DECISIONS.md`, format status in `FORMATS.md`, decoder comparison in `FORMATS_MATRIX.md`, long plan in `ROADMAP.md`). Corpus files come from `scripts/make_corpus.py`; items marked "(tool)" need a program the container lacks (`MP4Box`, `libultrahdr`, CharLS CLI, `dng_validate`, `img2sixel`), build it in `tmp/tools/`.

## Verify (code exists, never built or never compared with a real reader)

- Everything now builds and its own tests pass; still to compare with a reference: JPEG-LS restart intervals (counted in rows) and HP1-3 against CharLS or `dcmtk` (`tests/jpegls_extras.rs` only checks our own round trip), `Encode::JxlCicp` against `djxl`/`jxlinfo`, the 9/7 path of `j2k_own` against lossy files beyond the corpus (4 files differ by one step).
- Layouts written from memory, compare with real files or another reader: `scr`, `koala`, `macpaint`, `tim`, `degas` (STE palette, packed layout), `gem`, `sixel` (`img2sixel`), `pix` (`magick x.pix`), MIFF PseudoClass, TIFF old-style LZW (libtiff-written file in `tests/data/tiff`), HDR XYZE, `src/exif.rs` against real photos, MakerNote parsing against camera files.
- Our writers read by another program: `Encode::JpegArithmeticConditioned` (libjpeg), `Encode::Dng` (`dng_validate`), `Encode::HeifJpeg`, 16-bit `Encode::HeifUncompressed`, `Encode::Jpeg12` (compare ffmpeg pixels), `Encode::JpegArithmeticRestart` (libjpeg), DPX 12-bit (`magick`), tiled EXR and B44/PXR24 with tiles (`oiiotool`), `Encode::JpegLsSeparate`/`JpegLsSample` (ffmpeg), BC6H mode 10 and BC7 mode 6 DDS writers (`texconv`), `embed_metadata` for TIFF/JXL/HEIF/AVIF, GIF/APNG/WebP encoder dispose modes (ffmpeg, `webpmux`).
- Readers checked only against hand-built files: TIFF planar JPEG (`tests/tiff_planar_jpeg.rs`), TIFF old-style JPEG (compression 6 with `JPEGInterchangeFormat`), TIFF ReferenceBlackWhite, TIFF planar YCbCr (libtiff), deep EXR flattening, `decode_gain_map`, `decode_thumbnails`, `decode_auxiliary_images`, `encode_ultra_hdr_with` gain map thumbnails, JXL float output.
- `resize_nearest`, `rotate`: the 90/180 degree equality with exact rotations relies on float rounding.
- `cargo package` (the zune git dev-dependencies are stripped, verify); CI workflow `.github/workflows/ci.yml` never ran (corpus files must be in the repository).

- `src/codecs/jxl_dec/vardct/hf_dequant.rs` (HF dequantisation with quant bias, chroma from luma per 64x64, per varblock inverse transform with LF input, 4 unit tests, never built): compare the group samples against jxl-oxide (`jxl-render` `dequant_hf_varblock_grouped`, `chroma_from_luma_hf_grouped`, `transform_with_lf_grouped`); the DC-only flat block test assumes `write_llf` for DCT8 passes the LF value through unscaled.
- `src/codecs/jxl_dec/vardct/lf_image.rs` (LF dequantisation, chroma from luma, adaptive smoothing, 4 unit tests, never built): compare the LF image against jxl-oxide (`jxl-render` `copy_lf_dequant`/`adaptive_lf_smoothing`) on a lossy file; the Y/X/B channel order of `LfCoeff` is assumed to be Y, X, B.

- Threading helper `src/threading.rs` (`map_parallel`, `for_each_chunk_mut`, `rows_per_band`, `split_budget`, `Batch`), `Image::encode_threaded`, `tests/threading.rs`; the TIFF chunk decoder and encoder, PNG filter bands, HEIF tiles and YUV conversion moved from the `threads` feature to it, `src/codecs/png/deflate.rs` (parallel deflate in independent blocks: inflate it with `miniz_oxide` and `zlib`/`pngcheck`, check the `miniz_oxide::deflate::core` calls and the sync-flush loop), `Encode::DdsBlock` rows through `map_parallel` (output must equal the 1-thread file), rav1d `set_n_threads` from `Decode::threads`, tiles of `j2k_own::decoder::decode` decoded in batches through `map_parallel` (compare with the serial output); benches lost their `cfg!(feature = "threads")` filters.
- `FloatImage::encode_threaded`: EXR blocks/tiles and BC6H block rows through `map_parallel` (`tests/threading_float.rs`, output must equal the 1-thread file; never built), EXR decoding: block offsets parsed first into `BlockJob`s, then unpacked in batches through `map_parallel`, scattering stays serial (compare with the old serial result and `oiiotool` files).
- `j2k_own::encoder::encode_band` code-blocks through `map_parallel` and the `code_block_threads_do_not_change_the_stream` unit test (the encoder itself is not wired to `Encode::Jpeg2000` yet).
- `j2k::encode_own` (own encoder behind the `Encode::Jpeg2000` parameters, code-block size 4..64, levels clamped like `encode`) and `own_encoder_streams_decode_with_openjp2` in `src/codecs/j2k.rs`: once it passes and the streams are also read by `opj_decompress`, switch `codecs::encode` to it (pass `threads`) and compare sizes with the openjp2 encoder.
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

- `tests` module of `src/codecs/jxl.rs` (`header_size` on hand-packed size headers: small, 13-bit with aspect ratio 2:1, 30-bit, truncated, `jxlc` container; never built).
- `tests/corpus_threads.rs` (every manifest file up to 4 MiB decoded with 1, 2 and 4 threads must be equal or fail for all; never built, check `tests/corpus/manifest.tsv` first column is a path relative to `tests/corpus`; a failure is a threading bug in that format).
- `batch_decode_keeps_failures_local_to_their_image` in `tests/threading_batch.rs` (damaged and truncated inputs yield `Err` at their own index only; assumes a half-cut PNG fails strict decode, drop that assert if `Decode` returns partial pictures by default; never built).
- `tests/frame_limits.rs` (`Limits::max_bytes` bounds the sum over frames of GIF, APNG, TIFF pages, DCX and `frame_iter`; assumes the encoders accept 16x16 frames of a few colours and that the APNG iterator errors before its last frame; never built).
- `src/codecs/jxl_dec/` (`bitreader.rs`, `container.rs`, `headers.rs`, `mod.rs::read_header`) written from memory of ISO 18181-1, never built: compare image headers with `jxlinfo` on corpus files (all of these were cross-checked by reading `jxl-image` 0.13 in the cargo registry, so the remaining risk is typos); the hand-packed bit tests in each file need checking too.
- `src/codecs/jxl_dec/{ans,prefix,entropy}.rs` (entropy decoder: alias-table ANS, Brotli-style prefix codes, hybrid integers, LZ77, context maps, `read_permutation`; written after reading `jxl-coding` 1.0.1 (MIT/Apache) in the cargo registry, never built, no test of the ANS and prefix parsers yet): check against streams written by `jxl_enc` and libjxl files, add THIRD_PARTY.md entry if code was adapted (the special distance table and the log count code are copied data).
- `src/codecs/jxl_dec/icc.rs` (ICC predictor stream `read_stream` and the expansion `decode`, ported from `jxl-color` 0.11 (MIT/Apache); `read_header` now returns a `Preamble` with the profile): check with a libjxl file that embeds an ICC profile (`cjxl` with `-x icc_pathname=`), unit tests only cover trivial profiles.
- `src/codecs/jxl_dec/frame.rs` (`FrameHeader::parse`, `Toc::parse`, group geometry; ported from `jxl-frame` 0.13 (MIT/Apache) semantics, never built): check against `jxlinfo -v` on corpus files (frame size, passes, blending, durations), TOC offsets against the frame sizes of a multi-group file.
- `src/codecs/jxl_dec/modular/{ma,predictor}.rs` (MA tree parse in BFS order, `specialize`, all 14 predictors, weighted predictor state machine copied in structure from `jxl-modular` 0.11, `decode_channel`; samples are `i32`, neighbours are read from the full channel buffer instead of row rings): decode channels written by `jxl_enc` (Gradient/MA) and libjxl `-e 3..9` modular files and compare with jxl-oxide, add a test with a hand-built tree stream.
- `src/codecs/jxl_dec/modular/transform.rs` (transform parsing, channel list updates, inverse RCT, palette with delta palette and implicit colours, squeeze with default steps; owned `Vec<Channel>` instead of grid views; ported from `jxl-modular` 0.11 (MIT/Apache), including the `DELTA_PALETTE` table): compare against libjxl files with `-m 1 --modular_palette_colors`, `--modular_colorspace`, `-R`/squeeze (`--modular_group_size`, lossy modular `-m 1 -d 1`).
- `src/codecs/jxl_dec/modular/image.rs` (modular header, `decode_stream`, `GlobalModular` with the global/LF/pass group split of channels, `decode_group` returning `Piece`s so groups can run through `map_parallel`, `pass_shifts`; structure follows `jxl-modular` 0.11 `prepare_groups`): check the group rectangles of shifted channels (squeezed images) against jxl-oxide output on `cjxl -m 1 -R 1` files.
- `src/codecs/jxl_dec/{frame_decode,still}.rs` and the tests in `jxl_dec/mod.rs` and `still.rs` (decode what `jxl_enc` writes through the own decoder and compare samples: RGB 20x13, gray 33x9, multi-group RGBA 300x270 on 3 threads): first end to end check of everything in `jxl_dec` so far, expect small bugs in the bit-level parsers; if the encoder's streams fail, decode them with jxl-oxide to tell encoder from decoder bugs.
- `src/codecs/jxl_dec/vardct/transform.rs` (`TransformType`, matrix based 1D/2D DCT and inverse, DCT2/4/4x8/Hornuss/AFV, LLF from LF samples with `SCALE_F`; the AFV basis and `SCALE_F` tables were copied from `jxl-render` 0.11): compare the output of every transform type on random coefficients against jxl-oxide, replace the O(n^3) matrix DCT with a fast recursive one if it shows in profiles.
- `src/codecs/jxl_dec/vardct/dequant.rs` (the 17 dequantisation matrix sets: defaults, all 7 coded encodings including raw modular matrices through `decode_stream`, reciprocal and transposed tables; ported from `jxl-vardct` 0.11 (MIT/Apache), default tables copied) and the new `TransformType::{dequant_index, dequant_matrix_size, order_id, need_transpose}` in `vardct/transform.rs`: compare matrices of every transform against jxl-oxide, check a `cjxl` file with custom `--dequant` data (encoding modes 1-7).
- `src/codecs/jxl_dec/vardct/{hf_metadata,lf,hf_pass,hf_coeff}.rs` (HF metadata with varblock layout and EPF sigma, LF global parameters `LfChannelDequantization`/`Quantizer`/`LfChannelCorrelation`/`HfBlockContext`, `LfCoeff` modular LF image, `HfPass` orders with natural order generation, `read_hf_coeff` for one pass group; ported from `jxl-vardct` 0.11 (MIT/Apache), only two unit tests of the natural order): decode a `cjxl -d 1` VarDCT file group by group and compare coefficients and block layout with jxl-oxide, check that the natural order tables equal libjxl for all 13 order classes.

## Formats

### JPEG
- Fast own paths for odd sampling and CMYK in `dec.rs` (`check_layout` refuses them, the slow float `wide` decoder handles them); arithmetic 8-bit streams with supported layouts already go through `wide::coefficients` into the fast IDCT, a native arithmetic entropy decoder in `dec.rs` would remove the slow coefficient pass.
- CMYK output without RGB conversion for 12-bit streams and in `decode` (only `decode_jpeg_cmyk` returns ink amounts, 8-bit only, not compiled).
- Encoder: non-default arithmetic conditioning for progressive scans and per-table values, CMYK/YCCK.
- DCT-domain operations (`transform_jpeg`, scaling) for 12-bit, CMYK, other sampling, recompression, and the EXIF thumbnail that jpegtran also transforms.
- Partial decode: a cut inside a progressive scan keeps nothing of that scan; multi-scan and other modes beyond a single sequential Huffman scan.
- Corpus: Adobe marker variants (inverted Photoshop CMYK, no Adobe marker), Adobe RGB.

### JPEG 2000
- Port replacing `openjp2` (decoder written in `src/codecs/j2k_own/`, never compiled; `tests/j2k_own_differential.rs` compares it with openjp2 on the corpus): the bypass and termination code-block styles in the encoder, POC/PPM/PPT, partial decoding of truncated codestreams, wiring `decode` to it, then switching `Encode::Jpeg2000` from openjp2 to `j2k::encode_own` (written, see Verify), then dropping `openjp2`. Corpus: JPX features.

### HTJ2K
- Port of OpenJPH (BSD-2-Clause) replacing `htj2k`, sharing the codestream parts with JPEG 2000.

### JPEG XL
- Encoder: lossy VarDCT, effort levels, float and extra-channel encoding, custom primaries and white points, an ICC profile written into the file (CICP primaries and transfer are written by `Encode::JxlCicp`, check it against `djxl`/`jxlinfo`).
- A decoder of our own (replaces `jxl-oxide`), in `src/codecs/jxl_dec/` (not wired; `jxl.rs` keeps jxl-oxide until it is complete). Done: modular frames without XYB/patches/splines/noise decode to `Image` through `jxl_dec::still::decode_still` (not wired). Missing: XYB encoded modular (dequantisation of the channels), patches, splines, noise, upsampling (2/4/8 with the weights of the image header), frame crop/blending/animation and reference frames, orientation, float and 17-32 bit samples, extra channel upsampling and non-alpha extra channels, premultiplied alpha, YCbCr modular frames, VarDCT (block transforms, dequant matrices, HF metadata, LF global parameters, LF coefficient stream, HF orders, HF coefficient decoding and the frame wide LF image (dequantisation, chroma from luma, adaptive smoothing in `vardct/lf_image.rs`) done, per group HF dequantisation, chroma from luma and inverse transforms in `vardct/hf_dequant.rs`, missing the frame level glue (LF global section parse, calling read_hf_coeff and hf_dequant per pass group and copying group samples into the frame); stream indices: LF coefficients 1+lf, modular LF 1+n_lf+lf, HF metadata 1+2*n_lf+lf, pass groups 1+3*n_lf+17+pass*n_groups+group), restoration filters, XYB to RGB and colour management, frame header and TOC, VarDCT (quant, DCT sizes, chroma from luma, adaptive smoothing), restoration filters (Gaborish, EPF), noise, patches, splines, upsampling, blending and animation, XYB to RGB, then group threading via `map_parallel` and the wiring in `jxl.rs`.
- `jxl-oxide` allocates up to 1 GiB while parsing damaged headers (bytes 10-17, found by `tests/corpus_alloc.rs`) before `Limits` applies: pre-validate the header, then stop skipping JXL in that test.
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
- DWAA/DWAB (decoder and encoder; `oiiotool` writes test files), deep tiles are read for level 0 only and mip/rip levels above 0 are ignored (the sample-count table layout of deep tiles is guessed from the data size, check with `oiiotool` files). Corpus: deep files from `oiiotool`.

### MIFF, DDS
- MIFF: LZMA compression, CMYK corpus files from `magick` (the reader exists, only hand-built tests), BZip corpus files (`magick -compress BZip`, needs bzlib in ImageMagick).
- DDS: BC4, BC6H and BC7 files from an independent encoder.
- DDS encoders: BC7 modes other than 6 (partitions; the sawtooth test picture reaches only 24 dB), BC6H modes other than 10 (mode 10 interpolates half-float bit patterns, gradients across octaves are coarse).

### AVIF / HEIF
- HEVC inter prediction (P/B slices), image sequences (`msf1`), `tmap` gain map encoder, `mini`, grid/overlay produced by `MP4Box` (tool), chroma-derived matrices 11 and 13, AVC/VVC payloads, an AV1 encoder, an HEVC encoder for HEIC.
- Corpus: gain maps (tool), phone files (strip metadata first), `avif/svtav1-420` (needs height >= 64, bench set only), `avif/libaom-gray` (ffmpeg fails on the gray master).

### Other
- RAW: a few DNG and vendor files, only with a clean licence.
- Float output for integer-only paths (AVIF/HEIF HDR); `Decode::run` still clamps float images to 16 bit.
- Animation: AVIF/HEIF sequences; `Decode::frame_iter` is not lazy for every format.
- Metadata: MakerNote sub-IFDs and binary arrays of Canon and Nikon (Pentax, Ricoh, Samsung and Leica headers are parsed but their offset bases come from memory, check against camera files), Samsung `STMN` type; ICC colour management: CMYK and gray LUT profiles, `B2A` tables, other output spaces, rendering intents (RGB `A2B0`/`A2B1` lut8, lut16 and lutAtoB are read by `src/icc/lut.rs`, never compiled or compared with lcms).
- DICOM: near-lossless JPEG-LS and every other lossless transfer syntax in the matrix.
- Gain maps: compare `decode_gain_map`/`encode_ultra_hdr` with libultrahdr and Adobe files (tool), Apple HEIC aux gain maps, PQ/HLG base renditions, ICC colour spaces other than sRGB.
- Corpus infrastructure: a 12-16 MP and a 100 MP bench set (`make_corpus.py --bench-sizes`, sizes depend on memory limits), 64x48 files in the hostile runs.

## Performance
- SSE4.1 middle level and NEON (aarch64) behind the existing dispatch; kernels in order: YUV to RGB, IDCT, upsampling, forward DCT, CDEF, Wiener, PNG filters, inflate copy loops.
- AVX-512 where it pays off (VNNI for CDEF/Wiener, large copies).
- Huffman and arithmetic decoding: multi-symbol lookup tables, bit-reader refill tricks (JPEG, JPEG-LS, WebP, PNG inflate).
- HEVC: CABAC renormalising several bits at a time, zero-coefficient shortcuts in the inverse transform, SIMD for intra prediction and deblocking, WPP and tile threading.
- AV1 (rav1d): frame and tile threading for stills, replace `parking_lot` and `atomig` with std types, prune unused C-API wrappers, more kernels (inverse transforms, intra prediction, MC).
- Multi-threading with `src/threading.rs` still missing in: J2K (tiles and code-blocks of the own decoder and the code-blocks of the own encoder are done), JXL decoding (`jxl-oxide` is external), HEVC WPP and tiles (the in-loop filters of pictures from 4 megapixels are banded), JPEG (decoding of files without restart markers and of `Decode::partial` is serial; encoding is parallel only for `Encode::JpegRestart` without optimised tables, every other mode streams through one bit writer), the lossy WebP encoder (macroblock rows depend on each other; only the alpha plane and VP8L use threads); each takes its count from `Decode::threads` / `Image::encode_threaded`.
- Memory: decode into caller buffers, 8-bit pictures stored as `u16` in HEVC, avoid copies at the `Image` boundary, streaming decode for huge PNG/TIFF.

## Benchmarks and comparison tables (`bench/`, `FORMATS_MATRIX.md`)
- `yuvutils-rs` against our AVX2 colour path; resize comparison only covers 8-bit images at Lanczos3, Catmull-Rom, box and bilinear (16-bit and `pic-scale` with its threaded scaler are missing).
- Encoder matrix: JPEG (see `jpeg_suite`) is covered and `imgalifier-bench encoders` has imgalifier-only JPEG-LS, J2K and HTJ2K rows; lossy WebP, other crates' J2K (`openjp2`), HTJ2K (`htj2k`), JPEG-LS (`codecsls`) and the C references are missing, which also has no 16-bit or RGBA `jxl-encoder` input and no PSNR column for lossy encoders.
- More decoder columns: libheif and libavif via bindings (needs bindgen and clang), `zune-heic`, `avif-parse` + rav1d, `zune-image` crates, `zenjpeg`, `jxl-oxide` per feature, `exr`, `gif`, `bmp`/`tga`/`qoi` crates, `rawler`, `turbojpeg`, CharLS, OpenJPEG, libjxl (`c-reference` feature), OpenJPH (`ext/OpenJPH`).
- Lossless formats: require bit-exact and flag any `diffN`; lossy formats: PSNR or SSIMULACRA2 against the original, plus decode time per decoder.
- Bench the `corpus-bench` set per format with `just bench-codecs`; summary tables in `results/` (gitignored), interesting numbers in `README.md`.

## Tests, fuzzing, CI
- `tests/corpus.rs`: pixel-exact check against the source for lossless formats (needs the master saved or regenerated deterministically).
- Fuzz targets: `metadata.rs` never run; more than an hour per target in CI.
- Miri (only `threading` and `deflate` unit tests run in CI) and sanitizer runs for the `unsafe` blocks outside `vendor/`, the SIMD kernels first (`just miri jpeg <filter>`).
- CI: a matrix refresh job that needs the encoders image; the fuzz smoke job runs 60 seconds per target on an empty corpus (seed it with `just fuzz-seeds`).

## Docs and housekeeping
- `LICENSE`: keep checking that every port made later (anything adapted from another project) is in the table and in `THIRD_PARTY.md`; regenerate section 5 from `Cargo.lock` when dependencies change.
- `THIRD_PARTY.md`: add each new port and vendored crate with commit, licence text under `licenses/` and patches under `patches/<name>/`.
- Public module layout: decide whether `codecs::heif::container` and `codecs::heif::hevc` become `pub(crate)` before 1.0, and what `codecs::jpeg` should expose.
