# Architectural decisions

## Dependencies that stay
- Policy: image codecs are written in this repository so they can be modified and optimised freely. Low-level, widely used crates (compression, checksums, SIMD helpers, hashing) may be dependencies, and may be swapped for faster ones when a benchmark shows a gain.
- `pic-scale`, `fast_image_resize`, `rawler`, `moxcms`, `yuvutils-rs`, `thiserror`, `image` interop: kept as dependencies or adapters; replace one only after a benchmark in `bench/` shows a reason.
- `miniz_oxide` and `brotli-decompressor`: well tested, not worth porting. Replacing `miniz_oxide` by a faster popular crate (`fdeflate`, `zlib-rs`, ...) is allowed when a benchmark shows a gain.
- JPEG XL and JPEG 2000 are decoded by our own code (`src/codecs/jxl_dec/`, `src/codecs/j2k_own/`); jxl-oxide and openjp2 are dev-dependencies, the references of `tests/jxl_own_differential.rs` and `tests/j2k_own_differential.rs` (lossless names pixel exact, lossy within 2/255 or 16/65535). Where jxl-oxide differs from libjxl (it tone maps SDR files with an intensity target above 255, patches and PQ differ by a few steps) the tests accept a match with `djxl`. The own JPEG XL decoder follows libjxl: XYB output is converted to the colour encoding of the header (primaries by matrix with Bradford adaptation, transfer curves, HLG inverse OOTF), the EXIF orientation is always applied, no tone mapping.
- The own JPEG XL decoder follows `jxl-render` where the spec leaves room: features (patches, splines, noise) are drawn at coded resolution before upsampling, the noise seed counts the visible frames, LF chroma from luma runs before adaptive LF smoothing, unsubsampled channels of subsampled frames are padded to even sizes, and YCbCr frames use the JPEG matrix with the +128/255 offset.
- `dicom` and `dicom_rs` adapters are kept.
- `zune-jpeg` and `zune-core` are git dev-dependencies used only as test oracles; no runtime dependency may come from a git revision.
- Third-party code is vendored with patches only when we change it, as with rav1d (`patches/<name>/` with a README like `patches/rav1d/README.md`).

## Metadata
- Metadata is edited by byte ranges: a container scanner lists the blocks, the output is the input with ranges cut out or replaced, unknown blocks are copied byte for byte. Edits of EXIF never move existing data (MakerNotes hold offsets of their own): changed values are appended, grown directories are copied to the end, what was replaced is zeroed. `Exif::compact` drops the MakerNote and the holes.
- The MakerNote is opaque (raw bytes); there are no per-vendor MakerNote parsers.
- Tags that describe the image data (strip and tile layout, size, compression) cannot be set or removed; the Exif, GPS and interoperability pointers can be removed, which removes the directory.
- Stripping EXIF keeps the orientation unless `MetadataKinds::ORIENTATION` is given; the ICC profile stays unless `MetadataKinds::ICC` is given (`privacy()` keeps both).
- TIFF stripping zeroes removed values in place (offsets of the image data do not change); HEIF and AVIF stripping recomputes the `iloc` offsets.
- `embed_metadata` stays the writer of EXIF, ICC and XMP for finished files of every container that carries them (including HEIF, AVIF and ICC); `edit_exif` and `edit_xmp` of HEIF and AVIF files go through it.

## Conventions
- Every new codec is behind its own feature (`default = []`), has a corpus folder, a row in `FORMATS.md`, differential tests against the crate or C tool it replaces, fuzz coverage through the `decode` target, and keeps `just check-no-c` green. Ports keep the original licence notice in the file header, in `licenses/` and in `THIRD_PARTY.md`.
- `vendor/rav1d` is not formatted with rustfmt (`#[rustfmt::skip]` on the module, `scripts/vendor_rav1d.sh`); new vendored trees do the same.

## Deliberate limitations
- TIFF float: 32-bit samples are reduced to 16 bit.
- TIFF ReferenceBlackWhite is ignored for Lab and palette images, as libtiff does.

- TIFF: the `tiff` crate (dev-dependency, used as a reference reader in tests) fails with "no lzw end code found" on tiled LZW files, including ones written by libtiff and ImageMagick, so tiled LZW is checked against libtiff only.

