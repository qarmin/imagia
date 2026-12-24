# External dependencies

## zelazo 0.1.0 (path dependency `../../zelazo/crates/zelazo`)

### Needed: commits that have to be in zelazo

Without them the viewer does not compile. They are on the branch `imagia-viewer` of a clone of zelazo, based on its commit `b435b301`, and exported to `patches/zelazo/`. To put them into a checkout of zelazo: `git am <imagia>/imagia-viewer/patches/zelazo/*.patch`. Delete a patch and its row once zelazo has it. The patches fit zelazo at `b435b301` only: newer versions get the same abilities in another shape (`App::window_changed` with the scale instead of `window_scaled`), so the viewer has to follow that API before it builds against a current checkout.

| Patch | What it adds | Why | Used in | Status |
|---|---|---|---|---|
| `0001` | `App::window_scaled(scale)`: the pixels of the screen per unit of layout, before the first `window_resized` and on every change | a picture at 1:1 and the checkerboard lie on pixels of the screen; the layout alone does not know the scale | `src/app.rs` | to merge |
| `0002` | `Element::on_pointer_move(x, y)`: moves without a button | panning while Space is held; `on_drag` needs the button, `on_hover` tells only of coming and leaving | `src/view/picture.rs` | to merge |
| `0003` | `Element::on_context_release(msg)`: the secondary button let go after `on_context_menu` of the node | the hint "use the left mouse button" stays for as long as the button is held | `src/view/picture.rs` | to merge |

### Wanted: gaps with a workaround here

| What is missing | Workaround | Status |
|---|---|---|
| `Task::copy_data_to_clipboard` offers pictures on Linux only, Windows and macOS take text and HTML | none, the notice says "Copied" there too | to add |
| Nothing tells the application that the window manager took the window out of full screen | the bar stays hidden until F11 or Escape | to add |
| The software renderer paints one pixel differently when only the area of the hint is painted again over a picture (`E-RENDER-003`, seen in one of 6 runs of the explorer over a folder of 90 SVGs, seed 36) | none, invisible; the explorer reports it as an error. The same kind is in zelazo's `docs/TODO.md` | to find |

## winit 0.30.13 (through zelazo)

- X11: a notch of a wheel that arrives as a real button press (XTEST, so `xdotool click 4`; probably also VNC servers) is reported twice, for the press and for the release: `xinput2_button_input` in `src/platform_impl/linux/x11/event_processor.rs` makes a `MouseWheel` of the buttons 4 to 7 without looking at `state`. Wheels of real mice come as axis motion and are right.
- Minimal example: a window under Xvfb that prints `MouseWheel`, `xdotool click 4` prints two lines.
- Workaround: none; a script that zooms by `xdotool` gets twice as many steps.
- Status: to report.

## trash 5.4.2

- Names too long for `<name>.trashinfo` fail with ENAMETOOLONG; the file stays and the error is written to stderr. mykrut keeps a patched copy.
- Status: pitfall, the crate is unmaintained.

## lexical-sort 0.3.1

- `natural_lexical_cmp` reads a run of digits into a `u64` without a check: names with numbers of 20 digits or more are ordered wrongly, and panic with "attempt to multiply with overflow" in debug builds.
- Minimal example: `natural_lexical_cmp("99999999999999999999", "99999999999999999998")`.
- Workaround: `natural_cmp` in `src/folder.rs` has the same order without numbers, only `iter::iterate_lexical` of the crate is used.
- Status: to report.
