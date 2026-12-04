# TODO

Work list for the next iterations, concrete enough to pick an item and implement it. Status of formats is in `FORMATS.md`, how our decoders compare with other libraries in `FORMATS_MATRIX.md` (`just matrix`), the longer plan in `ROADMAP.md`. Conventions: every new codec is behind its own feature (`default = []`), gets a corpus folder, a row in `FORMATS.md`, differential tests against the crate or C tool it replaces, fuzz coverage through the `decode` target, and keeps `just check-no-c` green. Port with the original licence notice in the file header, `licenses/` and `THIRD_PARTY.md`.

## Checks against real files and tools (code exists, the reference is missing)

- Layouts written from memory, compare with real files or another reader: `scr`, `koala`, `macpaint`, `tim`, `degas` (STE palette, packed layout), `gem`, `sixel` (`img2sixel`), `pix` (`magick x.pix`), MIFF PseudoClass (`magick -type Palette x.miff`), TIFF old-style LZW (a libtiff-written file in `tests/data/tiff`), HDR XYZE (`ra_xyze`), `src/exif.rs` against the EXIF of real photos.
- Our writers read by another program: `Encode::Dng` (`dng_validate`), `Encode::HeifJpeg` (a reader with a JPEG plugin; the container's libheif has none), 16-bit `Encode::HeifUncompressed`, `Encode::Jpeg12` (compare ffmpeg's decoded pixels, today only "no error"), DPX 12-bit (`magick`), tiled EXR and B44/PXR24 with tiles (`oiiotool`), `Encode::JpegLsSeparate`/`JpegLsSample` (ffmpeg).
- `resize_nearest`, `rotate`: the 90/180 degree equality with the exact rotations relies on float rounding.
- `embed_metadata` writes JPEG, PNG, WebP and TIFF; TIFF has no check by an external reader yet.

## 1. Formats, corpus and implementation, per format

Corpus files come from `scripts/make_corpus.py` (photos in `corpuss/`, then `just sanitize-corpus`, `just corpus`, `python3 -I scripts/make_icns_fixtures.py`; byte-stable, scrubs paths and times). Each item lists the code to write and the test files still missing. Tools nobody packaged for the container yet (`MP4Box`, `libultrahdr`, a CharLS CLI, `dng_validate`, `img2sixel`) block the files marked "(tool)"; build them in `tmp/` (the Dockerfile is in `~/.claude/skills/NOT_SKILL`). For each new codec: feature, row in `FORMATS.md`, corpus folder, differential test, fuzz seed.

### Replacing current dependencies

- [ ] JPEG: `zune-jpeg` is gone from the runtime dependencies (dev-dependency oracle only, with `zune-core`); the slow float `wide` decoder now covers arithmetic, 12-bit, CMYK/YCCK and any sampling, and HEIF JPEG items. Still to do: fast own paths for those (arithmetic, odd sampling, CMYK in `dec.rs`, `check_layout` refuses them), CMYK output without RGB conversion, restart intervals now exist for every entropy mode (the arithmetic ones are unchecked against libjpeg: `Encode::JpegArithmeticRestart`), non-default arithmetic conditioning in the encoder, CMYK/YCCK encoder. Corpus: Adobe marker variants (inverted Photoshop CMYK, no Adobe marker), Adobe RGB.
- [ ] JPEG 2000 (replaces `openjp2`): port of OpenJPEG (BSD-2-Clause), decoder first (all progression orders, tiles, layers, ROI), then the encoder with the options of `Encode::Jpeg2000`. Corpus: JPX features, truncated codestreams.
- [ ] HTJ2K (replaces `htj2k`): port of OpenJPH (BSD-2-Clause), share the codestream parts with JPEG 2000.
- [ ] JPEG XL: `zune-jpegxl` is replaced by the own encoder port (`src/codecs/jxl_enc/`, written without compiling, unverified); `jxl-oxide` stays as the decoder (vendor with patches only if we change it). Still to do: lossy VarDCT and effort levels in the encoder, float and extra-channel encoding, colour encodings other than sRGB, a decoder of our own. Corpus: float lossy, layered animation with blending, extra channels, CICP.
- [ ] PNG: the encoder filters rows in parallel bands with the `threads` feature (compression itself is still one deflate stream on one thread, unchecked by a compile); explicit AVX2 filters (the filter loops are now branch-free slice loops meant for auto-vectorisation, unmeasured; Sub/Average/Paeth inverse are serial and need intrinsics). `miniz_oxide` and `brotli-decompressor` stay as dependencies (well tested, not worth porting).
- [ ] Base libraries that probably stay (decide per case): `pic-scale`, `fast_image_resize` (add a `resize` comparison in `bench/`), `rawler`, `moxcms`, `yuvutils-rs` (compare with our AVX2 path), `thiserror`, `dicom-*` adapters, `image` interop, `brotli-decompressor`. Vendor with patches only when we change them, as with rav1d.

