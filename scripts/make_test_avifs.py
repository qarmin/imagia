"""Generates the AVIF fixtures of tests/all/avif_encoded.rs with ffmpeg (libaom). Synthetic content only.

Usage: python3 -I scripts/make_test_avifs.py tests/avif_fixtures/encoded
Needs ffmpeg with libaom-av1 and Pillow. The fixtures are committed, rerun only to change them.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

BLOCKS = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (200, 200, 50)]


def blocks(path: Path, size: int, alpha: bool = False) -> None:
    img = Image.new("RGBA" if alpha else "RGB", (size * 2, size * 2))
    for i, colour in enumerate(BLOCKS):
        a = (255, 192, 128, 64)[i]
        fill = (*colour, a) if alpha else colour
        img.paste(fill, ((i % 2) * size, (i // 2) * size, (i % 2 + 1) * size, (i // 2 + 1) * size))
    img.save(path)


def gradient(path: Path, w: int, h: int) -> None:
    img = Image.new("RGB", (w, h))
    img.putdata([(x * 255 // max(w - 1, 1), y * 255 // max(h - 1, 1), 128) for y in range(h) for x in range(w)])
    img.save(path)


def encode(src: Path, out: Path, video_filter: str, extra: list[str] | None = None) -> None:
    cmd = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
        str(src),
        "-vf",
        video_filter,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "8",
        "-cpu-used",
        "8",
        *(extra or []),
        str(out),
    ]
    subprocess.run(cmd, check=True)


def encode_alpha(src: Path, out: Path, pix_fmt: str, extra: list[str] | None = None) -> None:
    graph = f"[0:v]format=rgba,split[c][a];[c]scale=out_color_matrix=bt709:out_range=pc,format={pix_fmt}[color];[a]alphaextract,format=gray,setparams=colorspace=bt709:range=pc[alpha]"
    cmd = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
        str(src),
        "-filter_complex",
        graph,
        "-map",
        "[color]",
        "-map",
        "[alpha]",
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "8",
        "-cpu-used",
        "8",
        *(extra or []),
        str(out),
    ]
    subprocess.run(cmd, check=True)


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        b16, b8 = tmp / "blocks16.png", tmp / "blocks8.png"
        blocks(b16, 16)
        blocks(b8, 8)
        rgb = "scale=out_color_matrix=bt709:out_range=pc"
        encode(b16, out / "blocks_gbr_8bit.avif", "format=gbrp")
        for name, pix_fmt in (("420", "yuv420p"), ("422", "yuv422p"), ("444", "yuv444p")):
            encode(b16, out / f"blocks_{name}_8bit_full.avif", f"{rgb},format={pix_fmt}")
        encode(b16, out / "blocks_420_8bit_limited.avif", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p")
        encode(b16, out / "blocks_420_8bit_bt601.avif", "scale=out_color_matrix=bt601:out_range=pc,format=yuv420p")
        encode(b16, out / "blocks_420_10bit.avif", f"{rgb},format=yuv420p10le")
        encode(b16, out / "blocks_444_12bit.avif", f"{rgb},format=yuv444p12le")
        encode(b16, out / "blocks_mono_8bit.avif", "format=gray")
        gradient(tmp / "grad33x17.png", 33, 17)
        encode(tmp / "grad33x17.png", out / "gradient_33x17.avif", f"{rgb},format=yuv420p")
        gradient(tmp / "px.png", 1, 1)
        encode(tmp / "px.png", out / "single_pixel.avif", f"{rgb},format=yuv444p")
        rgba = tmp / "blocks_alpha.png"
        blocks(rgba, 16, alpha=True)
        encode_alpha(rgba, out / "blocks_420_alpha.avif", "yuv420p")
        for i, tile in enumerate(BLOCKS):
            Image.new("RGB", (16, 16), tile).save(tmp / f"tile{i}.png")
            encode(tmp / f"tile{i}.png", out / f"tile{i}.avif", f"{rgb},format=yuv444p")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
