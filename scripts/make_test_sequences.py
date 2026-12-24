"""Generates the image sequences of tests/all/image_sequences.rs with ffmpeg (libx265) and avifenc. Synthetic content only.

A 16x12 square moves by 8 pixels per frame over a flat colour. In the `inter*` files, which hold P and B pictures, a 20x20 square moves by 6 pixels per frame over a texture that moves by fractions of a pixel and gets brighter (for weighted prediction). The HEVC streams hold the MD5 hash of every picture as x265 reconstructed it, which `Decode::strict` compares.

Usage: python3 -I scripts/make_test_sequences.py tests/sequence_fixtures
Needs ffmpeg with libx265, avifenc and avifdec (libavif 1.3) and Pillow. The fixtures are committed, rerun only to change them.
"""

import math
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

SIZE = (48, 32)
FRAMES = 3
BACKGROUND = (40, 90, 160, 128)
SQUARE = (220, 60, 40, 255)
INTER_SIZE = (96, 64)
INTER_FRAMES = 9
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


def draw_texture(folder: Path) -> None:
    for n in range(INTER_FRAMES):
        frame = Image.new("RGB", INTER_SIZE)
        for y in range(INTER_SIZE[1]):
            for x in range(INTER_SIZE[0]):
                u, v = x + 1.3 * n, y - 0.6 * n
                wave = math.sin(u / 3) * math.cos(v / 4) + math.sin((u + 2 * v) / 9)
                light = 0.6 + 0.05 * n
                frame.putpixel(
                    (x, y), (round(light * (90 + 30 * wave)), round(light * (120 - 25 * wave)), round(light * 150))
                )
        frame.paste(SQUARE[:3], (6 * n, 20, 6 * n + 20, 40))
        frame.save(folder / f"texture{n}.png")


def from_second_key_picture(file: Path, out: Path) -> None:
    """Cuts an open GOP stream, so it starts with a CRA picture whose leading pictures lack their references."""
    key = f"{INTER_FRAMES // 2 / 25}"
    run(
        *("ffmpeg", "-v", "error", "-y", "-ss", key, "-i", str(file), "-c", "copy", "-tag:v", "hvc1"),
        *("-map_metadata", "-1", "-brand", "hevc", "-f", "mp4", str(out)),
    )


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
        draw_texture(tmp)
        texture = tmp / "texture%d.png"
        motion = "keyint=99:ref=3:rect=1:amp=1:rd=4:ctu=32"
        eight, deep = (["-vf", f"{full},format={pixels}"] for pixels in ("yuv420p", "yuv422p10le"))
        heif(texture, out / "inter.heics", eight, f"{motion}:bframes=3:b-adapt=0:weightb=1")
        heif(texture, out / "inter10.heics", deep, f"{motion}:bframes=0:weightp=1")
        heif(texture, tmp / "open.heics", eight, "keyint=4:min-keyint=4:open-gop=1:bframes=3:b-adapt=0:scenecut=0")
        from_second_key_picture(tmp / "open.heics", out / "inter-leading.heics")
        kinds = {kind: [tmp / f"{kind}{n}.png" for n in range(FRAMES)] for kind in ("rgb", "rgba", "gray")}
        avif(kinds["rgb"], out / "deep.avif", ["-d", "10", "-y", "420", "--repetition-count", "2"])
        avif(kinds["gray"], out / "gray.avif", ["-y", "400", "--repetition-count", "infinite"])
        avif(kinds["rgba"], out / "premultiplied.avif", ["-p", "--repetition-count", "0"])


if __name__ == "__main__":
    main(Path(sys.argv[1]))
