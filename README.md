# imgalifier

Pure-Rust image decoding and encoding in one crate, with no C/C++ dependencies. Every format and operation is behind its own Cargo feature (`default = []`), so you compile only what you use, and distribution maintainers package a single crate instead of a dozen.

The codecs are ported or written here and tuned (AVX2 with runtime detection and a scalar fallback checked bit for bit, DCT-domain scaled JPEG decoding, row-wise colour conversion, threaded grid decoding). Where a good crate already exists and we do not change it, it is used as a dependency for now; the plan is to replace those with our own ports one by one. `FORMATS.md` lists every format, whether it is implemented and which file is responsible; `FORMATS_MATRIX.md` compares our decoders with the Rust alternatives on every test file variant.

## Use

```rust
let image = imgalifier::decode(&bytes)?;                                       // format from the header
let small = imgalifier::decode_scaled(&bytes, imgalifier::Scale::Quarter)?;    // JPEG: in the DCT, others: averaging
let jpeg = image.encode(imgalifier::Encode::Jpeg { quality: 90, subsampling: imgalifier::Subsampling::S420 })?;
let png = image.to_png()?;
let thumbnail = imgalifier::thumbnail(&bytes, 512, 90)?;                       // JPEG bytes
let image = imgalifier::Decode::new(&bytes).limits(imgalifier::Limits::default()).run()?;
let upright = imgalifier::Decode::new(&bytes).orient(true).run()?;           // applies the EXIF orientation
let lossless = imgalifier::auto_orient_jpeg(&bytes)?;                      // JPEG: turns it upright in the DCT domain, no re-encoding
let frames = imgalifier::Decode::new(&bytes).frames()?;                        // GIF, APNG, WebP, JPEG XL: composed frames + delay_ms
let animation = imgalifier::encode_frames(&frames, imgalifier::Encode::Webp, 0)?; // GIF, APNG, WebP and JPEG XL write animations
let meta = imgalifier::metadata(&bytes)?;                                       // raw exif, icc, xmp, cicp, orientation, comments
let tagged = imgalifier::embed_metadata(&bytes, &meta)?;                       // writes exif, xmp and icc into JPEG, PNG, WebP, TIFF, JXL, HEIF, AVIF
let note = meta.maker_note();                                                   // camera MakerNote entries (Nikon, Canon, Sony, ...)
let srgb = imgalifier::to_srgb(&image, &icc_profile)?;                         // matrix/TRC and gray ICC profiles to sRGB
let hdr = imgalifier::decode_gain_map(&bytes)?.to_hdr(1.0)?;                   // Ultra HDR JPEG, HEIC/AVIF with a tmap gain map
```

Threads are chosen per call, never by a cargo feature: `Decode::threads(n)` and `Image::encode_threaded(how, n)` parallelise inside one picture (1 = no thread is spawned, 0 = all CPUs), `Batch` runs many pictures side by side and splits one budget between the two levels:

```rust
let single = imgalifier::Decode::new(&bytes).threads(1).run()?;                // one thread, nothing spawned
let results = imgalifier::Batch::new().threads(8).decode(&inputs, |d| d);      // 8 workers shared by all images
let results = imgalifier::Batch::new().threads(8).per_image(1).decode(&inputs, |d| d); // 8 images at once, 1 thread each
```

Floating point formats (PFM, Radiance HDR, OpenEXR, TIFF float, FITS float, BC6H) are decoded by `decode` to 16 bits, clamped to 0..1 and scaled as stored, without gamma or tone mapping; `decode_float` returns them as unclamped `FloatImage` samples and `FloatImage::encode` writes OpenEXR (HALF or FLOAT), Radiance HDR, PFM, FITS and TIFF float.

`Image` has a width, height, 1-16 bits, `Gray`/`GrayAlpha`/`Rgb`/`Rgba` and interleaved samples. Untrusted input is handled with `Limits` (checked from the header before any allocation) and a panic inside a codec comes back as `Error::Panic`. The lower level API of the HEIF/AVIF pipeline (`imgalifier::codecs::heif::{Container, Decoder, CodecBackend, ...}`) is public for callers who need items, grids or their own codec.

