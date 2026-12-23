# TODO

## Pictures

- An animation whose frames do not fit into the memory limit together is played only up to there; decode such ones again on every round instead of keeping the frames.
- SVG is drawn at its own size and then scaled; draw it again at the zoom when it is enlarged.
- Decoding cannot be interrupted inside a frame, so a very large picture that was left behind still occupies a worker until it is done.
- Several pages (TIFF) and icon sizes (ICO, ICNS): only the first or largest one is shown.

## Verify

- Windows and macOS: never built.
- Wayland: started, stepped and quit only under a headless weston; never on a real desktop (dragging, clipboard, full screen).
- A display with a fractional scale: checked only in the harness.
- Files dragged from a file manager: checked only in the harness.
