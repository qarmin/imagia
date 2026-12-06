## Version 0.2.0 - ??.??.????r

- Added decoders and encoders for JPEG, lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, JPEG XL, PNG, APNG, GIF, WebP, TIFF, BigTIFF, BMP, ICO, TGA, QOI, PNM, farbfeld, PCX, SGI, Sun raster, WBMP, XBM, XPM, XWD, ICNS, AVS, MTV, VIFF, RLA, Softimage, Utah RLE, PIX, KTX, VTF, PKM, Palm, OTB, CUT, Xcursor, MSP, GIMP pattern and brush, FLI, HRZ, Amiga ILBM, Sixel, Atari Degas and NEOchrome, GEM, ZX Spectrum, PlayStation TIM, C64 Koala, Art Studio and Doodle, MSX, MacPaint, HDR, OpenEXR, DDS, DPX, Cineon, FITS, PSD, MIFF, NRRD, MATLAB MAT, Bio-Rad, PGX, DICOM RLE, HEIF/HEIC, AVIF and camera RAW
- Reading, listing, changing and removing metadata (EXIF tags by name, XMP properties, IPTC datasets, comments, ICC) of JPEG, PNG, APNG, WebP, GIF, JPEG XL, TIFF, BigTIFF, HEIF and AVIF files without touching the pixel data, as `Cow` results, in place or on files
- `Decode::strict` reports damage that decoders tolerate by default (PNG chunk checksums and data after IEND, JPEG without EOI, GIF without trailer, WebP with a wrong RIFF size, trailing data)
- One common interface for all formats (`decode`, `Decode`, `Encode`, `Image`, `Limits`, `Batch`, metadata, orientation, scaling) instead of a separate crate with its own API for each one; every format is behind its own cargo feature
- `imagia-cli`: the `imagia` command with `convert`, `info`, `formats`, `export-all`, `roundtrip`, `bench` and `bench-compare`, with a built-in photo so it runs on a board with nothing but the binary
- Renamed the project from `imgalifier` to `imagia`: the crate, `imagia-cli` and the `imagia` command, `imagia-bench`, the `IMAGIA_*` environment variables and all type names
- Fixed: PSB files did not compile on 32-bit targets (layer section length shifted by 32 bits in `usize`)

## Version 0.1.0 - 03.11.2026r

- Initial release
