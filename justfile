
BIN_NAME := "bench_item"
set shell := ["bash", "-cu"]

default:
    @just --list

## fix
# clippy --fix, then nightly fmt and stable fmt
[group('fix')]
fix:
    cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets
    # nightly groups imports (options in .rustfmt.toml), stable has the last word because CI checks with it; stable
    # warns about those nightly-only options, so its stderr is dropped
    cargo +nightly fmt --all
    cargo fmt --all 2>/dev/null
    just fix-python

## test
# unit and integration tests of both crates, with every feature
[group('test')]
test:
    cargo nextest run --cargo-profile rdebug --all-features --no-fail-fast
    cargo test --profile rdebug --all-features --doc
    cargo nextest run --cargo-profile rdebug -p imagia-cli --no-fail-fast
    cargo nextest run --cargo-profile rdebug -p imagia-extras --no-fail-fast

# differential tests against other implementations (separate crate `verify/` with its own Cargo.lock)
[group('test')]
test-verify *filter:
    cargo nextest run --release --manifest-path verify/Cargo.toml --no-fail-fast {{filter}}

# comparisons with external programs (ImageMagick, exiftool, libjpeg-turbo, OpenJPEG, ...); `cargo test` never starts them, a missing tool fails here; `bash scripts/install_external_tools.sh` installs them on Debian or Ubuntu
[group('test')]
external-tests:
    bash scripts/check_external_tools.sh
    PATH=$PWD/tmp/tools/ljt/bin:$PWD/tmp/tools/bin:$PATH LD_LIBRARY_PATH=$PWD/tmp/tools/ljt/lib IMAGIA_EXTERNAL_TESTS=1 cargo nextest run --cargo-profile release-checked --all-features --lib --test all --no-fail-fast

# slow tests (large image round trips), meant for CI
[group('test')]
test-slow:
    cargo test --release --features common,professional,raw,metadata,resize,slow-tests --test all round_trip_large::

# stress corpus of cjxl / opj_compress files into tmp/stress_corpus (needs `just corpus-bench` once, cjxl, opj_compress, ffmpeg, magick): `just stress-corpus jxl`
[group('test')]
stress-corpus *kinds:
    python3 -I scripts/make_stress_corpus.py {{kinds}}

# own SVG renderer against resvg on the resvg test suite (cloned into tmp/resvg-src once); per-file table in tmp/test_out/svg_resvg.tsv, set IMAGIA_SVG_DUMP=<dir> to get PNGs of the differences
[group('test')]
svg-suite:
    [ -d tmp/resvg-src ] || git clone --depth 1 https://github.com/linebender/resvg.git tmp/resvg-src
    cargo test --release --manifest-path verify/Cargo.toml svg_resvg -- --nocapture

# own JPEG XL and JPEG 2000 decoders against jxl-oxide, libjxl (djxl) and openjp2 on tests/corpus and the stress corpus
[group('test')]
test-differential:
    cargo test --release --manifest-path verify/Cargo.toml -- jxl_own_differential:: j2k_own_differential::
    IMAGIA_DIFF_DIR=$PWD/tmp/stress_corpus/jxl cargo test --release --manifest-path verify/Cargo.toml jxl_own_differential::
    IMAGIA_DIFF_DIR=$PWD/tmp/stress_corpus/j2k cargo test --release --manifest-path verify/Cargo.toml j2k_own_differential::

# clippy on every target with every feature
[group('test')]
clippy:
    cargo clippy --all-targets --all-features
    cargo clippy -p imagia-cli --all-targets
    cargo clippy -p imagia-extras --all-targets
    cargo clippy --manifest-path verify/Cargo.toml --all-targets

