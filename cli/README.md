# imagia-cli

The `imagia` command: the [imagia](https://github.com/qarmin/imagia) library from a shell.

```
imagia process in.jpg out.png --crop 800x600+10+10 --rotate 90 --gray --blur 1.5 --resize 400x300
imagia convert in.heic out.png                 # encoder from the extension
imagia convert in.png out.jpg --encoder jpeg-progressive --quality 85 --fit 1920x1080
imagia info photo.cr2
imagia formats                                 # what this binary reads and writes
imagia export-all [image] -o dir/              # the image with every encoder
imagia roundtrip [image]                       # encode, decode, compare, for every encoder
imagia bench [image] > board.txt               # timing report, copyable from the terminal
imagia bench-compare pc.txt board.txt          # times of reports side by side
```

Without an image, `export-all`, `roundtrip` and `bench` use a photo built into the binary, so a board needs nothing but the binary. Parameters of encoders are flags (`--quality`, `--subsampling`, `--near`, `--compression`, ...); a flag the chosen encoder does not take is an error. When an encoder refuses the picture (bit depth, channels, colours, a fixed size of a retro format), `convert`, `export-all`, `roundtrip` and `bench` give it the nearest picture it accepts and say what was changed.

## bench

`bench` shrinks the image to 1024 pixels on the longer side (`--size`), and for every encoder times encoding and decoding with 1 and 4 threads (`--threads 1,4`), each step repeated for about 0.3 s (`--iterations N` for a fixed count). The report goes to stdout as plain text: a header with the build, the machine (target, CPU, cores, RAM, SIMD) and a hash of the source pixels, then one line per encoder with the file size, a hash of the encoded file and the median times in ms. Progress goes to stderr. Paste reports from several machines into text files and run `bench-compare`: it prints the times next to each other with ratios to the first report, and lists encoders whose output bytes differ between machines (they should not).

## Installing on another machine

From the repository: `just install` installs locally, `just install 192.168.1.50` (or `user@host`) builds for the architecture found over ssh (x86_64, aarch64, armv7) against glibc 2.28 with `cargo zigbuild` and copies the binary to `~/.cargo/bin/imagia` there; both build a release without debug symbols. `just test-perf 192.168.1.50 [bench flags]` does the same and runs `imagia bench` there at once, printing the report and saving it in `tmp/bench/cli/`. `just cli-qemu-armv7` runs the armv7 build under `qemu-arm`.

## Features

`all` (default) enables every codec group of the library; `common`, `professional`, `uncommon`, `retro` and `raw` select groups for a smaller binary. JPEG is always in, it is the format of the built-in photo.
