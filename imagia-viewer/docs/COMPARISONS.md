# Comparisons

### emulsion 12.3.0

| Feature | emulsion | imagia-viewer |
|---|---|---|
| next, previous, slider over the folder, natural order | yes | yes |
| zoom around the pointer, drag, pan with Space, held keys | yes | yes, held zoom keys also leave 1:1 at high frame rates |
| original size, best fit, fit to borders | yes | yes |
| antialiasing automatic, on, off | yes | yes |
| enlarged SVG | pixels of the original size | drawn again at the zoom, sharp |
| animations | GIF, APNG, WebP | GIF, APNG, WebP, JPEG XL, AVIF |
| presentation, shuffled, folder as a film | yes | yes |
| trash, clipboard, user commands, dropped files | yes | yes; commands do not block the window; the clipboard takes pictures on Linux only |
| hint on the secondary button | while it is held | for a moment after the press |
| light and dark, full screen, window remembered | yes | yes |
| configuration and state files | yes | same format, own folders; `updates` is ignored |
| help | picture with the default keys | text with the keys in effect |
| check for new versions | yes (feature) | no |
| damaged files | error | what can be decoded |
| formats | JPEG, PNG, GIF, WebP, TIFF, TGA, BMP, ICO, HDR, PNM, SVG, AVIF (feature) | all of imagia, among them HEIC, JPEG XL, JPEG 2000, PSD, EXR, DDS, camera raw |
| empty, deleted or unreadable folder | may crash | message, keeps running |
