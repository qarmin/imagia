# Changelog

## Unreleased
- `Decode::partial(true)` also applies to lossy WebP (VP8): a truncated or broken macroblock stream keeps the macroblocks decoded so far and fills the rest with mid gray (`Vp8Decoder::decode_frame(r, partial)`, `read_macroblock`, `fill_gray_from` in src/codecs/webp_lossy/mod.rs; a cut inside an earlier partition of a multi-partition file still fails); test `partial_decode_keeps_the_macroblocks_before_a_truncated_lossy_stream` in tests/webp_lossless.rs. Not compiled yet.
- `Decode::partial(true)` also applies to lossless WebP (VP8L): a truncated or broken pixel stream keeps the pixels decoded so far and zeroes the rest (`decode_image` in src/codecs/vp8l.rs, `partial` argument of `vp8l::decode`; lossy VP8 and animations stay all-or-nothing); test `partial_decode_keeps_the_rows_before_a_truncated_lossless_stream` in tests/webp_lossless.rs. Not compiled yet.
- `Decode::partial(true)` also applies to GIF (first frame and `frame_iter`): a cut sub-block chain or a broken LZW stream keeps the pixels decoded so far and fills the rest with palette index 0 (`Reader::image_blocks`, `lzw_fill` in src/codecs/gif.rs); test `partial_decode_keeps_the_rows_before_a_truncated_lzw_stream` in tests/gif_local_palettes.rs. Not compiled yet.
- `Decode::partial(true)` also applies to JPEG: a single interleaved sequential Huffman scan that ends early or breaks keeps the MCUs decoded so far and fills the rest with mid gray (`Bits::overrun` detects consumed padding, `decode_mcu` and `gray_mcu` in src/codecs/jpeg/dec.rs; progressive, multi-scan and the zune fallback stay all-or-nothing); test `partial_decode_keeps_the_mcus_before_the_damage_and_grays_the_rest` in tests/jpeg_damaged_files.rs. Not compiled yet.
- `Decode::partial(true)` also applies to TIFF: strips and tiles that lie outside the file or fail to decompress stay zero instead of failing the decode (an error only when no chunk could be read); test `partial_decode_skips_damaged_strips_and_keeps_the_rest` in tests/tiff_damaged_files.rs. Not compiled yet.
- Added `Decode::partial(true)`: PNG files with truncated or corrupt image data decode to the rows that could be read (the rest is zeros) and chunk checksums are not verified, instead of an error (`DecodeOptions::partial` internally, other formats ignore it); test `partial_decode_returns_the_rows_of_a_truncated_or_corrupt_file` in tests/png_differential.rs. Not compiled yet.
- `metadata` reads `Metadata::cicp` from the JXL enum colour encoding (`jxl_cicp`, via `ColourEncoding::cicp`; none for ICC profiles and custom primaries or curves); test `cicp_of_jxl_enum_colour_encoding_is_srgb_or_absent` in tests/metadata.rs. Not compiled yet.
- `embed_metadata` writes `Metadata::cicp` into HEIF and AVIF as an `nclx` `colr` property (replacing an existing `nclx` association of the primary item, ICC kept); test `cicp_is_written_and_replaced_next_to_the_icc_profile` in tests/metadata_write_heif.rs. Not compiled yet.
- TIFF encoder: strips and tiles of images of 1 MiB or more are compressed in parallel with the `threads` feature (`map_parallel` in src/codecs/tiff/encode.rs, output order and bytes unchanged; covered by the existing many-strip and many-tile round-trip tests). Not compiled yet.
- Added `Decode::threads(n)` (0 = number of CPUs, 1 = calling thread) which bounds the worker threads of the TIFF strip and tile decoder (`DecodeOptions::threads` internally); test `thread_count_does_not_change_the_decoded_pixels` in tests/tiff_encoder.rs. Not compiled yet.
- Tests: `damaged_sixteen_bit_gray_and_rgba_tiffs_never_panic` in tests/tiff_damaged_files.rs truncates and damages encoder-written 16-bit gray and 8-bit RGBA TIFFs (4 compressions each); no panic allowed. Not compiled yet.
- Tests: `tiff_crate_reads_tiled_and_bigtiff_files` in tests/tiff_encoder.rs checks that the `tiff` crate decodes our tiled TIFF and BigTIFF (strips and tiles) output pixel for pixel in every compression. Not compiled yet.
- Tests: `large_sixteen_bit_interlaced_images_match_png_crate` in tests/png_differential.rs round-trips 16-bit Adam7 RGB and gray images through our decoder and the `png` crate. Not compiled yet.
- Tests: `idat_split_into_tiny_chunks_with_unknown_chunks_decodes_identically` in tests/png_differential.rs rewrites encoder-written PNGs (plain and Adam7) with IDAT split into 1, 2, 7 and 100 byte chunks plus unknown ancillary chunks before and after the image data, and compares our decoder with the `png` crate. Not compiled yet.
- Tests: `large_low_depth_gray_images_decode_identically` in tests/png_differential.rs round-trips 4000x2200 gray images stored at 1, 2 and 4 bits (large enough for the banded filter path) through our decoder and the `png` crate. Not compiled yet.
- Tests: `damaged_generated_interlaced_sixteen_bit_and_palette_pngs_never_panic` in tests/raster_damaged_files.rs truncates and damages encoder-written Adam7, 16-bit (plain and interlaced) and palette PNGs. Not compiled yet.
- Tests: `damaged_tiled_and_bigtiff_files_never_panic` in tests/tiff_damaged_files.rs truncates and damages encoder-written tiled TIFF, BigTIFF strips and BigTIFF tiles (4 compressions each); no panic allowed. Not compiled yet.
- Tests: `large_interlaced_images_match_png_crate` in tests/png_differential.rs round-trips three large Adam7 images (RGB, RGBA, gray) through our decoder and the `png` crate. Not compiled yet.
- Tests: `large_sixteen_bit_images_stay_exact_for_every_filter` in tests/png_differential.rs round-trips a 700x800 16-bit RGB image through the banded filter path for every `PngFilter` except None, checked by our decoder and the `png` crate. Not compiled yet.
- Tests: `damaged_generated_modern_files_never_panic` in tests/modern_damaged_files.rs truncates and damages encoder-written JPEG 2000, HTJ2K (plain and RPCL), JPEG XL and HEIF (uncompressed and JPEG item) files. Not compiled yet.
- WebP: the animation encoder disposes the previous frame to transparent (ANMF dispose bit) when that shrinks the next frame's rectangle (moving sprites on a transparent background); `plan_rects` in src/codecs/webp.rs, test `moving_sprite_uses_dispose_to_background_and_stays_exact` in tests/animation.rs. Not compiled yet.
- Tests: `damaged_generated_jpeg_variants_never_panic` in tests/jpeg_damaged_files.rs truncates and damages encoder-written baseline, optimized, progressive, arithmetic, restart, lossless and JPEG-LS files. Not compiled yet.
- Tests: `damaged_generated_pngs_of_every_filter_never_panic` in tests/raster_damaged_files.rs truncates and damages encoder-written PNGs of every `PngFilter`. Not compiled yet.
- Tests: `damaged_generated_bmp_gif_and_webp_files_never_panic` in tests/raster_damaged_files.rs truncates and damages encoder-written BMP (plain, RLE, palette), GIF (plain, quantized) and WebP (lossless, lossy) files. Not compiled yet.
- Tests: `damaged_animations_never_panic_in_the_lazy_iterator` in tests/animation.rs truncates and damages the committed GIF, APNG and WebP animations and drains `Decode::frame_iter` (up to 64 frames) without `Error::Panic`. Not compiled yet.
- Tests: `damaged_many_strip_files_never_panic_in_the_parallel_batches` in tests/tiff_damaged_files.rs truncates and damages encoder-written multi-strip TIFFs (4 compressions) so the threaded strip batches never surface `Error::Panic`. Not compiled yet.
- PNG: test that a 1100x1000 RGBA image takes the banded filter path for every `PngFilter` and decodes identically with our decoder and the `png` crate.
- Tests: `banded_filtering_matches_a_single_band` in src/codecs/png/mod.rs compares the threaded PNG row filtering (1.1 MB image, adaptive and fixed filters) with a single band. Not compiled yet.
- Tests: `tests/gif_local_palettes.rs` decodes hand-built GIFs with local palettes of 2 to 256 entries (single image and `frames()`) and an index past the palette end. Not compiled yet.
- Tests: `many_strip_files_round_trip_through_the_parallel_batches` in tests/tiff_encoder.rs round-trips 40-60 strip files in every compression (8/16-bit, gray/RGB/RGBA) so the threaded strip batches are exercised.
- Tests: `many_tile_files_round_trip_through_the_parallel_batches` in tests/tiff_encoder.rs round-trips tiled files with hundreds of tiles in every compression so the threaded tile batches are exercised. Not compiled yet.
- TIFF: with the `threads` feature the decoder decompresses strips and tiles in batches of up to `available_parallelism` chunks on scoped threads and places them in file order (`chunk_job`/`place_chunk`/`read_chunks` in src/codecs/tiff/mod.rs); output and errors are unchanged. Not compiled yet.
- PNG: with the `threads` feature the encoder filters rows in parallel bands (images of 1 MiB of samples and more, band count from `available_parallelism`); rows depend only on the source, so the output is byte-identical to the serial path. Not compiled yet.
- Fuzzing: new `frames` target (`fuzz/fuzz_targets/frames.rs`) drives `Decode::frame_iter` (GIF, APNG, WebP, JXL lazy iterators) for up to 64 frames; `just fuzz-seeds` seeds it from `tests/animation` and `tests/data/webp_anim`. Never run, not compiled.
- WebP: `Decode::frame_iter` is lazy; `webp::Frames` (src/codecs/webp.rs) composes one frame per `next()` (a still WebP gives one frame, a broken later frame ends the iteration quietly); `frames()` and the still-image first-frame decode share its `next_frame`. Not compiled yet, tests `frame_iterator_*` in `tests/animation.rs` (webp_encoder).
- APNG: `Decode::frame_iter` is lazy; `png::Frames` composes one frame per `next()` (a plain PNG gives one frame, a broken later frame ends the iteration quietly); `frames()` collects it and keeps the total-bytes limit. Not compiled yet, tests `frame_iterator_*` in `tests/animation.rs` (apng_encoder).
- GIF: `Decode::frame_iter` is lazy; `gif::Frames` composes one frame per `next()` (same output and same quiet stop at a broken later frame as `frames()`, which now collects it and keeps the total-bytes limit). Not compiled yet, tests `frame_iterator_*` in `tests/animation.rs` (gif_encoder).
- PNG: scanline filters rewritten as equal-length slice loops with the first `bpp` bytes split off (no per-byte branch), so forward filters and inverse Up/Average/Paeth heads auto-vectorise; new test compares every filter against the plain definition for short rows. Not compiled yet, no benchmark run.
- Tests: `tests/tiff_damaged_files.rs` truncates and damages single bytes of every file in `tests/data/tiff`; no panic allowed. Not compiled yet.
- Tests: `tests/raster_damaged_files.rs` truncates and damages single bytes of every committed PNG, GIF, WebP and BMP file (corpus, animations, metadata); no panic allowed. Not compiled yet.
- Tests: `tests/jpeg_damaged_files.rs` truncates and damages single bytes of every committed JPEG, lossless JPEG and JPEG-LS corpus file; no panic allowed. Not compiled yet.
- Tests: `tests/modern_damaged_files.rs` does the same for the AVIF, HEIF, JPEG 2000, HTJ2K and JPEG XL corpus files (~150 truncations and damages per file); no panic allowed. Not compiled yet.
- APNG encoder: a frame is disposed to the previous canvas (`APNG_DISPOSE_OP_PREVIOUS`) when the frame after it then needs a smaller rectangle (a sprite blinking over a background, opaque or not); used only when the frame before was left in place. Not compiled yet, test `blinking_sprites_over_a_background_use_dispose_to_previous_and_stay_exact` in `tests/animation.rs`.
- TIFF: planar (PlanarConfiguration 2) subsampled YCbCr without JPEG is read; the Cb and Cr planes are stored at reduced size and expanded in `read_chunks`. Not compiled yet, tests in `tests/tiff_planar_ycbcr.rs` (hand-built files).

