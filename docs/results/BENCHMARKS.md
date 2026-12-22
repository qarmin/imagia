# Benchmarks

One system measures decoding and encoding of every format we have, with imagia's own code, our wrappers around third-party crates, the third-party crates themselves and the installed command line tools. Three modes share the same item plan and the same CSV layout:

| mode | recipe | per item | threads | concurrency | use |
|---|---|---|---|---|---|
| slow | `just bench-slow` | 1 warm-up + 5 measured runs (median), 20 s limit | single-thread (pinned) and multi-thread (4 threads, `--mt-threads`) | one item at a time | the numbers to quote |
| fast | `just bench-fast` | 1 measured run, no warm-up, 20 s limit | single-thread (pinned) and multi-thread | one item at a time | the same coverage in a fraction of the time |
| ultrafast | `just bench-ultrafast` | 1 measured run, no warm-up, 10 s limit | single-thread only, each job pinned to its own core | 6 jobs at once (`--jobs`) | finding crashes, mismatches and large gaps quickly; the timings are rough because jobs share caches, memory bandwidth and turbo clocks |

An item is one file x one implementation x one operation x one thread variant. Every item runs in its own child process (the in-process Rust implementations through `bench/src/bin/bench_item.rs`, the tools directly), so a crash, an out-of-memory kill or a hang only loses that item. Implementations that cannot use threads (`mt_capable = no`) get only the single-thread row.

## Running

The benchmark corpus comes from `just corpus-bench` (`tmp/bench_corpus`, about 2.3 GB, one folder per format, decode items) plus the optional 12 MP files of `tmp/perf_corpus` (made by `scripts/perf_own_corpus.sh`, decode items of JPEG XL, JPEG 2000 and JPEG). Encode items take as input the 8-bit RGB and gray PNG of the corpus (and `perf_corpus/src.png`), one item per target format and encoder.

```
just bench-slow                      # everything (long)
just bench-fast --format jpeg,png    # filters: --format, --file <substring>, --impl <substring>, --op decode|encode
just bench-ultrafast --jobs 4
just bench-slow --smoke              # 2 files per format, results in tmp/test_out/bench_smoke/ instead of benchmark-results/
just bench-status slow               # state from the CSV and the plan, runs nothing
just bench-report                    # markdown tables of benchmark-results/*.csv (add --out file.md, --format jpeg)
python3 -I scripts/bench_run.py list # implementation table with versions
```

Other options: `--limit <s>` per-item limit, `--hard-cap <s>` (default 120) after which a process group is killed, `--iters N`, `--rerun failed` (redo error, mismatch, limit_hit, timeout and tool_missing rows) or `--rerun all` (deletes the old rows first, so nothing stale such as removed thread counts or old versions stays; with `--format/--file/--impl/--op` only the matching rows are replaced), `--dry-run`, `--summary-every N`. Send `kill -USR1 <pid>` (the pid is printed at the start) for a summary at any time.

Progress line per finished item:

```
[  123/1480 |  8% | elapsed 00:12:31 | eta 02:01:10] jpeg bench_corpus/jpeg/x.jpg decode djpeg 1t -> 123.4 ms ok
```

and a summary (done, remaining, remaining per format, problems, slowest items) every 50 items. The ETA is the average time of the items finished in this session times the items left.

## Results

`benchmark-results/slow.csv`, `fast.csv` and `ultrafast.csv` are committed text files; every finished item is appended and flushed at once, so an interrupted run loses nothing. A run reads the CSV first and skips every item whose key is already in it (mode, format, file, operation, group, implementation, threads requested, version, machine); a new `imagia` version (the tree hash of `src/`, with `-dirty` for uncommitted changes), a new tool version or another machine therefore re-runs the item, and the newest row of a key wins. Columns:

| column | meaning |
|---|---|
| timestamp, mode, machine | when, which mode, `hostname/logical cores` |
| format, file, size | corpus folder name (target format for encoders), path below `tmp/`, `WxH` |
| operation | `decode`, `encode` (lossless target) or `encode-lossy` |
| group | what can be compared: `decode`, or the encoder setting (`jpeg-baseline`, `png-default`, `webp-lossless`, `webp-lossless-fast`, `webp-lossy`, `jxl-lossless`, ...); lossless and lossy rows of one format never share a group |
| implementation, kind, version | see below; crate versions come from `Cargo.lock`, tool versions from the tool |
| mt_capable | `yes`, `partial` (only some stages, formats or modes) or `no`: the capability of the implementation, from its documentation |
| threads_requested | 1 (single-thread variant) or the multi-thread count (4 by default) |
| threads_effective, cpu_wall_ratio | measured: user+sys CPU time divided by wall time of the whole item (all runs including the warm-up, child processes included), and that ratio rounded; about 1 means one thread, above 1.3 really threaded |
| iterations, median_ms, min_ms | measured runs; external tools are timed as whole processes (start-up and writing the output file included), in-process rows time the call only |
| status | `ok`, `limit_hit`, `error`, `mismatch`, `timeout`, `tool_missing` |
| output_bytes | encoders: size of the output |
| check | decoders: against an in-process reference decoder of the same file (`zune-jpeg` for JPEG, `png`, `tiff`, `image-webp`, `jxl-oxide`, `openjp2`, `codecsls`, `image` for the simple formats, else imagia itself), 8-bit samples; `exact` or `psnr <dB>`, below 35 dB is a `mismatch`; encoders: imagia decodes the output and compares it with the source (`exact` for lossless, PSNR for lossy) |
| note | error message, `limit hit, N iteration(s)`, `tool missing: <tool>` |

Kinds: `own` (code in this repository), `wrapper` (our API over third-party code: AVIF the vendored rav1d), `dependency` (that third-party crate called directly, the ones planned to be replaced: image-webp; jxl-oxide and openjp2 stay as references), `external` (a reference we do not use: zune-jpeg, jpeg-decoder, png, tiff, hayro-jpeg2000, codecsls, image, jxl-encoder, jpeg-encoder, mozjpeg-rs and the tools). Formats served only by dependencies (camera RAW through rawler, resizing through fast_image_resize) have no corpus files in this plan yet.

A missing tool gets one `tool_missing` row per format and operation (file `*`), so the report shows what could not be compared. Not packaged references are installed by `just bench-tools` (oxipng into `tmp/tools/bin`, libjpeg-turbo 3 into `tmp/tools/ljt`; `tmp/tools/bin` is added to the PATH of the runner); `cjpegli` has no installer.

### Limits

`--limit` (20 s, 10 s in ultrafast) is checked after every run: when the time spent on an item (warm-up included) exceeds it before all iterations are done, the item stops and keeps what it measured (`limit_hit`, note `limit hit, N iteration(s)`; when the first run already exceeds it, that single measurement). A very slow implementation therefore costs at most the limit plus one run. The hard cap kills a process that never returns (`timeout`, whole process group, no timing).

## Threads: which wins come from the algorithm

Every row says whether the implementation can use threads at all and what it did. Read it like this: compare single-thread rows (`threads_requested = 1`, cpu/wall about 1) to judge algorithms and SIMD, multi-thread rows to judge the parallel design, and ignore a gap that disappears at 1 thread. The report only compares rows with the same thread situation: ours with N threads against references with N threads, and a reference that cannot use threads (`mt_capable = no`) only through its single-thread row.

### Can every implementation, even the external tools, be forced to run single-threaded?

Yes, in two layers, both used for every single-thread item.

1. Native switches where they exist (preferred): `djxl`/`cjxl --num_threads=0`, `opj_decompress`/`opj_compress -threads 1`, `dwebp`/`cwebp` without `-mt`, `ffmpeg -threads 1 -filter_threads 1`, `magick -limit thread 1` with `MAGICK_THREAD_LIMIT=1`, `oiiotool --threads 1`, `avifdec -j 1`, `heif-dec --codec-threads 1`, `OMP_NUM_THREADS=1` and `RAYON_NUM_THREADS=1` in the environment of every child, `jxl_oxide::JxlThreadPool::none()`, `jxl-encoder` `with_threads(1)`, `Decode::threads(1)` and `Image::encode_threaded(how, 1)` for imagia. `cjpeg`, `djpeg`, `ojph_*` and the single-threaded crates have no thread option and need none.
2. Universal enforcement on top: the single-thread variant runs under `taskset -c <one core>` (CPU affinity inherited by every child, in-process runner included), so even a tool without a switch cannot use more than one core, and the `cpu_wall_ratio` column proves it (about 1.0 in every single-thread row). Pinning makes any leftover threads time-slice on one core, which costs a little (context switches) and gives an honest single-core number; native switches are preferred because they also avoid that overhead. The core is the highest-numbered allowed one (ultrafast: one distinct core per job, counted down from it).