# Own raw decoder against LibRaw and rawler over every tmp/raw_samples/<ext> folder (fetch the samples with scripts/fetch_raw_samples.py)
[group('test')]
verify-raw *args:
    scripts/build_raw_tools.sh
    cargo build --release --features raw --example raw_inspect
    cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
    python3 -I scripts/verify_raw_libraw.py {{args}} tmp/raw_samples/*

# The same over every sample, `JOBS` files at a time (default 12), report in tmp/test_out/verify_raw_all.txt.
[group('test')]
verify-raw-parallel:
    scripts/build_raw_tools.sh
    cargo build --release --features raw --example raw_inspect
    cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
    scripts/verify_raw_parallel.sh

## fuzz
# cargo-fuzz (nightly): targets decode, by_format (forced codec, every enabled format), threads (1 vs 4 threads must agree), transform, convert, cdef_avx2, wiener_avx2, encode_threads (1 vs 4 thread encoders must write equal bytes), hevc_inter_avx2, jpeg_avx2 and jpeg_idct_avx2; the corpus directory is yours (not tracked)
[group('fuzz')]
fuzz target corpus seconds="600":
    cd fuzz && cargo +nightly fuzz run {{target}} {{corpus}} -- -max_total_time={{seconds}} -rss_limit_mb=3000 -timeout=20 -max_len=30000

# SVG fuzz target in its own small crate (the full fuzz crate needs over 12 GB of RAM to build with coverage); seed the corpus with `scripts/seed_svg_fuzz_corpus.sh`
[group('fuzz')]
fuzz-svg seconds="600":
    cd fuzz/svg_only && cargo +nightly fuzz run --fuzz-dir . svg -- -max_total_time={{seconds}} -rss_limit_mb=2048 -timeout=10

# Miri (nightly) over the unit tests of the given features and name filter; slow, pick narrow filters
[group('fuzz')]
miri features="jpeg png" filter="":
    MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test --lib --features "{{features}}" -- {{filter}}

## deps
# Upgrades every dependency of the library and bench (workspace), verify and fuzz to the newest releases, also across incompatible versions (pinned `=x.y.z` versions the zune git revisions stay), then refreshes the lock files; needs cargo-edit
[group('deps')]
upgrade:
    for manifest in Cargo.toml verify/Cargo.toml fuzz/Cargo.toml; do cargo upgrade --incompatible --exclude zune-jpeg --exclude zune-core --exclude zenjpeg --manifest-path "$manifest"; done
    for manifest in Cargo.toml verify/Cargo.toml fuzz/Cargo.toml; do cargo update --manifest-path "$manifest"; done

## vendoring
# Re-vendor rav1d from a local checkout (see LICENSE_THIRD_PARTY)
[group('vendoring')]
vendor-rav1d path:
    scripts/vendor_rav1d.sh {{path}}

## release
# `just publish`: tests, clippy, a dry run of `imagia` and a package listing of `imagia-cli` (its dry run needs imagia on crates.io), then asks; only a capital Y publishes `imagia` and then `imagia-cli`. Fails unless the branch is master with a clean tree. Needs `cargo login`.
[group('release')]
publish:
    #!/usr/bin/env bash
    set -euo pipefail
    branch=$(git branch --show-current)
    if [ "$branch" != "master" ]; then
        echo "publish only from the master branch, this is '$branch'" >&2
        exit 1
    fi
    if [ -n "$(git status --porcelain)" ]; then
        echo "publish needs a clean working tree" >&2
        exit 1
    fi
    version=$(cargo pkgid -p imagia | sed 's/.*[#@]//')
    cargo nextest run --cargo-profile release-checked --all-features --no-fail-fast
    cargo test --profile release-checked --all-features --doc
    cargo nextest run --release --manifest-path verify/Cargo.toml --no-fail-fast
    cargo nextest run --release -p imagia-extras --no-fail-fast
    cargo clippy --all-targets --all-features -p imagia -p imagia-extras -p imagia-cli -- -D warnings
    echo "== dry run: imagia $version"
    cargo publish --dry-run -p imagia
    echo "== package listing: imagia-extras and imagia-cli"
    cargo package -p imagia-extras --list
    cargo package -p imagia-cli --list
    read -r -p "Publish imagia $version, then imagia-extras and imagia-cli to crates.io? Type Y to confirm: " answer
    if [ "$answer" != "Y" ]; then
        echo "Not published."
        exit 1
    fi
    cargo publish -p imagia
    cargo publish -p imagia-extras
    cargo publish -p imagia-cli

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
# Slow, fast and ultrafast benchmark of every format and implementation (see docs/results/BENCHMARKS.md). Results are appended to benchmark-results/<mode>.csv and a run resumes where it stopped.
# Filters for all recipes: `--format jpeg,png`, `--file q90`, `--impl djxl,imagia`, `--op decode|encode`; `--smoke` runs 2 files per format into tmp/test_out/bench_smoke;
# `--rerun failed|all`, `--limit <seconds per item>`, `--jobs <ultrafast concurrency>`, `--dry-run`. Needs `just corpus-bench` once.

# reference tools that are not packaged (oxipng, libjpeg-turbo 3) into tmp/tools
[group('bench')]
bench-tools:
    bash scripts/install_bench_tools.sh

# in-process runner of the benchmark system
[group('bench')]
bench-build:
    cargo build --release -p imagia-bench --bin bench_item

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

# Resize comparison (imagia, fast_image_resize, pic-scale-safe) into tmp/bench/latest/resize.md
[group('bench')]
bench-resize *args: corpus-bench
    cargo run --release -p imagia-bench -- resize --manifest tmp/bench_corpus/bench.tsv {{args}}

# Lossless encoder comparison (imagia, png, tiff, image-webp, jxl-encoder) into tmp/bench/latest/encoders.md
[group('bench')]
bench-encoders *args: corpus-bench
    cargo run --release -p imagia-bench -- encoders --manifest tmp/bench_corpus/bench.tsv {{args}}

# Codec benchmark (imagia against the Rust alternatives) on the generated benchmark files
[group('bench')]
bench-codecs *args: corpus-bench
    cargo run --release -p imagia-bench -- bench --manifest tmp/bench_corpus/bench.tsv {{args}}

# Corpus files as seeds for the `decode`, `frames`, `threads` and `by_format` fuzz targets (by_format gets a zero selector byte, all seeds start as JPEG)
[group('fuzz')]
fuzz-seeds:
    mkdir -p fuzz/corpus/decode
    find tests/corpus -type f -not -name '*.tsv' -exec cp -n {} fuzz/corpus/decode/ \;
    mkdir -p fuzz/corpus/raw_own
    IMAGIA_SAVE_SEEDS=1 cargo test --features raw --test all raw_own::
    IMAGIA_SAVE_SEEDS=1 cargo test --features raw --lib crx_tracks_decode
    cp -n tmp/test_out/raw_own_seeds/* fuzz/corpus/raw_own/
    mkdir -p fuzz/corpus/frames
    find tests/animation tests/data/webp_anim -type f -exec cp -n {} fuzz/corpus/frames/ \;
    mkdir -p fuzz/corpus/threads
    find tests/corpus -type f -not -name '*.tsv' -exec cp -n {} fuzz/corpus/threads/ \;
    mkdir -p fuzz/corpus/by_format
    bash scripts/seed_by_format.sh

## checks
# the no_std build: every capable format alone and together without `std` (host, aarch64-unknown-none and 32-bit x86)
[group('test')]
check-no-std:
    bash scripts/check_no_std.sh

# WebAssembly: every format alone for `wasm32-unknown-unknown`, then the test files decoded and encoded under Node (22 or later) with the results of the native build
[group('test')]
check-wasm:
    bash scripts/check_wasm.sh

# every feature alone and pairs of light features, with and without std (cargo-hack)
[group('test')]
check-features:
    bash scripts/check_features.sh

# every format of imagia-extras builds alone without warnings
[group('test')]
check-extras-features:
    bash scripts/check_extras_features.sh

# the library must never pull C/C++ code: no *-sys, cc, cmake, nasm or bindgen in its tree
[group('test')]
check-no-c:
    #!/usr/bin/env bash
    set -euo pipefail
    bad=$(cargo tree -p imagia --features common,professional,raw -e normal,build --prefix none | sed 's/ v[0-9].*//' | sort -u | grep -E -- '-sys$|^cc$|^cmake$|nasm|^bindgen$|^pkg-config$' || true)
    if [ -n "$bad" ]; then echo "C dependencies in imagia: $bad"; exit 1; fi
    echo "imagia: no C dependencies"

