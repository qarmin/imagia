# External dependencies: problems and pitfalls

## tiny-skia 0.12.0 (used by resvg 0.51.0 and usvg 0.51.0, the SVG differential reference only)

- Status: to report (not reported). The non-separable blend modes `color` and `saturation` (`clip_color` in `src/pipeline/highp.rs`) test `mx >= 0` where Skia tests `mn >= 0`, so a colour with a negative channel is never scaled back into range and comes out too bright.
- Minimal example: `resvg/tests/tests/painting/mix-blend-mode/color.svg` (yellow gradient over green, about 12 levels too bright per channel).
- Workaround: our own `src/codecs/svg/raster/blend.rs` follows the specification and Skia; the two suite files are listed in `RESVG_CRATE_BUGS` of `verify/tests/all/svg_resvg.rs` and skipped.

## tiff 0.11.3 (reference reader in tests only)

- Status: to report (not reported). Tiled LZW files whose tiles reach past the right edge and compress well fail with "no lzw end code found", whoever wrote them (libtiff, ImageMagick, imagia); the streams do end with the end code. Tiles that fit and strips are read.
- Minimal example: `convert -size 130x97 'xc:gray(40%)' -depth 8 -define tiff:tile-geometry=64x64 -compress lzw out.tif` and a decode of `out.tif`.
- Workaround: `tiff_crate_reads_tiled_and_bigtiff_files` in `verify/tests/all/tiff_encoder.rs` skips LZW, libtiff checks those files instead (`tiled_files_round_trip_and_libtiff_reads_them`).

## simd-adler32 0.3.10 (checksum of PNG and TIFF inflate)

- Status: missing feature, not reported. The vector code is chosen at run time only with its `std` feature; without it only what `-C target-feature` allows is used, so a `no_std` build of imagia for x86_64 gets SSE2 instead of AVX2.
- Workaround: none, `docs/TODO.md` (section no_std) has the idea of an own checksum.

## OpenJPH 0.26.0 (Debian `openjph-tools`, `ojph_expand`)

