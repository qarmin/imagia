"""Generates the image sequences of tests/all/image_sequences.rs with ffmpeg (libx265) and avifenc. Synthetic content only.

A 16x12 square moves by 8 pixels per frame over a flat colour. The HEVC streams hold the MD5 hash of every picture as x265 reconstructed it, which `Decode::strict` compares.

Usage: python3 -I scripts/make_test_sequences.py tests/sequence_fixtures
Needs ffmpeg with libx265, avifenc and avifdec (libavif 1.3) and Pillow. The fixtures are committed, rerun only to change them.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

SIZE = (48, 32)
FRAMES = 3
BACKGROUND = (40, 90, 160, 128)
SQUARE = (220, 60, 40, 255)
X265 = "log-level=none:info=0:crf=8:hash=1"
SPLIT_ALPHA = "[0:v]format=rgba,split[c][a];[c]scale=out_color_matrix=bt709:out_range=pc,format=yuv420p[colour];[a]alphaextract,format=gray[alpha]"


def run(*command: str) -> None:
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)


def draw(folder: Path) -> None:
    for n in range(FRAMES):
        frame = Image.new("RGBA", SIZE, BACKGROUND)
        frame.paste(SQUARE, (8 * n, 8, 8 * n + 16, 20))
        frame.save(folder / f"rgba{n}.png")
        frame.convert("RGB").save(folder / f"rgb{n}.png")
        frame.convert("RGB").convert("L").save(folder / f"gray{n}.png")


def heif(source: Path, out: Path, picture: list[str], x265: str = "keyint=1") -> None:
    run(
        *("ffmpeg", "-v", "error", "-y", "-framerate", "25", "-i", str(source), *picture),
        *("-c:v", "libx265", "-x265-params", f"{X265}:{x265}", "-tag:v", "hvc1"),
        *("-map_metadata", "-1", "-brand", "hevc", "-f", "mp4", str(out)),
    )


def as_alpha_track(file: Path) -> None:
    """Turns the second video track into an auxiliary one, which ffmpeg cannot write."""
    data = bytearray(file.read_bytes())
    handlers = [at for at in range(12, len(data)) if data[at : at + 4] == b"vide" and data[at - 12 : at - 8] == b"hdlr"]
    data[handlers[1] : handlers[1] + 4] = b"auxv"
    file.write_bytes(data)


def avif(sources: list[Path], out: Path, options: list[str]) -> None:
    run("avifenc", "-q", "90", "--timescale", "25", *options, *map(str, sources), str(out))
    for n in range(FRAMES):
        run("avifdec", "-u", "nearest", "--index", str(n), str(out), str(out.with_name(f"ref-{out.stem}-{n}.png")))


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as name:
        tmp = Path(name)
        draw(tmp)
        full = "scale=out_color_matrix=bt709:out_range=pc"
        heif(tmp / "rgb%d.png", out / "intra.heics", ["-vf", f"{full},format=yuv420p"])
        heif(tmp / "rgb%d.png", out / "intra10.heics", ["-vf", f"{full},format=yuv420p10le"])
        heif(tmp / "gray%d.png", out / "gray.heics", ["-vf", "format=gray"])
        tracks = ["-filter_complex", SPLIT_ALPHA, "-map", "[colour]", "-map", "[alpha]"]
        heif(tmp / "rgba%d.png", out / "alpha.heics", tracks)
        as_alpha_track(out / "alpha.heics")
        kinds = {kind: [tmp / f"{kind}{n}.png" for n in range(FRAMES)] for kind in ("rgb", "rgba", "gray")}
        avif(kinds["rgb"], out / "deep.avif", ["-d", "10", "-y", "420", "--repetition-count", "2"])
        avif(kinds["gray"], out / "gray.avif", ["-y", "400", "--repetition-count", "infinite"])
        avif(kinds["rgba"], out / "premultiplied.avif", ["-p", "--repetition-count", "0"])


if __name__ == "__main__":
    main(Path(sys.argv[1]))
