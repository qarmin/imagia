# TODO

Only work that is not done yet (rules in `CLAUDE.md`, decisions in `docs/DECISIONS.md`, format status in `docs/FORMATS.md`, what was verified and measured in `docs/results/VERIFICATION.md`, decoder comparison in `docs/results/FORMATS_MATRIX.md`, other implementations in `docs/COMPARISONS.md`). Corpus files come from `scripts/make_corpus.py`; items marked "(tool)" need a program the container lacks (`MP4Box`, `libultrahdr`, CharLS CLI, `dng_validate`, `img2sixel`), build it in `tmp/tools/`.

## Verify (code exists, never built or never compared with a real reader)
- `Encode::Avif`: read by libavif (`avifdec`) on one photo only; check libheif, Chrome and a 10-bit file against another reader.
- CI job `external-tests` and `scripts/install_external_tools.sh`: never run on a GitHub runner; check the apt package names, that `magick` (ImageMagick 7, the AppImage download) and `avifgainmaputil` (libavif tools) exist there, and that OpenJPH and libjpeg-turbo 3 build in time.
- `scripts/make_psd_oiio_fixtures.sh`: its steps were run by hand, the script itself was never run end to end.
- CI jobs `test`, `test-std-threads` and `verify` (nextest): never run on a GitHub runner; check the wall time against the 2 minute target on 2-4 cores and that the filter `test(threading) | test(threads)` of `test-std-threads` matches the thread tests.

