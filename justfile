set shell := ["bash", "-cu"]

default:
    @just --list

## fix
# fmt + clippy --fix + fmt
[group('fix')]
fix:
    cargo +nightly fmt
    cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets
    cargo +nightly fmt
    # stable rustfmt warns that the nightly-only import options in .rustfmt.toml aren't
    # available on this channel - harmless noise on every run, so it's silenced here.
    cargo fmt 2>/dev/null

## test
# unit and integration tests of both crates, with every feature
[group('test')]
test:
    cargo test --profile rdebug --all-features

# slow tests (large image round trips), meant for CI
[group('test')]
test-slow:
    cargo test --release --features all,slow-tests --test round_trip_large

# stress corpus of cjxl / opj_compress files into tmp/stress_corpus (needs `just corpus-bench` once, cjxl, opj_compress, ffmpeg, magick): `just stress-corpus jxl`
[group('test')]
stress-corpus *kinds:
    python3 -I scripts/make_stress_corpus.py {{kinds}}

# own JPEG XL and JPEG 2000 decoders against jxl-oxide, libjxl (djxl) and openjp2 on tests/corpus and the stress corpus
[group('test')]
test-differential:
    cargo test --release --features all --test jxl_own_differential --test j2k_own_differential
    IMGALIFIER_DIFF_DIR=tmp/stress_corpus/jxl cargo test --release --features all --test jxl_own_differential
    IMGALIFIER_DIFF_DIR=tmp/stress_corpus/j2k cargo test --release --features all --test j2k_own_differential

# clippy on every target with every feature
[group('test')]
clippy:
    cargo clippy --all-targets --all-features