Multi-thread variants run unpinned with `threads = 4` by default (`--mt-threads`, the number is in `threads_requested`); every tool gets that count explicitly instead of its automatic one, because starting and feeding all 24 logical cores costs more than it gains on these image sizes.

## Implementations

`python3 -I scripts/bench_run.py list` prints the full table with versions. Families:

| operation | implementations | kind | mt_capable | single-thread switch |
|---|---|---|---|---|
| decode, 38 formats | imagia (`Decode::threads`) | own; wrapper for JPEG 2000, HTJ2K, JPEG XL, AVIF | partial | `Decode::threads(1)` |
| decode JPEG XL | imagia, jxl-oxide, djxl | own, dependency, external | yes | pool none / `--num_threads=0` |
| decode JPEG 2000, HTJ2K | imagia, openjp2, hayro-jpeg2000, opj_decompress, ojph_expand | own, dependency, external | own and opj yes, openjp2 partial (off in the harness), others no | `-threads 1` |
| decode JPEG | zune-jpeg, jpeg-decoder, djpeg (libjpeg-turbo) | external | no | none needed |
| decode PNG, TIFF, WebP | png, tiff, image-webp (dependency), dwebp | external | no (dwebp partial) | no `-mt` |
| decode JPEG-LS | codecsls, dcmnorm-jpegls | external | no | none needed |
| decode AVIF, HEIF | avifdec, heif-dec | external | yes, partial | `-j 1`, `--codec-threads 1` |
| decode simple formats | image crate (10 formats) | external | no | none needed |
| decode, many formats | ffmpeg (25), magick (35), oiiotool (20) | external | yes, partial, partial | see above |
| decode JPEG lossless | djpeg of libjpeg-turbo 3 (`tmp/tools/ljt`), ffmpeg | external | no, yes | none needed |
| decode DCX, DDS, PSD | pillow (`scripts/benchlib/pil_convert.py`, includes about 50 ms of Python start and PIL import) | external | no | none needed |
| decode and encode simple formats | Netpbm tools (xbmtopbm, xpmtoppm, wbmptopbm, mtvtoppm, avstopam, rasttopnm, pcxtoppm, sgitopnm, xwdtopnm, tgatoppm, bmptopnm; pnmtorast, ppmtopcx, pnmtosgi, ppmtobmp, ppmtotga, pamtoqoi) | external | no | none needed |
| encode PNG optimized | oxipng, optipng -o2, pngcrush against imagia `PngWith { level: 10 }` | external | oxipng yes, others no | `--threads 1` |
| encode JPEG-LS | ffmpeg `-c jpegls` | external | yes | `-threads 1` |
| encode | imagia (23 encoder settings through `Image::encode_threaded`) | own; wrapper for JPEG 2000, HTJ2K | yes for PNG, TIFF, JPEG XL, partial for JPEG, WebP, JPEG 2000, HTJ2K, no for the simple formats | `encode_threaded(how, 1)` |
| encode JPEG | jpeg-encoder, mozjpeg-rs, cjpeg (baseline, `-optimize`, `-progressive`), cjpegli | external | no, cjpegli yes | none / `--num_threads=0` |
| encode PNG, TIFF, WebP | png, tiff, image-webp (dependency), cwebp (lossless, `-q 75`), oxipng | external | no, cwebp partial, oxipng yes | no `-mt` / `--threads 1` |
| encode JPEG XL, JPEG 2000, HTJ2K | jxl-encoder (effort 3), cjxl (`-e 3`), opj_compress, ojph_compress | external | yes, yes, yes, no | `with_threads(1)`, `--num_threads=0`, `-threads 1` |
| encode, many formats | magick, ffmpeg | external | partial, yes | see above |

Parameters of the encoders are chosen to be comparable, not best: JPEG quality 90 with 4:2:0, PNG default compression, TIFF Deflate, WebP lossless default method, JPEG XL lossless effort 3, JPEG 2000 lossless one tile.

## Reading the results

`just bench-report` writes, per mode, format and group, a table per implementation and thread variant (files, geometric mean of the medians, ratio, mean cpu/wall, not-ok statuses). The ratio is the geometric mean over the common files of the time divided by the time of the imagia single-thread row of the same group, so imagia with 1 thread is 1.00, below 1 is faster than it and above 1 slower. At the end come the `No results` table (tool missing, error, timeout rows, kept out of the group tables) and the `Problems` table with the notes; a group where only one implementation has results says so.

