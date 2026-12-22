# imagia-extras

Decoders and encoders of rare image formats for [imagia](https://crates.io/crates/imagia), in pure Rust. imagia keeps the popular formats; the formats that almost nobody needs live here, each behind its own cargo feature (all on by default), so a program pays only for what it reads.

Formats: PCX and DCX, SGI, Sun raster, XBM, XPM, XWD, WBMP, farbfeld, PGX, AVS, MTV, VIFF, HRZ, Palm, OTB, CUT, Xcursor, Softimage PIC, RLA, MSP, GIMP pattern and brush, FLI/FLC, NRRD, Bio-Rad PIC, Utah RLE, PIX, MATLAB MAT, MIFF (raw, RLE, zip, bzip2, lzma), FITS, Cineon, ILBM, Sixel, TIM, the texture formats KTX and KTX 2.0 (BCn, ETC1/2, EAC, ASTC, zlib and Zstandard supercompression, mip chains, float), VTF, ASTC and PKM, and the old computer formats Degas, NEOchrome, GEM, ZX Spectrum SCR, Koala, Art Studio, Doodle, MSX and MacPaint.

## Use

```rust
// teach imagia::decode (and Decode::run) the formats of the enabled features
imagia_extras::register_all();
let image = imagia::decode(&std::fs::read("picture.pcx")?)?;

// or use one format directly, with encoding
let bytes = imagia_extras::pcx::encode(&image)?;
let again = imagia_extras::Format::Pcx.decode(&bytes, &imagia_extras::default_options())?;
```

`register_all` adds one decoder, [`Extras`], to imagia's registry. It is asked before the built-in formats, so it leaves everything imagia detects by itself alone. `Decode::new(bytes).decoder(Arc::new(Extras))` uses it for a single call, and a call that sets `Decode::format` skips it. `imagia::decode`, `Decode::run`, `Decode::frames` (every mip level and cube face of a KTX file, every page of a DCX file, every size of an Xcursor file), `imagia::info` (which reports `Format::Custom`), `imagia::frame_count` and `imagia::decode_float` (FITS, NRRD, RLA, KTX and ASTC keep their float samples) all see these formats once `register_all` was called. The same is available per format: `ktx::decode_pages`, `ktx::decode_pages_float`, `fits::decode_float` and so on.

Every format module has `encode(&Image)` (KTX 2.0 and ASTC have more writers: `ktx::encode2*`, `astc::encode` with a block footprint); `Format::encode` picks the default one. Formats that store only some colour types or sizes return `Error::Unsupported` for the others.

## Licence

MIT, see `LICENSE`; third party test files in `LICENSE_THIRD_PARTY`; test data CC BY 4.0.
