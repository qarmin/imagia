# Decisions

## Structure

- Own workspace, excluded from the one of imagia: zelazo is a path dependency that a plain checkout of imagia and its CI do not have, and one missing path would break every cargo command of the whole workspace.
- `[patch.crates-io] imagia = { path = ".." }`: zelazo asks for imagia from crates.io, the patch leaves one copy in the binary and shows changes of the decoders at once.
- What touches the machine (trash, user commands, the state file) goes through `Services`, so tests use real files in a temporary folder and nothing else.
- `src/camera.rs` counts in pixels of the screen, `f64`: 1:1 is exact on any display scale and extreme zooms do not lose precision. Only the view divides by the scale.

## Behaviour

- Keys, mouse, fitting, colours, the bar, the title and both configuration files follow emulsion 12.3. Differences on purpose are in `COMPARISONS.md`.
- The wanted file and the shown one are separate: the old picture stays until the new one is decoded, and holding a key walks as fast as the keys repeat without waiting for every picture.
- Decoded pictures take at most a sixteenth of the memory (a gibibyte at least), the furthest from the current one go first. Two neighbours on each side are decoded ahead, three files at a time.
- The pictures being decoded at the same time share as much memory once more (`src/memory.rs`): each waits until it fits, one that never would is decoded alone, and only when it is wanted, not ahead. Without it a folder of large or damaged files took all of the machine's memory.
- An animation keeps its first frames up to a quarter of that; the rest of a longer one is decoded again in every round (`src/reel.rs`), two frames ahead, while it is on the screen.
- A file may hold 100 megapixels, or 1000 pixels for each of its bytes when that is more: a damaged header of a few bytes otherwise asks for gigabytes. A solid picture above that is refused.
- Damaged files show what can be decoded of them; a file that gives nothing is named in the title and the folder goes on.
- A file that failed is tried again whenever the window is come back to; a panic of a decoder is a failure like any other.
- Closing the window waits for a file on its way to the trash and for nothing else: a decoder still at work ends with the program.
- Messages carry decoded frames as something taken out once (`src/parcel.rs`): zelazo keeps every message for tests, the explorer and `--control`, and with it every picture ever shown.
- Pictures wider or higher than 4096 pixels are cut into tiles, since textures have a largest size; tiles outside of the window are not drawn.
- An enlarged SVG is drawn again at the zoom, only the part in the window and a quarter of the window around it (`src/drawing.rs`), so its cost does not grow with the zoom. Until that is ready the last drawing is scaled. It has no pixels, so the choice of antialiasing does not touch it.
- The help lists the keys in effect as text instead of a picture with the default ones.

## Non-goals

- Editing, thumbnails, metadata panels: it shows one picture.
- A check for new versions: a viewer does not talk to the network.