# docs/results/FORMATS_MATRIX.md and .tsv: every corpus file decoded by imagia and the Rust alternatives (versions from Cargo.lock); fails on regressions, `just matrix --accept` stores them anyway
[group('corpus')]
matrix *args:
    python3 -I scripts/format_matrix.py {{args}}

## cli
# release build of the CLI without debug symbols
cli_release_env := "RUSTFLAGS='' CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=symbols"

# Installs the `imagia` command: `localhost` with cargo install, otherwise over ssh (a bare IP means $USER@IP, the local user name) into ~/.cargo/bin, built for the detected architecture against glibc 2.28 (needs cargo-zigbuild)
[group('cli')]
install target="localhost":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "{{ target }}" = localhost ]; then
        {{ cli_release_env }} cargo install --locked --path cli
        exit
    fi
    just _cli_deploy "{{ target }}"

# Installs on `target` as `install` does and runs `imagia bench` there at once; the report is printed and saved in tmp/bench/cli/
[group('cli')]
test-perf target *args:
    #!/usr/bin/env bash
    set -euo pipefail
    dest=$(just _cli_dest "{{ target }}")
    just _cli_deploy "$dest"
    mkdir -p tmp/bench/cli
    report="tmp/bench/cli/${dest#*@}-$(date +%Y%m%d-%H%M%S).txt"
    ssh "$dest" '~/.cargo/bin/imagia bench {{ args }}' | tee "$report"
    echo "saved $report"

