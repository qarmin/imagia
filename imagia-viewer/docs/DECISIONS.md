# Decisions

## Structure

- Own workspace, excluded from the one of imagia: zelazo is a path dependency that a plain checkout of imagia and its CI do not have, and one missing path would break every cargo command of the whole workspace.
- `[patch.crates-io] imagia = { path = ".." }`: zelazo asks for imagia from crates.io, the patch leaves one copy in the binary and shows changes of the decoders at once.
- What touches the machine (trash, user commands, the state file) goes through `Services`, so tests use real files in a temporary folder and nothing else.
- `src/camera.rs` counts in pixels of the screen, `f64`: 1:1 is exact on any display scale and extreme zooms do not lose precision. Only the view divides by the scale.

## Behaviour

- Keys, mouse, fitting, colours, the bar, the title and both configuration files follow emulsion 12.3. Differences on purpose are in `COMPARISONS.md`.
- The wanted file and the shown one are separate: the old picture stays until the new one is decoded, and holding a key walks as fast as the keys repeat without waiting for every picture.
- Decoded pictures take at most an eighth of the memory (a gibibyte at least), the furthest from the current one go first. Two neighbours on each side are decoded ahead, three files at a time.
- Damaged files show what can be decoded of them; a file that gives nothing is named in the title and the folder goes on.
- Pictures wider or higher than 4096 pixels are cut into tiles, since textures have a largest size; tiles outside of the window are not drawn.
- The help lists the keys in effect as text instead of a picture with the default ones.

## Non-goals

- Editing, thumbnails, metadata panels: it shows one picture.
- A check for new versions: a viewer does not talk to the network.