- HEIF `clap`, `irot` and `imir` are applied after the YCbCr to RGB conversion, so chroma stays aligned with luma on odd sizes; libheif transforms the planes first and shifts the chroma by one luma sample there. A primary item that is the `thmb` thumbnail of another image (`C005.heic`, Pillow's `invalid_id.heic`) is replaced by that image, as libheif does, although ISO/IEC 23008-12 only recommends against such files.

- HEIF and AVIF upsample chroma by replication (nearest), which is what libheif does; libavif's default is bilinear and differs by up to 8/255 on 4:2:0 photos (`avifdec -u nearest` matches).

## Strict decoding

`Decode::strict` is a container check in `codecs/strict.rs` that runs before the decoder (PNG, JPEG, GIF, WebP), not a flag threaded through every decoder; other formats are as strict as the default decode, which already fails on truncated pixel data.

## Threading
- Threads are a runtime choice, never a cargo feature (the `threads` feature is gone): the same build decodes one picture with or without threads. Every call carries its own bound: `Decode::threads(n)`, `Image::encode_threaded(how, n)`, `Limits::max_threads` for the HEIF/AVIF pipeline. 0 means all CPUs, 1 means no thread is ever spawned.
- Two levels: inside one picture (strips and tiles, PNG filter bands and deflate blocks, YUV conversion, grid tiles, rav1d) and across pictures (`Batch::decode` / `Batch::encode`). `Batch::threads(total)` is the whole budget: with N images `min(total, N)` run side by side and every image gets `total / that` threads, so the product never exceeds the budget; `Batch::per_image(k)` fixes the inner count instead (`per_image(1)` is plain one-image-per-thread).
- All helpers live in `src/threading.rs` (`map_parallel`, `for_each_chunk_mut`, `rows_per_band`, `split_budget`) on `std::thread::scope`; no pool, no `rayon`. Codecs must go through them, jobs under about 1 MiB stay on the calling thread.
- AV1 stills use rav1d threads only when `Decode::threads` is 2 or more; 0 keeps rav1d on one thread, because a pool for a small picture costs more than the decode.
- PNG deflate with several threads compresses independent 512 KiB blocks (no shared dictionary, sync flush between them); the file is a little larger than with 1 thread. `threads = 1` gives the byte-identical single stream.
- MIFF Zip and BZip are one stream per image (length-prefixed pieces of a single deflate or bzip2 stream), so MIFF stays single-threaded; the sample conversion alone is too cheap to split.
- Parallel decoders never change the pixels: every band or batch computes exactly what the serial loop would (JPEG bands redo the MCU row above their first row, EXR/J2K batches only reorder independent blocks), and every parallel encoder that splits the work (EXR blocks, BC6H rows, WebP/JPEG XL trials and groups, J2K code-blocks) writes the same bytes for any thread count. Only PNG deflate with several threads differs on purpose (independent blocks, see above).
- JPEG decoding is parallel only for progressive/multi-scan files (output stage in MCU-row bands) and for sequential scans that carry restart markers (entropy decoding in bands that start at a restart boundary); a baseline file without restarts has one serial bit stream and decodes on the calling thread. `Decode::partial` always decodes serially so that damaged files keep the exact partial-result behaviour.
- `Image::resize` runs `fast_image_resize` on the calling thread (its `rayon` support is a compile-time feature, which this crate does not use): splitting the destination in bands with crop boxes would change the pixels at the seams. Resize many images at once with `Batch`; a threaded resize needs our own separable kernels.

## Benchmarks
- Every benchmark item runs in its own child process (`bench_item` for in-process Rust implementations, the tool itself otherwise), orchestrated by Python (`scripts/bench_run.py`, `scripts/benchlib/`): a crash or hang only loses one item and the per-item limit and hard cap work the same for Rust and C tools. In-process rows time only the call, tools are timed as whole processes.
- Single-thread rows use the native switch of each tool plus `taskset -c <core>` (and `RAYON_NUM_THREADS`/`OMP_NUM_THREADS`/`MAGICK_THREAD_LIMIT` set to 1) and prove it with the cpu/wall ratio; multi-thread rows are unpinned with 4 threads (`--mt-threads`). The threading choice stays a runtime choice, no cargo feature.
- Groups without a second implementation get references from whatever reads or writes the format: Netpbm tools (stdout redirected by `sh -c`), ffmpeg, Pillow (decode only, its Python start is part of the time), libjpeg-turbo 3 for lossless JPEG, oxipng/optipng/pngcrush for optimized PNG. `bench_item check` reads P4, P5, P6 and P7 files and scales samples of any maxval to 8 bits. Formats that still have only magick as a second implementation: MIFF, VIFF, and the encoders of farbfeld, PSD, DDS.
- Results are committed CSVs under `benchmark-results/` (one per mode, append-only, resumable); smoke runs go to `tmp/test_out/bench_smoke/`.
- Size limits are on by default (`Limits::default()`: 65535 per side, 2^28 pixels, 1 GiB of samples) and a caller who needs more passes `Limits::none()` or its own values. Catching codec panics is opt-in through the `catch-panics` feature (a panic then comes back as `Error::Panic`); it is a compile-time choice because `guard` has 30 call sites without access to the call's options. Tests that feed damaged files run with `--all-features` or `catch-panics`.
- Features come in groups by how widely a format is used: `common`, `professional` (medical, scientific, cinema), `uncommon`, `retro`; every format keeps its own feature. There are no `dicom`, `photo` or `simple` groups.
- `raw` enables `image` only to name `image::DynamicImage`, the type `rawler` returns; `rawler` depends on `image` anyway, so nothing extra is compiled.

- Benchmark groups compare equal effort: `webp-lossless` (imgalifier `Encode::Webp` against libwebp tools) and `webp-lossless-fast` (`Encode::WebpFast` against `image-webp`, which only does subtract green, one predictor and one prefix code). Result tables show output size (geometric mean KB and ratio).
- Benchmark rows of one CSV must come from one machine: the `machine` column (processor model and thread count, no host name) is part of the key and the report mixes machines, so never merge runs from another host into `benchmark-results/`.

## Camera raw
- `RawBackend::Auto` uses the own clean-room decoder (feature `raw-own`, `src/codecs/raw_own/`) for DNG and for the maker formats whose mosaics are identical to LibRaw on the CC0 samples (`Maker::auto_own`: CR2, CR3, ARW, NEF/NRW, PEF, RAF, RW2, ORF, SRW, MRW, ERF, MEF, MOS), verified with `scripts/verify_raw_libraw.py`, and falls back to `rawler` (feature `raw`) when the own decoder reports the file as unsupported (sRAW, compact CR3, compressed RAF, other RW2 formats...) or a maker file has neither a colour matrix nor an embedded JPEG to estimate one from. The estimated matrix is enough: against LibRaw's development (its own per-camera matrices) the median hue angle over 32 maker files is 2.0 degrees for the own decoder and 3.8 for rawler, the own one closer on 19 of them (`scripts/raw_hue_compare.py`, December 2026); unknown TIFF makers stay with rawler. Builds with `raw-own` only use the own decoder. `Decode::raw_backend` picks one explicitly. Rules (no reading of other raw decoders' code, black-box comparison only) and documents are in `doc/raw_own.md`.
- Maker format data the files do not carry is not filled in from other projects' tables: no colour matrices, no black or white level presets. Colour comes from the file where a maker note has a matrix (Olympus `ColorMatrix`), else from a matrix estimated per file against its own embedded JPEG (`preview_fit.rs`, half way to the identity), or white balanced camera RGB when there is none. Where a file has no level, black is measured on its masked area (Canon) or left at 0 and white is the bit depth maximum; the Bayer phase is read from the file or, for Canon CR2 which does not store it, found from the picture (`doc/raw_own.md`).
- The own decoder follows the DNG specification for geometry: the developed picture is the `DefaultCrop` rectangle inside `ActiveArea` (LibRaw crops differently for some cameras, so sizes can differ), levels follow DNG chapter 5 (`BlackLevel` pattern plus deltas, per-plane scale `1 / (white - max black)`), colour follows chapter 6 (forward matrices when present, else `ColorMatrix` with Bradford adaptation, calibrations interpolated by inverse correlated colour temperature), `BaselineExposure` is not applied and output is sRGB encoded unless `Tone::Linear` is asked for.
- Lossless JPEG tiles and strips take the sample count from the file, not the JPEG frame size (DNG 1.7.1 chapter 3); a frame with a DCT marker under `Compression` 7 goes to the DCT JPEG decoder (Blackmagic 12-bit files).
- `Decode` fuzz targets skip `Format::Raw` (rawler panics on malformed input); the `raw_own` fuzz target covers the own decoder.