alias test_perf := test-perf

_cli_dest target:
    #!/usr/bin/env bash
    if [[ "{{ target }}" == *@* ]]; then echo "{{ target }}"; else echo "${USER:-$(whoami)}@{{ target }}"; fi

_cli_deploy target:
    #!/usr/bin/env bash
    set -euo pipefail
    dest=$(just _cli_dest "{{ target }}")
    triple=$(just _cli_target "$dest")
    echo "Detected $triple on $dest"
    {{ cli_release_env }} cargo zigbuild --release -p imagia-cli --target "$triple.2.28"
    # removing first, scp into a running binary fails with "Text file busy"
    ssh "$dest" 'mkdir -p ~/.cargo/bin && rm -f ~/.cargo/bin/imagia'
    scp -O "target/$triple/release/imagia" "$dest:.cargo/bin/imagia"
    ssh "$dest" '~/.cargo/bin/imagia --version'

# Checks the glibc loader rather than `uname -m`, because a 64-bit kernel can run a 32-bit userland
_cli_target dest:
    #!/usr/bin/env bash
    set -euo pipefail
    arch=$(ssh {{ dest }} 'if [ -e /lib/ld-linux-aarch64.so.1 ]; then echo aarch64; elif [ -e /lib/ld-linux-armhf.so.3 ]; then echo armhf; else uname -m; fi')
    case "$arch" in
        aarch64|arm64) echo aarch64-unknown-linux-gnu ;;
        armhf|armv7l) echo armv7-unknown-linux-gnueabihf ;;
        x86_64) echo x86_64-unknown-linux-gnu ;;
        *) echo "unsupported architecture: $arch" >&2; exit 1 ;;
    esac

# Runs the tests as a 32-bit build under qemu-arm with overflow checks: lengths read from a file wrap `usize` there. Each test gets its own process, since all together they need more than 4 GiB; about 10 min
[group('test')]
test-armv7 filter="":
    CARGO_TARGET_DIR=target/armv7-tests RUSTFLAGS="" cargo zigbuild --tests --all-features -p imagia --profile release-checked --target armv7-unknown-linux-musleabihf
    scripts/run_32bit_tests.sh target/armv7-tests qemu-arm "{{ filter }}"

# The same for 32-bit x86, which this CPU runs itself: the quicker way to catch `usize` overflows and code that assumes x86_64
[group('test')]
test-i686 filter="":
    rustup target add i686-unknown-linux-musl
    CARGO_TARGET_DIR=target/i686-tests RUSTFLAGS="" cargo zigbuild --tests --all-features -p imagia --profile release-checked --target i686-unknown-linux-musl
    scripts/run_32bit_tests.sh target/i686-tests "" "{{ filter }}"

# Runs the armv7 build of the CLI under qemu-arm (default `roundtrip`), to catch 32-bit ARM failures without a board; times under qemu mean nothing
[group('cli')]
cli-qemu-armv7 *args="roundtrip":
    {{ cli_release_env }} cargo zigbuild --release -p imagia-cli --target armv7-unknown-linux-gnueabihf.2.28
    qemu-arm -L /usr/arm-linux-gnueabihf target/armv7-unknown-linux-gnueabihf/release/imagia {{ args }}


# clippy autofix without formatting, for the edit loop
[group('fix')]
fix-noformat:
    cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets

# checks only: formatting and clippy as errors
[group('fix')]
lint:
    cargo fmt --all --check
    cargo clippy --workspace --exclude imagia-bench --all-features --all-targets -- -D warnings
    cargo clippy -p imagia-bench --all-targets -- -D warnings
    # the C references of the benchmarks need an OpenJPH checkout
    [ ! -d ext/OpenJPH ] || cargo clippy -p imagia-bench --all-features --all-targets -- -D warnings
    just lint-python