### Features

| feature | what |
|---|---|
| `jpeg`, `jpeg-lossless`, `jpeg-ls`, `jpeg2000`, `htj2k`, `jxl`, `rle` | the DICOM-relevant codecs |
| `png`, `tiff`, `webp` | common web and photo formats |
| `qoi`, `farbfeld`, `pnm`, `bmp`, `tga`, `gif`, `ico`, `pcx`, `sgi`, `sun`, `wbmp`, `xbm`, `xpm`, `xwd`, `miff`, `icns`, `pgx`, `hdr`, `exr`, `fits`, `dpx`, `dds`, `psd`, `avs` | simple raster formats (group `simple`) |
| `heif`, `avif` | HEIC/HEIF (own container and HEVC decoder) and AVIF (vendored rav1d) |
| `raw` | camera RAW through rawler |
| `resize` | `Image::resize` through fast_image_resize |
| `image` | conversions to and from the `image` crate and `register_decoding_hooks()` for HEIC and AVIF |
| `dicom`, `photo`, `simple`, `all` | groups |

Without any feature you still get `Image`, colour conversions, windowing from 16 to 8 bit, crop, rotation, mirroring, EXIF orientation and box scaling.

## Layout

- `src/` - the crate: `codecs/<format>/`, `ops/`, `simd/`, `dicom.rs`; `codecs/heif/` holds the ISOBMFF container and the shared HEIF/AVIF pipeline
- `vendor/rav1d/` - vendored rav1d, regenerated by `scripts/vendor_rav1d.sh`; `patches/rav1d/` - what we changed on top (kept separate so it can go upstream)
- `licenses/` - licence texts of the code our ports derive from; `LICENSE` and `THIRD_PARTY.md` say which file derives from what
- `corpuss/` - source photos without metadata (`just sanitize-corpus`); `tests/corpus/` - small test files of every format generated from them (`just corpus`); the big benchmark files go to `tmp/bench_corpus` and are not committed (`just corpus-bench`)
- `bench/` - `imgalifier-bench`, comparison with the Rust alternatives (not published; C/C++ references are behind its `c-reference` feature); `bench/src/bin/bench_item.rs` is the in-process runner of the complete benchmark system (`just bench-slow`, `bench-fast`, `bench-ultrafast`, `bench-status`, `bench-report`; results in `benchmark-results/*.csv`, see `doc/benchmarks.md`)
- `fuzz/` - cargo-fuzz targets `decode`, `heic`, `avif`, `container`, `mini`, `items`, `transform`, `convert`, and the differential `cdef_avx2` and `wiener_avx2`
- `justfile` - `just test`, `just clippy`, `just fuzz <target> <corpus>`, `just corpus`, ...

## Tests

`just test` runs everything; no external files are needed (fixtures and the corpus are committed). `tests/corpus.rs` decodes every file of `tests/corpus`, and `tests/corpus_known_failures.tsv` lists what the decoders cannot do yet.

## Published crate

The published package leaves out `bench/`, `fuzz/`, `references/`, `corpuss/`, `tmp/`, `scripts/`, the generated `tests/corpus/` and two fuzz fixtures derived from third-party samples (`exclude` in `Cargo.toml`). No runtime dependency comes from a git revision any more; `zune-jpeg` and `zune-core` are git dev-dependencies used as test oracles.

## Using it in Czkawka

Replace `libheif_rs::integration::image::register_all_decoding_hooks()` with `imgalifier::codecs::heif::register_decoding_hooks()` (features `heif`, `image`) and `imgalifier::codecs::avif::register_decoding_hooks()` (features `avif`, `image`). Orientation (`irot`/`imir`) is already applied, like with libheif. Threads are a runtime choice, not a feature: `Decode::threads`, `Image::encode_threaded` and `Batch` (see `DECISIONS.md`).

## Created with AI

This project was created with the help of AI (Claude, by Anthropic), working under human direction: the code and the tests were written by the AI. The decoders were checked against libheif, libavif, libjpeg-turbo, DCMTK and sample files, and fuzzed, but they have not had the long production use of the libraries they are meant to replace. Review the code and test it on your own data before relying on it.
