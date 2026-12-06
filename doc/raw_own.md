# Own camera raw decoder (`raw-own`)

A decoder for camera raw files written in this repository, as a replacement for the `rawler` dependency (LGPL-2.1, panics on malformed TIFF structures, `rawloader` heritage). The code lives in `src/codecs/raw_own/`, the public surface in `imgalifier::raw` (`decode_mosaic`, `RawMosaic`, `Tone`, `Maker`) and `Decode::raw_backend(RawBackend::Own)`.

Status: DNG (see `FORMATS.md`); every other maker is detected (`raw::detect`) and fails with `Error::Unsupported` naming it. `RawBackend::Auto` keeps using `rawler` when the `raw` feature is compiled in; switching the default is an open item in `TODO.md` that needs the verification below to pass for the format.

## Clean-room rules

The decoder is licensed with the rest of the crate and must not be a derivative of LGPL, GPL or otherwise incompatible code.

- Written only from published format documents, tag tables and file analysis (hex dumps of CC0 sample files). The documents are listed below; `scripts/fetch_raw_specs.sh` downloads them into `tmp/specs/raw/` (never committed: copyright of their publishers).
- The source of `rawler`, `rawloader`, LibRaw, dcraw, RawSpeed, darktable, libopenraw, exiv2, ExifTool's Perl code and Adobe's DNG SDK is not read, copied or translated while writing this decoder. Their tag-name documentation pages (not the code) are fine.
- LibRaw and `rawler` are used as black boxes: run them on a file and compare outputs (`scripts/libraw_dump.c`, `scripts/verify_raw_libraw.py`). A difference is investigated from the format documents and the file, not from their sources. Behaviour of a reference that is only visible in its source (camera quirks, black-level presets) is not reproduced from there; derive it from the files or leave it out.
- Per-camera data (colour matrices, black and white levels, crops) is not copied from other projects' tables. For DNG the file carries it; for other makers it comes from the files themselves or from tables released under a compatible licence (CC0 samples with their metadata), recorded in `THIRD_PARTY.md` when added.
- Test inputs are CC0 samples from https://raw.pixls.us/ (`scripts/fetch_raw_samples.py`); https://rawdb.dnglab.org/ (the dnglab project's sample database) is a second source for cameras missing there, but its page is script driven, `fetch_raw_samples.py` does not read it, and the licence of each file has to be checked before use (do not assume CC0; keep such files in `tmp/raw_samples/` only, never commit them), files made by this crate's encoders, or hand-built files in `tests/raw_own.rs`. Nothing downloaded is committed.

## Documents

Downloaded by `scripts/fetch_raw_specs.sh` into `tmp/specs/raw/`:

| File | Content | Used for |
| --- | --- | --- |
| `dng_spec_1_7_1_0.pdf` | Adobe Digital Negative Specification 1.7.1.0 | DNG tags, compression, levels, colour model (chapters 3 to 6) |
| `tiff6.pdf` | TIFF 6.0 | IFD structure, strips, tiles, predictors |
| `t81.pdf` | ITU-T T.81 | lossless and DCT JPEG streams in raw files |
| `canon_cr3.md` | community description of the CR3 container (`lclevy/canon_cr3`) | CR3 (ISOBMFF boxes, CRX codec) |
| `tags_{DNG,Canon,Nikon,Sony,Olympus,Panasonic,Pentax,Samsung,FujiFilm}.html` | ExifTool tag documentation | tag numbers and value meanings of the maker formats |

Still to find or write down before the matching format starts (see `TODO.md`): TIFF/EP (ISO 12234-2, paywalled; the DNG text repeats what is needed), CIPA DC-008 (Exif), Canon CR2 and CRW layouts, Nikon NEF compression, Sony ARW, Olympus ORF, Panasonic RW2, Fujifilm RAF and X-Trans, Pentax PEF, Samsung SRW, Minolta MRW, Kodak, Hasselblad 3FR, Phase One IIQ. For most of them no complete public specification exists; the layout has to be derived from sample files, with the ExifTool tag tables as the field dictionary.

## Verification

- `just verify-raw` (or the commands in `scripts/verify_raw_libraw.py`): builds the LibRaw dump tool and the `raw_inspect` example, runs both over `tmp/raw_samples/`, and compares the unprocessed mosaic (exact; lossy DCT data may differ in rare samples), the CFA grid, levels and crop (informational), the linear development against LibRaw (PSNR after a per-channel gain fit) and the sRGB development against `rawler`.
- `tests/raw_own.rs`: hand-built DNGs for every sample coding (packed 12-bit, 16-bit both byte orders, lossless JPEG tiles with padding and a different JPEG shape, Deflate with predictor, linearization table), a neutral-scene colour check, round trip with `Encode::Dng`, damaged files.
- `fuzz/fuzz_targets/raw_own.rs` (`just fuzz raw_own`): `decode_mosaic_limited`, `develop` and the `Decode` entry with the own backend on arbitrary bytes.
- `tests/corpus_*`/`decode` fuzz targets skip `Format::Raw` because `rawler` panics on malformed input; the `raw_own` target covers the own decoder instead.
