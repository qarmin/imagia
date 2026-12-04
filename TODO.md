# TODO

Work list for the next iterations, concrete enough to pick an item and implement it. Status of formats is in `FORMATS.md`, how our decoders compare with other libraries in `FORMATS_MATRIX.md` (`just matrix`), the longer plan in `ROADMAP.md`. Conventions: every new codec is behind its own feature (`default = []`), gets a corpus folder, a row in `FORMATS.md`, differential tests against the crate or C tool it replaces, fuzz coverage through the `decode` target, and keeps `just check-no-c` green. Port with the original licence notice in the file header, `licenses/` and `THIRD_PARTY.md`.

## Unverified changes (2026-12-04)

Written without cargo, then compiled, clippy-clean and `cargo test --all-features` green (not yet checked: `cargo fmt`, differential checks against ImageMagick/libtiff that the tests skip when the tool is missing, the corpus files from `scripts/make_corpus.py`). The guesses listed below still deserve a look.

- `scr`, `koala`, `macpaint` codecs (tests `spectrum_screens_*`, `koala_bitmaps_*`, `macpaint_round_trips_*` in `tests/simple_formats.rs`; the Koala palette and cell layout and the Spectrum attribute layout are from memory, check against real files; `Format::detect` now also recognises exact sizes 6912 and 10003).
- `Encode::Dng` (test `tests/raw_encode.rs`; whether rawler accepts the minimal tag set - Make/Model, ColorMatrix1, AsShotNeutral, CFA tags - is a guess, check with `dng_validate`).
- `Encode::HeifJpeg` (test `tests/heif_encode.rs`; the container is the same layout as the test helper `heif_common::build`, check it with libheif `heif-convert`).
- `TiffCompression::CcittG4` (`ccitt::encode_g4`, test `ccitt_g4_round_trips_and_libtiff_reads_it`; the 2D mode selection after a pass code and extended make-up codes for runs above 1728 are the likely spots for bugs).
- `Encode::BmpPalette` (test `palette_bmp_picks_the_depth_from_the_colour_count`).
- `Encode::TgaPalette`, `Encode::PcxPalette` (test `tga_and_pcx_palette_encoders_round_trip`).
- `src/exif.rs` (tests in `tests/exif.rs`, hand-built TIFF structures; run it against real photos' `metadata(..).exif` too).
- `resize_nearest`, `rotate`, `composite_over`, `levels`, `saturate` (tests in `tests/ops_compose.rs`; the 90/180 degree equality with the exact rotations relies on float rounding to the nearest integer).
- MIFF PseudoClass decoding (test `miff_pseudo_class_images_*` uses hand-built files; compare with a real `magick -type Palette x.miff`).
- `tim` codec (test `tim_textures_round_trip_in_all_pixel_modes`; layout from memory of the PSX TIM spec, check with a real texture).
- Filters in `src/ops/filter.rs` (tests in `tests/ops_filter.rs`; the dither count range 7..=9 and the Gaussian symmetry checks are hand-reasoned).
- GEM raster codec (`src/codecs/gem.rs`, test `gem_round_trips_mono_and_palette_images_with_repeated_lines`; run structure from memory of the GEM IMG spec, check with a real `.img`).
- Degas codec (`src/codecs/degas.rs`, test `degas_round_trips_all_resolutions_packed_and_plain`; the STE palette scaling and the packed layout are from memory, check against a real file or ImageMagick).
- Sixel codec (`src/codecs/sixel.rs`, test `sixel_round_trips_exact_palettes_and_reads_hand_written_files`; check files against `img2sixel`/`magick` when available).
- PCX encoder: 1-bit gray and RGBA (`src/codecs/pcx.rs`, test `pcx_writes_bilevel_and_rgba`).
- EXR `ExrCompression::B44A` (`src/codecs/exr/b44.rs`, `mod.rs`, test `exr_b44a_stores_flat_blocks_in_three_bytes`).
- New codec `pix` (Alias PIX, `src/codecs/pix.rs`, `format.rs::pix_header`, test `pix_round_trips_and_is_detected`); no fixture from ImageMagick yet (`magick x.pix`), add a differential test.
- `Encode::TgaRle`, `Encode::SunRle`, `Encode::BmpRle` (test `rle_variants_of_tga_sun_and_bmp_round_trip`).
- `Encode::IcoPng` (test `ico_with_png_payload_round_trips`).
- `Encode::PngWith { level, filter }` and `PngFilter` (test `fixed_filters_and_levels_are_read_back_by_png_crate`).
- PNG encoder stores 8-bit gray with few levels at 1, 2 or 4 bits (`encode_low_depth_gray`, test `gray_with_few_levels_is_stored_at_a_low_depth_and_decodes_identically`).
- `Encode::GifQuantized { dither }` (test `quantized_gif_keeps_the_picture_close`; the error thresholds in it are guesses).
- `Encode::PnmAscii` (test `ascii_pnm_round_trips`).
- `embed_metadata` (`src/metadata_write.rs`, `png::embed_metadata`, `tests/metadata_write.rs`). Left: TIFF, JXL, HEIF/AVIF; the first-WebP-chunk case for animated files is only lightly considered.
- TIFF YCbCr without JPEG, 1x1 sampling (`colour::ycbcr_to_rgb`, `tests/tiff_ycbcr.rs`; the sample 3 of the test, 151/0/50, is hand-computed). Left: subsampled data and non-default ReferenceBlackWhite.
- TIFF encoder for 1/2/4-bit gray (`packed_bits` in `src/codecs/tiff/encode.rs`, test `low_depth_gray_round_trips_in_every_compression`; check that the decoder returns the same bit depth).
- PNG gray at low depth when the levels allow (`gray_with_few_levels_is_stored_at_a_low_depth_and_decodes_identically`; the step 3 case relies on 86 levels staying 8-bit).
- `BlockFormat::Bc2` (added to the two DDS block tests in `tests/simple_formats.rs`).
- FITS BITPIX 32/64 decode (`decode_wide_integers`, `tests/fits_wide.rs`).
- `metadata` for PSD (`psd_image_resources`) and JP2 (`jp2`, untested: needs a file from `opj_compress` with an ICC profile, `exiftool` can add XMP).
- `animation_loops` (`src/animation.rs`, test `loop_counts_are_read_back`; assumes our APNG and WebP encoders write `loops` as given).
- New codec `ilbm` (`src/codecs/ilbm.rs`, test `ilbm_round_trips_and_reads_palette_files`); add ImageMagick-written fixtures (`magick x.png ilbm:x.iff` does not exist, use `convert` with `IFF`? else netpbm `ppmtoilbm`) for a differential test.
- `EncodeFloat::ExrTiled` (`exr_tiled_encoder_matches_the_scanline_encoder`; also run `oiiotool` on a tiled output to confirm other readers accept it, B44/PXR24 with tiles untested).
- PGX signed samples (test `pgx_reads_both_byte_orders_and_shifts_signed_samples`).
- VP8L cross-colour transform (`cross_colour_transform` in `src/codecs/vp8l_enc.rs`; `tests/webp_lossless.rs` must stay green, also `encoder_output_decodes_with_libwebp`; compare sizes with `cwebp -lossless` afterwards).
- TIFF old-style LZW (`src/codecs/tiff/lzw.rs`; the unit test uses a literal-only encoder, add a real libtiff-compat file to `tests/data/tiff`).
- Image operations in `src/ops/adjust.rs` (test `tests/ops_adjust.rs`; the half-alpha flatten expectations are hand-computed: (255*128 + 0*127 + 127)/255 = 128, blue (255*127+127)/255 = 127).
- HDR XYZE decode (`XYZ_TO_RGB` matrix is from memory of Radiance's color.h; compare with `ra_xyze`/`pfsin` output).
- DPX 12-bit encode (test `dpx_writes_12_bit_samples`; verify with `magick` that the 12-bit method A files read back).
- `Format::extensions`/`from_extension`/`mime_type` (`src/format.rs`; the `ALL` array length 47 must match the enum, add new formats to it and to `extensions`; test `extensions_and_media_types` in `tests/codecs.rs`, check its feature gate).
- MIFF RLE (`expand_runs`, test `miff_rle_round_trips_and_reads_hand_made_packets`; verify against `magick x.png -compress RLE x.miff`).
- Multi-size ICO through `encode_frames` (`src/codecs/ico.rs` was restructured, test `ico_with_several_sizes_opens_with_the_largest`).
- `Decode::run_with_metadata` (test `run_with_metadata_gives_both`).
- XBM X10 decode (test `xbm_x10_short_words`).
- `scripts/make_corpus.py` has new ImageMagick variants (Sun RLE, PIX, MIFF RLE, DPX 12-bit, BMP RLE8): run `just corpus`, check the "skipped" lines and the manifest sizes, commit the files; `ilbm` needs `ppmtoilbm` from netpbm (not in the script yet).
- `Encode::JpegLsSeparate` (`tests/jpegls_differential.rs::separate_scans_round_trip_and_near_lossless_stays_in_bound`; try comparing with `encode_interleaved(.., Interleave::None, ..)` byte for byte).
- `Encode::JpegLsSample` (`encode.rs::triplet_line`; test `sample_interleaved_encoder_matches_codecsls_byte_for_byte` compares bytes with codecsls, if only the bytes differ the stream is probably still valid: check the decode assertion first).
- `embed_metadata` for TIFF (ICC, XMP; test `icc_and_xmp_are_written_into_tiff`).
- `Encode::Cur` (test `cursor_files_carry_the_hotspot`; the ICO decoder must accept type 2 with the hotspot in the planes field).

## 0. Environment (blocks part of the corpus)

- [x] Rebuild the container image (done 2026-12-04, `just corpus && just matrix` run): the Dockerfile in `~/.claude/skills/NOT_SKILL` has a new layer with `avifenc`, `heif-enc` (+ x265, aom, j2k, jpeg plugins), `cjxl`/`djxl`, `cwebp`, `opj_compress`, `cjpeg`/`djpeg`/`jpegtran`, `tiffcp` and friends, `exiftool`, `netpbm`, `jbigkit`. Then run `just corpus && just matrix` and commit the new files.
- [ ] Missing encoders nobody has yet, to add to the Dockerfile when needed: OpenJPH (`ojph_compress`, build from source, needed for HTJ2K files), `charls` CLI or a small tool for JPEG-LS near-lossless with other settings, `MP4Box` (gpac) for HEIF grids/sequences/`mini`, `libultrahdr` for gain maps, `oiiotool` or `exrstdattr` for more OpenEXR variants (deep, tiled, multipart), `pngcrush`/`zopflipng` for odd PNG streams, `giflib` tools for animated GIF, `ImageMagick` delegates for JBIG/PCD if wanted.
- [ ] Still skipped: `avif/svtav1-420` (SVT-AV1 needs height >= 64, corpus sizes are smaller; generate it only in the `--bench` set), `avif/libaom-gray` (ffmpeg fails on the gray master, works on a synthetic input; investigate). Done: libjpeg-turbo 3.2.1 built locally by `scripts/build_libjpeg_turbo.sh` (12-bit, lossless; the corpus script uses `tmp/ljt/bin` when present). Dockerfile has a new layer (2026-12-04) with OpenJPH, oiiotool, OpenEXR tools, SvtAv1EncApp, zopfli, pngcrush, optipng, giflib tools, gifsicle, jbig2; after the next image rebuild check them. Still not packaged for Ubuntu 26.04: gpac (MP4Box), libultrahdr, a CharLS CLI: build in `tmp/` when needed.
- [ ] Corpus variants that need those tools are already listed in `scripts/make_corpus.py` and are skipped with a message until the tools exist; check the "skipped" lines of its output and make sure none remain.

## 1. Test files (corpus)

Generated by `scripts/make_corpus.py` from `corpuss/` (add photos there, run `just sanitize-corpus`, `just corpus`). Missing variants, per format:

- [ ] JPEG: (12-bit, arithmetic and progressive arithmetic are done), 4:4:0 and 4:1:1 (`cjpeg -sample`), 2x2/1x2/other unusual factors, restart intervals in blocks, multiple scans with spectral selection and successive approximation (`cjpeg -scans`), non-interleaved baseline, 16-bit lossless, CMYK and YCCK with Adobe marker, Adobe RGB, progressive with EOB runs, optimised and standard Huffman tables, extended sequential with 16-bit quantisation tables, truncated and corrupt files, EXIF orientation 1-8 (needs a metadata writer; strip with `scripts/sanitize_corpus.py` stays the rule for the source photos).
- [ ] Lossless JPEG: predictors 1-7 each, point transform, 2-16 bits, RGB and gray, restart intervals.
- [ ] JPEG-LS: near-lossless with several NEAR values, interleave modes none/line/sample, 2-16 bits, restart markers, custom preset parameters (LSE), colour transforms HP1-3.
- [ ] JPEG 2000: lossy at several rates, tiles, precincts, layers, progression orders (LRCP, RLCP, RPCL, PCRL, CPRL), 16-bit, signed samples, JPX features, ICC, subsampled components, with and without MCT, EPH/SOP markers, ROI, truncated codestreams.
- [ ] HTJ2K: files from OpenJPH and OpenJPEG 2.5+, lossy and lossless, RPCL, 16-bit.
- [ ] JPEG XL: VarDCT and modular at several effort levels, progressive, 16-bit and float, gray, alpha, animation (first frame), JPEG recompression, Squeeze, patches, noise, ICC and CICP.
- [ ] PNG: all colour type and bit depth combinations (1, 2, 4, 8, 16 bit gray; palette 1-8; RGB 8/16; GA 8/16; RGBA 8/16), Adam7 interlace, `tRNS` for every type, `gAMA`, `cHRM`, `sRGB`, `iCCP`, `bKGD`, all five filter types and mixed, APNG, truncated and corrupt chunks, large `IDAT` splits.
- [ ] TIFF: CMYK, Lab, YCbCr (subsampled and JPEG-in-TIFF), float 16/32/64 (predictor 3), 1/2/4/12/32-bit integer, planar, palette, CCITT G3/G4, LZW old-style, Deflate with predictor, PackBits, JPEG, tiles and strips of odd sizes, BigTIFF, big-endian, multi-page (first page), `SampleFormat` signed, associated and unassociated alpha, ExtraSamples.
- [ ] WebP: `cwebp` lossy at several `-q`, `-m`, segments and filter settings, lossless with every transform (predictor, colour, subtract green, palette, colour cache), alpha with filtering and quantisation, animated (first frame), ICC, 16383-pixel edge sizes.
- [ ] AVIF: `avifenc` 8/10/12-bit, 4:0:0/4:2:0/4:2:2/4:4:4, lossless, alpha (premultiplied and not), grid, `irot`/`imir`/`clap`, `mini`, ICC, CICP (BT.601/709/2020, PQ, HLG, identity matrix), film grain, `still_picture` vs sequences (`avis`), depth and gain-map auxiliary images, large sizes, every AV1 tool via `aomenc` presets (palette, intrabc, CfL, switchable filters, loop restoration types).
- [ ] HEIF/HEIC: `heif-enc` HEVC 8/10/12-bit, 4:0:0/4:2:0/4:2:2/4:4:4, grid, overlay, alpha, thumbnails, `irot`/`imir`/`clap`, ICC, lossless, uncompressed (`unci`) with all component layouts and compressions, image sequences (`msf1`), `mini`, gain maps (`tmap`), JPEG and J2K payloads, files from phones (strip metadata first).
- [ ] RAW: a few DNG and vendor files, only if a source with a clean licence exists (generate DNG from the photos with `dng_validate`-style tooling, or synthetic Bayer data).
- [ ] BMP: OS/2 headers, V4/V5, top-down, RLE4/RLE8, `BI_BITFIELDS` 16/32, 1/4/8/16/24/32-bit, palettes with fewer entries, embedded JPEG/PNG (`BI_JPEG`), truncated.
- [ ] GIF: animated, transparency, local palettes, interlaced, 87a, disposal methods, odd sizes, comment/application extensions.
- [ ] ICO/CUR: PNG-in-ICO, multiple sizes, 1/4/8/32-bit, AND masks, hotspot.
- [ ] TGA: all types (1, 2, 3, 9, 10, 11), 15/16/24/32-bit, colour-mapped, origin flags, extension area.
- [ ] PNM: P1-P6 ASCII and binary, PAM tuple types, PFM both endiannesses, 16-bit, comments, max value not 255.
- [ ] QOI, farbfeld, Radiance HDR (RLE and flat, XYZE), OpenEXR (all compressions: none, RLE, ZIPS, ZIP, PIZ, PXR24, B44, B44A, DWAA, DWAB; tiled, mip-mapped, deep, multipart, half/float/uint), DDS (BC1-BC7, uncompressed, cube maps, mipmaps, DX10 header), PCX, SGI, PSD (layers, 16-bit, CMYK, Lab), DPX (10/12/16-bit, packing methods), FITS (every BITPIX), XBM, XPM, WBMP, Sun raster.
- [ ] Broken and hostile files: `tests/corpus_hostile.rs` truncates (every 1/8), flips bits and blanks headers of every corpus file in memory and requires no `Error::Panic`; still to do: oversized and zero dimensions, huge allocation claims per format.
- [ ] Larger benchmark set: `just corpus-bench` makes 2048x1536 files; add a 12-16 MP set and a 100 MP edge set once the memory limits are known.
- [ ] Metadata check: `just check-corpus-metadata` (`scripts/check_corpus_metadata.py`, exiftool, deny list of camera, GPS, date and author tags) passes on the committed corpus; run it after every `just corpus`.
- [ ] `scripts/make_test_hevc.py`, `make_test_avifs.py` and `make_test_jpegs.py` produce the older fixtures; fold them into `make_corpus.py` or keep and document.

## 2. Decoders and encoders to write (own code, port, or vendor with patches)

For each: new feature, row in `FORMATS.md`, corpus folder, differential test, fuzz seed. "Replaces" is the dependency that goes away.

### Replace current dependencies

- [x] PNG decoder and encoder (replaced `png`, now a dev-dependency for the differential test): done with `miniz_oxide` as the zlib backend. The encoder writes a palette (1-8 bit, `tRNS` for RGBA) when the image has at most 256 colours and it is smaller. `Encode::PngInterlaced` writes Adam7. Left: AVX2 filters, low-depth gray, own inflate/deflate.
- [x] TIFF decoder and encoder (replaces `tiff`): done, `src/codecs/tiff/`, differential test `tests/tiff_differential.rs` (corpus, files written by the crate's encoder, our encoder read back by the crate), `tests/tiff_variants.rs` + `tests/data/tiff` (tiffcp variants: tiles, predictors, G3 variants, big endian, fill order). Multi-page decode (`Decode::frames`) and encode (`encode_frames`), LZW/PackBits/Deflate encoder (`Encode::TiffWith`) are done (`tests/tiff_encoder.rs`, libtiff `tiffcp` reads the output). `Encode::TiffTiled` writes square tiles and `Encode::BigTiff` writes BigTIFF (strips or tiles). Left: subsampled YCbCr without JPEG, old-style JPEG (6).
- [x] WebP (replaced `image-webp`, now a dev-dependency): own container/alpha/animation code, VP8L decoder and encoder (palette, predictor, LZ77, cache), VP8 lossy decoder and encoder vendored from image-webp under `src/codecs/webp_lossy/` (THIRD_PARTY.md). Left: own VP8 port of libwebp (segments, RD optimisation, filter strength in the encoder), cross-colour transform and entropy image in VP8L, metadata chunks in the encoder, SIMD.
- [x] JPEG-LS (replaces `codecsls`): done, `src/codecs/jpegls/`, `tests/jpegls_differential.rs` (our encoder byte-identical to codecsls for 3-16 bits, 1-4 components; ILV none/line/sample streams from codecsls decode; near-lossless within the bound and identical to ffmpeg's decoder on the corpus). Left: restart markers, mapping tables, colour transforms HP1-3.
- [ ] JPEG 2000 (replaces `openjp2`): port of OpenJPEG (BSD-2-Clause), decoder first (all progression orders, tiles, layers, ROI), then the encoder with the options in `Encode::Jpeg2000`.
- [ ] HTJ2K (replaces `htj2k`): port of OpenJPH (BSD-2-Clause); share the codestream parts with JPEG 2000.
- [ ] JPEG XL (replaces `zune-jpegxl`, `jxl-oxide`): lossless modular encoder and decoder first, then VarDCT decoder; large, consider vendoring `jxl-oxide` (MIT/Apache) with patches as the pragmatic path.
- [ ] JPEG fallbacks (removes `zune-jpeg`, `zune-core` and the git dependency): arithmetic coding, 12-bit, CMYK/YCCK, unusual sampling factors, non-interleaved scans in `codecs/jpeg/dec.rs`; 12-bit in the encoder, restart intervals and non-default arithmetic conditioning in the encoder; reduced-size IDCT for sampling factors the own decoder lacks.
- [x] Lossless JPEG fallback (`jpeg-decoder` removed): the own decoder is the only one now; streams with subsampled components, arithmetic coding or restart intervals that are not whole rows are refused (jpeg-decoder did not handle arithmetic either).
- [ ] Base libraries that will probably stay as dependencies instead of being vendored or ported (decide per case, "we will see"): `pic-scale` (resizing, next to or instead of `fast_image_resize`; add a `resize` backend comparison in `bench/`), `fast_image_resize`, `rawler`, `moxcms` (ICC colour management), `yuvutils-rs` (YUV conversion, compare with our row-wise AVX2 path), `thiserror`. Vendor with patches only when we change them, as with rav1d.
- [ ] Stay dependencies on purpose: `rawler` (RAW), `fast_image_resize` / `pic-scale` (resize), `thiserror`, `dicom-*` adapters, `image` interop. Revisit `miniz_oxide` and `brotli-decompressor` (used by `unci`).

### New formats (`FORMATS.md`, "Not yet")

- [ ] Done: BMP, TGA, PNM/PAM, QOI, farbfeld (`src/codecs/`, feature group `simple`, tests in `tests/simple_formats.rs`). Also done: OpenEXR (scanline and tiled, none/RLE/ZIPS/ZIP/PIZ/PXR24/B44/B44A, ZIP encoder; DWAA/DWAB, deep, multi-part left), Radiance HDR, XPM, XWD, GIF (first frame), ICO/CUR, PCX, SGI, Sun raster, WBMP, XBM, FITS (8/16 bit), DPX, DDS (BC1-BC7), PSD (merged image), AVS. Float images: `FloatImage`, `decode_float`, `EncodeFloat` (EXR, HDR, PFM, FITS BITPIX -32, TIFF float) are done (`tests/float_images.rs`); left: float output for the integer-only paths (JXL, AVIF/HEIF HDR), PNM float for `Decode`, EXR DWAA/DWAB encoder (RLE/ZIPS/ZIP/PIZ/PXR24/B44/B44A/none are done, `EncodeFloat::ExrWith`).
- [ ] Animation: `Decode::frames()` covers GIF, APNG and animated WebP (composed RGBA frames with delays); still to do: AVIF/HEIF sequences, JXL animation, multi-page TIFF, an iterator instead of a `Vec`, the loop count on decode (`animation_loops` reads it from the bytes). Animated encoders: GIF, APNG and animated WebP (`imgalifier::encode_frames`, delta rectangles); left: dispose/blend selection (animated lossy WebP is done: `encode_frames` with `Encode::WebpLossy`).
- [ ] HEIF/AVIF: HEVC inter prediction (P/B slices), image sequences, `tmap` gain maps, thumbnails and auxiliary images as API, 16-bit output, YCgCo-Ro and ICtCp, other payloads (AVC, VVC, J2K), an AV1 encoder (large; possibly port of rav1e or SVT-AV1 pieces) and an HEVC encoder for HEIC output.
- [ ] Metadata: `imgalifier::metadata(bytes)` returns raw EXIF, ICC, XMP and the EXIF orientation for JPEG, PNG, WebP, TIFF/DNG, JPEG XL and HEIF/AVIF (`src/metadata.rs`, fixtures in `tests/metadata`); still to do: ICC of JXL codestreams, JP2 boxes, PSD resources, GIF/BMP/TGA extension areas, returning the metadata next to the pixels, writing it in the encoders (`embed_metadata` does JPEG, PNG and WebP as a post-processing step), parsed EXIF (done: `Exif::parse`; still to do: MakerNotes and writing it back), ICC-based colour management, CICP.
- [ ] DICOM: the container itself is out of scope, keep `dicom` (transfer syntaxes) and `dicom_rs` adapters; add the near-lossless JPEG-LS and every other lossless transfer syntax to the matrix.
- [ ] Higher bit depth output for HEIF/AVIF (10/12-bit decoded as 8-bit RGBA today), float images are `FloatImage` now (`decode_float`); `Decode::run` still clamps them to 16 bit.

### Performance (SIMD, "tricky" optimisations)

- [ ] SSE4.1 middle level and NEON (aarch64) behind the existing dispatch; kernels in order: YUV to RGB, IDCT, upsampling, forward DCT, CDEF, Wiener, PNG filters, inflate copy loops.
- [ ] AVX-512 where it pays off (VNNI for CDEF/Wiener, large copies).
- [ ] Huffman and arithmetic decoding: multi-symbol lookup tables, bit-reader refill tricks (JPEG, JPEG-LS, WebP, PNG inflate).
- [ ] DCT-domain operations without full decode: scaling by 1/2, 1/4, 1/8 exists for baseline and progressive; add lossless rotation/flip (jpegtran style), crop on MCU boundaries, recompression.
- [ ] HEVC: CABAC renormalising several bits at a time, zero-coefficient shortcuts in the inverse transform, SIMD for intra prediction and deblocking, WPP and tile threading.
- [ ] AV1 (rav1d): frame and tile threading for stills, replace `parking_lot` and `atomig` with std types, prune unused C-API wrappers; more kernels (inverse transforms, intra prediction, MC are the hot ones for stills).
- [ ] Multi-threaded decode and encode for all big formats (strips of TIFF/PNG, tiles of J2K, groups of JXL), controlled by `Limits::max_threads` and the `threads` feature.
- [ ] Memory: decode into caller buffers, 8-bit pictures stored as `u16` in HEVC, avoid copies at the `Image` boundary, streaming decode for huge PNG/TIFF.

## 3. Comparison tables and benchmarks (`bench/`, `FORMATS_MATRIX.md`)

- [ ] Encoder matrix (new section or file): for every format and variant, encoders (`jpeg-encoder`, `mozjpeg-rs`, `zenjpeg`, `png`, `tiff`, `image-webp`, `jxl-encoder`, `openjp2`, `htj2k`, `codecsls`, imgalifier, C references) with output size, encode time, and whether imgalifier decodes the result and with what pixel difference. `bench/` already has most encoders wired for timing.
- [ ] More decoder columns once available: libheif and libavif through `libheif-rs` and `libavif` bindings as C references (container has `libheif-dev` and `libavif-dev`; needs bindgen and clang), `zune-heic`, `avif-parse` + rav1d, `zune-image` crates (`zune-png`, `zune-bmp`, `zune-qoi`, ...), `jpeg-encoder`, `zenjpeg` decode, `jxl-oxide` per feature, `exr`, `gif`, `bmp`/`tga`/`qoi` crates, `rawler`, `libjpeg-turbo` (`turbojpeg`), CharLS, OpenJPEG, libjxl (`c-reference` feature of `bench/`, build with `just setup-ref` style recipe, OpenJPH needs `ext/OpenJPH`).
- [ ] Show more than yes/no: for lossless formats require bit-exact (flag any `diffN` as a finding), for lossy formats report PSNR or SSIMULACRA2 against the original photo (the bench already depends on `ssimulacra2`), and decode time per decoder.
- [ ] Matrix cells for both test sizes are merged as `a / b`; keep that but add a per-file detail view or a TSV next to the markdown for tooling.
- [ ] CI-friendly mode: `just matrix` fails when a lossless decoder differs from its reference or a previously passing cell becomes `no`; store the last matrix and diff.
- [ ] Bench the `corpus-bench` set per format against the Rust alternatives with `just bench-codecs`, commit nothing large, put summary tables in `results/` (gitignored) and the interesting numbers in `README.md`.

## 4. Tests, fuzzing, quality

- [ ] `tests/corpus_round_trip.rs` decodes every 61x37 corpus image and runs it through every lossless encoder (decode, encode, decode: same values); `tests/corpus.rs`: channel count and bit depth are checked against `manifest.tsv` now (deliberate deviations listed in the known-failures file; 16-bit HEIF/AVIF output will remove most); still to do: pixel-exact against the source for lossless formats (needs the source master saved or regenerated deterministically), and round trip: decode, encode, decode for every encoder.
- [ ] Differential tests for each AVX2 kernel exist for CDEF, Wiener and the colour conversion; add the same for the JPEG kernels in `codecs/jpeg/simd_x86.rs` (dedicated fuzz targets `fdct`, `idct`, `ycc`).
- [ ] Fuzz targets per codec (JPEG progressive, lossless, JPEG-LS, J2K, PNG, TIFF, WebP once ported) beyond the generic `decode`; seed with `just fuzz-seeds`; run longer than an hour per target in CI.
- [ ] Miri or sanitizer runs for the `unsafe` blocks outside `vendor/` (each has a `SAFETY` comment, `undocumented_unsafe_blocks` is on).
- [ ] The known failures in `tests/corpus_known_failures.tsv` are the first bug list (planar, CMYK, palette and 1/2/4-bit TIFF fixed): TIFF float (32-bit samples are reduced to 16 bit, by design).
- [ ] CI: GitHub Actions for `just test`, `just clippy`, `just check-no-c`, each feature alone, MSRV (1.92), `cargo +nightly fmt --check`, a short fuzz run, and a matrix refresh job that needs the encoders image.
- [ ] `cargo package` check once the zune git dependency is gone (crates.io is a late concern).

## 5. Docs and housekeeping

- [ ] `README.md` examples are not compiled; turn them into doc tests (needs a small embedded image or `no_run`).
- [ ] Per-feature documentation on docs.rs (`#[cfg_attr(docsrs, doc(cfg(...)))]`), crate-level docs listing features.
- [ ] `LICENSE` section 5 (dependency licences) is stale for the merged feature set: run `python3 -I scripts/dependency_licenses.py` and paste, add the `frey-image` dependencies (jpeg-decoder, png, tiff, image-webp, codecsls, openjp2, htj2k, zune-jpegxl, jxl-oxide, rawler, fast_image_resize, dicom-*).
- [ ] `THIRD_PARTY.md`: add each new port and vendored crate with commit, licence text under `licenses/`, and patches under `patches/<name>/` with a README like `patches/rav1d/README.md`.
- [ ] `scripts/vendor_rav1d.sh` is not wired to rustfmt on purpose (`#[rustfmt::skip]` on the module); keep new vendored trees the same way.
- [ ] Rename the files of `corpuss/` automatically in `sanitize_corpus.py` (`photo_NN`) so dates in camera file names never reach the repository.
- [ ] Decide the public module layout: `codecs::heif` and `codecs::avif` are public today for the pipeline API; document which of `codecs::*` are stable.
- [ ] Update `CHANGELOG.md` per iteration.

- JXL: jxl-oxide allocates up to 1 GiB while parsing damaged headers (found by `tests/corpus_alloc.rs`, byte 10-17 of the header), before `Limits` can be applied. The test skips JXL until this is fixed upstream or the header is pre-validated.
