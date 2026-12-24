# imagia

Pure-Rust image decoding and encoding with EXIF and other metadata handling in one crate. No C/C++ dependencies and few Rust dependencies. It is meant as an alternative to [image-rs](https://github.com/image-rs/image) with more codecs and with the functions and settings that users often had to write themselves: limits, panic catching, threads per call, metadata, orientation and scaling in one place.

This crate combines many external projects: ports of C libraries (libjpeg-turbo, DCMTK, libjxl's `fast_lossless`), vendored Rust code (rav1d in `vendor/`, patched), Rust code copied into the tree and modified (heifer-hevc-dec, image-webp), parts of other Rust crates and plain Cargo dependencies, next to code written here from the specifications. [LICENSE_THIRD_PARTY](LICENSE_THIRD_PARTY) lists every origin, the licence of each part, which files are ported and where the licence texts are; the code written here is MIT.

This crate addresses several issues I encountered while using `image-rs`:

- **Configuration and control:** `image-rs` has no setting for how many threads a decode or encode may use; each wrapped crate decides on its own. A program that handles many pictures at once cannot bound its total CPU use, and one that wants a single thread per picture has nothing to ask for. Limits and panic handling depend on the individual decoders too, so a damaged or hostile file can still allocate a lot or panic inside a codec and take the caller down. Imagia makes these choices explicit and the same for every format: `Decode::threads` and `Image::encode_threaded` cap the threads of one picture (1 never spawns a thread), `Batch` splits one thread budget between many pictures and the work inside each of them, `Limits` on side, pixel count and memory are on by default, and the `catch-panics` feature turns a panic inside a codec into `Error::Panic`.

- **Fragmentation of the ecosystem:** `image-rs` combines separate crates (`png`, `tiff`, `image-webp`, `zune-jpeg` and others) with different maintainers, release cycles, dependencies and conventions. Limits, decoding quality and other options can therefore differ from format to format, and keeping everything consistent and well optimised is hard. Nearly all codecs of Imagia live in one crate with one code style, one set of Clippy rules and one test setup. The exceptions are plain dependencies: `htj2k` and `fast_image_resize`.

- **Missing formats:** `image-rs` is meant as a convenient abstraction over format crates, but some formats, such as JPEG XL, were never integrated ([image-rs issue #1765](https://github.com/image-rs/image/issues/1765), closed as not planned in August 2025 after decoding hooks were merged). Hooks let users register their own decoders, which helps, but the format is still not built in. Imagia decodes JPEG XL itself and covers nearly all common image formats for decoding, plus many rare ones.

- **Uneven codec coverage:** The features supported by the `image-rs` codecs differ from format to format: some cover most variants of a format, others only the common ones. Imagia aims at the full range of each format (bit depths, compressions, multiple pages, animations). Where it does not get there, `docs/FORMATS.md` and the table below say what is missing.

I do not want to belittle the work of the `image-rs` maintainers, quite the opposite: I have used their library for a long time and appreciate both the work that went into it and its continued development.

Still, I eventually reached the point where the limitations I ran into, together with the growing accessibility of AI-assisted development tools, made it realistic to build a library that fits my requirements better.

I am not trying to convince anyone to switch to Imagia, but I believe it can be a better fit than `image-rs` for many use cases.

## Codecs and what implements them

"Own" is code in this repository (ported from a reference implementation or written here); everything else is named. `docs/FORMATS.md` has every format with its limits, `docs/results/FORMATS_MATRIX.md` compares our decoders with other Rust crates file by file, `LICENSE_THIRD_PARTY` lists where the code of every format comes from and under which licence.

| format | decode | encode | implementation |
|---|---|---|---|
| JPEG | yes (8 and 12 bit, also hierarchical) | yes | own |
| Lossless JPEG | yes (also arithmetic, subsampled and hierarchical) | yes | own|
| JPEG-LS | yes | yes | own |
| JPEG 2000 (J2K, JP2) | partial (of Part 2 only the array decorrelation and dependency transforms) | yes (also lossy 9/7 with one quality layer) | own |
| HTJ2K | yes | yes | own (port of OpenJPH block coder) |
| JPEG XL | partial (HDR to SDR tone mapping unsupported) | partial (lossless, and lossy RGB, gray and alpha; ICC profiles through `embed_metadata`; no HDR or extra channels) | own |
| PNG / APNG | yes | yes | own |
| TIFF / BigTIFF | partial (old-style JPEG unsupported) | partial (8 and 16 bit only) | own |
| WebP | yes | yes | own |
| AVIF | yes (animations too) | yes (8/10/12 bit, alpha, animations) | vendored `rav1d` (decoder) and `rav1e` (encoder), pure Rust AV1, own container |
| HEIC / HEIF | yes (also sequences with P and B pictures) | partial (no HEVC: uncompressed and JPEG items only) | own container, HEVC decoder copied from heifer-hevc-dec |
| Camera RAW (DNG, CR2, NEF, ...) | yes (own clean-room decoder, `raw`; DNG, CR2, CR3 (lossless and compact), ARW, NEF/NRW, PEF, RAF (uncompressed, packed, SuperCCD), RW2, ORF (uncompressed), MRW, ERF, MEF, MOS, Kodak KDC and DCR, Hasselblad 3FR/FFF and Phase One IIQ; some compressed variants are still missing, see `docs/FORMATS.md`) | partial (DNG only) | own decoder |
| OpenEXR | partial (mip-map levels unsupported) | partial (mip-map levels unsupported) | own |
| Radiance HDR, PFM, DPX | yes | yes | own |
| DDS | partial (lower mips and volumes unsupported) | yes | own |
| PSD | partial (layers unsupported, merged image only) | partial (merged image only) | own |
| SVG | shapes, paths, gradients, patterns, markers, clip paths, masks, blend modes, `use`, CSS, filters, embedded images, text (system fonts, `Decode::svg_fonts` or `@font-face` data URLs), SMIL and CSS animations drawn at a moment or as frames | no | own interpreter; rasteriser, path data and attribute grammar are own; XML, CSS, font files (`fontdb`), shaping (HarfRust) and glyph outlines (skrifa) from crates |
| GIF, BMP, ICO, TGA, QOI, PNM, ICNS and others | yes | yes | own |
| DICOM RLE | yes | yes | own |
| resizing | | | `fast_image_resize` crate |

Read "partial" as: the listed parts are not supported, the rest is. `docs/FORMATS.md` has the details of every format.

Some rare formats (Amiga, C64, MSX, Atari and similar) were written from the format descriptions and are not yet checked against another decoder; `docs/FORMATS.md` marks each of them.

## Use

```rust
let image = imagia::decode(&bytes)?;                                       // format from the header
let small = imagia::decode_scaled(&bytes, imagia::Scale::Quarter)?;    // JPEG: in the DCT, others: averaging
let jpeg = image.encode(imagia::Encode::Jpeg { quality: 90, subsampling: imagia::Subsampling::S420 })?;
let png = image.to_png()?;
let thumbnail = imagia::thumbnail(&bytes, 512, 90)?;                       // JPEG bytes
let image = imagia::Decode::new(&bytes).limits(imagia::Limits::none()).run()?;
let upright = imagia::Decode::new(&bytes).orient(true).run()?;           // applies the EXIF orientation
let mut buffer = Vec::new();                                                 // kept between frames
let info = imagia::Decode::new(&bytes).run_into(&mut buffer)?;             // pixels into a reused buffer; JPEG decodes straight into it
let info = imagia::Decode::new(&bytes).run_rgba_into(&mut buffer)?;        // any image as RGBA8 for a GUI texture, JPEG straight into it
let yuv = imagia::Decode::new(&bytes).run_yuv()?;                          // JPEG: Y, Cb, Cr planes in the file's sampling (I420 for 4:2:0), no RGB conversion
let photo = imagia::decode_file("photo.cr2")?;                             // reads the file with a size limit, RAW by extension
let thumb = imagia::thumbnail_image(&bytes, 512, 512)?;                    // upright, fits 512x512, thumb.original_width/height
let rgba = thumb.image.into_rgba8();                                           // plain RGBA bytes, e.g. for a GUI buffer
let lossless = imagia::auto_orient_jpeg(&bytes)?;                      // JPEG: turns it upright in the DCT domain, no re-encoding
let frames = imagia::Decode::new(&bytes).frames()?;                        // GIF, APNG, WebP, JPEG XL, AVIF, HEIF: composed frames + delay_ms
let animation = imagia::encode_frames(&frames, imagia::Encode::Webp, 0)?; // GIF, APNG, WebP, JPEG XL and AVIF write animations
let meta = imagia::metadata(&bytes)?;                                       // raw exif, icc, xmp, cicp, orientation, dpi, comments
let tagged = imagia::embed_metadata(&bytes, &meta)?;                       // writes exif, xmp and icc into JPEG, PNG, WebP, TIFF, JXL, JP2, HEIF, AVIF, EXR (no icc)
let report = imagia::inspect(&bytes)?;                                      // EXIF, XMP, IPTC, comment, ICC blocks and where they are, headers only
let clean = imagia::strip_metadata(&bytes, imagia::MetadataKinds::privacy())?; // drops EXIF, XMP, IPTC, comments; keeps ICC and orientation; borrowed when nothing was there
let edited = imagia::edit_exif(&bytes, |exif| exif.set("Artist", "Me"))?;  // set or remove tags by name ("GPS:GPSLatitude"), no offsets to compute; also edit_xmp, edit_iptc
let srgb = imagia::to_srgb(&image, &icc_profile)?;                         // matrix/TRC and gray ICC profiles to sRGB
let print = imagia::convert_profile(&image, &icc_profile, &printer_icc)?;  // profile to profile: matrix/TRC, gray (kTRC or B2A) and B2A targets (RGB, CMYK)
let hdr = imagia::decode_gain_map(&bytes)?.to_hdr(1.0)?;                   // Ultra HDR JPEG, HEIC/AVIF with a tmap gain map
```

Threads are chosen per call, never by a cargo feature: `Decode::threads(n)` and `Image::encode_threaded(how, n)` parallelise inside one picture (1 = no thread is spawned, 0 = all CPUs), `Batch` runs many pictures side by side and splits one budget between the two levels:

```rust
let single = imagia::Decode::new(&bytes).threads(1).run()?;                // one thread, nothing spawned
let results = imagia::Batch::new().threads(8).decode(&inputs, |d| d);      // 8 workers shared by all images
let results = imagia::Batch::new().threads(8).per_image(1).decode(&inputs, |d| d); // 8 images at once, 1 thread each
imagia::Batch::new().decode_each(&inputs, |d| d, |index, result| show(index, result)); // each as soon as it is ready
```

Floating point formats (PFM, Radiance HDR, OpenEXR, TIFF float, BC6H) are decoded by `decode` to 16 bits, clamped to 0..1 and scaled as stored, without gamma or tone mapping; `decode_float` returns them as unclamped `FloatImage` samples and `FloatImage::encode` writes OpenEXR (HALF or FLOAT), Radiance HDR, PFM and TIFF float.

Own decoders: implement `CustomDecoder` (`decode` returns `None` to ignore a file, `Some(Ok(image))` to take it, `Some(Err(_))` to claim it and fail) and add it with `imagia::register_decoder` (process wide, at any time, from any thread; `unregister_decoder` removes it) or `Decode::decoder` (one call). Custom decoders are asked before the built-in formats and apply to `decode`, `decode_file`, `Decode::run`, `run_with_metadata`, `frames`, `info` (returns `Format::Custom`), `frame_count` and `decode_float` (the methods `info`, `frame_count`, `frames`, `decode_float` and `format_name` of the trait are optional; `imagia::custom_format_name` returns the name: without them imagia decodes and measures or converts the picture), not to `run_into` or the YUV paths; the BCn block codecs (`imagia::bcn`, feature `dds`) and the Zstandard codec (`imagia::zstd`, feature `zstd` or `tiff`) are public for such decoders; `examples/custom_decoder.rs` shows a complete one. The rare formats removed in 0.3 (PCX, SGI, Sun, XPM, FITS, NRRD, the retro computer formats and more) live in the separate crate `imagia-extras`, which registers itself with `imagia_extras::register_all()`.

`Image` has a width, height, 1-16 bits, `Gray`/`GrayAlpha`/`Rgb`/`Rgba` and interleaved samples. Untrusted input is handled with `Limits` (on by default, checked from the header before any allocation); with the `catch-panics` feature a panic inside a codec comes back as `Error::Panic`. The lower level API of the HEIF/AVIF pipeline (`imagia::codecs::heif::{Container, Decoder, CodecBackend, ...}`) is public for callers who need items, grids or their own codec.

### Features

| feature | what |
|---|---|
| `common` | JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, TGA, QOI, PNM, HDR, OpenEXR, DDS, JPEG XL, AVIF, HEIF, SVG, ICNS |
| `professional` | lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, DICOM RLE, DPX, PSD |
| `raw` | the own clean-room camera RAW decoder (`docs/FORMATS.md`) |
| `resize` | `Image::resize` through `fast_image_resize` |
| `proc` | `imageproc`-like processing in `imagia::proc`: morphology (shapes, L1/L2/Linf norms, custom masks), perspective/affine warps, connected components and contours (and `find_hole_contours`), drawing (`Canvas`, antialiased lines, cubic Bezier), Canny, Harris and FAST corners, Hough lines, template matching (also `match_template_fft`), distance transform, integral image, average, difference and perceptual hashes, Otsu, Kapur and adaptive thresholds (and `adaptive_threshold_parallel`), threshold types, histogram matching, Sobel/Scharr/Prewitt gradients, Laplacian, percentiles, PSNR/RMSE, comparison with a tolerance and a picture of the differences (`compare`, `diff_image`, and `compare_u8`, `write_diff_u8` on borrowed buffers), noise, `warp_with` (and `warp_parallel`, `warp_with_parallel`), rotation without cropping, `separable_filter` (and `separable_filter_parallel`), `map_pixels` (and `map_pixels_parallel`), `map_samples_parallel`, `zip_samples_parallel`, `dilate_parallel`/`erode_parallel` (and `open_parallel`, `close_parallel`, `morphological_gradient_parallel`, `top_hat_parallel`, `black_hat_parallel`), `match_template_parallel`, `harris_corners_parallel`, `fast_corners_parallel`, `canny_parallel`, `gradients_parallel`, `laplacian_filter_parallel`, `sharpen3x3_parallel`, `translate_parallel`, `rotate_about_center_no_crop_parallel`, `stretch_contrast_parallel`, `threshold_parallel`, `threshold_value_parallel`, `threshold_otsu_parallel`, `match_histogram_parallel`, `hog_parallel`, `local_binary_patterns_parallel`, `lbp_histogram_parallel`, `flood_fill`, `bilateral_filter` (and `bilateral_filter_parallel`), squared distance transform (and `distance_transform_parallel`), polygon area, arc length, `min_area_rect`, seam carving, `Rect` and `Point`, local binary patterns, HOG and Haar-like features, BRIEF descriptors (also rotation-aware) with Hamming matching |
| `dicom-rs` | adapters that back the pixel data codecs of `dicom-rs` (the `dicom` module with frame codecs needs no feature) |
| `dicom-object` | `dicom_rs::display`: a frame of a parsed `dicom-object` dataset decoded, windowed or palette expanded for display (implies `dicom-rs`) |
| `metadata` | changing EXIF tags (tag table with names and types), XMP properties and IPTC datasets; listing and stripping metadata need only the format's own feature |
| `std` | on by default: files (`decode_file`, `read_file`, `Image::save`, `*_file` functions), scoped threads, the global decoder registry, runtime CPU detection through `std`; without it the crate is `no_std` + `alloc` and needs the `alloc` feature (implied by every format feature) |
| `alloc` | what a build without `std` needs: `libm` for floating point maths, `hashbrown` for hash maps, `spin` for locks; the formats that work without `std` are listed in `docs/DECISIONS.md` (JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, ICNS, TGA, QOI, PNM, HDR, `OpenEXR`, DDS, JPEG XL, the professional formats, `metadata`); a feature that needs `std` (`svg`, `avif`, `heif`, `resize`, `raw`, `proc`, ...) turns it on |
| `catch-panics` | a panic inside a codec becomes `Error::Panic` instead of unwinding (off by default; the size limits are always on, `Limits::none()` removes them) |

Every format also has its own feature with the name of the format (`jpeg`, `png`, `qoi`, ...), listed in `Cargo.toml` under the group it belongs to.

All formats, decoders and encoders, also work on WebAssembly (`wasm32-unknown-unknown` and `wasm32-wasip1`, tested under Node), on one thread whatever `Decode::threads` says, without the fonts of the system in SVG (add them with `Decode::svg_fonts`) and without JavaScript bindings.

Without any feature you still get `Image`, colour conversions, windowing from 16 to 8 bit, crop, rotation, mirroring, EXIF orientation and box scaling.

## Performance

Compared one image at a time, single-threaded, against the fastest other tool or crate for the same file (`just bench-fast`, details in `benchmark-results/*.md` and `docs/results/BENCHMARKS.md`). In the latest fast run (1 thread): faster in 46 comparisons, on par (0.95 to 1.05) in 6, slower in 7. Roughly:

- **Faster**: most simple formats (PNM, ICO, GIF, TGA, BMP, DDS encode), PNG encoding, JPEG XL lossless encoding, lossless JPEG and JPEG 2000 lossless encoding, TIFF deflate encoding, and everything that gains from threads.
- **On par**: HDR, PNG decoding, WebP decoding, WebP lossless fast encoding, DDS decoding.
- **Slower**: JPEG XL decoding (about 2.4x `djxl`), JPEG 2000 decoding (1.3x `hayro-jpeg2000`), progressive JPEG lossy encoding (1.3x `cjpeg -progressive`), lossless JPEG-LS decoding (1.2x `dcmnorm-jpegls`), JPEG decoding (1.2x `zune-jpeg`, mostly CMYK files), TIFF decoding (1.15x the `tiff` crate), QOI decoding (1.07x `image`).

Speed of the own JPEG XL and JPEG 2000 decoders is the next thing to work on; correctness against openjp2, jxl-oxide and libjxl comes first and is tested on a stress corpus.

## What to check before integrating

The gaps most likely to matter in an application (the full list is in `docs/TODO.md`, per format in `docs/FORMATS.md`):

- **No NEON/SSE4.1 paths yet.** Hot kernels (colour conversion, IDCT, PNG unfiltering) have AVX2 and scalar versions only. On aarch64 and especially 32-bit ARM the crate is measurably slower than `zune-jpeg` or `png` (JPEG decode 1.2x, PNG decode 1.3x on a Cortex-A9).
- **PNG encoding has no fast mode.** Low levels still go through `miniz_oxide` with adaptive filtering, which is very slow on armv7 compared to `png` with `fdeflate`.
- **JPEG XL** decodes about 2.4x slower than `djxl`; the encoder has no HDR or extra channels other than alpha, and the lossy encoder stores alpha exactly. **JPEG 2000** decodes 1.3x slower than `hayro-jpeg2000` and the encoder has no rate control to a target size.
- **No encoder for HEVC** (HEIC writing covers uncompressed and JPEG items only).
- **Camera RAW** is a clean-room decoder with some compressed variants still missing (compressed ORF, Fujifilm compressed RAF, Nikon small and High Efficiency NEF, CRW, CR3 roll bursts). The demosaic is bilinear-class (no AHD/RCD), no highlight reconstruction or noise reduction, and there is no colour calibration beyond the matrices in the files. Do not expect LibRaw-level colour for every camera. Metadata of RAW files other than DNG can be read, but not listed (`inspect`) or changed.
- **Damaged files**: `Decode::partial` and `DecodeReport` recover what they can for the common formats, `Decode::repair` (CLI `imagia repair`) writes the recovered picture back as a valid file of the same format (a JPEG from its coefficients without recompression for the gray fill, at quality 95 otherwise; GIF, ICO, ICNS, AVIF and camera raw as PNG), but the report covers valid rows only (no per-block mask), JPEG progressive and HEIF/AVIF concealment is limited, and there is no check-only mode without a full decode yet.
- **Unsupported features inside supported formats**: TIFF old-style JPEG, PSD layers, EXR mip levels, DDS volume writing, CMYK in encoders other than JPEG (the image is converted to RGB).
- **Resizing** (`Image::resize`) is single-threaded unless `resize_threads` is used (bands of output rows; the result may differ from one pass by rounding, up to 2 levels, more where alpha is low).
- **Memory**: decoding allocates the whole picture (no streaming of huge PNG/TIFF, no decoding into caller buffers).
- **Verification level**: many readers and writers were checked only against own files or hand-built ones, not yet against the reference programs. The `Verify` section of `docs/TODO.md` lists them; treat such paths (rare raw makers, KTX2 writing, BC6H/BC7 modes, partial decoding, DNG opcodes) as less proven than JPEG, PNG, WebP, TIFF and GIF. The CI workflow has not run yet either.
- **API stability**: the crate is pre-1.0; only `codecs::heif` and `codecs::avif` are public (the pipeline API); every other module of `codecs::*` is private.

## Crate structure

Right now the whole project is one monolithic crate: every codec lives in `src/codecs/<format>/` and shares the `Image` type, `Limits`, the threading helpers and the SIMD kernels. Cargo features keep unused formats out of the build, but you cannot depend on a single codec on its own.

If users need it, I can split part or all of the codecs into separate crates (for example JPEG, PNG, WebP, JPEG XL, JPEG 2000, the camera RAW decoder, the HEVC and AV1 decoders) so they can be reused independently, with the shared types in a small core crate. Open an issue with the codec you want to reuse and why.

## Compared with image-rs

`docs/COMPARISONS.md` lists the differences in formats, threads, limits and speed.

### Converting to and from `image::DynamicImage`

Instead of `libheif_rs::integration::image::register_all_decoding_hooks()`, decode with `imagia::decode` (features `heif`, `avif`) and turn the result into an `image::DynamicImage` with the code from the code below. Orientation (`irot`/`imir`) is already applied, like with libheif. Threads are a runtime choice, not a feature (see `docs/DECISIONS.md`).

Imagia has no feature for the `image` crate, so no dependency has to follow its releases. The conversion is short; copy it into your project and adjust it to your `image` version. They are free functions because a downstream crate cannot implement `From` between two foreign types. A 9-15 bit image becomes 16-bit (values unchanged).

```rust
use image::{DynamicImage, ImageBuffer};
use imagia::{ColorType, Error, Image, Pixels};

pub fn from_dynamic(img: DynamicImage) -> Result<Image, Error> {
    let (w, h) = (img.width(), img.height());
    match img {
        DynamicImage::ImageLuma8(b) => Image::from_u8(w, h, ColorType::Gray, b.into_raw()),
        DynamicImage::ImageLumaA8(b) => Image::from_u8(w, h, ColorType::GrayAlpha, b.into_raw()),
        DynamicImage::ImageRgb8(b) => Image::from_u8(w, h, ColorType::Rgb, b.into_raw()),
        DynamicImage::ImageRgba8(b) => Image::from_u8(w, h, ColorType::Rgba, b.into_raw()),
        DynamicImage::ImageLuma16(b) => Image::from_u16(w, h, 16, ColorType::Gray, b.into_raw()),
        DynamicImage::ImageLumaA16(b) => Image::from_u16(w, h, 16, ColorType::GrayAlpha, b.into_raw()),
        DynamicImage::ImageRgb16(b) => Image::from_u16(w, h, 16, ColorType::Rgb, b.into_raw()),
        DynamicImage::ImageRgba16(b) => Image::from_u16(w, h, 16, ColorType::Rgba, b.into_raw()),
        other => Image::from_u16(w, h, 16, ColorType::Rgba, other.into_rgba16().into_raw()),
    }
}

pub fn to_dynamic(img: Image) -> DynamicImage {
    let (w, h, color) = (img.width(), img.height(), img.color());
    match img.into_pixels() {
        Pixels::U8(v) => match color {
            ColorType::Gray => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLuma8),
            ColorType::GrayAlpha => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLumaA8),
            ColorType::Rgb => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgb8),
            ColorType::Rgba => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgba8),
        },
        Pixels::U16(v) => match color {
            ColorType::Gray => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLuma16),
            ColorType::GrayAlpha => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLumaA16),
            ColorType::Rgb => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgb16),
            ColorType::Rgba => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgba16),
        },
    }
    .unwrap_or_else(|| DynamicImage::new_luma8(w, h))
}
```

## Layout

- `src/` - the crate: `codecs/<format>/`, `ops/`, `simd/`
- `cli/` - the `imagia` command (`imagia-cli`): convert, info, export to every format, round-trip check, a portable benchmark (`cli/README.md`)
- `vendor/rav1d/`, `patches/rav1d/` - vendored AV1 decoder and our changes to it
- `tests/`, `fuzz/`, `bench/`, `scripts/`, `justfile` - tests (`just test`), cargo-fuzz targets, the benchmark system (`just bench-fast`, `docs/results/BENCHMARKS.md`) and helper scripts
- `LICENSE_MIT_CODE` (MIT, our own code), `LICENSE_THIRD_PARTY` (origin, licence and licence text of everything else), `LICENSE_CC_BY_4_TEST_FILES` (the test data and where each family comes from)

## Tests

`just test` runs everything; no external files or programs are needed (fixtures and the corpus are committed, `cargo test` never starts an external tool). Comparisons with ImageMagick, exiftool, libjpeg-turbo, OpenJPEG and the like are `just external-tests` (`scripts/install_external_tools.sh` installs them on Debian or Ubuntu), a separate CI job. Large round-trip tests run with `just test-slow` (feature `slow-tests`, meant for CI).

## License

The code written for this repository is [MIT](LICENSE_MIT_CODE). Ported and vendored code keeps its own licence (BSD-2-Clause, BSD-3-Clause, IJG, MIT, Apache-2.0), listed with the text of each in [LICENSE_THIRD_PARTY](LICENSE_THIRD_PARTY). The test data written here is [CC BY 4.0](LICENSE_CC_BY_4_TEST_FILES); what each test file is and where it came from is in the same file, the few test files of other authors are in [LICENSE_THIRD_PARTY](LICENSE_THIRD_PARTY). No copyleft code is part of the library.

## AI

This project uses AI.
