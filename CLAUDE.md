# imagia

Pure-Rust image decoding and encoding with metadata handling in one crate, an alternative to image-rs with more codecs and per-call control (threads, limits). No C/C++ dependencies. `README.md` has the goals and usage.

## Where things are

- `src/` the library (`codecs/`, `decode.rs`, `encode.rs`, `meta/`, `icc/`, `dicom/`), `cli/` the `imagia` binary, `imagia-extras/` the rare formats removed from imagia in 0.3 as a separate crate (decoders and encoders, one feature per format, `register_all`), `imagia-viewer/` a picture viewer on the GUI framework zelazo, a workspace of its own with its own `CLAUDE.md`, `bench/` benchmark harness against other implementations, `verify/` verification against reference tools, `fuzz/` fuzz targets, `tests/` integration tests, `examples/`, `vendor/` and `patches/` vendored third party code (patched, not linted), `references/` and `corpuss/` reference sources and test files, `scripts/` Python and shell helpers.

## Docs

- `README.md` what it is, for whom, quick start; `CHANGELOG.md` user visible changes.
- `docs/DECISIONS.md` architectural decisions, non-goals and the clean-room rules of the raw decoder; **start here**. `docs/TODO.md` open work only.
- `docs/FORMATS.md` supported formats and their state, the camera raw decoder notes and the specifications used.
- `docs/EXTERNAL_DEPS.md` problems in external crates (tiny-skia blend bug) and workarounds.
- `docs/COMPARISONS.md` against image-rs, and notes on the other implementations per format.
- `docs/results/` measurements and generated reports: `VERIFICATION.md`, `BENCHMARKS.md`, `RAW_UNSUPPORTED_SAMPLES.md`, `FORMATS_MATRIX.md` (and `.tsv`, `just matrix`); `benchmark-results/` the raw benchmark output.
- The feature list is the table in `src/lib.rs` (same as in `README.md`), an API tour is `examples/readme.rs` (same as the code block of `README.md`); keep both copies in sync by hand.

## Working rules

Global rules apply (tmp/, TODO.md, formatting with `just fix`). Project specifics: the camera raw decoder is clean-room (rules in `docs/DECISIONS.md`); tests, scripts and benches write only below `tmp/` (tests: `tmp/test_out/`).