- TIFF: ReferenceBlackWhite (tag 532) is applied to CMYK images before the ink conversion, like gray and RGB. Not compiled yet, tests in `tests/tiff_reference_black_white.rs` (hand-built gray and CMYK files).
- GIF encoder: animations with transparent pixels no longer write every frame as a full canvas; frames are delta rectangles with disposal 1, and only a frame followed by one that hides visible pixels covers the whole canvas with disposal 2 (a sprite that only grows now costs a few bytes per frame). Not compiled yet, tests `sprite_on_transparent_background_is_exact` and `growing_sprite_needs_no_full_canvas_frames` in `tests/animation.rs`.
- APNG encoder: with an alpha channel a frame is disposed to the background (`APNG_DISPOSE_OP_BACKGROUND`) when the next frame then needs a smaller rectangle (a sprite moving over a transparent canvas); the planning moved into `plan_frame`. Not compiled yet, test `moving_sprite_uses_dispose_to_background_and_stays_exact` in `tests/animation.rs`.
- New codec `msx` (MSX Screen 2 `.sc2` BSAVE dump, exactly 14343 bytes with header FE 00 00 FF 37 00 00): decodes to 256x192 RGB in the TMS9918 palette and `Encode::Msx` writes images whose pixel rows per 8x8 cell use at most two palette colours. Not compiled yet, tests in `tests/simple_formats.rs`.
- New codec `doodle` (Commodore 64 Doodle hires `.dd`/`.jj`, exactly 9218 bytes with load address 0x5C00): decodes to 320x200 RGB in the Pepto palette and `Encode::Doodle` writes images whose 8x8 cells use at most two palette colours. Not compiled yet, tests in `tests/simple_formats.rs`.
- New codec `artstudio` (Commodore 64 Art Studio hires `.art`/`.aas`, 9009 or 9002 bytes with load address 0x2000): decodes to 320x200 RGB in the Pepto palette and `Encode::ArtStudio` writes images whose 8x8 cells use at most two palette colours. Not compiled yet, tests in `tests/simple_formats.rs`.
- New codec `biorad` (Bio-Rad confocal PIC, 76-byte header with file id 12345 at offset 54): decodes the first image of an 8 or 16-bit gray stack and `Encode::Biorad` writes a single image. Not compiled yet, tests in `tests/simple_formats.rs` (round trips, hand-built stack). The `pic` extension still maps to Softimage.
- `nrrd` decodes `encoding: gzip` (own gzip header parser, inflate from `miniz_oxide`, so the feature now depends on it) and `encoding: ascii`. Not compiled yet, test `nrrd_reads_gzip_and_ascii` in `tests/simple_formats.rs`.
- New codec `nrrd` (NRRD, magic `NRRD000` and a digit): decodes attached-header raw files of 8 and 16 bit samples, 2D gray and 3D with 1 to 4 channels on the first axis, both byte orders; `Encode::Nrrd` writes them. Not compiled yet, tests in `tests/simple_formats.rs` (round trips, hand-built files).
- New codec `fli` (Autodesk Animator FLI/FLC, magic `0xAF11`/`0xAF12` at offset 4): decodes the first frame (COLOR_256, COLOR_64, BLACK, BYTE_RUN, COPY chunks) to RGB and `Encode::Fli` writes one FLC frame from an image with at most 256 colours. Not compiled yet, tests in `tests/simple_formats.rs` (round trips, hand-built files).
- New codec `pkm` (ETC1 texture in a PKM container, `PKM 10` and `PKM 20` with texture type 0): decodes individual and differential blocks with both flips and `Encode::Pkm` writes lossy individual-mode blocks from 8-bit RGB. Not compiled yet, tests in `tests/simple_formats.rs` (hand-built blocks, flat-image round trip).
- New codec `gimpbrush` (GIMP brush `.gbr` version 2, `GIMP` magic at offset 20): decodes 8-bit gray and RGBA brushes and `Encode::GimpBrush` writes them. Not compiled yet, tests in `tests/simple_formats.rs`.
- New codec `gimppat` (GIMP pattern `.pat` version 1, `GPAT` magic at offset 20): decodes 8-bit gray, gray-alpha, RGB and RGBA patterns and `Encode::GimpPat` writes them. Not compiled yet, tests in `tests/simple_formats.rs` (round trips, hand-built file with a long name).
- `vtf` decodes DXT1, DXT1 with one-bit alpha, DXT3 and DXT5 textures through the block decoders of `dds` (the `vtf` feature now enables `dds`). Not compiled yet; test `vtf_decodes_dxt_formats`.
- New codec `vtf` (Valve Texture Format 7.0 to 7.5, magic `VTF\0`): decodes the first frame of the largest mip level of uncompressed gray, gray-alpha, RGB, RGBA and 565 textures (thumbnail and smaller mips skipped, 7.3+ resource table read) and `Encode::Vtf` writes version 7.2 with one mip level. Not compiled yet; layout from memory of VTFLib, tests in `tests/simple_formats.rs` (round trips, a hand-built 7.1 file with thumbnail and two mips).
- New codec `neochrome` (Atari ST NEOchrome `.neo`, exactly 32128 bytes, detected by the zero flag word, resolution word, palette and printable name): decodes all three resolutions with ST and STE palettes and `Encode::Neochrome` writes 320x200, 640x200 and 640x400 images. Not compiled yet, tests in `tests/simple_formats.rs`.
- New codec `ktx` (Khronos KTX 1.1, 12-byte magic): decodes the first mip level of uncompressed unsigned byte and short gray, gray-alpha, RGB and RGBA 2D textures in either byte order and `Encode::Ktx` writes 8 and 16-bit images. Not compiled yet; layout from memory of the KTX 1.1 spec, tests in `tests/simple_formats.rs` (round trips, a hand-built big-endian file with row padding).
- New codec `msp` (Microsoft Paint MSP, magic `DanM` or `LinS`): decodes version 1 (raw rows) and version 2 (run-length coded rows) 1-bit images and `Encode::Msp` writes version 2. Not compiled yet; layout from memory of ImageMagick's reader, tests in `tests/simple_formats.rs` (round trips, hand-built files of both versions).
- New codec `rla` (Wavefront RLA, no magic number, detected by the 740-byte header and the offset table): 8-bit gray/RGB with optional matte decode and `Encode::Rla`. Not compiled yet; layout from memory of ImageMagick's reader, tests in `tests/simple_formats.rs` (round trips, hand-built file with bottom-first scanlines).
- New codec `softimage` (Softimage PIC, magic `53 80 F6 34` + `PICT`): decode of 8-bit RGB/RGBA with uncompressed, pure RLE and mixed RLE packets, and `Encode::Softimage` (mixed RLE). Not compiled yet; layout from memory of the stb_image reader, tests in `tests/simple_formats.rs` (round trips, a hand-built file with two packets).
- New codec `xcursor` (X11 cursors, magic `Xcur`): decodes the first image chunk to RGBA (alpha un-premultiplied) and `Encode::Xcursor` writes one image. Not compiled yet; layout from memory of `libXcursor`, tests in `tests/simple_formats.rs` (round trip, hand-built file).
- Xcursor animations: `Decode::frames` returns every image chunk with its delay and `encode_frames` with `Encode::Xcursor` writes one chunk per frame (any sizes). Not compiled yet.
- New codec `cut` (Dr. Halo CUT, no magic number, detected by decoding every row): 8-bit index decode as gray and `Encode::Cut`. Not compiled yet; layout from memory of ImageMagick's reader, tests in `tests/simple_formats.rs` (round trip, hand-built file).
- New codec `utahrle` (Utah Raster Toolkit RLE, magic `52 CC`): decode of 8-bit gray, RGB, alpha, colour maps, background and comments, and `Encode::UtahRle`. Not compiled yet; the opcode layout is taken from memory of the Utah Raster Toolkit and ImageMagick's reader, tests in `tests/simple_formats.rs` (round trips, a hand-built file, an optional `magick` comparison).
- Housekeeping: `.github/workflows/ci.yml`, `scripts/README.md`, a `metadata` fuzz target and README examples for the new API; none of it has been run.
- DDS: `EncodeFloat::DdsBc6h` writes BC6H (unsigned, mode 10 blocks, DX10 header) from linear float pictures. Not compiled yet; the layout is taken from the decoder's own tables.
- JPEG: `Encode::JpegArithmeticRestart { quality, subsampling, interval, progressive }` writes arithmetic-coded files (sequential or progressive) with restart markers. Not compiled yet; the own decoder reads them in `tests/jpeg_restart.rs`, no libjpeg comparison.
- `embed_metadata` writes EXIF and XMP into HEIF and AVIF files (`src/codecs/heif/embed.rs`: new `mdat`, rebuilt `iloc`, `infe` and `cdsc` items, ICC as a `colr` property; refuses `moov`/`mini` files). The XMP detection of the HEIF metadata reader never matched `<x:xmpmeta ` because of a window length that was one too long; fixed. Not compiled yet.
- `Decode::to_srgb(true)` converts the pixels with the embedded ICC profile when this crate can apply it. Not compiled yet.
- `Decode::frame_iter` returns a `FrameIter`; JPEG XL animations are rendered frame by frame, other formats decode everything first. Not compiled yet.
- JPEG XL: `Limits` are checked from the size header before jxl-oxide reads the file. Not compiled yet.
- `metadata` returns the embedded ICC profile of JPEG XL files (through jxl-oxide). Not compiled yet.
- `embed_metadata` writes `Metadata::cicp` into PNG (`cICP`). Not compiled yet.
- JPEG: the lossless transforms and `crop_jpeg` write the new size into the EXIF PixelXDimension and PixelYDimension tags. Not compiled yet.
- JPEG: `transform_jpeg_trimmed` drops partial edge MCUs so mirrors and rotations work on any size (`jpegtran -trim`). Not compiled yet.
- TIFF: old-style JPEG (compression 6) is decoded when `JPEGInterchangeFormat` points at one complete JPEG stream. Not compiled yet.
- JPEG: `crop_jpeg` crops in the DCT domain on MCU boundaries. Not compiled yet.
- JPEG: `transform_jpeg` and `auto_orient_jpeg` accept arithmetic-coded 8-bit gray and three-component input (the output is baseline Huffman). Not compiled yet.
- `Metadata::cicp` carries the colour code points of PNG `cICP` and HEIF/AVIF `nclx`. Not compiled yet.
- `to_srgb(image, icc)` converts pixels with a matrix/TRC or gray ICC profile to sRGB (own code in `src/icc.rs`, no new dependency). Not compiled yet.
- HEIF/AVIF: ICtCp with the PQ or HLG transfer is converted to encoded BT.2020 RGB; the 16-bit conversion handles YCgCo (matrix 8 and 16), which came out gray before. Not compiled yet.
- JPEG: the `wide` fallback decoder scales with a reduced `n` x `n` IDCT (1/2, 1/4, 1/8, libjpeg's output size) instead of box averaging; the pixels differ from before for arithmetic, 12-bit and CMYK files. Not compiled yet.
- `encode_ultra_hdr_with` writes the gain map at 1/N of the base size. Not compiled yet.
- WebP lossless: the encoder writes an entropy image (meta prefix codes for 8 tile clusters ordered by residual size) when it makes the file smaller. Not compiled yet.
- HEIF/AVIF: `iovl` overlays are composed at 16 bits (`decode_primary_16`). Not compiled yet.
- HEIF/AVIF: premultiplied alpha (`prem`) is undone in the 16-bit output path too. Not compiled yet.
- TIFF: subsampled YCbCr with 16-bit samples (uncompressed family) is decoded. Not compiled yet.
- `MakerNote::parse` and `Metadata::maker_note` decode MakerNotes (Nikon type 3, Olympus, Sony, Panasonic, Fujifilm, plain IFDs such as Canon). Not compiled yet.
- `Metadata` has `software` and `created` filled from the TGA extension area (software id with version, date stamp). Not compiled yet.
- JPEG XL: `encode_frames` writes lossless animations (animation header with a millisecond timebase, one frame per image, durations and loop count; frames share size, depth and colour type of the first). Not compiled yet.
- JPEG XL: `decode_float` returns the samples as jxl-oxide renders them in f32 (HDR values outside 0 to 1 survive). Not compiled yet.
- JPEG XL: `Decode::frames` returns every keyframe of animated files (durations from the animation ticks) and `animation_loops` reports their loop count. Not compiled yet.
- HEIC and AVIF: `decode_thumbnails` and `decode_auxiliary_images` (non-alpha `auxl` items with their `auxC` URN) return the extra pictures of a file. Not compiled yet.
- `encode_ultra_hdr(&FloatImage, quality)` writes an Ultra HDR JPEG (sRGB base clipped to SDR, per-channel gain map, `hdrgm` XMP, MPF index). Not compiled yet; the round trip test in `src/gain_map.rs` is the only check, no libultrahdr comparison.
- Gain maps in HEIC and AVIF: `decode_gain_map` decodes the base and gain map items of a `tmap` derived image and parses its ISO 21496-1 metadata (`GainMapMetadata::from_iso21496`); the same function reads Ultra HDR JPEGs. Not compiled yet.
- Gain maps: `GainMapMetadata` (parsed from `hdrgm` XMP), `GainMapImage::to_hdr(weight)` applies the map to the SDR base (linear float, 1.0 = SDR white), `decode_gain_map_jpeg` reads Ultra HDR JPEGs (MPF index or next SOI). Not compiled yet and unchecked against libultrahdr output.
- OpenEXR: deep scanline files and deep parts of multipart files are decoded and flattened by compositing the samples of each pixel front to back (`src/codecs/exr/deep.rs`, compression none, RLE, ZIPS, ZIP). Not compiled yet and no deep corpus file exists to compare with.
- `embed_metadata` writes EXIF and XMP into JPEG XL files (container boxes, a bare codestream is wrapped first). Not compiled yet.
- JPEG: `Encode::JpegProgressiveRestart { quality, subsampling, interval }` writes progressive Huffman files with restart markers (DC scans per MCU, AC scans per block). Not compiled yet, and the parallel djpeg check lives in `tests/jpeg_restart.rs`.
- TIFF: ReferenceBlackWhite (tag 532) is applied to gray and RGB images (not only YCbCr). Not compiled yet.
- MIFF: `compression=BZip` files are decoded with the new own bzip2 decompressor (`src/codecs/bzip2.rs`, block CRCs checked). Not compiled yet, and the piece framing of ImageMagick's BZip writer is assumed to equal Zip's (a raw stream is accepted as a fallback).
- DDS: `BlockFormat::Bc7` writes BC7 (DX10 header) in mode 6, the single-subset RGBA mode. Not compiled or checked against another reader yet.
- Metadata: the `#` comments of PNM headers (including PAM) are returned in `Metadata::comments`.
- JPEG XL: the lossless encoder is an own port of zune-jpegxl (`src/codecs/jxl_enc/`), `zune-jpegxl` and `zune-core` are no longer dependencies (zune-core only for tests).
- JPEG: `zune-jpeg` is no longer a dependency of the `jpeg` feature (dev-dependency for comparison tests only). The `wide` decoder handles 4-component CMYK and YCCK (converted to RGB), scaled output of fallback streams is box averaged, and HEIF JPEG items are decoded through it.
- OpenEXR: multipart files (version bit 0x1000) are decoded; the first non-deep part is read.
- HEIF: items of type `j2k1` (JPEG 2000 payload) are decoded with the `jpeg2000` feature, with the nclx matrix choosing between RGB and YCbCr planes.
- Corpus: `tests/corpus_broken/` holds committed truncated and damaged copies of 39 formats, checked for no panics by `tests/corpus_hostile.rs`; `make_corpus.py --bench-sizes WxH,...` (`just corpus-bench-sizes`) makes larger benchmark files in `tmp/bench_corpus`.
- New codec `tim` (Sony PlayStation TIM textures, decode and `Encode::Tim`) in the `simple` group.
- MIFF: PseudoClass images (colour map plus indices, optional matte, optional RLE) are decoded. Not compiled yet; the layout is from memory of ImageMagick's coder (check against `magick -type Palette`).
- Image operations `resize_nearest`, `rotate` (any angle, bilinear), `composite_over`, `levels` and `saturate` (`src/ops/compose.rs`, `src/ops/adjust.rs`).
- ICNS: legacy RLE icons (`is32`, `il32`, `ih32`, `it32`) are decoded, with the 8-bit mask as alpha, when the file holds no PNG icon.
- `Exif::to_bytes` writes entries back as a little-endian TIFF structure for `embed_metadata`. `Exif::parse` (and `Metadata::parsed_exif`) returns typed EXIF entries of IFD0, the thumbnail, Exif, GPS and interoperability directories, with helpers for make, model, capture time, exposure, ISO, focal length and GPS position (`src/exif.rs`).
- XPM: the plain-text XPM2 variant is decoded and detected.
- TGA: `Encode::TgaPalette { rle }` (colour-mapped, types 1 and 9); PCX: `Encode::PcxPalette` (VGA palette); both for gray and RGB images with at most 256 colours. The shared palette extraction is `src/codecs/palette.rs`, also used by BMP and GEM.
- BMP: `Encode::BmpPalette` writes 1, 4 or 8-bit files with a colour table for gray and RGB images with at most 256 colours.
- XPM: about 100 more X11 colour names (`SteelBlue`, `DarkSlateGray`, ...).
- New codecs `scr` (ZX Spectrum screens), `koala` (C64 Koala multicolour bitmaps) and `macpaint`, each with a decoder and an encoder (`Encode::Scr`, `Encode::Koala`, `Encode::MacPaint`), in the `simple` group.
- Image operations `convolve`, `box_blur`, `gaussian_blur`, `sharpen`, `equalize`, `trim`, `extract_channel`, `threshold`, `dither_bilevel`, `median_filter` and `sobel` (`src/ops/filter.rs`).
- New codec `gem` (GEM raster with XIMG palettes, decode and `Encode::Gem`) in the `simple` group.
- New codec `degas` (Atari ST Degas and Degas Elite, decode and `Encode::Degas` / `Encode::DegasPacked`) in the `simple` group.
- New codec `sixel` (DEC Sixel, decode and `Encode::Sixel`) in the `simple` group.
- PCX: the encoder also writes 1-bit gray (one 1-bit plane, black and white header palette) and RGBA (four planes).
- ICO: `Encode::Cur { x, y }` writes a Windows cursor with a hotspot.
- `embed_metadata` also writes ICC and XMP into classic TIFF files (EXIF is refused there).
- JPEG-LS: `Encode::JpegLsSample { near }` writes sample-interleaved scans (three components, interleave mode 2).
- JPEG-LS: `Encode::JpegLsSeparate { near }` writes one scan per component (interleave none).; no byte-for-byte check against codecsls yet (the LSE segment placement may differ).
- XBM: the X10 variant (`short` words) is decoded.
- `Decode::run_with_metadata` returns the image and its `Metadata`.
- ICO: `encode_frames(.., Encode::Ico | Encode::IcoPng, ..)` writes one directory entry per frame; `Encode::IcoPng` no longer needs the `png` feature at compile time (it errors at run time without it).
- MIFF: `compression=RLE` is decoded and `Encode::MiffRle` writes it.; the packet layout is from memory of ImageMagick's coder, check against `magick -compress RLE`.
- `Format::extensions`, `Format::from_extension` and `Format::mime_type`.
- DPX: the encoder writes 12-bit images (packing method A).
- Radiance HDR: `32-bit_rle_xyze` files are decoded (Radiance primaries; `tests/hdr_xyze.rs`).
- Image operations (`src/ops/adjust.rs`, `tests/ops_adjust.rs`): `invert`, `gamma`, `brightness_contrast`, `flatten`, `premultiply_alpha`, `unpremultiply_alpha`, `pad`, `histogram`, `resize_bilinear`, `convert_bits`.
- TIFF: old-style (LSB-first) LZW streams are decoded; unit test `old_style_streams_are_decoded`.
- WebP lossless encoder: cross-colour transform per 32x32 tile (multipliers picked per tile, kept only when the stream gets smaller).
- PGX: signed samples are decoded (shifted by 2^(bits-1)).
- OpenEXR: `EncodeFloat::ExrTiled { half, compression, tile }` writes tiled files (one level).
- New codec `ilbm` (IFF ILBM and PBM): decode and `Encode::Ilbm`.
- `animation_loops(bytes)` reads the repeat count of GIF, APNG and animated WebP files.
- `metadata`: PSD image resources (ICC, EXIF, XMP) and JP2 boxes (ICC from `colr`, XMP `uuid`).; JP2 has no test yet.
- FITS: BITPIX 32 and 64 integers decode to 16 bits (`tests/fits_wide.rs`).
- DDS: `BlockFormat::Bc2` (DXT3) in `Encode::DdsBlock`.
- PNG encoder: 8-bit gray images whose levels are all multiples of 255, 85 or 17 are stored at 1, 2 or 4 bits (same pixels after decoding).
- TIFF encoder: 1, 2 and 4-bit gray images (packed, no predictor, strips only; `low_depth_gray_round_trips_in_every_compression`).
- TIFF: uncompressed YCbCr (photometric 6) is converted to RGB (before it was returned as if it were RGB); subsampled YCbCr without JPEG is refused instead of decoded wrongly (`tests/tiff_ycbcr.rs`).
- `Image::encode_with_metadata` and `embed_metadata(bytes, &Metadata)` write EXIF, ICC and XMP into finished JPEG, PNG and WebP files (`tests/metadata_write.rs`).
- PNM: `Encode::PnmAscii` (P1, P2, P3).
- GIF: `Encode::GifQuantized { dither }` writes images with more than 256 colours (median cut, optional Floyd-Steinberg).
- PNG encoder: 8-bit gray with only 2, 4 or 16 evenly spaced levels is stored at 1, 2 or 4 bits (the decoder scales it back, `gray_with_few_levels_is_stored_at_a_low_depth_and_decodes_identically`).
- PNG: `Encode::PngWith { level, filter }` (deflate level 0-10, fixed row filter or adaptive; `PngFilter`).
- ICO: `Encode::IcoPng` (PNG payload, needs `png`).
- TGA: `Encode::TgaRle` (types 10 and 11, packets never cross rows). Sun raster: `Encode::SunRle` (byte-encoded, type 2). BMP: `Encode::BmpRle` (8-bit gray, BI_RLE8).
- New codec `pix` (Alias/Wavefront PIX): decode and `Encode::Pix`, detection by the run lengths.
- OpenEXR: `ExrCompression::B44A` (flat 4x4 blocks in 3 bytes; B44 now always writes 14-byte blocks as OpenEXR does).
- JPEG: `Encode::JpegOptimized { quality, subsampling }` writes per-image optimal Huffman tables (two passes; byte-identical to `cjpeg -optimize -dct int`). The table builder is shared with the lossless JPEG codec (`src/codecs/jpeg_huffman.rs`).

- DDS: `Encode::DdsMips` (uncompressed with a full box-filtered mip chain). Fixed: the uncompressed DDS encoder wrote a 132-byte header (one dword too many), so its files decoded shifted by one dword; `dds_mip_chain_is_written_and_readable` now checks the round trip.
- WebP: `encode_frames(.., Encode::WebpLossy { quality }, ..)` writes animated lossy WebP (delta rectangles, ALPH when needed; libwebp `anim_dump` and `webpmux` read it). Fixed: lossy ANMF frames without an ALPH chunk decoded with alpha 0 inside files that have the alpha flag.
- Fix: a lossy WebP whose VP8 header says width or height 0 panicked in the YUV conversion; it is an error now (found by the new `zero_and_extreme_header_fields_never_panic` test in `tests/corpus_hostile.rs`, which writes zero and extreme values into every header position of the 61x37 corpus files).
- Animated WebP encoder (lossless): a frame is stored with blending and its unchanged pixels transparent when that is smaller and no changed pixel is translucent (libwebp's coalesced frames equal ours).
- TIFF: gray and RGB images with more extra samples than one alpha channel decode (the extras are dropped; the first one is kept as alpha when `ExtraSamples` says associated or unassociated alpha). Corpus files for 12-bit packed gray and RGB, two extra samples and unassociated alpha (12-bit values equal ImageMagick's after scaling).
- Corpus: JPEG CMYK (Adobe transform 0, Pillow), YCCK (transform 2, ImageMagick) and 8-bit extended sequential files with 16-bit quantisation tables (cjpeg); the decoder output equals ImageMagick's, YCCK within rounding (PSNR 52 dB).
- Corpus: WebP animations from `webpmux` with sub-rectangle frames at offsets and blend/dispose combinations (our frames equal Pillow's/libwebp's within 2 levels of rounding), GIFs with 3, 5, 7 and 17 colours.
- MIFF: `compression=Zip` is read (DirectClass and PseudoClass; the length-prefixed pieces of one zlib stream) and written (`Encode::MiffZip`, one piece per row, ImageMagick reads it); PseudoClass images with a gray colour map decode as Gray or GrayAlpha. The `miff` feature now needs `miniz_oxide`. Corpus files made by ImageMagick (zip, gray, 16-bit, palette) equal its decode.
- APNG encoder: a frame uses `APNG_BLEND_OP_OVER` with its unchanged pixels transparent when that compresses smaller and no changed pixel is translucent (`tests/animation.rs`).
- Fix: a colour-mapped TGA whose colour-map origin was above an index overflowed `i * entry_size` (debug panic), and a DDS bit-mask file with a zero mask shifted by 32 (debug panic); both found by the header-field test.
- Corpus generation is byte-stable: `scripts/make_corpus.py` removes the `date:*` properties from MIFF and the creation dates and times from DPX and Cineon headers, so regenerating no longer rewrites those files (checked by regenerating twice a minute apart and comparing every file).
- The README example is compiled as a `no_run` doc test (`doc/readme_example.md`, included in the crate docs with the `all` feature); `doc/features.md` (the README feature table) opens the crate docs; `tests/readme_example.rs` fails when the README block or table and the included ones differ.
- docs.rs: `[package.metadata.docs.rs]` builds with all features and `--cfg docsrs`, `#![cfg_attr(docsrs, feature(doc_cfg))]` shows the feature badges; `cargo +nightly doc` has no warnings.
- `LICENSE` section 5 is regenerated for the merged crate (one tree instead of `imgalifier-heif`/`imgalifier-avif`; `rawler` is LGPL-2.1 and now called out for the `raw` feature) and the vendored-code table lists the VP8 code from image-webp.
- `scripts/sanitize_corpus.py` renames every file of `corpuss/` that is not `photo_NN.<ext>` to the next free number, so camera names and dates in file names never reach the repository.
- `Metadata::comments`: GIF comment extensions, JPEG COM segments, PNG `Comment` text chunks, the TGA image ID and the four comment lines of the TGA extension area (`tests/metadata.rs`). The GIF reader no longer stops at the XMP extension for the comments before it.
- TIFF YCbCr honours `YCbCrCoefficients` (tag 529) and `ReferenceBlackWhite` (tag 532) like libtiff (`Ifd::rationals`); corpus files with BT.709 coefficients and studio-range references equal `tiff2rgba` (identical, studio range within rounding).
- DDS: DX10 headers with the TYPELESS DXGI formats of BC1, BC2, BC3, BC4, BC5 and BC7 (what Pillow writes) and BC7_UNORM_SRGB decode; corpus files from Pillow (BC2, BC3, BC5 with DX10 header) decode to exactly Pillow's pixels.
- Corpus: flat (uncompressed) Radiance files, RGBE (identical to ImageMagick) and XYZE (ImageMagick reads it as an XYZ image and converts differently, so only the Radiance matrix check remains).
- Lossless JPEG transformations (`transform_jpeg(bytes, Orientation)`, `auto_orient_jpeg(bytes)`, `src/codecs/jpeg/transform.rs`): the quantised coefficients of a Huffman file, sequential or progressive, are entropy-decoded (`read_coefficients`, sharing the scan loop of the decoder), blocks moved and signs/positions changed in the DCT domain, quantisation tables transposed for the transposing operations, and the result written again with optimal Huffman tables; APPn and COM segments are kept and `auto_orient_jpeg` sets the EXIF orientation to 1. The mirrored sides must be multiples of the MCU size. The output decodes to exactly `jpegtran`'s pixels for all seven operations (35 generated files in 4:4:4, 4:2:2, 4:2:0 and gray, 203 corpus files including progressive ones; `tests/jpeg_transform.rs`).
- Corpus: hand-built files from `gen_extra` in `scripts/make_corpus.py`: PNG with `cHRM`/`sRGB`/`pHYs`/`sBIT`/`gAMA`/`hIST` and 16-bit `tRNS`, PNM header and row comments, PFM scales other than 1, CUR hotspots, TGA 15-bit and extension area, BMP top-down, `BI_BITFIELDS` 32 and embedded PNG/JPEG, XBM X10, 4-plane PCX, DPX packing methods A and B (checked against the other packing and against ImageMagick where it reads them).
- Corpus: `scripts/make_corpus.py` has about 400 new variants (JPEG scans, orientations and lossless depths, JPEG 2000 progressions, layers, ROI, signed and subsampled raw input, HTJ2K from OpenJPH, PNG depths, filters and ICC, TIFF float, signed, associated alpha, G3/G4, WebP encoder settings and animation, AVIF/HEIC depths, chroma formats, transforms, grain and sequences, GIF animation and disposal, BMP/ICO/TGA/PNM/PFM variants, every EXR compression, tiled EXR, DDS mip maps, PSD, DPX, FITS, ILBM from netpbm, JPEG XL effort levels). It scrubs paths, times and tool history from the files, and `scripts/check_corpus_metadata.py` now also looks for path fragments.
- JPEG 2000: signed samples are shifted into the unsigned range and subsampled components are repeated to full size; mixed precisions use the largest.
- ILBM: HAM6 and HAM8 are decoded. FITS: BITPIX 32 with the rounded BZERO that ImageMagick writes. EXR: unsigned 32-bit gray and colour channels (scaled to 0..1). JPEG XL: 16-bit gray-alpha is written as RGBA because zune-jpegxl dropped its alpha.
- AVIF and HEIF: images with more than 8 bits per sample (`pixi`) decode to 16-bit RGB(A) instead of 8 bit (`Decoder::decode_primary_16`, `yuv_to_rgba16`; overlays and premultiplied alpha stay 8-bit; `tests/high_bit_depth.rs` with avifenc and heif-enc).
- AVIF and HEIF: monochrome images (`av1C` monochrome flag, `hvcC` chroma format 0) decode as Gray or GrayAlpha instead of RGB (`ImageInfo.monochrome`).
- TIFF: subsampled YCbCr without JPEG (8-bit, factors 1, 2 or 4, strips or tiles, any lossless compression) is read and upsampled by replication (`tests/tiff_ycbcr.rs`).
- HEIF: `Encode::HeifUncompressed` writes a lossless `unci` item (8 or 16 bit gray, gray-alpha, RGB, RGBA); libheif (`heif-dec`) decodes it to the same pixels. The HEIF decoder now keeps the alpha component of `unci` items.
- Metadata: `metadata()` reads the XMP application extension of GIF and the embedded ICC profile of BMP V5 headers.
- JPEG: `Encode::Jpeg12 { quality, subsampling }` writes 12-bit extended sequential JPEG (SOF1, float DCT, optimal Huffman tables, `src/codecs/jpeg/enc12.rs`); the own decoder reads it back and ffmpeg accepts it (`tests/jpeg_restart.rs`).
- JPEG: `Encode::JpegRestart { quality, subsampling, interval, optimize }` writes a DRI segment and `RSTn` markers every `interval` MCUs (standard or optimal Huffman tables); same pixels as `Jpeg`, djpeg reads it (`tests/jpeg_restart.rs`).
- RAW: `Encode::Dng` writes an uncompressed 16-bit RGGB Bayer DNG (`src/codecs/dng.rs`, test `tests/raw_encode.rs`).
- HEIF: `Encode::HeifJpeg { quality, subsampling }` writes a HEIF file whose primary item is a baseline JPEG (`src/codecs/heif/encode.rs`, test `tests/heif_encode.rs`).
- TIFF: `TiffCompression::CcittG4` writes 1-bit gray images as Group 4 strips (`ccitt::encode_g4`).
- TIFF: `Encode::BigTiff { compression, tile }` writes BigTIFF; libtiff `tiffcp` reads it back (`bigtiff_round_trips_and_libtiff_reads_it`).
- TIFF: `Encode::TiffTiled { compression, tile }` writes tiled files (libtiff `tiffcp` reads them back, `tiled_files_round_trip_and_libtiff_reads_them`).
- PNG: `Encode::PngInterlaced` (Adam7), checked against the `png` crate for every colour type and several sizes.
- JPEG: `Encode::JpegArithmeticProgressive` (SOF10), byte-identical to `cjpeg -arithmetic -progressive -dct int`.
- JPEG: `Encode::JpegArithmetic { quality, subsampling }` (sequential arithmetic coding, port of `jcarith.c`), byte-identical to `cjpeg -arithmetic -dct int` for every sampling tested (`arithmetic_jpeg_is_byte_identical_to_cjpeg_and_decodes_like_huffman`).
- JPEG: `Encode::JpegProgressive { quality, subsampling }` writes progressive JPEG (libjpeg's default scan script, optimal Huffman tables per scan); `progressive_jpeg_has_identical_pixels_and_libjpeg_reads_it` checks djpeg decodes it to the same pixels as the baseline file.
- PNM: XV 3-3-2 thumbnails (`P7 332`) decode to RGB (channels scaled to 8 bits).
- New codec `mat` (MATLAB level 5 image arrays): decode and `Encode::Mat`.
- New codec `otb` (Nokia over-the-air bitmap): decode and `Encode::Otb`.
- PNG encoder: RGB and RGBA 8-bit images with at most 256 colours are written as palette images (1, 2, 4 or 8 bit, with `tRNS`) when that is smaller; they decode to the same pixels.
- New codec `palm` (Palm OS bitmaps): decode and `Encode::Palm`, fixtures from ImageMagick in `tests/data/palm`.
- New codec `hrz` (slow-scan television, 256x240): decode and `Encode::Hrz`.
- New codec `viff` (Khoros VIFF, `.xv`): decode and `Encode::Viff`, corpus from ImageMagick (`tests/corpus/viff`).
- BMP: BI_JPEG and BI_PNG (embedded payload) decode through the JPEG and PNG codecs (`bmp_with_embedded_png_and_jpeg`).
- OpenEXR encoder compressions: `EncodeFloat::ExrWith { half, compression: ExrCompression }` writes none, RLE, ZIPS, ZIP, PIZ, B44 (lossy) and PXR24 (lossy to 24 bits for FLOAT). `exr_encoder_compressions` in `tests/float_images.rs` checks our decoder and oiiotool read every variant like the uncompressed file.
- Float images: `FloatImage` (unclamped `f32` samples), `decode_float` / `Decode::run_float` for OpenEXR, Radiance HDR, PFM, TIFF (16/32/64-bit float), FITS (BITPIX -32 and -64, new for `decode` too) and BC6H (full range, signed); other formats come back divided by their maximum. `FloatImage::encode(EncodeFloat::{Exr { half }, Hdr, Pfm, Fits, Tiff})`; `Encode::Pfm` for integer images. `Decode::run` is unchanged apart from rounding in the last bit for float TIFF. `tests/float_images.rs` checks that OpenEXR, PFM, FITS and TIFF files written by other tools (`scripts/make_float_fixtures.sh`) give the same floats.

- JPEG-LS: own codec (`src/codecs/jpegls/`) replaces `codecsls`, which is now a dev-dependency of `tests/jpegls_differential.rs`. New: near-lossless decoding (identical to ffmpeg's decoder on the corpus) and encoding (`Encode::JpegLsNear { near }`), sample-interleaved scans, preset parameters (LSE). Encoder output stays byte-identical to CharLS/codecsls for lossless.

- TIFF: own decoder and encoder (`src/codecs/tiff/`) replace the `tiff` crate, which is now a dev-dependency of `tests/tiff_differential.rs` (corpus, files from its encoder, our encoder read back by it). New: CCITT Group 3 (1D, 2D, fill bits, byte-aligned) and Group 4, JPEG in TIFF (RGB photometric is not colour-converted, like libtiff), 12-bit and other odd depths, 16/64-bit float, signed samples, the floating point predictor, GrayAlpha encoding. The `tiff` feature now depends on `miniz_oxide`; the `jpeg` feature enables JPEG-in-TIFF. `scripts/make_tiff_variants.sh` writes the tiffcp fixtures in `tests/data/tiff`.

- OpenEXR: PIZ, PXR24, B44 and B44A decoding, tiled files (full-resolution level), UINT channels skipped instead of refused, and an encoder (`Encode::Exr`: FLOAT channels, ZIP, exact for 16-bit samples). `src/codecs/exr.rs` became `src/codecs/exr/` (`piz.rs`, `b44.rs`). Every compression decodes identically to oiiotool (`scripts/make_exr_fixtures.sh`, `tests/data/exr`). DWAA/DWAB are still refused.


- Animated GIF encoder `imgalifier::encode_frames(frames, Encode::Gif, loops)`: delta rectangles with transparent unchanged pixels, local palettes (exact up to 256 colours, median cut above), NETSCAPE loop count, restore-to-background when the animation has transparency. Read back by own decoder and gifsicle.
- DDS: BC7 and BC6H (unsigned and signed) decoding (`src/codecs/bcn.rs`); BC6H is clamped to 0..1 and returned as 16-bit RGB until there is a float image type. Bit-exact against Pillow's decoder (bcdec) on random blocks of every mode (`scripts/make_bc_fixtures.py`, `tests/data/bc7.*`, `bc6h*.*`).

- Radiance HDR encoder (`Encode::Hdr`): RGB from samples scaled to 0..1, RLE scanlines; round trip within RGBE precision.

- PNG: own decoder and encoder (`src/codecs/png/`), the `png` crate is now a dev-dependency used only by `tests/png_differential.rs` (corpus, generated files of every colour type and depth, Adam7, `tRNS`, our encoder read back by `png`). The `png` feature now depends on `miniz_oxide` for zlib. APNG frames and the ICC/EXIF/XMP chunks are read by own code too. The encoder picks a filter per row (smallest sum of absolute residuals) and deflates at level 4.

- New codec `pgx` (JPEG 2000 conformance format, decode and encode): unsigned gray components of 1 to 16 bits, both byte orders; signed samples are refused.

- New codec `icns` (Apple icons, decode and encode): the largest PNG icon; legacy RLE and JPEG 2000 icons are refused. Fixtures are written by `scripts/make_icns_fixtures.py`.

- New codec `miff` (ImageMagick MIFF, decode and encode): uncompressed DirectClass 8 and 16-bit gray, gray-alpha, RGB and RGBA; output is identical to ImageMagick's. Compressed, PseudoClass, CMYK and sequences are refused.

- BMP: a bitfield mask with gaps no longer overflows (found by fuzzing); `tests/corpus_alloc.rs` checks that damaged header fields never make a decoder allocate far beyond `Limits` (JXL is skipped, see TODO.md).

- New codec `exr`: OpenEXR scanline files with no compression, RLE, ZIPS and ZIP (HALF and FLOAT channels), decoded to 16-bit as stored like HDR and PFM; checked against ffmpeg's decoder. PIZ, PXR24, B44, DWA, tiles, deep data and multi-part files are refused.

- Animation: `Decode::frames()` returns every frame of an animated GIF (own decoder, disposal methods 0-3 and transparency), APNG (all dispose and blend operations) and WebP (through image-webp) composed onto the full RGBA canvas with its delay in milliseconds (`Frame { image, delay_ms }`); still images give one frame. Frames are equal to ffmpeg's for APNG and to Pillow's for GIF; `Limits::max_bytes` bounds the total size. `scripts/compare_frames.py` and `tests/animation` hold the checks.

- New codec `hdr` (Radiance RGBE, decode) and float support without a float `Image`: PFM, Radiance HDR and TIFF float 32/64 are clamped to 0..1 and scaled to 16 bit as stored (no gamma, equal to ImageMagick); values above 1 are clipped. A real float image type is still on the TODO list.

- The `jpeg-decoder` dependency is gone: lossless JPEG decoding is only the own port of libjpeg-turbo (the fallback served subsampled components, arithmetic coding and restart intervals that are not whole rows, which are now refused).
- New formats MTV (`mtv` feature) and DCX multi-page PCX (inside the `pcx` feature, pages through `Decode::frames` and `encode_frames`); ImageMagick reads our files and its corpus files decode.
- New format Kodak Cineon (`cineon` feature, `Format::Cineon`, `Encode::Cineon`): 8, 10, 12 and 16-bit gray and RGB; the corpus files from ImageMagick decode to the same code values.
- DDS: `Encode::DdsBlock { format: BlockFormat }` writes BC1 (with punch-through alpha), BC3, BC4 and BC5 files; Pillow decodes them to the same pixels as our decoder (`tests/simple_formats.rs`).
- PSD: ZIP (2) and ZIP with prediction (3) merged image data decode (fixtures from `scripts/make_psd_zip_fixtures.py`), and a new `Encode::Psd` writes the merged image with PackBits (8/16 bit gray, gray-alpha, RGB, RGBA); ImageMagick reads it back identically.
- TIFF: `Decode::frames()` returns every page (with a cycle check and a total size limit), `encode_frames(.., Encode::Tiff, _)` writes one directory per frame, and `Encode::TiffWith { compression: TiffCompression }` selects none, LZW (the same code stream libtiff writes), PackBits or Deflate. `tests/tiff_encoder.rs` checks round trips, the tiff crate and `tiffcp`.
- WebP no longer depends on `image-webp` at run time (it stays a dev-dependency for differential tests): the container, ALPH alpha planes (all filters, raw and VP8L compressed) and animation compositing (dispose, blend) are our code, the VP8 key frame decoder and encoder are vendored from image-webp 0.2.5 (`src/codecs/webp_lossy/`, MIT). Output is bit-identical to image-webp on every corpus file and animation fixture (`tests/data/webp_anim`, `scripts/make_webp_anim_fixtures.sh`) and within rounding of Pillow/libwebp on animations. New `Encode::WebpLossy { quality }` (lossy VP8, alpha as a lossless plane), decodable by `dwebp` and image-webp. The encoder's YUV conversion was fixed (odd sizes, partial macroblocks and grey input).
- `encode_frames` also writes APNG (`Encode::Png`) and animated WebP (`Encode::Webp`, lossless frames): every frame after the first stores only the changed rectangle (no blending, no disposal). Round trips are exact (`tests/animation.rs`), `ffprobe`, `webpmux` and Pillow read the files.
- WebP lossless encoder of our own (`codecs/vp8l_enc.rs`, replaces image-webp's encoder): palette transform with pixel bundling or subtract-green plus a per-tile predictor transform, LZ77 hash chain, colour cache and length-limited prefix codes. Output decodes bit-exactly with `dwebp`, image-webp and the own decoder (`tests/webp_lossless.rs`) and is 8-19% larger than `cwebp -lossless -z 6` on photos and screenshots.
- WebP lossless (VP8L) decodes with the own decoder `codecs/vp8l.rs` (prefix codes, meta prefix images, colour cache, all four transforms); output is bit-identical to `dwebp` on files from `cwebp -lossless` at several effort levels, near-lossless, palettes, noise and alpha (`tests/webp_lossless.rs` also compares with image-webp). Lossy and animated files still use image-webp.

- TIFF: CIELab (8 and 16 bit) is converted to sRGB and 32-bit integer samples are reduced to their top 16 bits; more corpus variants (CCITT G3/G4, PackBits, predictors, 1/4/32-bit, Lab, YCbCr JPEG, one-row strips).

- `Decode::orient(true)` applies the EXIF orientation of JPEG, PNG, WebP and TIFF files.
- `imgalifier::metadata(bytes)` and `Metadata { exif, icc, xmp, orientation }`: raw EXIF (from the TIFF header), ICC profile and XMP packet plus the EXIF orientation, read from the headers of JPEG, PNG, WebP, TIFF/DNG, JPEG XL containers and HEIF/AVIF without decoding pixels. The `decode` fuzz target calls it too.

- New own codecs `xpm` (X pixmap, decode and encode) and `xwd` (X window dump, decode and encode) in the `simple` group; many more corpus variants for the simple formats (BMP RLE4/555/565/ARGB4444/V5/OS-2, GIF 87a and transparency, TGA palette and RLE, PCX, SGI, Sun RLE, PNM ASCII and odd maxval, DPX, PSD, FITS, MIFF, AVS).

- JPEG: arithmetic coding (SOF9 and progressive SOF10, 8 to 12 bit, DAC marker, restarts) and 12-bit progressive Huffman in `codecs/jpeg/arith.rs` and `wide.rs` (spectral selection and successive approximation), a Rust port of libjpeg-turbo's `jdarith.c` and `jaricom.c`; pixels are within 2 of 255 (3 of 4095) of `djpeg`. zune-jpeg failures now fall back to the own wide decoder.

- JPEG: 12-bit (9 to 12 bit) extended sequential streams decode through the new `codecs/jpeg/wide.rs` (DICOM JPEG Extended, libjpeg-turbo 3.x `-precision 12`); pixels are within 3 of 4095 of `djpeg -precision 12`. Fuzzing found and fixed a panic in the ICO decoder.

- New own codecs, each behind a feature (group `simple`): QOI, farbfeld, PNM/PAM, BMP, TGA, GIF (first frame), ICO/CUR, PCX, SGI, Sun raster, WBMP, XBM, FITS, DPX, DDS (BC1-BC5), PSD (merged image) and AVS, with encoders where the format allows (pixels compared with PIL and ImageMagick by `scripts/compare_with_pil.py`), detection, corpus checks and `tests/simple_formats.rs` (round trips, orientation, RLE, damaged input). TIFF: planar files decode correctly (the `tiff` crate returned the first plane only), CMYK is converted to RGB, palettes are expanded and 1/2/4-bit gray (also WhiteIsZero) is decoded at its depth. `tests/corpus.rs` also checks channels and bit depth; 16-bit PNG corpus masters are really 16-bit now.

- One crate: `imgalifier-heif` and `imgalifier-avif` became the modules `codecs::heif` and `codecs::avif` of the new crate `imgalifier` (features `heif`, `avif`); rav1d lives in `vendor/rav1d` and the crate is edition 2024 (patch `0004`). The public API changed; there is a single `Image` type, `decode`, `decode_scaled`, `thumbnail`, `Limits` and `Error` for all formats.
- New formats and operations (all behind features, `default = []`): own JPEG decoder and encoder with AVX2 (ports of libjpeg-turbo), lossless JPEG, DICOM RLE, JPEG-LS, JPEG 2000, HTJ2K, JPEG XL, PNG, TIFF, WebP, RAW, resize, DICOM transfer syntaxes and `dicom-rs` adapters, brought over from the internal frey-image project (code only).
- Test corpus: `scripts/sanitize_corpus.py` strips metadata, `scripts/make_corpus.py` generates small files in every format that can be produced (`tests/corpus`) and benchmark files (`tmp/bench_corpus`); `tests/corpus.rs` decodes them all and found the TIFF and JPEG-LS gaps listed in `tests/corpus_known_failures.tsv`.
- `FORMATS_MATRIX.md` (`just matrix`) compares imgalifier with zune-jpeg, jpeg-decoder, image, png, tiff, image-webp and jxl-oxide on every corpus variant.
- `FORMATS.md` lists all formats with their status and responsible file; `bench/` (codec comparison) and the `decode` fuzz target were added.

- Performance: YUV to RGBA conversion works row by row with AVX2 kernels for chroma upsampling and the matrix (about 2x faster than before on one thread: 115 ms to 35 ms for 4096x4096 4:2:0; bit-exact, covered by a differential test and fuzz target), with a row-wise path for GBR as well and `Limits::max_threads` now really splits it into bands; rotation by 90 degrees is blocked for the cache (about 1.5x faster); SAO skips the per-pixel slice and tile checks inside a CTB.
- Fix: YCgCo-Re pictures with a 1 or 2 bit depth overflowed a shift (panic in debug builds, infinite scale in release); found by the new differential test of the colour conversion.
- New fuzz targets `mini`, `items`, `transform`, `convert` (row-wise conversion vs per-pixel reference) and `cdef_avx2`.
- Multi-threading (grid tiles, colour conversion) is behind the new `threads` feature, off by default: everything runs on the calling thread unless it is enabled.
- Performance: grid tiles are decoded by a fixed pool of workers that stream finished tiles into the canvas instead of spawning a thread per tile and waiting for each batch (small-tile grids 10x faster with all threads); on failure the lowest-numbered tile error is reported.
- Performance (AVIF): Wiener loop restoration has AVX2 kernels, `selfguided_filter` is built with AVX2 enabled, `inv_txfm_add` no longer zeroes 16 KB of scratch per call (all bit-exact; patches in `patches/rav1d/`, new fuzz target `wiener_avx2`).
- Performance (AVIF): the CDEF filter has an AVX2 kernel (runtime detected, bit-exact with the scalar code) and const-generic block sizes (large lossy images about 25-35% faster); the change to the vendored file is kept in `patches/rav1d/` and applied by `scripts/vendor_rav1d.sh`.
- `mini` box (brand `mif3`, AVIF and HEIC) is expanded into items and properties: codec configuration, alpha, ICC, `clli` and orientation are supported, gain maps, Exif and XMP are skipped.
- `jpeg` items inside HEIF are decoded with zune-jpeg (feature `jpeg`, on by default).
- `icef` compressed unit lists of `unci` items are parsed, an empty `icbr`/`icef` list means the whole item is one compressed unit.
- `clap` rounding follows libheif: the left edge is truncated, the top edge is rounded half up.
- Fix: GBR (matrix 0) pictures, as produced by uncompressed HEIF RGB, came out one level too dark in red and blue at 8 bit; planes are now scaled like luma instead of re-centred.
- LICENSE now lists every vendored file, test fixture and dependency licence; `scripts/dependency_licenses.py` regenerates the dependency tables. The two fuzz fixtures of `imgalifier-avif` are excluded from the published crate.
- Tests: `mini` (all optional fields, orientation, errors, truncation), JPEG items, compressed `unci` (deflate, zlib, brotli, `icef`, `icbr`), `clap` rounding and every rotation/mirror, YUV conversion edge cases, truncated files.
- Tests with real encoded data: AVIF (libaom) and HEVC (libx265) fixtures cover chroma formats, 8/10/12 bit, limited and full range, BT.601/709, GBR, monochrome, alpha, odd sizes, grids, rotation, mirror, clean aperture, the `mini` box around real HEVC, thread-count independence, and truncated/bit-flipped inputs; the `image` hooks of `imgalifier-avif` are tested on the bundled fixtures.
- Benchmarks (`cargo bench`, no extra dependencies): `imgalifier-heif` (YUV conversion, transforms, HEVC grids) and `imgalifier-avif` (fixtures, AV1 grids), optional real files via `IMGALIFIER_BENCH_DIR`; `just bench`, `scripts/bench_compare.py`.
- A truncated trailing box (usually `mdat`) after a complete `meta` no longer fails the whole file.

## 2026-11-03

- Initial commit