Known limits of the numbers:

- Tools are timed as whole processes (start-up of 5 to 50 ms, reading, writing a PPM/PNG file), the in-process Rust rows time only the decode or encode call (the file is read before). Small files favour the in-process rows.
- Corpus files with hostile variants (unusual J2K progression orders, subsampled components, HEIC without a decoding plugin) that a tool cannot read are listed in `scripts/benchlib/known.py` as `skip` rules: the item is not planned, because it could only produce an `error` row. The same file lists `diff` rules, outputs that differ from the reference by a convention (alpha, EXIF orientation, float scaling, `oiiotool` writing other 8-bit values); such rows are timed, stored as `known_diff`, shown in the report section "Known differences" with the reason and never used as a speed reference. Only a `mismatch` or `error` that no rule explains is a problem. A reason that starts with "unverified" was not checked against a third decoder. `--no-known` runs and reports everything. Reading the CSV applies the rules, so adding one also cleans old rows.
- The in-process reference of the check refuses what it cannot return as interleaved 8-bit samples (the `tiff` crate: packed bits, separate planes, raw CMYK or YCbCr); the check then says `reference tiff failed` and the item is not a mismatch.
- `magick` is skipped for a format when `magick -list format` does not list it as readable on the machine (JPEG XL, OpenEXR, ...).
- Rows made with another thread count (the earlier runs used all 24 logical cores) stay in the CSV as separate rows and show up as separate thread variants in the report. The multi-thread rows depend on turbo clocks and other load: run the slow mode on an idle machine.

Every `run` also tees its console output to `tmp/bench_logs/<mode>-<time>.log` and, when it ends, writes `benchmark-results/<mode>.md` (the report of that CSV, starting with a table of all problems with their notes). The console shows one line per item and a short final count; `--summary-every N` or SIGUSR1 prints the status view on demand.

## SVG renderer against resvg 0.51

`cd verify && cargo test --release svg_benchmark -- --ignored --nocapture` renders the files of the resvg suite that our renderer supports and four generated large files with both, best of 3 runs each, per-file table in `tmp/test_out/svg_bench.tsv`. Ours includes parsing, the output copy to straight RGBA8 and the format detection of `Decode`; resvg includes parsing and rendering only. Single thread, noisy machine (numbers move by 10-30 % between runs, ratios less).

| case | ours | resvg | ours / resvg |
|---|---|---|---|
| 20k stroked and filled rectangles, 2000 x 2000 | 437 ms | 744 ms | 0.59 |
| 2k dashed curves, 2000 x 2000 | 144 ms | 248 ms | 0.58 |
| linear and radial gradient over 4096 x 4096 | 127 ms | 211 ms | 0.60 |
| 200 groups with opacity, clip path and mask, 2000 x 2000 | 627 ms | 1311 ms | 0.48 |
| resvg suite, 1847 files (416 with text), total | 330 ms | 365 ms | 0.90 |