- KTX `Decode::frames` and `Decode::frames_float` (`ktx.rs` `decode_pages`, `decode_pages_float`): the layout of mip levels, cube faces (KTX 1.1 per-face `imageSize`), array layers and depth slices is only checked with hand-built KTX 1.1 and our own KTX 2.0 mip files; compare with `ktx extract` / libktx on a cube map and an array texture.
- WebP lossy `Decode::partial` of multi-partition files (`webp_lossy/mod.rs`: missing or damaged residual partitions are concealed by prediction without residuals; the encoder's multi-partition output only read back by our decoder): compare with a `cwebp`-written multi-partition file (needs the libwebp API) and `dwebp` on a truncated one.
- OpenEXR `Decode::partial` (`exr/mod.rs`: a cut file or a damaged offset table is rebuilt by scanning the chunks, a chunk failing to unpack is left black; scanline and tiled single-part files tested with the corpus, multi-part and deep files only use the table): compare with a file damaged by another tool and OpenEXR's reconstruction (`exrcheck`).
- JPEG 2000 `Decode::partial` (`j2k_own/decoder.rs`, `codestream::parse`: tiles after a damaged tile-part are gray, a failing tile is gray, a bad packet ends its tile): tested with own tiled files only; compare with `opj_decompress -allow-partial` on a truncated file.
- JPEG XL `Decode::partial` (skipped groups of truncated modular and VarDCT files; tested with own encoder files only): compare with a truncated `cjxl` file against libjxl's progressive output.
- DDS `Decode::frames` (`dds.rs` `decode_pages`): storage order per array slice, cube face and mip level, volume mips per level and depth slice; checked with corpus files and a hand-built volume only, compare with Pillow/texconv on a cube map and a volume with mips.
- Phase One IIQ (`phase_one.rs`): the Sv2 right shift when `l > n` (floor or truncation), precision codes beyond 12 or below 3, Sv2 field lengths outside 3 to 7, IIQ L/S lengths above 12 bits, the black corrections `0x223`/`0x225` and the developed picture against LibRaw.
- Kodak DCR white balance (`kodak_dcr.rs`): compare the multipliers of tag `0x0848 + 0x03FC` with LibRaw's.
- Detection of TIFF-based raw files by content (`format.rs` `is_camera_raw`): run it over a wide non-raw TIFF corpus for false positives.
- Canon sRAW (`canon_sraw.rs`): exact match on LibRaw's RGB beyond the 6D file, the chroma centre of the 7D, 60D and 50D files, ColorData versions 4, 5 and 8, LibRaw's gains `k_R`/`k_B`, the white level.
- Lossless CR3 (`crx.rs`, `cr3.rs`): files of other bit depths than 14, the `FF11`/`FF12` (codec version 2) header layout, files with more than two tiles or tile rows, the white balance of the R10 and R50 V against LibRaw's.
- `Decode::partial` of HEIF/AVIF grids (`heif/decode.rs` `decode_grid`: failing tiles gray and opaque; tested with a cut HEIC file only, no AVIF test, no libheif comparison).
- DDS `Decode::partial` of `frames` and BC6H `run_float` (`dds.rs` `decode_pages`, `tests/all/dds_partial.rs`): own files only.
- PSD `Decode::partial` with damaged mode, resource or layer section lengths (`psd.rs` `find_image_data`: raw data as the exact file tail, an RLE row count table ending at the file end; `tests/all/raster_partial.rs`): own corpus files only, a palette (indexed) file is not covered by the test.
- `Decode::partial` of QOI, farbfeld, PNM (also ASCII P1-P3 and PFM: missing or bad values become zero, white for bitmaps, too large values the maximum), TGA, DDS, PSD (`tests/all/raster_partial.rs`) and JPEG-LS (`jpegls/decode.rs`: rows before a cut or bad code kept, a damaged restart interval skipped, `tests/all/jpegls_partial.rs`): checked on cut or damaged own files only, not with files damaged by another tool or CharLS output.
- KTX `Decode::partial` (`ktx.rs` `zero_padded`: cut pixel data of KTX 1.1 and stored KTX 2.0 files completed with zeros, zlib levels keep the inflated prefix and Zstandard levels the whole blocks before the cut (`zstd::decompress_partial`), a missing image size or level index ignored; `tests/all/ktx_files.rs`): own and hand-built files only.
- `Error::kind` (`error.rs`, keyword classification of `Corrupt` messages; `tests/all/error_kind.rs` PNG only): check other codecs word truncation, checksum and header errors recognisably.
- `Decode::run_report` (`report.rs`, `Extent` of a cut non-interlaced PNG, QOI, farbfeld, binary PNM, DDS (first level only), top-down TGA, top-down BMP, a damaged TIFF strip, a damaged sequential JPEG, a cut lossy WebP and a cut lossless WebP, a cut top-down RLE BMP, a damaged JPEG 2000 tile-part, a cut DDS, a cut PSD): tested on these only (`tests/all/decode_report.rs`); the verdicts of other formats depend on their strict checks.
- GIF `Decode::partial` skipping unknown bytes and damaged extension blocks before an image, repairing an empty or off-screen descriptor, a missing colour table and a bad LZW code size (`repaired_frame`) and a cut colour table (`blank_screen`, also `frames` before the first image: `Frames::blank_frame`) (`gif.rs`, `tests/all/gif_local_palettes.rs`): own files only.
- PNG `Decode::partial` resync after a damaged chunk length (`png/mod.rs` `Chunks::find_chunk`, invalid filter type continued in `decode_pixels`, `tests/all/png_resync.rs`): own files only, compare with a file damaged by another tool.
- PNG `Decode::partial` with a missing or damaged IHDR (`png/mod.rs` `guess_header`: 8-bit, shortest row length whose every row starts with a valid filter type; RGB wins ties against RGBA/gray): own files only, `tests/all/png_resync.rs`.
- TIFF `Decode::partial` with an entry count beyond the file, a cut entry table or a damaged first IFD offset (classic or BigTIFF) or a damaged link to a later page (`Ifd::scan_next`, hand-built two-page file) found by `scan_directory` (`tiff/ifd.rs` `parse_with`, `tests/all/tiff_partial_ifd.rs`): own files only.
- WebP `Decode::partial` resync at the next known chunk after a bad header or size, damaged ALPH dropped, damaged VP8X/ANMF headers of animations (canvas from the frame rectangles, frame size from the bitstream, a failing frame skipped) (`webp.rs` `riff_chunks`, `frame_bounds`, `tests/all/webp_resync.rs`): own files only.
- JPEG `Decode::partial` resync at the next RSTn marker after a Huffman error (`dec.rs` `decode_sequential`, `Bits::find_restart`) and skipping damaged APPn/COM segments (`Parser::next_known_marker`), a missing SOI and Annex K quantisation tables for a missing DQT (`read_header`, `Stream::default_missing_quant`): own files only, compare with a libjpeg-damaged file; a cut progressive file keeps its decoded scans (`cut_progressive_file_keeps_the_decoded_scans`), a progressive scan that fails to decode or whose header is damaged is skipped with the refinement scans of its components and later scans continue (`collect_coefficients`, `Parser::next_scan_lenient`, `damaged_progressive_scan_header_does_not_stop_the_later_scans`).
- `Decode::size_hint` for a JPEG without SOF (`decode_without_frame` in `jpeg/mod.rs`, `Assumed` in `dec.rs`, `tests/all/carve_partial.rs`): own files with the SOF segment removed only; a stream cut by a real damage and the sampling guess on a file from another encoder are unchecked.
- `Decode::partial` carving (`decode.rs` `carve_offsets`, `tests/all/carve_partial.rs`): the largest picture decoded from a later signature when the start is unknown or fails; own files only, an EXIF thumbnail is taken when the main image start is destroyed.
- Own maker readers: Nikon prefix codes of categories never seen (lossy 12-bit: 11 and 12; lossy 14-bit: 12 to 14; lossless 12-bit: 10 to 12; split table: 10 to 12 and their dropped bits; find samples with large jumps and run `scripts/nef_prefix_codes.py`), 14-bit NEF with a split row (refused), Sony ARW lossless JPEG tiles (compression 7), unknown TIFF CFA files, and the rules resting on few files listed in `docs/results/VERIFICATION.md`.
- Own raw decoder: `scripts/verify_raw_libraw.py` in CI; whether our DCT decoder or LibRaw's differs from libjpeg-turbo on the 12-bit DCT DNG files of two Blackmagic cameras; colour error against real chart shots; non-square CFA patterns in `tests/all/raw_own.rs`; a meaningful run of the `raw_own` fuzz target.
- Layouts written from memory, compare with real files or another reader: `pix` (needs ImageMagick newer than 7.1.2-18 or a real file), Degas STE palettes, TIFF old-style LZW (libtiff-written file in `tests/data/tiff`), HDR XYZE against a real file, MakerNote parsing against camera files.
- DICOM YBR_PARTIAL_420 (`dicom.rs` `decode_native_subsampled`): the 2x2 block sample order; dcmtk refuses native 420 frames (the photometric is only valid for MPEG), so it needs an MPEG-2/H.264 file or another reader; JPEG-compressed frames with the YBR_PARTIAL photometrics are not converted.
- BC7 encoder modes 0, 2, 4, 5 and 7 (`bcn_enc_subsets.rs`, `bcn_enc_alpha.rs`) and the BC6H modes 0 to 9 and 11 to 13 (`bcn_enc_bc6h.rs`): decode a written file with Pillow or bcdec (only our own decoder checked it). Signed BC6H (`EncodeFloat::DdsBc6hSigned`): only a one-region/two-region sample read by Pillow (clamped to 8 bit, matches); compare with bcdec and a DirectX reader on negative values.
- DNG `MapTable`, `DeltaPerRow`, `DeltaPerColumn` (`opcodes.rs`): table index rounding of the normalised value and the delta units against Adobe's reference SDK; only hand-built lists tested.
- DNG `WarpRectilinear` (`warp.rs`, applied in list order with `TrimBounds`): the coefficient formula, the normalisation radius (farthest corner) and the pixel centre convention against the Adobe SDK; only an identity and a scaling test.
- DNG `WarpFisheye` (`warp.rs` `warp_fisheye`, opcode 2): the `atan` radius polynomial `atan(r)*(k0+k1 t^2+...)/r` is from memory of the Adobe SDK; only a hand-built list tested.
- DNG planar LinearRaw (`dng.rs` `read_image`, PlanarConfiguration 2, one chunk list per plane): only a hand-built uncompressed file tested.
- DNG `CFAPlaneColor` (`dng.rs` `build_cfa`): the pattern values index the plane colour list; only a hand-built file tested.
- DNG `TrimBounds` (`develop.rs` `develop`): crop of the developed picture from list 3 before `DefaultScale`; only a hand-built file tested, compare with the Adobe SDK.
- DNG `DefaultScale` (`develop.rs` `develop`): the developed picture is resized with Lanczos3 by the factors; only a hand-built file tested, compare the output size with LibRaw/Adobe on a non-square pixel DNG.
- DNG floating point and 32-bit integer samples (`samples.rs` `wide`, `dng.rs`): the floating point predictors (3, 34894, 34895, byte plane order and step) and the default white level of 1.0 for floats, against a file from the DNG SDK or Lightroom (HDR merge) and a LibRaw rendering.
- KTX 2.0 writer (`ktx.rs` `encode2`, `encode2_float`, `Encode::Ktx2`/`Ktx2Zlib`/`Ktx2Zstd`/`Ktx2Mips`, `EncodeFloat::Ktx2`/`Ktx2Mips`): only read back by our own decoder; check with `ktx info`/`ktx validate` or another reader (data format descriptor, level alignment, level order of the mip chain).
- Zstandard encoder (`zstd/enc.rs`, `zstd/huff.rs` Huffman literals with direct and FSE coded weights, one and four streams, sequence tables fitted to the data, one repeated symbol or repeated from the previous block, treeless literals reusing the previous Huffman table, TIFF 50000 and KTX 2.0 scheme 2): read by the `zstd` tool (also the Huffman literals) and libtiff's `tiffcp`; no KTX reader other than ours has read a Zstandard level yet.
- KTX 2.0 block writer (`Encode::Ktx2Block`/`Ktx2BlockZstd`, `EncodeFloat::Ktx2Bc6h`, `Encode::Ktx2Astc` (vkFormat 157 + 2 per footprint, +1 for `srgb` with transfer function 2, colour model ASTC 162, one 128-bit sample, all from memory), `Encode::Ktx2Etc1` (blocks of ETC1 individual mode or ETC2 T, H and planar mode, chosen by error, the bit layout and the bits forcing the mode only read back by our decoder; with `alpha`: `ETC2_R8G8B8A8` vkFormat 151, EAC alpha block plus ETC1 block, DFD samples ETC2_ALPHA channel 15 then ETC2_COLOR 2, from memory), `Encode::Ktx2Etc2A1` (`ETC2_R8G8B8A1` vkFormat 149/150, differential, T, H and planar punch-through blocks, DFD samples ETC2_COLOR 2 and ETC2_ALPHA 15 with the linear bit, from memory), `Encode::Ktx2Eac` (vkFormat 153 to 156, ETC2 model 161, samples EAC_R 13 and EAC_G 14, signed flag with limits -1023 and 1023, from memory) (colour model ETC2 161 with sample channel 2 from memory), the `srgb` flag of `Ktx2Block`/`Ktx2BlockZstd`/`Ktx2Etc1` (vkFormat +1, transfer function 2), `ktx.rs` `encode2_blocks`/`encode2_bc6h`/`encode2_etc1`/`block_dfd`; colour model numbers BC1A 128 to BC7 134 and the BC6H sample flags and limits from memory of khr_df.h): data format descriptor of the BC models (sample offsets and channel ids) level alignment and mip chain only read back by our decoder (which ignores the descriptor); check with `ktx validate`.
- ASTC encoder (`Encode::Astc`, `astc/enc.rs`, partitions in `astc/enc/part.rs`): only decoded by our own decoder; decode a written file with `astcenc -dl` and compare.
- VTF (`vtf.rs`): RGBA16161616, RGBA16161616F, ATI1N, versions 7.0/7.1, volume textures with mips.
- PSD 32-bit ZIP with prediction (`psd.rs` `undo_prediction`) and PSB files with `Lr16`/`Lr32` blocks: no sample file.
- HTJ2K `Encode::Htj2kLossyRefined` (`ht_enc.rs` `encode_block_refined`, `tests/all/htj2k_openjph.rs`): decodes identically in our decoder and OpenJPH master (`scripts/build_openjph.sh`); the packaged OpenJPH 0.26.0 `ojph_expand` decodes the significance propagation pass differently (differences up to 36 grey levels), find out which side the standard supports (OpenJPEG has no HT encoder to compare, Kakadu).
- Our writers read by another program: `Encode::Dng` (`dng_validate`; LibRaw and exiftool read it and the mosaic matches the source), `Encode::HeifJpeg` pixels (needs a libheif with libjpeg; `HeifUncompressed` is read exactly by libheif's built-in codec).
- Readers checked only against hand-built files: TIFF planar YCbCr with subsampled chroma planes, `decode_gain_map` on Ultra HDR JPEG and HEIC (AVIF `tmap` files of `avifgainmaputil combine` decode to the alternate picture), `decode_thumbnails`, `decode_auxiliary_images`, `encode_ultra_hdr_with` gain map thumbnails.
- JPEG 2000 Part 2 dependency array layout, reversible rounding and the dropped DC level shift against T.801 or a Kakadu-written stream.
- JPEG-LS point transform (`decode_scan` `shift` and `encode_jpegls_point_transform`, the encoder is read back only by our decoder; decoded samples are shifted left, coded MAXVAL is 2^(P-Pt)-1 unless an LSE type 1 gives it; refused with mapping tables and HP transforms): decoder tested on a hand-patched stream, check against T.87 (A.? and C.2.4.1.1) and a reader that supports it.
- JPEG-LS LSE type 3 layout against T.87 C.2.4.1.3, also written by `encode_jpegls_mapped` (read only by our decoder; CharLS decodes mapping tables of its own files).
- 12-bit JPEG `transform_jpeg`/`crop_jpeg` (`transform.rs`, written as SOF1 with the source precision): checked against the pixel transform only, not against `jpegtran` of a 12-bit libjpeg build.
- 12-bit CMYK JPEG (`encode_jpeg_cmyk16`, `decode_jpeg_cmyk16`): only read back by our decoder; check with libjpeg (12-bit build) or another reader.
- JPEG 2000 predictable termination (style 0x10, `mq::Encoder::finish_predictable`): decoded by our decoder and OpenJPEG, never checked with a decoder that verifies the predictable termination pattern (OpenJPEG ignores it).
- PNG `Raw profile type exif`/`APP1` text chunks (`meta/png.rs` `raw_profile_exif`, tEXt, zTXt and iTXt, read for orientation when stripping and for `metadata().exif`): checked only against a hand-built chunk; compare with a real ImageMagick-written file.
- JPEG XL `brob` Exif boxes (`meta/jxl.rs` `brob_exif`, orientation kept when stripping, `metadata().exif`): checked only against a hand-built stored-block Brotli stream; compare with a file from `cjxl`/exiftool with compressed metadata.
- `resize_nearest`, `rotate`: the 90/180 degree equality with exact rotations relies on float rounding.
- CI workflow `.github/workflows/ci.yml` never ran (corpus files must be in the repository); CI jobs `miri` and `fuzz-smoke` and `just miri` (check the filters match unit tests, Miri may reject some intrinsics).
- HEVC in-loop filters in bands (`filters::deblock`/`sao` with `threads`, `for_each_edge_band`): run `tests/all/threading_heif.rs` with `IMAGIA_BIG_HEIC` (a HEIC of 4 megapixels or more).
- `examples/thread_scaling.rs`: run on large files of each format, check speed-ups and that results agree.
- `bench/src/resize_suite.rs` (`just bench-resize`): build it; check `ResamplingFunction::{CatmullRom, Bilinear}`, the `resize_plane8`/`resize_rgb8` signatures and that `Filter` is exported at the crate root (expect PSNR 99 against `fast_image_resize`).
- `bench/src/encode_suite.rs` (`just bench-encoders`): build it; check `png::Compression::{Fast, High}`, `TiffEncoder::write_image_with_compression` and `WebPEncoder::encode` signatures, that the JPEG-LS, JPEG 2000 and HTJ2K rows are lossless for 8-bit RGB and the "imagia decodes it" column is bit-exact.
- `just install <ip>` and `just test-perf <ip>` (cli): never run against a real machine over ssh (architecture detection, `scp -O` into `~/.cargo/bin`); `imagia bench` on a real armv7 board (only run under `qemu-arm` so far).
- `png::filter::sse2` (inverse Sub/Average/Paeth, `sub_narrow`, `paeth_forward`): check the intrinsics compile without `unsafe` warnings and measure against the scalar loops on large RGB and grayscale PNGs and the encoder.

## Damaged files (recovery for tools like czkawka)

Goal: a file checker and recovery path for czkawka (PR qarmin/czkawka#2130) that uses this crate instead of the `image` crate's decoders, reading as much of a damaged file as possible.
- Recovery report: `DecodeReport::extent` (valid leading rows, `report::record_rows`) is reported by PNG without interlacing, QOI, farbfeld, binary PNM, top-down TGA, top-down BMP (also RLE), TIFF (rows before the first failed strip or tile row), lossy WebP (rows before the first macroblock row with a failed header or residual partition) and JPEG 2000 (tile rows before the first missing, cut or failing tile) and sequential Huffman JPEG (leading MCU rows before the first failed MCU; a file merely cut is decoded by default with zero padding so it is only `Tolerated`) only. PSD (rows of the last plane; planar data) also. Other codecs still have to call it (progressive JPEG, bottom-up BMP and TGA, other simple rasters), plus a per-block or per-row validity mask, first error offset, count of skipped chunks/segments.
- Resynchronise instead of stopping at the first error. JPEG: resync at RSTn markers inside a damaged progressive or multi-scan scan (a cut progressive file keeps the scans decoded before the cut, a failing scan or bad SOS is skipped and later scans continue, a single sequential scan resumes at the next RSTn marker and a bad APPn/COM segment or garbage between segments is skipped already). PNG: a bad chunk length is resynchronised at the next chunk with a valid CRC, rows before a deflate error are kept and an invalid filter type leaves its row as stored already. GIF: unknown bytes, a damaged extension, an empty or off-screen image descriptor, a missing colour table and a bad code size are repaired already; a colour table cut by the end of the file gives a screen of the first entry already; damaged interlace/size fields inside the screen are not recovered. WebP: a bad chunk header or size is resynchronised and a damaged ALPH chunk leaves the picture opaque already; a damaged VP8X (missing, flag cleared, canvas too small) and a damaged ANMF header are recovered already. TIFF: a bad entry value is skipped and a count beyond the file is clamped already; an entry cut by the end of the file and a failing later page are tolerated and a damaged first IFD offset or a damaged link to a later page is recovered by scanning for a classic or BigTIFF directory already. BMP: damaged RLE runs.
- Missing headers: decode pixel data from caller hints or guessed values (PNG: a missing or damaged IHDR is guessed already for 8-bit non-interlaced files, 16-bit, low depth and interlaced files and RGB against RGBA of equal row length need caller hints; JPEG without SOF is decoded with `Decode::size_hint` already (missing SOI, DHT and DQT fall back to the Annex K tables; the sampling is tried as 4:2:0, 4:4:4, 4:2:2; progressive, 4-component and 12-bit files and PNG are not); JFIF or EXIF thumbnail as fallback), files with overwritten first bytes or a wrong extension, wrong-format files whose start is intact but whose header is damaged (carving of a later PNG, GIF, JPEG, WebP, QOI, farbfeld, PSD or DDS signature after unknown or failing leading bytes is done; other formats and a signature inside an intact file are not carved).
- More formats under `partial`: JPEG 2000 (a damaged tile is gray as a whole, a cut inside a tile keeps the packets read; no per-resolution or per-layer concealment of a damaged packet), HEIF/AVIF (a grid tile that fails is gray and opaque; a single coded image, overlay and `unci` tiles still fail as a whole, a damaged HEVC/AV1 slice is not concealed) and the other simple layouts (QOI, farbfeld, PNM, PFM, TGA, DDS (also `frames` with mips, cube faces and volumes: levels after the cut dropped, the cut one zero filled, BC6H float too), PSD, ASCII PNM and PFM are done: cut pixel data only; a damaged QOI/RLE stream is not resynchronised, PSD header sections are not recovered).
- Options beyond `partial`: a damage limit by skipped units (`DecodeReport::is_repairable` covers the recovered row fraction only); `DecodeReport::fill_unrecovered` fills rows after the extent only, codecs that conceal damage themselves (gray tiles, black chunks) do not take a mode; `Decode::anomalies` lists every anomaly for PNG, JPEG and TIFF only (all bad CRCs, trailing data, missing IEND, each scan's restart count, every value or strip outside the file), other formats give the first one: split the box checks in `codecs/strict.rs` the same way.
- Repair output: write the recovered picture back as a valid file of the same format (lossless re-encode; JPEG via `transform_jpeg` without recompression, keeping metadata).
- Tests: the damage test (`tests/all/damage_partial.rs`, cuts, bit flips, zeroed and deleted ranges, swapped header bytes over the 61x37 and small corpus files) only checks that `partial` never panics or hangs; still missing: a check that the report extent is correct and the recovered amount does not drop below a per-format baseline (needs the report extent), larger files, a fuzz target for `partial` and the report.
- For czkawka: a cheap check-only mode (container walk plus decode into a discarded row buffer, no full image) (`Error::kind` exists, but damage kinds are guessed from the message text; codecs should report them explicitly).

## Format and extension lists for file finders (czkawka)
- `Format::Raw::extensions()` lists 23 extensions (rwl checked with the Leica samples); check dcs, crw, ari, cap (no sample) and the other extensions `rawler` reads against sample files and add those that decode.
- Extension aliases: ImageMagick-written files already match the table for 63 extensions (`tests/all/format_list.rs`, covering dib, cur, icb vda vst, the PNM family, psb, jp2 j2k j2c jpc, fits, dpx, cin, psd, miff, mat, pcx sgi ras xbm xpm xwd and more); still unchecked against real files from another writer: jfif ljpg jls jpx jph jhc hif avifs, the camera raw extensions, rle bw rgbe xyze icns fit cut xcursor pic rla msp ktx ktx2 vtf pat gbr pkm astc fli flc nrrd nhdr urle pix als iff lbm tim scr koa kla aas dd jj sc2 mac pntg macpaint img pi1-pi3 pc1-pc3 neo, and `ico`/`cur` frame handling.

## Camera RAW (own decoder, `docs/FORMATS.md`)
- Drop `rawler` and its LGPL note from `LICENSE_THIRD_PARTY` once every format in the README table is covered by the own decoder; until then `Decode` fuzz targets keep skipping `Format::Raw`. Look at the colour estimate of the Sony RX10M2, RX1R and Epson R-D1 files, further from LibRaw than rawler's.
- DNG gaps: samples of more than 16 bits keep only 16 bits of precision and no headroom above the white level (the mosaic holds `u16`; JPEG XL compressed float tiles are refused), CFA colours other than RGB (the pattern is developed only when RGB) and non-rectangular layouts (`CFALayout` 2 to 9, refused with an error now, `dng.rs` `build_cfa`), four-colour `ColorMatrix`/`ReductionMatrix`, `OpcodeList1` beyond the two bad pixel fixes, from lists 2 and 3 everything but `MapPolynomial`, `MapTable`, `GainMap`, `FixVignetteRadial`, `ScalePerRow`/`ScalePerColumn`, `DeltaPerRow`/`DeltaPerColumn`, `WarpRectilinear`, `WarpFisheye`, `TrimBounds` (`WarpRectilinear2`, bad pixel fixes), three calibrations (DNG 1.6), `ProfileHueSatMap` and tone curves, enhanced, depth and semantic IFDs, `Decode::partial` past a bad Huffman code in lossless JPEG; real files for JPEG XL tiles, `GainMap` (Android), `MaskedAreas` and `BlackLevelDeltaH/V`.
- Developing: an edge-aware demosaic (AHD/RCD/Markesteijn style), highlight reconstruction, noise reduction, `BaselineExposure`, exposure/white balance/tone options, less memory than a whole-image `f32` plane, SIMD, threads beyond the final pass; compare sharpness and colour with LibRaw and `rawler` on a chart shot.
- Maker formats still missing: compact CR3 with more than one row of tiles or the per-line quantisation flag (bit 27 of `FF03`; no sample), CR3 of other bit depths or encodings (roll burst `CSI_*.CR3`, encoding 3), dual pixel, CRM, CRW; Nikon small NEF (needs a published or file-borne luma curve), the D1X, the D5 second code table, the High Efficiency NEF of the Z50, Z5 and Z6 III (compressed tag without a `0x96` tag); the remaining older compressed ARW samples (rerun `just verify-raw`), SR2/SRF and the encrypted SR2 directory; compressed Olympus ORF (neither orf-cleanroom nor the patents specify the codec, `docs/FORMATS.md`; needs an implementer not exposed to the reference decoders' code) and the new-style ORF levels and colour (`ImageProcessing` `0x2040`: `WB_RBLevels`, `ColorMatrix`, `BlackLevel2`); Fujifilm compressed RAF, SuperCCD SR F700, HS10, S2 Pro orientation; Samsung SRW 32770 with short data, 32772, 32773 and the EX2F colour; Kodak DCR/KDC other than the EasyShare Z and P files (DC50 compression 32867, DC120 and others) and the DCR colour matrices; Hasselblad FFF; Phase One RAW 1/2 and IIQ L16 (`RawFormat` 1, 2, 8); ARRI ARI; the Sony A100 ARW.
- Colour of maker formats: calibrated matrices (needs a compatibly licensed source or CC0 chart shots per camera); the preview estimate for previews rotated by the camera and letterboxed ones.
- Metadata: rebase MakerNote offsets so the rebuilt EXIF of TIFF based raws can keep it; a CR3 sample with GPS; a `Decode::raw_preview` test with a real preview; RAF previews with their EXIF orientation.
- Performance: compact CR3 is slower than LibRaw (subband entropy decoder); single-strip lossless JPEG (CR2), NEF/PEF Huffman streams and 12/14-bit unpacking are serial; the non-Bayer bilinear path reads through a bounds-checked tap table; no SIMD in the demosaic; compare with `rawler` and put the cases into `bench/`.
- Samples: download support for https://rawdb.dnglab.org/ in `scripts/fetch_raw_samples.py` (see `docs/results/VERIFICATION.md`).
- `scripts/verify_raw_libraw.py`: more reference columns (libopenraw, `dcraw_emu`, Adobe DNG Converter output), a colour error check (CIEDE2000 against a rendering of the as-shot neutral) instead of PSNR after a gain fit, a sample corpus with a SHA-256 manifest.

## Formats

### JPEG
- Fast own paths for odd sampling and CMYK in `dec.rs` (`check_layout` refuses them, the slow float `wide` decoder handles them); a native arithmetic entropy decoder in `dec.rs` instead of the `wide::coefficients` pass.
- CMYK output without RGB conversion in `decode` (`decode_jpeg_cmyk`/`decode_jpeg_cmyk16` are separate functions); 12-bit CMYK with subsampling.
- Encoder: CMYK/YCCK through `Encode` (only `encode_jpeg_cmyk`/`encode_jpeg_cmyk_with` exist; `Image` has no four-channel type), subsampled plain CMYK.
- DCT-domain operations (`transform_jpeg`, scaling): scaling for 12-bit, other sampling, recompression, and the EXIF thumbnail; scaling for CMYK.
- DCT scaling by any M/8 (libjpeg-turbo has 1/8 to 16/8 in steps of 1/8, imagia only 1/2, 1/4, 1/8): `thumbnail` to a minimum side then decodes larger than needed and resizes more; turbojpeg users pick the smallest M/8 that covers the target.
- Partial decode: resync inside a damaged progressive or multi-scan scan (restart markers of those scans); hierarchical and lossless modes.
- Corpus: Adobe RGB.

### JPEG 2000
- Part 2: reversible decorrelation transforms, wavelet-based MCT, arbitrary decomposition (ADS/DFS), CBD bit depths, segments split with Zmct/Zmcc.
- Own encoder gaps against OpenJPEG: tile-parts split by resolution or layer boundaries (now an even packet count), layers split by distortion (now by bit plane only) and layers with the bypass style, rate control to a target size, precincts.

### HTJ2K
- Encoder gaps: SigProp and MagRef passes only in the lossy `Htj2kLossyRefined` (one pair after a cleanup pass one bit plane up; no lossless use, no further bit planes, no rate-distortion choice), several quality layers, placeholder passes; decoder accepts at most one cleanup, SigProp and MagRef set per block.

### JPEG XL
- Encoder: lossy alpha (modular extra channel next to VarDCT colour), adaptive quantisation (per block `hf_mul`), larger DCT sizes and other transforms, chroma from luma maps, Gaborish and EPF with encoder side compensation, a better quality to distance calibration, threads and speed, effort levels, float and extra-channel encoding, custom primaries and white points, an ICC profile written into the file.
- Decoder gaps against libjxl: splines against real files, tests for extra channels other than alpha, YCbCr modular frames, noise on modular XYB frames, gamut and tone mapping for HDR to SDR, `Decode::partial` of a truncated file only skips whole groups (a group with a missing pass is skipped as a whole, a cut in the LF global, LF or HF global section or a single-section frame is an error; progressive passes are not used one by one).
- Corpus: float lossy, layered animation with blending, extra channels, CICP.

### PNG
- Inverse Average/Paeth for bpp 1 and 2, AVX2 and NEON variants of the filters.
- Parallel inflate and unfiltering, a priming dictionary for the parallel deflate blocks.

### TIFF
- Zstandard encoder: repeat offsets, levels; the same for KTX 2.0.
- Partial decode for the cases not listed under Verify.
- Corpus: old-style LZW written by libtiff, truncated files.

### WebP
- Own VP8 port of libwebp (segments, RD optimisation, filter strength in the encoder), a better VP8L entropy image (tiles are clustered by residual size only), metadata chunks written by the encoder, SIMD.
- Corpus: odd `ANMF` combinations of lossy animation with alpha.

### JPEG-LS
- Encoder: restart intervals in units other than rows if T.87 allows them.

### OpenEXR
- DWAA/DWAB encoder, a test for DWA blocks with deflate coded AC data (`acCompression` 1), more than one run-length channel per block, a bit identical inverse DCT matching OpenEXR's SIMD variants, deep tiles above level 0 (level 0 deep scanline and tile files of `oiiotool` flatten identically). Corpus: deep files from `oiiotool`.

### MIFF, DDS
- MIFF: LZMA files larger than 128x128 (ImageMagick 7.1.2 hangs writing them, so none can be generated).
- DDS: BC6H files from an independent encoder, settle which of Pillow and bcdec is right on signed BC6H, BC7 mode 4 from an encoder.
- DDS encoders: a rate-distortion mode choice for BC6H (endpoints are the farthest pair, no refinement).

### KTX, ASTC
- KTX: Basis Universal payloads (vkFormat 0 with BasisLZ/ETC1S or UASTC), and a better T/H/planar search (endpoints come from 2-means only, no refinement).
- ASTC: 3D footprints; the encoder (`astc/enc.rs`) has no HDR blocks, no per-partition endpoint modes (2 or 3 partitions share one RGB or RGBA direct mode, no 4 partitions, no dual plane with partitions), dual plane only for alpha, and picks endpoints from the principal axis only; the partition seed search ranks seeds by texel spread, not by the real error.

### AVIF / HEIF
- HEVC inter prediction (P/B slices), `tmap` gain map encoder, `mini`, grid/overlay produced by `MP4Box` (tool), chroma-derived matrices 11 and 13, AVC/VVC payloads, an HEVC encoder for HEIC.
- Corpus: gain maps (tool), phone files (strip metadata first), `avif/svtav1-420` (needs height >= 64, bench set only), `avif/libaom-gray` (ffmpeg fails on the gray master).

### Other
- Corpus: a few DNG and vendor raw files with a clean licence.
- Float output for integer-only paths (AVIF/HEIF HDR); `Decode::run` still clamps float images to 16 bit.
- Animation: HEIF (HEVC) sequences; lazy `Decode::frame_iter` for AVIF sequences, more than 8 bits, the repeat count (`elst`).
- Metadata: MakerNote sub-IFDs and binary arrays of Canon and Nikon, offset bases of the Pentax, Ricoh, Samsung and Leica headers against camera files, Samsung `STMN`; ICC colour management: `B2A` tables, other output spaces, rendering intents, and `src/icc/lut.rs` compiled and compared with lcms.
- Gain maps: compare `decode_gain_map`/`encode_ultra_hdr` with libultrahdr and Adobe files (tool), Apple HEIC aux gain maps, PQ/HLG base renditions, ICC colour spaces other than sRGB.
- Corpus infrastructure: a 12-16 MP and a 100 MP bench set (`make_corpus.py --bench-sizes`), 64x48 files in the hostile runs.

## SVG (`src/codecs/svg/`)
- Not implemented, ignored when drawing: `transform-box` on `symbol`, the root, clip paths, patterns, gradients and text paths (shapes, groups, `use` and text take it), network URLs and files outside `Decode::svg_base_dir` in `image` and `feImage` hrefs (by design), relative references inside an external SVG file used as an image.
- Text: the scale of the root `viewBox` is not part of the arc length accuracy of `textPath` (resvg measures with half a unit of the final picture, we with half a unit of the user space times the scale of the ancestors' `transform`); the `font-family` default (`Times New Roman`) is fixed.
- Comparison with librsvg 2.63.5 (`scripts/svg_cmp_librsvg.sh`, per-file table in `tmp/test_out/rsvg_cmp/result.tsv`): needs `rsvg-convert` (`git clone --depth 1 https://gitlab.gnome.org/GNOME/librsvg.git tmp/librsvg`, `cargo build --release -p rsvg_convert --target-dir ../librsvg-target` inside it), a resvg binary from `tmp/resvg-src` (`cargo build --release -p resvg --target-dir ../resvg051-target`) and `tmp/imagia_cmp` (copy of the `imagia` binary). Result against resvg 0.51 on 1431 suite files without `text/` ("close" = at most 0.1 % of pixels off by more than 16 %): imagia 1315, librsvg 989; librsvg is clearly closer in 8 files, the rest are text files (the binary has no suite fonts) and `marker/on-ArcTo`, `marker/recursive-reference-via-display-none-element` (not looked at). Browsers differ from resvg in places the resvg suite marks undefined.
- Rasteriser (benchmark in `docs/results/BENCHMARKS.md`): the suite total is slightly ahead of resvg (0.90), individual filter files are still up to 2-3x, cache clip paths and masks per element, decide whether to emulate hairline strokes.
- A corpus of real world SVG files (icon sets, Wikimedia, maps) for the fuzzer and for comparison with resvg beyond its own suite (`IMAGIA_RESVG_TESTS=<dir> just svg-suite` compares any directory with resvg; system icons, Godot, Slint and ReactOS icon sets show only anti-aliasing differences, tiny-skia's 4 sub-scanlines are less exact than our area coverage, and hairline strokes). The fuzz target runs (`just fuzz-svg`, own small crate `fuzz/svg_only`, seeds from `scripts/seed_svg_fuzz_corpus.sh`; the full `fuzz/` crate needs over 12 GB of RAM to build with coverage); one finding fixed (textPath overflow), then no finding in 967k further runs of 15 minutes and 303k of 10 minutes after the later features.
- Verify: COLR v1 Porter-Duff composite modes (`BlendMode::SourceIn` etc., unit tested on a pixmap only, no font with them among the test fonts), COLR v1 sweep gradients (`Shader::sweep`, angles clockwise on the page, unit tested only; no font with a sweep gradient is among the test fonts).

## Performance

- PNG decode of a 3000x2000 RGB8 picture takes 18 ms on 1 thread and 30-34 ms with 2, 4, 8 or 24 (both backends, `scripts/bench_thread_backends.sh`): the banded decode is slower than the serial one; find the cost (bands redoing work, allocation, the join) or raise the size above which it goes parallel. JPEG 2000 encode scales poorly (286 ms on 1 thread, 114 ms on 24).
- Own JPEG XL decoder: the weighted predictor and `decode_channel` (per-sample property lookup), EPF, the serial piece placement in `GlobalModular::apply` and the `GlobalModular::finish` inverse transforms; lossy: EPF copies and pads whole planes per pass, `OutputColour::apply` calls `powf` per sample, Gaborish clones each plane (fuse into one tiled pass as libjxl does).
- Own JPEG 2000 decoder: `t1::decode_block_half` and `mq::Decoder::decode`, serial packet parsing, per-resolution barriers.
- SSE4.1 middle level and NEON (aarch64) behind the existing dispatch; kernels in order: YUV to RGB, IDCT, upsampling, forward DCT, CDEF, Wiener, PNG filters, inflate copy loops.
- AVX-512 where it pays off (VNNI for CDEF/Wiener, large copies).
- Huffman and arithmetic decoding: multi-symbol lookup tables, bit-reader refill tricks (JPEG, JPEG-LS, WebP, PNG inflate).
- HEVC: CABAC renormalising several bits at a time, zero-coefficient shortcuts in the inverse transform, SIMD for intra prediction and deblocking, WPP and tile threading.
- AV1 (rav1d): frame and tile threading for stills, replace `parking_lot` and `atomig` with std types, prune unused C-API wrappers, more kernels (inverse transforms, intra prediction, MC).
- Multi-threading with `src/threading.rs` still missing in: J2K, HEVC WPP and tiles, JPEG (files without restart markers, `Decode::partial`, encoding other than `Encode::JpegRestart` without optimised tables), the lossy WebP encoder.
- xz/LZMA2: multi-symbol literal and length fast paths instead of bit-at-a-time range decoding.
- Zstandard: a faster backward bit reader, multi-symbol Huffman literals, interleaved literal streams.
- WebP lossless decoding (1.8x `image-webp`): table building for many prefix groups and the per-pixel loop in `vp8l::decode_image`; lossy: the RGBA intermediate and page faults.
- JPEG: CMYK/YCCK files take the slow float path.
- armv7 (i.MX6, Cortex-A9, measured with `tmp/scratch/rust/arm_jpeg_png`, single thread, 765x990 report page): JPEG encode of RGBA q75 129 ms against 112 ms of `jpeg-encoder` 0.7.1, JPEG decode 87 ms against 70 ms of zune-jpeg, PNG decode 89 ms against 67 ms of `png` 0.18. Needs NEON (armv7 and aarch64) for colour conversion, DCT/IDCT and PNG unfiltering, or faster scalar code where the 32-bit target hurts.
- PNG encode for screenshots on armv7: compare `PngWith { level: 1, filter: Sub }` with `png` 0.18 `Compression::Fast` (which ignores `Filter::NoFilter` and filters with Sub, so `filter: None` gives 2.5 times larger files) on the device; on x86 a 1024x1280 RGBA screen takes 9.3 ms against 10.5 ms, same size, since the forward filters vectorise. The armv7 numbers above predate that and the 8-bit `Image::to_color` shortcut.
- `Image::resize`: threads, premultiplied alpha, no byte copy in the 16-bit path.
- Memory: decode into caller buffers, 8-bit pictures stored as `u16` in HEVC, avoid copies at the `Image` boundary, streaming decode for huge PNG/TIFF.

## Benchmarks and comparison tables (`bench/`, `docs/results/FORMATS_MATRIX.md`)
- `yuvutils-rs` against our AVX2 colour path; resize comparison for 16-bit images and `pic-scale` with its threaded scaler.
- Encoder matrix: lossy WebP, other crates' J2K (`openjp2`), HTJ2K (`htj2k`), JPEG-LS (`codecsls`, `dcmnorm-jpegls`) and the C references, 16-bit, RGBA and palette sources, a PSNR column for lossy encoders.
- More decoder columns: libheif and libavif via bindings (needs bindgen and clang), `zune-heic`, `avif-parse` + rav1d, `zune-image` crates, `zenjpeg`, `jxl-oxide` per feature, `exr`, `gif`, `bmp`/`tga`/`qoi` crates, `rawler`, `turbojpeg`, CharLS, OpenJPEG (multi-thread too), libjxl (`c-reference` feature), OpenJPH.
- Lossless formats: require bit-exact and flag any `diffN`; lossy formats: PSNR or SSIMULACRA2 against the original, plus decode time per decoder.
- Full runs of `just bench-slow`, `bench-fast`, `bench-ultrafast` (`docs/results/BENCHMARKS.md`) on an idle machine, then the numbers in `README.md`.
- Harness issues: install `cjpegli`; ffmpeg decodes our JPEG lossless RGB file differently from imagia and libjpeg-turbo 3 (PSNR 13, which side is right; the row is a `diff` rule in `scripts/benchlib/known.py` until settled); raw and resize items in the main harness; verify the "unverified" reasons of the `diff` rules in `scripts/benchlib/known.py` against a third decoder (cineon, fits, premultiplied alpha, RGBA PCX and PSD, 1-bit PCX, TIFF associated alpha, 16-bit gray J2K, `oiiotool` values).

## Decoder differences found by `scripts/compare_tree.py` (libheif with HEVC from `scripts/build_heif_reference.sh`)
- AVIF grids whose `dimg` list mixes colour and alpha tiles (`color_grid_alpha_grid_tile_shared_in_dimg.avif`, `..._shared_tiles.avif`).
- AVIF `color_grid_alpha_item_shared_in_auxl.avif`: one alpha item shared by two grid tiles; libavif drops the alpha, we apply it.
- A reference decoder for HEIC with JPEG 2000 payload, brotli/zlib-compressed `unci` and the cgohlke sequence files.

## Tests, fuzzing, CI

- Test fixtures without a generator (families listed in `LICENSE_CC_BY_4_TEST_FILES`, "Generated by the maintainer"): their scripts were lost (the tests still name `tmp/scratch/python/<format>/testdata.py`); write new scripts in `scripts/` that regenerate them and the reference files, fix the test headers, and record the seeds of `hang_no_picture.avif` and `tests/regressions/`.
- `tests/all/corpus.rs`: pixel-exact check against the source for lossless formats (needs the master saved or regenerated deterministically).
- Fuzz targets: more than an hour per target in CI.
- Miri and sanitizer runs for the `unsafe` blocks outside `vendor/`, the SIMD kernels first (`just miri jpeg <filter>`).
- CI: a matrix refresh job that needs the encoders image; seed the fuzz smoke job's corpus (`just fuzz-seeds`).

## Replacing other crates (checked by porting projects, clones in `tmp/compat/`: pixa, wondermagick, photon, imageproc, vixel, truss, ditherlib, imagekit2, ouestcharlie-imageproc)

Ports of the central code paths compiled and ran against imagia for all of them; the projects' own test suites were run only for ditherlib (102 of 103), ouestcharlie (38 unit tests, 13 of 15 decode tests) and imagekit2 core (8 of 8). Pixel parity with `image`/`fast_image_resize`/`imageproc` was not compared.
- `Encode::Avif` (vendored rav1e): 4:2:0 output, EXIF/ICC/XMP in the file, premultiplied alpha and cleaning of invisible colour under alpha (ravif does both), grids for ouestcharlie `avif_grid`, tuning of the speed presets against `avifenc` (size and PSNR/SSIMULACRA2 at equal quality; 1024 px photo, quality 75 speed 6: 19.8 KB at 40.6 dB against avifenc -q 75 -s 6 44.8 KB at 41.8 dB, the quality scales differ), tile threads of the rav1e frame stage (deblock, CDEF and loop restoration run on one thread), `bench/` column against `ravif`.
- `FloatImage` has crop, flips, rotate by right angles, `levels`, `blend_over`, `gaussian_blur`, `resize`, `resize_crop`, `rotate`, `rotate_expand`, `convolve`, `exposure`, `tone_map` (`ops::ToneMap`: Reinhard, extended Reinhard, ACES, clamp), `invert`, `gamma`, `brightness_contrast`, `saturate`, `sharpen`, `premultiply_alpha`, `unpremultiply_alpha`, `pad`, `flatten`, `histogram`, `median` and `sobel` (wondermagick works on `Rgb32F`/`Rgba32F`).
- `PngWith` strength against oxipng and `Encode::JpegOptimized` against mozjpeg (trellis quantisation, quality curve): `Encode::JpegOptimized` was not measured yet. `PngWith { level: 10 }` measured on a 3072x4080 photo RGB PNG (oxipng 1 `-o4`): imagia 9.06 MB (adaptive filter) and 8.29 MB (fixed Up) against oxipng 7.53 MB (`-o4`) and 7.59 MB (fixed Up), optipng -o2 8.86 MB; on a 200x200 RGBA drawing 44264 against 40907 bytes. The gap is the deflate stage (miniz_oxide level 10 in parallel blocks against libdeflate), not the filter choice: an entropy based per-row filter selection changed nothing (9.08 MB); closing it needs a stronger own deflate (lazy matching with optimal parsing, Zopfli-like). `Encode::PngQuantized` and `Encode::PngQuantizedTo` (error bound, fewest colours by binary search; CLI `--max-error`) are plain median cut with Floyd-Steinberg; `Encode::PngQuantizedWith { quantizer: Quantizer::NeuQuant { sample_factor } }` trains NeuQuant (float port; on a 3072x4080 photo RMSE against the source is 0.0082 undithered and 0.0164 dithered, median cut 0.0069 and 0.0130, size 6.02 MB against 6.10 MB undithered; not compared with the reference implementation; 5.3 s against 0.5 s, of which the training is about 4.4 s at sample factor 1 (a fused bias update and a separate distance array were both slower than the plain two-pass scan); no error bound variant; CLI `--neuquant N`; `Encode::GifQuantizedWith` takes the same quantizer); a perceptual error metric is missing (vixel).
- Animated encoders: the GIF, APNG and JPEG XL encoders choose disposal and blend themselves and take a loop count; caller controlled per-frame offsets, disposal and blend flags exist for WebP, GIF and APNG (`encode_placed_frames`; GIF has no `BlendMode::Source` with transparency); a GIF quantiser speed setting is missing (the dithered `GifQuantized` of a 12.5 MP photo takes 2.0 s, without dither 0.7 s; the nearest-colour search is brute force over 256 entries).
- `cmyk_to_srgb` is a function on ink samples (`Image` has no CMYK type): `Decode::to_srgb` applies CMYK profiles of JPEG files (full scale only) and of TIFF files (without alpha) and of PSD files (image resource 1039); CMYK `B2A` is missing (matrix-less gray profiles with an `A2B0` lookup table work).
- SVG text (vixel enables resvg `text`; imagia SVG has no text).
- `proc` gaps against imageproc (list of what is missing): `_parallel` variants (only `map_pixels_parallel`, `map_samples_parallel`, `zip_samples_parallel`, `separable_filter_parallel`, `warp_parallel`, `warp_with_parallel`, `adaptive_threshold_parallel`, `distance_transform_parallel`, the morphology ones (also `open`, `close`, gradient, top and black hat), `match_template_parallel` and `harris_corners_parallel`, `fast_corners_parallel`, `canny_parallel`, `bilateral_filter_parallel`, `gradients_parallel`, `laplacian_filter_parallel`, `sharpen3x3_parallel`, `translate_parallel`, `rotate_about_center_no_crop_parallel`, `stretch_contrast_parallel`, `threshold_parallel`, `threshold_value_parallel`, `threshold_otsu_parallel`, `match_histogram_parallel`, `hog_parallel` and the LBP ones exist).
- Content detection beats the extension: a text file named `.jpg` is `UnknownFormat` and a JPEG named `.nef` decodes (differs from `image`; intended, mention in `docs/COMPARISONS.md` when porting guides are written).

## API
- Public module layout: whether `codecs::heif::container` and `codecs::heif::hevc` become `pub(crate)` before 1.0, and what `codecs::jpeg` should expose.
- `Decode::strict` for the formats not yet covered (QOI end marker, farbfeld size, PNM raster size, bare JPEG 2000 EOC, the DDS file size and the PSD sections and raw or RLE image data and the TGA pixel data and footer are checked), inside HEIF/AVIF, JPEG XL and JP2 (the box walk covers the top level, the JPEG XL signature, `ftyp` and `jxlc`/`jxlp` structure and the container boxes `meta`, `moov`, `iprp`, `ipco` and the like and `jp2h`, but not the other box contents or the codestreams) and the other formats (TIFF checks the IFD chain, entry values and strip/tile extents, but not sub-IFDs or trailing data), and checksum failures inside entropy data (WebP VP8 partitions; JPEG restart markers are checked for order and count, but not the DRI of lossless or DNL files; a JPEG scan that runs out of data is caught only by the own 8-bit Huffman decoder, not by the arithmetic, 12-bit, lossless or hierarchical paths).
- Lossless metadata editing on bytes: `strip_metadata` (remove EXIF, XMP, ICC without re-encoding) and changing single EXIF tags; `embed_metadata` only adds.

## Metadata
- Adding EXIF to GIF (the format has no EXIF block; only an XMP extension exists).
- Setting tags, XMP and IPTC in BigTIFF files; shrinking a stripped TIFF instead of zeroing removed values.
- HEIF and AVIF: removing the ICC profile (`colr`), image sequences (`moov`), cutting out items stored in `idat` instead of zeroing them.
- Listing and editing metadata of RAW, DNG, JPEG 2000, OpenEXR and FITS files; writing XMP structures (full RDF model).
- Removing the ICC profile from JPEG XL (part of the codestream) and HEIF/AVIF (a `colr` property referenced by index).

## proc
- SIMD versions of the slow loops (morphology, template matching, Harris).

## Lints to fix gradually

These clippy lints are set to `allow` in `Cargo.toml` because they fire in code that predates the lint set. Fix the sites, then delete the line from the list (counts are from the time of adoption).

- `doc_markdown`: 202 sites
- `inline_always`: 127 sites
- `many_single_char_names`: 90 sites
- `single_match_else`: 22 sites
- `cast_ptr_alignment`: 13 sites
- `decimal_bitwise_operands`: 11 sites
- `verbose_bit_mask`: 8 sites
- `manual_ilog2`: 8 sites
- `nonminimal_bool`: 7 sites
- `redundant_closure_for_method_calls`: 6 sites
- `if_not_else`: 5 sites
- `tuple_array_conversions`: 5 sites
- `manual_bit_width`: 4 sites
- `naive_bytecount`: 4 sites
- `imprecise_flops`: 3 sites

## Code comments

Open `TODO` / `FIXME` comments in the sources (resolve them, then remove the comment).

- `src/codecs/jxl_enc/mod.rs:1178` Make this an encode_inner function
- `src/codecs/jxl_enc/mod.rs:1648` Support XYB
- `src/codecs/webp_lossy/encoder.rs:42` Consider merging this with the MacroBlock from the decoder
- `src/codecs/webp_lossy/encoder.rs:221` encode this as per 9.3
- `src/codecs/webp_lossy/encoder.rs:226` encode this
- `src/codecs/webp_lossy/encoder.rs:244` work out when we want to update these probabilities
- `src/codecs/webp_lossy/encoder.rs:261` set segment for macroblock
- `src/codecs/webp_lossy/encoder.rs:334` change to get index from macroblock
- `src/codecs/webp_lossy/mod.rs:160` Remove in the next API breaking release

## Python lints to fix gradually

These ruff rules are in the `ignore` list of `pyproject.toml` because they fire in code that predates the rule set. Fix the sites, then delete the line from the list (counts are from the time of adoption).

- `ANN001` (unannotated-parameter): 530 sites
- `ANN201` (missing-return-annotation-for-public-function): 199 sites
- `PLR2004` (magic-value-comparison): 104 sites
- `S603` (subprocess-without-shell-equals-true): 88 sites
- `E501` (line-too-long): 82 sites
- `PLW1510` (subprocess-run-without-check): 55 sites
- `CPY001` (missing-copyright-notice): 52 sites
- `S607` (start-process-with-partial-path): 45 sites
- `PTH123` (builtin-open): 44 sites
- `ANN202` (missing-return-annotation-for-private-function): 37 sites
- `ARG001` (unused-function-parameter): 37 sites
- `PTH110` (os-path-exists): 35 sites
- `SIM115` (open-file-without-context-manager): 32 sites
- `PTH118` (os-path-join): 29 sites
- `INP001` (implicit-namespace-package): 26 sites
- `PLR0913` (too-many-parameters): 22 sites
- `PLR0917` (too-many-positional-parameters): 22 sites
- `PTH119` (os-path-basename): 20 sites
- `UP031` (printf-string-formatting): 20 sites
- `C901` (complex-structure): 17 sites
- `EXE001` (non-executable-file-with-shebang): 17 sites
- `PTH120` (os-path-dirname): 17 sites
- `ANN002` (unannotated-args): 15 sites
- `RUF005` (collection-literal-concatenation): 14 sites
- `PLR0915` (too-many-statements): 13 sites
- `FBT003` (boolean-positional-value-in-call): 12 sites
- `E731` (lambda-assignment): 12 sites
- `B905` (zip-without-explicit-strict): 12 sites
- `PLW2901` (redefined-for-or-with-target): 11 sites
- `PTH100` (os-path-abspath): 10 sites
- `PLR0912` (too-many-branches): 10 sites
- `S108` (hardcoded-temp-file): 9 sites
- `PLC0415` (import-outside-top-level): 9 sites
- `RUF059` (unused-unpacked-variable): 9 sites
- `E402` (module-import-not-at-top-of-file): 8 sites
- `PTH107` (os-remove): 8 sites
- `BLE001` (catch-exception-or-base-exception): 7 sites
- `PTH103` (os-makedirs): 7 sites
- `FBT002` (boolean-positional-parameter-default): 6 sites
- `F841` (unused-variable): 6 sites
- `RUF100` (unused-suppression-comment): 6 sites
- `PERF401` (manual-list-comprehension): 4 sites
- `ANN204` (missing-return-annotation-for-special-method): 4 sites
- `TRY003` (raise-exception-with-message): 4 sites
- `FBT001` (boolean-annotated-positional-parameter): 3 sites
- `PTH207` (glob): 3 sites
- `ISC004` (implicit-string-concatenation-in-collection-literal): 3 sites
- `EM101` (string-literal-in-exception): 3 sites
- `SIM105` (suppressible-exception): 3 sites
- `S310` (suspicious-url-open-usage): 3 sites
- `C408` (unnecessary-collection-call): 3 sites
- `E741` (ambiguous-variable-name): 2 sites
- `N803` (non-lowercase-parameter-name): 2 sites
- `PLR0911` (too-many-return-statements): 2 sites
- `ANN003` (unannotated-kwargs): 2 sites
- `SIM102` (collapsible-if): 1 sites
- `EM102` (f-string-in-exception): 1 sites
- `B023` (function-uses-loop-variable): 1 sites
- `S324` (hashlib-insecure-hash-function): 1 sites
- `SIM108` (if-else-assignment-to-same-variable): 1 sites
- `RUF034` (if-expr-with-identical-branches): 1 sites
- `RET503` (implicit-return): 1 sites
- `PIE810` (multiple-starts-ends-with): 1 sites
- `B006` (mutable-parameter-default): 1 sites
- `N802` (non-lowercase-function-name): 1 sites
- `N806` (non-lowercase-variable-in-function): 1 sites
- `PTH208` (os-listdir): 1 sites
- `PTH202` (os-path-getsize): 1 sites
- `PTH112` (os-path-isdir): 1 sites
- `PTH105` (os-replace): 1 sites
- `PLR1714` (repeated-equality-comparison): 1 sites
- `PLW0127` (self-assigning-variable): 1 sites
- `S311` (suspicious-non-cryptographic-random-usage): 1 sites
- `TRY300` (try-consider-else): 1 sites
- `S112` (try-except-continue): 1 sites
- `C419` (unnecessary-comprehension-in-call): 1 sites
- `RUF015` (unnecessary-iterable-allocation-for-first-element): 1 sites
- `PLW0108` (unnecessary-lambda): 1 sites
- `C405` (unnecessary-literal-set): 1 sites
- `ARG005` (unused-lambda-parameter): 1 sites
- `B007` (unused-loop-control-variable): 1 sites

## Python type checking

- `uv run pyrefly check` reports 53 errors (count at adoption of pyrefly); fix them and keep it at zero.
