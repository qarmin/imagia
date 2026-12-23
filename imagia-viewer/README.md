# imagia-viewer

A fast and minimal picture viewer: one picture, the folder it lies in and a bar at the bottom. It behaves like [emulsion](https://github.com/ArturKovacs/emulsion), without its crashes, and is built on [imagia](../README.md) (decoding) and zelazo (the window).

## Quick start

zelazo has to lie next to the imagia checkout (`../../zelazo` from here) with the patches of `patches/zelazo` applied, see `docs/EXTERNAL_DEPS.md`.

```bash
cd imagia-viewer
just runr ~/Pictures/photo.jpg    # or: cargo run --release -- ~/Pictures
```

`i` at the bottom right shows the keys. `imagia-viewer --help` lists the options and the places of the files below.

## Configuration

`cfg.toml` in the configuration folder (`~/.config/imagia-viewer/` on Linux) has the format of emulsion and is only read. Everything in it is optional:

```toml
[bindings]                      # replaces the default keys of the actions named
img_next = ["N", "Ctrl+Right"]
zoom_in = ["add"]               # zoom_*, pan_left/right/up/down, pan_vert and pan_hor have no default keys

[[commands]]                    # started with the picture on the screen
input = ["Ctrl+E"]
program = "gimp"
args = ["${img}"]               # ${folder} is the folder
envs = [{ name = "LANG", value = "C" }]

[title]
displayed_folders = 1
show_program_name = false

[image]
antialiasing = "auto"           # auto, always, never, previous

[window]
start_fullscreen = false
start_maximized = false
show_bottom_bar = true
theme = "dark"                  # light, dark; the last one chosen without it
use_last_window_area = false    # then win_w, win_h, win_x, win_y
```

Actions: `toggle_fullscreen`, `escape`, `img_next`, `img_prev`, `img_orig`, `img_fit`, `img_fit_best`, `img_del`, `img_copy`, `pan`, `pan_vert`, `pan_hor`, `play_anim`, `play_present`, `play_present_rnd`, `toggle_antialias`, `automatic_antialias`, `zoom_in`, `zoom_out`, `pan_left`, `pan_right`, `pan_up`, `pan_down`.

`cache.toml` in the cache folder keeps the window, the shade and the fit; it is written when the window closes.

## Documentation

- `docs/DECISIONS.md` why it is built this way, and what it does not do on purpose.
- `docs/EXTERNAL_DEPS.md` what is needed from zelazo, and problems of other libraries.
- `docs/COMPARISONS.md` against emulsion.
- `docs/TODO.md` open work.