The suite files are tiny (0.1 - 1 ms), the ratio there is the fixed cost per call (XML parse, tree build, a canvas allocation and the straight-alpha copy), largest on files that draw nothing. Fills of 8192 pixels or more through a smooth gradient (no hard stop) use a 2048-entry colour table instead of the stop search. `draw_pixmap` copies opaque pixels of a layer at full opacity. Once the table exists, gradients are looked up and blended as premultiplied bytes (`Shader::bytes_at`, `blend_bytes`), and a radial gradient with equal centres and no focal radius skips the quadratic solve. The gradient parameters of a 128-pixel chunk are computed first into an array (index based, so it vectorises), then spread and table lookup run in an AVX2 build, and runs of fully covered pixels are blended without branches (4096 x 4096 gradients 189 -> 117 ms). Filters are the largest part of the suite excess: box blurs (from a deviation of 2, like resvg) run their horizontal passes as vertical ones on the transposed plane with an AVX2 build (`avx2::with_avx2` with `#[inline(always)]` closures, a closure that is not inlined stays baseline code), averages are a 32-bit multiply and shift. `feConvolveMatrix` sums over a padded plane row by row, `feMorphology` uses a van Herk sliding window whose horizontal pass runs on columns of all rows at once (wide lanes, radius-larger-than-region.svg 1.35 -> 0.33 ms), pattern tiles are sampled with pre-wrapped indices. The rasteriser clears and scans only the touched part of each row (helps small glyphs most) and hands thin outlines to the blender as separate spans; a group whose clip path or mask has no content is skipped, and the layer of a clipped group is cropped to the bounds of its clip path (marker viewports: 0.74 -> 0.14 ms). Lighting runs in row stages over arrays (vectorised), `feConvolveMatrix` converts its output without iterator chains. Luminance masks convert through a 256-entry table and skip the alpha division for opaque pixels; lighting filters look up `x^exponent` in a 4096-entry table on areas of 12000 pixels or more. Filter planes and blur work buffers are kept per thread (`filter/scratch.rs`; fresh large allocations cost mostly page faults), the blur computes only the rows and columns later passes need (huge-region.svg 9.9 -> 0.9 ms, drop-shadow with a large deviation 2.4 -> 1.0 ms); the blur also skips the blank border of its input, colour space conversion skips blank 256-byte blocks, and feBlend and feComposite repeat the previous result for equal input pixels (mode=hue 0.96 -> 0.27 ms). The rasteriser keeps its accumulation band and the pixmap buffers per thread (a 200 x 200 file spent half its time in page faults and zeroing of fresh allocations: 155 -> 51 us), has a vertical edge fast path, tests empty chunks with an OR over the bits and converts to straight alpha skipping 16-pixel chunks that are all opaque or all empty. A non-normal blend of a layer (mix-blend-mode) repeats the previous output row when source, destination and mask rows are equal (mix-blend-mode hue 0.6 -> 0.17 ms). Remaining hot spots: per-call fixed cost, text (rasteriser edge accumulation, blending), bicubic pattern sampling under rotation (2.5x resvg), filter primitives with per-pixel division, clip and mask layers.

## PNG `Deflate::Auto` choices on photos and screenshots

What `Encode::Png` (Auto) picks against fixed levels, adaptive filter, best of 5, 24-thread machine under a load of about 5 (times are comparable within a row only). Sources: two 12 and 3 MP camera JPEGs, a 4K and a 720p webcam frame, two UI screenshots; each scaled with `thumbnail_file` to the side shown, plus the full image. Probe: a throwaway binary in `tmp/scripts/png_auto_probe` (encodes with `to_png` and `PngWith { level: 1 | 4 | 6 }`).

| image | size | Auto KB / ms | level 1 KB / ms | level 4 KB / ms | level 6 KB / ms |
|---|---|---|---|---|---|
| 12 MP photo | 193x256 | 69 / 3.5 | 73 / 0.45 | 69 / 3.5 | 67 / 10.0 |
| 12 MP photo | 386x512 | 251 / 4.1 | 251 / 2.0 | 236 / 13.6 | 226 / 45.4 |
| 12 MP photo | 771x1024 | 865 / 14.8 | 996 / 4.6 | 865 / 12.8 | 816 / 44.0 |
| 12 MP photo | 3072x4080 | 10572 / 134 | 15617 / 80 | 10572 / 125 | 9625 / 330 |
| 4K webcam | 512x288 | 179 / 3.4 | 179 / 1.4 | 170 / 9.7 | 162 / 34.1 |
| 4K webcam | 3840x2160 | 8998 / 87 | 14555 / 44 | 8998 / 85 | 8210 / 202 |
| UI screenshot | 256x198 | 158 / 7.1 | 231 / 0.8 | 158 / 5.6 | 158 / 8.8 |
| UI screenshot | 1024x792 | 1711 / 18.6 | 3111 / 7.8 | 1711 / 17.2 | 1701 / 23.6 |
| camera wall screenshot | 1024x640 | 527 / 5.3 | 527 / 3.9 | 569 / 9.2 | 550 / 21.9 |

- The choice is right in every row: level 1 where it is within the 5 and 10 percent bounds (it is even smaller than level 4 on the camera wall), level 4 where fdeflate is 15 to 60 percent larger (photos from about 1000 px up, where long runs of smooth sky compress better with lazy matching, and drawings).
- Inputs under 256 KB (up to about 256x192 RGBA) always take level 4: for a photo that is 3.5 ms instead of 0.45 ms for 5 percent smaller output, for a screenshot it saves 46 percent. Callers that know they write photo thumbnails (mykrut's freedesktop thumbnail cache) ask for `PngWith { level: 1 }` themselves.
- The sample costs about 2 ms (64 KB through fdeflate, miniz level 1 and level 4): Auto at 386x512 takes 4.1 ms where the level 1 it picks takes 2.0 ms. Only worth shrinking if mid-size PNG encodes become a hot path.
