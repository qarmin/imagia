"""Generates the HEVC fixtures of tests/all/heif_encoded_hevc.rs with ffmpeg (libx265). Synthetic content only.

Each fixture is a one-frame MP4; the tests lift the `hvcC` box and the sample out of it and wrap them in HEIF
containers (the sample of an MP4 and the data of a HEIF `hvc1` item are the same length-prefixed NAL units).

Usage: python3 -I scripts/make_test_hevc.py tests/heif_fixtures/hevc
Needs ffmpeg with libx265 and Pillow. The fixtures are committed, rerun only to change them.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

BLOCKS = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (200, 200, 50)]
ALPHA = [255, 192, 128, 64]
X265 = "log-level=error:crf=8:keyint=1"
# The numbers of x265 for the kinds of decoded picture hash, and the pixel format to use each with.
HASHES = (("md5", 1, "yuv420p"), ("crc", 2, "yuv420p10le"), ("checksum", 3, "yuv422p10le"))


def blocks_png(path: Path, size: int, colours: list[tuple[int, int, int]]) -> None:
    img = Image.new("RGB", (size * 2, size * 2))
    for i, colour in enumerate(colours):
        img.paste(colour, ((i % 2) * size, (i // 2) * size, (i % 2 + 1) * size, (i // 2 + 1) * size))
    img.save(path)


def encode(src: str, out: Path, video_filter: str, x265: str = X265, *, generated: bool = False) -> None:
    subprocess.run(
        [
            "ffmpeg",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            *(["-f", "lavfi"] if generated else []),
            "-i",
            src,
            "-vf",
            video_filter,
            "-c:v",
            "libx265",
            "-tag:v",
            "hvc1",
            "-frames:v",
            "1",
            "-x265-params",
            x265,
            str(out),
        ],
        check=True,
    )


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    rgb = "scale=out_color_matrix=bt709:out_range=pc"
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        blocks, alpha = tmp / "blocks.png", tmp / "alpha.png"
        blocks_png(blocks, 16, BLOCKS)
        blocks_png(alpha, 16, [(a, a, a) for a in ALPHA])
        for name, pix_fmt in (
            ("420_8bit", "yuv420p"),
            ("420_10bit", "yuv420p10le"),
            ("444_8bit", "yuv444p"),
            ("422_8bit", "yuv422p"),
        ):
            encode(str(blocks), out / f"blocks_{name}.mp4", f"{rgb},format={pix_fmt}")
        encode(str(blocks), out / "blocks_420_limited.mp4", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p")
        encode(str(blocks), out / "blocks_mono_8bit.mp4", "format=gray")
        encode(str(alpha), out / "alpha_gray.mp4", "format=gray")
        encode(str(blocks), out / "blocks_40x24.mp4", f"scale=40:24:flags=neighbor,{rgb},format=yuv420p")
        for i, colour in enumerate(BLOCKS):
            Image.new("RGB", (32, 32), colour).save(tmp / f"tile{i}.png")
            encode(str(tmp / f"tile{i}.png"), out / f"tile{i}.mp4", f"{rgb},format=yuv444p")
        for name, number, pix_fmt in HASHES:
            x265 = f"{X265}:crf=24:info=0:hash={number}"
            encode("testsrc2=s=64x48", out / f"hash_{name}.mp4", f"format={pix_fmt}", x265, generated=True)
        # Many small coding tree units, for the tests of cut files.
        x265 = f"{X265}:crf=24:info=0:ctu=16:min-cu-size=8"
        encode("testsrc2=s=96x90", out / "small_units.mp4", "format=yuv420p", x265, generated=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
