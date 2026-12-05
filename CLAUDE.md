# Project rules

## tmp/
- `tmp/` is gitignored scratch space, nothing from it may ever be committed or required by a clean checkout. Keep it organised, never loose files at its top level: `test_out/` (files the tests write), `tools/` (locally built third-party tools), `backups/`, `notes/`, `projects/`, `scratch/<language>/`, `bench_corpus/`. The layout is described in `tmp/README.md`; update it when adding a folder.
- Tests, scripts, examples and benches must write their output only below `tmp/` (tests: `tmp/test_out/`), never into the repo root or next to sources. New scripts need the same: use `tempfile`/`mktemp -d` or a `tmp/` subfolder, and create the folder first.
- Delete scratch files when done; do not leave perf data, logs, binaries or reference dumps behind.

## TODO.md
- `TODO.md` lists only work that is not done yet and still has to be done, each item stating exactly what is missing. No status of finished work, no "stays as is" decisions, no history.
- Decisions that something stays (kept dependencies, deliberate limitations, conventions) go to `DECISIONS.md`.
- When a TODO item is finished, delete it (or shrink it to the remainder) in the same commit.
- Code written without compiling or without a reference tool is listed in the "Verify" section of `TODO.md` until it has been built and checked.
