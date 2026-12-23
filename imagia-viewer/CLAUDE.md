# imagia-viewer

Minimal picture viewer, a behavioural copy of emulsion on zelazo and imagia. A workspace of its own inside the imagia repository. `README.md` has the usage and the configuration.

## Where things are

- `src/app.rs` the state and the messages; `src/app/` what they do: `navigation.rs` which file is wanted, `showing.rs` what is on the screen, `input.rs` keys and pointer, `title.rs`.
- `src/camera.rs` fitting, zooming and panning in pixels of the screen, `src/view.rs` and `src/view/` the elements, in units of layout.
- `src/pictures.rs` decoded pictures in memory, `src/loader.rs` decoding on a worker, `src/reel.rs` the rest of long animations, `src/drawing.rs` an SVG at the zoom, `src/memory.rs` how much memory they may take, `src/tiles.rs` cutting for the GPU, `src/workers.rs` the threads and what closing waits for, `src/folder.rs` listing.
- `src/keys.rs` actions and bindings, `src/config.rs` the two files, `src/services.rs` what touches the machine (tests replace it), `src/cli.rs` command line and window.
- `tests/all/` the viewer driven through zelazo's harness; `patches/zelazo/` commits zelazo needs.

## Docs

- `docs/DECISIONS.md` **start here**; `docs/EXTERNAL_DEPS.md` before touching zelazo or a workaround; `docs/COMPARISONS.md` against emulsion; `docs/TODO.md` open work.

## Traps

- `cargo build` and `cargo test` share their artifacts, `cargo check` and clippy build the dependencies once more (minutes).
- A new key action needs a line in `Action`, `default_keys`, `Viewer::act`, the help (`src/view/help.rs`) and `README.md`.
- Nothing in `update` may block: files are read in tasks, commands run on threads of their own.