# Own raw decoder against LibRaw and rawler over every tmp/raw_samples/<ext> folder (fetch the samples with scripts/fetch_raw_samples.py)
[group('test')]
verify-raw *args:
    scripts/build_raw_tools.sh
    cargo build --release --features raw,raw-reference --example raw_inspect
    python3 -I scripts/verify_raw_libraw.py {{args}} tmp/raw_samples/*

# The same over every sample, `JOBS` files at a time (default 12), report in tmp/test_out/verify_raw_all.txt.
[group('test')]
verify-raw-parallel:
    scripts/build_raw_tools.sh
    cargo build --release --features raw,raw-reference --example raw_inspect --example rawler_dump
    scripts/verify_raw_parallel.sh

## bench
# Heavy: run on an idle machine. `BENCH_SECS` is the time budget per case (default 2), `BENCH_JSON=file` appends one
# JSON line per case, `IMGALIFIER_BENCH_DIR` adds real files, `filter` is a substring of the case name.
# Compare two runs with `python3 -I scripts/bench_compare.py old.json new.json`.

# pipeline and HEVC benchmarks of imgalifier-heif
[group('bench')]
bench-heif *filter:
    cargo bench --features heif --bench heif_pipeline -- {{filter}}

# AVIF benchmarks of imgalifier-avif
[group('bench')]
bench-avif *filter:
    cargo bench --features avif --bench avif_decode -- {{filter}}

# both benchmark suites, results appended to tmp/bench.json
[group('bench')]
bench:
    mkdir -p tmp
    BENCH_JSON=tmp/bench.json cargo bench --features heif,avif

## samples
# The compare recipes need a sample set that is not part of this repository: `samples` holds <origin>/<file> files,
# `refs` holds <origin>__<file>/libheif.png reference pictures (layout of the Czkawka zune_heic_test harness).
# Instead of PNGs the reference can be RGBA dumps (<origin>__<file>.rgba: u32 LE width, height, flags, then RGBA8)
# made with a reference decoder: set LIBHEIF_REF (heic) or LIBAVIF_REF (avif) to their directory.

# HEIC/HEIF files vs a reference (one line per file on stdout, summary on stderr)
[group('samples')]
compare-heic samples refs *filter:
    cargo run --release -q --features heif --example heif_compare -- {{samples}} {{refs}} {{filter}}

# AVIF files vs a reference
[group('samples')]
compare-avif samples refs *filter:
    cargo run --release -q --features avif --example avif_compare_avif -- {{samples}} {{refs}} {{filter}}

# Parse containers only: VERBOSE=1 lists items, properties and references
[group('samples')]
inspect *files:
    cargo run --release -q --features heif --example heif_inspect -- {{files}}

# Time decoding of the given HEIC files
[group('samples')]
time-heic *files:
    cargo run --release -q --features heif --example heif_bench -- {{files}}

## fuzz
# cargo-fuzz (nightly): targets decode, by_format (forced codec), threads (1 vs 4 threads must agree), heic, avif, container, mini, items, transform, convert, cdef_avx2, wiener_avx2, encode_threads (1 vs 4 thread encoders must write equal bytes), jpeg_avx2 and jpeg_idct_avx2; the corpus directory is yours (not tracked)
[group('fuzz')]
fuzz target corpus seconds="600":
    cd fuzz && cargo +nightly fuzz run {{target}} {{corpus}} -- -max_total_time={{seconds}} -rss_limit_mb=3000 -timeout=20 -max_len=30000

# Miri (nightly) over the unit tests of the given features and name filter; slow, pick narrow filters
[group('fuzz')]
miri features="jpeg png" filter="":
    MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test --lib --features "{{features}}" -- {{filter}}

## vendoring
# Re-vendor rav1d from a local checkout (see THIRD_PARTY.md)
[group('vendoring')]
vendor-rav1d path:
    scripts/vendor_rav1d.sh {{path}}

## release
# `just publish`: dry run (tests, clippy, `cargo publish --dry-run`). `just publish --force` publishes for real.
# Needs `cargo login` and a clean git tree.

# dry run of publishing; add --force to really publish
[group('release')]
publish *args:
    #!/usr/bin/env bash
    set -euo pipefail
    force=0
    for arg in {{args}}; do
        case "$arg" in
            --force) force=1 ;;
            *) echo "unknown argument '$arg' (the only supported one is --force)" >&2; exit 2 ;;
        esac
    done
    cargo test --all-features
    cargo clippy --all-targets --all-features -- -D warnings
    if [ "$force" = 1 ]; then
        cargo publish
    else
        cargo publish --dry-run
        echo "dry run ok; run 'just publish --force' to publish for real"
    fi

## corpus
# Strip metadata from corpuss/ in place (originals are copied to tmp/backups/corpus_originals)
[group('corpus')]
sanitize-corpus:
    python3 -I scripts/sanitize_corpus.py

# Small test files of every format into tests/corpus (committed), from the photos in corpuss/
[group('corpus')]
corpus:
    python3 -I scripts/make_corpus.py

# Fails when a corpus file carries metadata that could come from the source photos (needs exiftool)
[group('corpus')]
check-corpus-metadata:
    python3 -I scripts/check_corpus_metadata.py

# Large benchmark files into tmp/bench_corpus (not committed)
[group('corpus')]
corpus-bench:
    python3 -I scripts/make_corpus.py --bench

# Extra large sizes, e.g. just corpus-bench-sizes 4096x3072,10000x10000
[group('corpus')]
corpus-bench-sizes sizes:
    python3 -I scripts/make_corpus.py --bench-sizes {{sizes}}

## bench system
# Slow, fast and ultrafast benchmark of every format and implementation (see doc/benchmarks.md). Results are appended to benchmark-results/<mode>.csv and a run resumes where it stopped.
# Filters for all recipes: `--format jpeg,png`, `--file q90`, `--impl djxl,imgalifier`, `--op decode|encode`; `--smoke` runs 2 files per format into tmp/test_out/bench_smoke;
# `--rerun failed|all`, `--limit <seconds per item>`, `--jobs <ultrafast concurrency>`, `--dry-run`. Needs `just corpus-bench` once.

# reference tools that are not packaged (oxipng, libjpeg-turbo 3) into tmp/tools
[group('bench')]
bench-tools:
    bash scripts/install_bench_tools.sh

# in-process runner of the benchmark system
[group('bench')]
bench-build:
    cargo build --release -p imgalifier-bench --bin bench_item

# normal benchmark: every file, every implementation, 1 warm-up + 5 iterations, single-thread (pinned) and multi-thread variants, 20 s limit per item
[group('bench')]
bench-slow *args: bench-build
    python3 -I scripts/bench_run.py run slow {{args}}

# one measured iteration of everything, one item at a time
[group('bench')]
bench-fast *args: bench-build
    python3 -I scripts/bench_run.py run fast {{args}}

# one iteration, single-threaded only, 6 items at once (rough timings, finds crashes and mismatches quickly)
[group('bench')]
bench-ultrafast *args: bench-build
    python3 -I scripts/bench_run.py run ultrafast {{args}}

# state of a mode from its CSV and the item plan, runs nothing: `just bench-status fast --format jpeg`
[group('bench')]
bench-status mode="slow" *args:
    python3 -I scripts/bench_run.py status {{mode}} {{args}}

# markdown comparison tables of the CSVs (all of benchmark-results/ by default): `just bench-report benchmark-results/slow.csv --out tmp/report.md`
[group('bench')]
bench-report *args:
    python3 -I scripts/bench_report.py {{args}}

# Resize comparison (imgalifier, fast_image_resize, pic-scale-safe) into results/latest/resize.md
[group('bench')]
bench-resize *args: corpus-bench
    cargo run --release -p imgalifier-bench -- resize --manifest tmp/bench_corpus/bench.tsv {{args}}

# Lossless encoder comparison (imgalifier, png, tiff, image-webp, jxl-encoder) into results/latest/encoders.md
[group('bench')]
bench-encoders *args: corpus-bench
    cargo run --release -p imgalifier-bench -- encoders --manifest tmp/bench_corpus/bench.tsv {{args}}

# Codec benchmark (imgalifier against the Rust alternatives) on the generated benchmark files
[group('bench')]
bench-codecs *args: corpus-bench
    cargo run --release -p imgalifier-bench -- bench --manifest tmp/bench_corpus/bench.tsv {{args}}

# Corpus files as seeds for the `decode`, `frames`, `threads` and `by_format` fuzz targets (by_format gets a zero selector byte, all seeds start as JPEG)
[group('fuzz')]
fuzz-seeds:
    mkdir -p fuzz/corpus/decode
    find tests/corpus -type f -not -name '*.tsv' -exec cp -n {} fuzz/corpus/decode/ \;
    mkdir -p fuzz/corpus/raw_own
    IMGALIFIER_SAVE_SEEDS=1 cargo test --features raw --test raw_own
    IMGALIFIER_SAVE_SEEDS=1 cargo test --features raw --lib lossless_crx_tracks_decode
    cp -n tmp/test_out/raw_own_seeds/* fuzz/corpus/raw_own/
    mkdir -p fuzz/corpus/frames
    find tests/animation tests/data/webp_anim -type f -exec cp -n {} fuzz/corpus/frames/ \;
    mkdir -p fuzz/corpus/threads
    find tests/corpus -type f -not -name '*.tsv' -exec cp -n {} fuzz/corpus/threads/ \;
    mkdir -p fuzz/corpus/by_format
    bash scripts/seed_by_format.sh

## checks
# the library must never pull C/C++ code: no *-sys, cc, cmake, nasm or bindgen in its tree
[group('test')]
check-no-c:
    #!/usr/bin/env bash
    set -euo pipefail
    bad=$(cargo tree -p imgalifier --features all -e normal,build --prefix none | sed 's/ v[0-9].*//' | sort -u | grep -E -- '-sys$|^cc$|^cmake$|nasm|^bindgen$|^pkg-config$' || true)
    if [ -n "$bad" ]; then echo "C dependencies in imgalifier: $bad"; exit 1; fi
    echo "imgalifier: no C dependencies"

# FORMATS_MATRIX.md and .tsv: every corpus file decoded by imgalifier and the Rust alternatives (versions from Cargo.lock); fails on regressions, `just matrix --accept` stores them anyway
[group('corpus')]
matrix *args:
    python3 -I scripts/format_matrix.py {{args}}