### Per format

- [ ] TIFF: old-style JPEG with separate tables and strips (compression 6 with a `JPEGInterchangeFormat` stream is read, unchecked against a real file), ReferenceBlackWhite (libtiff ignores it for Lab and palette images, so those stay as they are; gray, RGB and CMYK are done, covered by hand-built files in `tests/tiff_reference_black_white.rs`, unchecked by libtiff), subsampled YCbCr with planar layout (uncompressed-family planar layout is read, 16-bit samples too, covered by hand-built single and multi-strip files in `tests/tiff_planar_ycbcr.rs`, unchecked by libtiff; planar with JPEG is refused). Corpus: old-style LZW written by libtiff, truncated files.
- [ ] WebP: own VP8 port of libwebp (segments, RD optimisation, filter strength in the encoder), a better entropy image in VP8L (the encoder now clusters tiles by residual size only), metadata chunks written by the encoder, SIMD. Corpus: odd `ANMF` combinations of lossy animation with alpha.
- [ ] JPEG-LS: restart markers, mapping tables, colour transforms HP1-3. Corpus (tool): near-lossless with several NEAR values, interleave modes, 2-16 bits, restart markers, LSE, HP1-3.
- [ ] OpenEXR: DWAA/DWAB (decoder and encoder; `oiiotool` writes test files, see the known-failures list), deep tiles and mip-mapped parts (deep scanline files are flattened, written without a reference file). Corpus: deep files from `oiiotool`.
- [ ] MIFF: BZip corpus files (`magick -compress BZip`, needs bzlib in the container's ImageMagick) to confirm the framing, LZMA compression, CMYK. DDS: BC4, BC6H and BC7 files from an independent encoder (our BC6H mode 10 and BC7 mode 6 writers exist, unchecked by another reader).
- [ ] AVIF/HEIF: HEVC inter prediction (P/B slices), image sequences (`msf1`), a `tmap` gain map encoder (the decoder `decode_gain_map` exists, unchecked against real files), `mini`, grid/overlay produced by `MP4Box` (tool), thumbnails and auxiliary images are returned by `decode_thumbnails`/`decode_auxiliary_images` (unchecked against real files), the chroma-derived matrices 11 and 13, AVC/VVC payloads, an AV1 encoder, an HEVC encoder for HEIC. Corpus: gain maps (tool), phone files (strip metadata first), `avif/svtav1-420` (needs height >= 64, bench set only), `avif/libaom-gray` (ffmpeg fails on the gray master).
- [ ] RAW: a few DNG and vendor files, only with a clean licence.
- [ ] Float output for the integer-only paths (AVIF/HEIF HDR; JXL float output exists, unchecked); `Decode::run` still clamps float images to 16 bit.
- [ ] Animation: AVIF/HEIF sequences, (`Decode::frame_iter` is lazy for JPEG XL, GIF, APNG and WebP, unchecked by a compile), dispose selection in the GIF encoder exists (delta frames with keep, full canvas with background only before a frame that hides pixels; unchecked by a compile or ffmpeg), dispose to background in the WebP encoder (chosen when it shrinks the next rectangle, unchecked by a compile or webpmux), (the APNG encoder has dispose-to-background and dispose-to-previous, unchecked by a compile or ffmpeg).
- [ ] Metadata: MakerNotes of Pentax, Ricoh, Samsung, Leica and the Canon/Nikon sub-IFDs (`MakerNote::parse` reads Nikon type 3, Olympus, Sony, Panasonic, Fujifilm and plain IFDs, unchecked against camera files), CICP in JXL (`Metadata::cicp` is read from PNG `cICP` and HEIF/AVIF `nclx`, written into PNG and into HEIF/AVIF by `embed_metadata`, unchecked by a compile), ICC colour management beyond `to_srgb` and `Decode::to_srgb` (matrix/TRC and gray profiles only: no LUT profiles, no CMYK, no other output spaces, no rendering intents), an ICC profile in JXL (`embed_metadata` writes EXIF and XMP for JPEG, PNG, WebP, TIFF, JXL, HEIF and AVIF and the ICC profile for all but JXL, all unchecked by an external reader).
- [ ] DICOM: keep `dicom` and `dicom_rs` adapters; add near-lossless JPEG-LS and every other lossless transfer syntax to the matrix.
- [ ] Gain maps: compare `decode_gain_map`/`encode_ultra_hdr` with libultrahdr and Adobe files (tool), gain map thumbnails in the encoder (`encode_ultra_hdr_with` writes smaller gain maps, unchecked), Apple HEIC aux gain maps, PQ/HLG base renditions, ICC based colour spaces other than sRGB.
- [ ] Corpus infrastructure: a 12-16 MP and a 100 MP bench set (`make_corpus.py --bench-sizes WxH,...` writes into `tmp/bench_corpus`; pick sizes once memory limits are known), `Limits` checks on multi-frame totals, 64x48 files in the hostile runs.

### Performance (SIMD, "tricky" optimisations)

- [ ] SSE4.1 middle level and NEON (aarch64) behind the existing dispatch; kernels in order: YUV to RGB, IDCT, upsampling, forward DCT, CDEF, Wiener, PNG filters, inflate copy loops.
- [ ] AVX-512 where it pays off (VNNI for CDEF/Wiener, large copies).
- [ ] Huffman and arithmetic decoding: multi-symbol lookup tables, bit-reader refill tricks (JPEG, JPEG-LS, WebP, PNG inflate).
- [ ] DCT-domain operations without full decode: scaling by 1/2, 1/4, 1/8 exists for baseline and progressive; lossless rotation/flip exists for Huffman files (`transform_jpeg`, `auto_orient_jpeg`); still to do: 12-bit (arithmetic 8-bit input is read and written as Huffman, unchecked), CMYK, other sampling, recompression, the EXIF thumbnail that jpegtran also transforms (the EXIF pixel dimensions are updated now).
- [ ] HEVC: CABAC renormalising several bits at a time, zero-coefficient shortcuts in the inverse transform, SIMD for intra prediction and deblocking, WPP and tile threading.
- [ ] AV1 (rav1d): frame and tile threading for stills, replace `parking_lot` and `atomig` with std types, prune unused C-API wrappers; more kernels (inverse transforms, intra prediction, MC are the hot ones for stills).
- [ ] Multi-threaded decode and encode for all big formats (TIFF strips and tiles decode and compress in parallel (round trip of many-strip files in `tests/tiff_encoder.rs`) and the PNG encoder filters in bands with `threads`, both unchecked by a compile; still: PNG decode, deflate,  tiles of J2K, groups of JXL), controlled by the `threads` feature and `Decode::threads` (so far only the TIFF chunk decoder reads it, unchecked by a compile; the PNG filter bands and HEIF still pick their own count).
- [ ] Memory: decode into caller buffers, 8-bit pictures stored as `u16` in HEVC, avoid copies at the `Image` boundary, streaming decode for huge PNG/TIFF.

## 2. Comparison tables and benchmarks (`bench/`, `FORMATS_MATRIX.md`)

- [ ] Encoder matrix (new section or file): for every format and variant, encoders (`jpeg-encoder`, `mozjpeg-rs`, `zenjpeg`, `png`, `tiff`, `image-webp`, `jxl-encoder`, `openjp2`, `htj2k`, `codecsls`, imgalifier, C references) with output size, encode time, and whether imgalifier decodes the result and with what pixel difference. `bench/` already has most encoders wired for timing.
- [ ] More decoder columns once available: libheif and libavif through `libheif-rs` and `libavif` bindings as C references (container has `libheif-dev` and `libavif-dev`; needs bindgen and clang), `zune-heic`, `avif-parse` + rav1d, `zune-image` crates (`zune-png`, `zune-bmp`, `zune-qoi`, ...), `jpeg-encoder`, `zenjpeg` decode, `jxl-oxide` per feature, `exr`, `gif`, `bmp`/`tga`/`qoi` crates, `rawler`, `libjpeg-turbo` (`turbojpeg`), CharLS, OpenJPEG, libjxl (`c-reference` feature of `bench/`, build with `just setup-ref` style recipe, OpenJPH needs `ext/OpenJPH`).
- [ ] Show more than yes/no: for lossless formats require bit-exact (flag any `diffN` as a finding), for lossy formats report PSNR or SSIMULACRA2 against the original photo (the bench already depends on `ssimulacra2`), and decode time per decoder.
- [ ] Matrix cells for both test sizes are merged as `a / b`; keep that but add a per-file detail view or a TSV next to the markdown for tooling.
- [ ] CI-friendly mode: `just matrix` fails when a lossless decoder differs from its reference or a previously passing cell becomes `no`; store the last matrix and diff.
- [ ] Bench the `corpus-bench` set per format against the Rust alternatives with `just bench-codecs`, commit nothing large, put summary tables in `results/` (gitignored) and the interesting numbers in `README.md`.

## 3. Tests, fuzzing, quality

- [ ] `tests/corpus_round_trip.rs` decodes every 61x37 corpus image and runs it through every lossless encoder (decode, encode, decode: same values); `tests/corpus.rs`: channel count and bit depth are checked against `manifest.tsv` now (deliberate deviations are listed in the known-failures file); still to do: pixel-exact against the source for lossless formats (needs the source master saved or regenerated deterministically).
- [ ] Differential tests for each AVX2 kernel exist for CDEF, Wiener and the colour conversion; add the same for the JPEG kernels in `codecs/jpeg/simd_x86.rs` (dedicated fuzz targets `fdct`, `idct`, `ycc`).
- [ ] Fuzz targets per codec (`fuzz/fuzz_targets/metadata.rs` covers the metadata, embed, MakerNote, ICC, gain map and JPEG transform parsers, never run; JPEG progressive, lossless, JPEG-LS, J2K, PNG, TIFF, WebP once ported) beyond the generic `decode`; seed with `just fuzz-seeds`; run longer than an hour per target in CI.
- [ ] Miri or sanitizer runs for the `unsafe` blocks outside `vendor/` (each has a `SAFETY` comment, `undocumented_unsafe_blocks` is on).
- [ ] The known failures in `tests/corpus_known_failures.tsv` are the first bug list (planar, CMYK, palette and 1/2/4-bit TIFF fixed): TIFF float (32-bit samples are reduced to 16 bit, by design).
- [ ] CI: `.github/workflows/ci.yml` runs fmt, clippy, tests, `check-no-c`, MSRV and each feature alone (never run yet; the corpus files must be in the repository for the tests); still to do: a short fuzz run and a matrix refresh job that needs the encoders image.
- [ ] `cargo package` check (the zune git dev-dependencies are stripped from the package, but verify).

## 4. Docs and housekeeping

- [ ] `LICENSE`: check that every port made since the table was written (JPEG-LS, JPEG XL pieces, EXR, the ISOBMFF/`unci` code, anything adapted from another project) is listed in the table at the top and in `THIRD_PARTY.md`; section 5 is regenerated from `Cargo.lock` (rerun the script when dependencies change).
- [ ] `THIRD_PARTY.md`: add each new port and vendored crate with commit, licence text under `licenses/`, and patches under `patches/<name>/` with a README like `patches/rav1d/README.md`.
- [ ] `scripts/vendor_rav1d.sh` is not wired to rustfmt on purpose (`#[rustfmt::skip]` on the module); keep new vendored trees the same way.
- [ ] Public module layout: `codecs::heif::container` and `codecs::heif::hevc` are reachable but documented as unstable; decide whether to hide them (`pub(crate)`) behind a smaller API before 1.0, and what `codecs::jpeg` (public module with only crate-private items) should expose.

- JXL: jxl-oxide allocates up to 1 GiB while parsing damaged headers (found by `tests/corpus_alloc.rs`, byte 10-17 of the header), before `Limits` can be applied. The test skips JXL until this is fixed upstream or the header is pre-validated.