- Status: pitfall, probably fixed upstream (not confirmed). `ojph_expand` of the packaged 0.26.0 decodes the HT significance propagation pass of `Encode::Htj2kLossyRefined` streams with differences of up to 36 grey levels; OpenJPH master (0.33.0 and later, built by `scripts/build_openjph.sh`) decodes them exactly as our decoder does.
- The scalar decoder sources of 0.26.0 and master differ only in alignment-safe loads (`load_le_ui32`, strict aliasing fixes #300), the SSSE3, AVX2 and WASM decoders changed more (#276 AVX2 block coder optimizations, #281), so the packaged build most likely hits an aliasing or SIMD bug that master has fixed.
- Workaround: `tests/all/htj2k_openjph.rs` compares with the master build only.
- Status: pitfall, not a bug. OpenJPH master refuses a codestream with several quality layers ("The current implementation supports 1 quality layer only"), so `Htj2kLossyRefinedLayers` streams cannot be read back by it; the test compares them with our own single-layer decode and skips the OpenJPH step.

## fontdb 0.24.0 (font lookup of SVG text)

- Status: to report. A font without a family name or a PostScript name (name IDs 1 or 16 and 6) is refused as `UnnamedFont`; tools that subset web fonts often remove them, and a caller who gives the family (`@font-face`) needs neither. Example: `tests/data/svg_colr/colr0.ttf` has no PostScript name.
- Workaround: `nameless_face` in `src/codecs/svg/text/fonts.rs` registers such a font of an `@font-face` rule itself; fonts of `SvgFonts::with_data` and the system stay out, nothing could name them.

## Pillow 12.1.1 (DDS reader, signed BC6H)

- Status: pitfall, probably a bug (not reported, check first with a current Pillow). Delta modes of `DXGI_FORMAT_BC6H_SF16` blocks: when base plus delta wraps below the endpoint width Pillow does not sign extend the sum, bcdec (imagecodecs 2026.11) and our decoder do; random signed blocks differ in about half the samples of every delta mode, modes with raw endpoints agree. Pillow also clamps BC6H to 8-bit RGB.
- Minimal example: random blocks of a delta mode (`scripts/make_bc_fixtures.py`, `tests/data/bc6h_signed.dds`).
- Workaround: `tests/data/bc6h_signed.rgb` is the bcdec decoding clamped to 8 bits; the encoder avoids wrapped negative sums.

## ExifTool 13.50 (BigTIFF GPS directory)

- Status: pitfall, probably an ExifTool bug (not reported). In a BigTIFF file the GPS directory (pointer tag 0x8825, type IFD8) is listed with the Interoperability table: tag 2, GPSLatitude as three rationals (52/1 13/1 0/1), comes out as `[GPSInfo] InteropVersion : 52 13 0`. The same directory in a classic TIFF is listed as `GPSLatitude`. The bytes are the ones the specification asks for (`-v3` shows rational64u).
- Workaround: `exif_tags_are_edited_in_big_tiff_files` in `tests/all/meta_tiff.rs` accepts both listings.

## libjxl 0.11.1 (`cjxl`, `djxl`)

- Status: to report (check first with a current libjxl). `djxl` garbles patches when an extra channel is upsampled more than the colour channels: text drawn with patches is partly missing or misplaced, our decoder shows the source. Minimal example: `cjxl -d 1 -e 7 --patches=1 --resampling=2 --ec_resampling=4` on a picture of repeated text with an alpha channel.
- Status: to report, not explained. On frames that are not XYB encoded, with Gaborish and two EPF iterations, the first colour channel of `djxl` differs from ours by up to 0.1 while the other two agree to 1e-6 (all three go through the same filter with the same weights); one iteration, no Gaborish or an XYB encoded frame agree. Minimal example: `cjxl -d 2.5 -e 2 --disable_perceptual_optimizations --epf=2 --gaborish=1`.
- Status: to report (check first with a current libjxl). In a modular stream with LZ77 `djxl` fills a channel whose only leaf has the Zero predictor and a distribution of one symbol with that symbol, even when a copy begun in an earlier channel still has values to give; the copy then goes on too late. Emulating that in our decoder gives exactly the picture of `djxl`, without it ours equals jxl-oxide 0.12.6. Minimal example: `tests/data/jxl_libjxl/lz77_across_channels.jxl` (13x15, written by `cjxl -e 8 -d 1 -m 1`), up to 34 of 255 apart.
- Status: pitfall. `cjxl --disable_perceptual_optimizations` of a build with assertions stops now and then at `enc_ac_strategy.h:56`; `scripts/make_jxl_libjxl_fixtures.sh` repeats the call.

## libheif 1.21.2 with libde265 1.1.3 and x265 (`heif-dec`, `heif-enc`)

- Status: pitfall when used as a reference for HEIC. `heif-dec` leaves the samples of limited range monochrome pictures as they are (white comes out as 235), and libde265 decodes 4:4:4 pictures with a high chroma QP differently from ffmpeg and from the picture hash of the stream. The hash written by `heif-enc -p x265:hash=1` (MD5) or `hash=3` (checksum) is the better check of the HEVC decoder; not the CRC of `hash=2` (next entry).
- Status: x265 4.1, to report. The CRC picture hash (`-p x265:hash=2`) is wrong for the chroma planes of 51 out of 54 colour pictures (8, 10 and 12 bits, 4:2:0, 4:2:2 and 4:4:4); the luma value agrees with the formula of H.265 D.3.19 over the planes ffmpeg decodes (60 of 60 random pictures), the MD5 of the same settings agrees for all planes. Minimal example: `ffmpeg -f lavfi -i testsrc2=s=64x48 -frames:v 1 -c:v libx265 -x265-params hash=2 out.hevc`. Workaround: `PictureHash::matches` in `src/codecs/heif/hevc/sei.rs` compares only the luma value of a CRC.
- Status: x265 4.1, to report. `-p x265:slices=2` writes a damaged picture (ffmpeg reports an overread slice header, the picture has nothing to do with the source) or crashes the encoder, and with a chroma QP above 57 in the deblocking filter x265 clips the mapped QP to 51, which H.265 table 8-10 does not, so its own hash fails.

## Node.js 22.24.0 (runs the WebAssembly checks only)

- Status: to report (not reported). A `wasm32-wasip1` module can crash the process with a segmentation fault: `uvwasi_fd_write` allocates through `NgLibMemoryManager`, which may start a garbage collection inside a V8 fast API call, and the stack walk fails (`InnerPointerToCodeCache::GetCacheEntry`).
- Minimal example: none; `node scripts/check_wasm.mjs` with the wasip1 build of `examples/corpus_digest.rs` and `tests/corpus/tiff/src00-61x37-rgb12-packed.tif` crashed every time.
- Workaround: `--no-turbo-fast-api-calls` in `scripts/check_wasm.sh`.