# read-only health check
[group('setup')]
doctor:
    #!/usr/bin/env bash
    set +e
    fail=0
    # Pokazuje wersje (pierwsza linia stdout+stderr polecenia), nie tylko OK/BRAK - inaczej
    # "jest" potrafi znaczyc zbyt stara, zeby cokolwiek z tego dzialalo.
    check() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [BRAK] %s\n" "$name"
            fail=$((fail + 1))
        fi
    }
    info() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [-]    %s (opcjonalne)\n" "$name"
        fi
    }

    echo "Toolchain Rust:"
    check "rustc"              rustc --version
    check "cargo"              cargo --version
    check "toolchain nightly"  rustup run nightly rustc --version
    check "rustfmt (nightly)"  rustup run nightly cargo fmt --version
    check "clippy"             cargo clippy --version
    check "cargo-edit (cargo upgrade)" cargo upgrade --version

    echo ""
    echo "Python (skrypty w scripts/):"
    check "uv"                 uv --version

    echo ""
    echo "Narzędzia opcjonalne (potrzebne tylko do konkretnych recipe):"
    info "samply"                          samply --version
    info "heaptrack"                       heaptrack --version
    info "perf"                            perf --version
    info "llvm-symbolizer (do 'just runs')" bash -c "command -v llvm-symbolizer"
    info "nightly: rust-src (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q rust-src"
    info "nightly: llvm-tools-preview (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q llvm-tools"

    echo ""
    echo "Cross-kompilacja (do 'just binaries'):"
    info "cargo-zigbuild"                       cargo-zigbuild --version
    info "zig"                                  zig version
    info "target x86_64-unknown-linux-gnu"      bash -c "rustup target list --installed | grep -q x86_64-unknown-linux-gnu"
    info "target x86_64-pc-windows-gnu"         bash -c "rustup target list --installed | grep -q x86_64-pc-windows-gnu"
    info "mingw-w64 (x86_64-w64-mingw32-gcc)"   bash -c "command -v x86_64-w64-mingw32-gcc"

    echo ""
    if [ "$fail" -eq 0 ]; then
        echo "Wszystko OK."
    else
        echo "$fail wymaganych narzędzi brakuje - uruchom 'just setup', żeby je zainstalować."
        exit 1
    fi

# installs whatever `doctor` flagged as missing
[group('setup')]
setup:
    #!/usr/bin/env bash
    set -e
    # Installs nightly only when missing - updating it is `rustup update`'s job, not setup's.
    rustup toolchain list | grep -q '^nightly' || rustup toolchain install nightly --profile minimal
    rustup component add rustfmt rust-src llvm-tools-preview --toolchain nightly
    rustup component add clippy
    command -v cargo-upgrade >/dev/null 2>&1 || cargo install cargo-edit --locked

    rustup target add x86_64-unknown-linux-gnu
    rustup target add x86_64-pc-windows-gnu
    command -v cargo-zigbuild >/dev/null 2>&1 || cargo install cargo-zigbuild --locked

    # No sudo needed: unpacks straight into ~/.cargo, which is already on PATH. Pinned to
    # x86_64-linux - bump the version or adjust the tarball name for other platforms.
    if ! command -v zig >/dev/null 2>&1; then
        zig_version="0.16.0"
        zig_home="$HOME/.cargo/zig-x86_64-linux-${zig_version}"
        mkdir -p "$HOME/.cargo/bin"
        if [ ! -x "$zig_home/zig" ]; then
            curl -fsSL "https://ziglang.org/download/${zig_version}/zig-x86_64-linux-${zig_version}.tar.xz" \
                | tar -C "$HOME/.cargo" -xJf -
        fi
        ln -sf "$zig_home/zig" "$HOME/.cargo/bin/zig"
    fi

    if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
        echo "mingw-w64 nie znaleziony - zainstaluj: sudo apt install gcc-mingw-w64-x86-64"
    fi

    if command -v uv >/dev/null 2>&1; then
        just sync
    else
        echo "uv nie znaleziony - zainstaluj: https://docs.astral.sh/uv/getting-started/installation/"
    fi

    echo "Gotowe - uruchom 'just doctor', żeby zweryfikować."

# non-Rust dependency sync (npm/python/...), mostly empty for a pure-Rust project
[group('setup')]
sync:
    # cd frontend && npm ci && npm run build
    uv sync --locked

[group('fix')]
fix-python:
    uv run ruff format
    uv run ruff check --fix
    uv run pyrefly check

[group('fix')]
lint-python:
    uv run ruff format --check
    uv run ruff check
    uv run pyrefly check
