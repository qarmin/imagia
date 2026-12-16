"""Builds animations whose frames need every dispose mode (a sprite moving over transparency, a frame returning to an
earlier one, unchanged frames, a frame that clears pixels), encodes them with our GIF, APNG and WebP writers and
compares the frames FFmpeg and Pillow decode from our files with the source frames.

Usage: uv run --no-project --with numpy --with pillow python3 -I scripts/verify_animation_ffmpeg.py
Needs `cargo build --profile rdebug --features common,professional,raw --example encode_frames` first, and ffmpeg.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageSequence

ROOT = Path(__file__).resolve().parent.parent
ENCODE = ROOT / "target" / "rdebug" / "examples" / "encode_frames"
W, H = 48, 32
FORMATS = [("gif", "gif"), ("apng", "png"), ("webp", "webp")]
# FFmpeg's WebP decoder refuses animated files
SKIP = {("ffmpeg", "webp")}


def scenes() -> dict[str, list[np.ndarray]]:
    yy, xx = np.mgrid[0:H, 0:W]
    background = np.zeros((H, W, 4), np.uint8)
    # few enough colours for GIF to be lossless
    background[..., 0] = (xx // 6) * 36
    background[..., 1] = (yy // 4) * 36
    background[..., 2] = 90
    background[..., 3] = np.where((xx // 8 + yy // 8) % 2 == 0, 255, 0)

    def sprite(base: np.ndarray, x: int, y: int, colour: tuple[int, int, int]) -> np.ndarray:
        frame = base.copy()
        frame[y : y + 8, x : x + 10] = (*colour, 255)
        return frame

    empty = np.zeros((H, W, 4), np.uint8)
    moving = [sprite(empty, 4 * i, 2 * i, (255, 40 * i, 0)) for i in range(6)]
    over = [sprite(background, 3 + 6 * i, 20 - 3 * i, (0, 255, 255)) for i in range(5)]
    back_and_forth = [
        background,
        sprite(background, 10, 10, (255, 255, 0)),
        background,
        background,
        sprite(empty, 0, 0, (9, 9, 9)),
    ]
    shrinking = []
    for i in range(5):
        frame = empty.copy()
        frame[i * 3 : H - i * 3, i * 4 : W - i * 4] = (200, 30 + 40 * i, 60, 255)
        shrinking.append(frame)
    return {"moving": moving, "over": over, "back_and_forth": back_and_forth, "shrinking": shrinking}


def ffmpeg_frames(path: Path, tmp: Path) -> list[np.ndarray]:
    for old in tmp.glob("ff_*.png"):
        old.unlink()
    subprocess.run(
        [
            "ffmpeg",
            "-loglevel",
            "error",
            "-y",
            "-i",
            str(path),
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "rgba",
            str(tmp / "ff_%03d.png"),
        ],
        check=True,
    )
    return [np.asarray(Image.open(p).convert("RGBA")) for p in sorted(tmp.glob("ff_*.png"))]


def pillow_frames(path: Path) -> list[np.ndarray]:
    return [np.asarray(f.convert("RGBA")) for f in ImageSequence.Iterator(Image.open(path))]


def diff(ours: list[np.ndarray], ref: list[np.ndarray]) -> str:
    if len(ours) != len(ref):
        return f"{len(ref)} frames, expected {len(ours)}"
    worst = 0
    for a, b in zip(ours, ref):
        a, b = a.astype(int), b.astype(int)
        # colour of fully transparent pixels does not matter
        visible = (a[..., 3] > 0) | (b[..., 3] > 0)
        worst = max(worst, int(np.abs(a - b)[visible].max(initial=0)))
    return f"max diff {worst}"


def main() -> int:
    failed = 0
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as tmp:
        tmp = Path(tmp)
        for name, frames in scenes().items():
            source = tmp / f"{name}.png"
            images = [Image.fromarray(f, "RGBA") for f in frames]
            images[0].save(source, save_all=True, append_images=images[1:], duration=100, loop=0, disposal=0, blend=0)
            # Pillow merges equal consecutive frames when writing, so the reference is what it wrote
            frames = pillow_frames(source)
            for kind, ext in FORMATS:
                out = tmp / f"{name}.{ext}"
                subprocess.run([str(ENCODE), str(source), kind, str(out)], check=True)
                results = []
                for tool, frames_of in (("ffmpeg", lambda p: ffmpeg_frames(p, tmp)), ("pillow", pillow_frames)):
                    if (tool, kind) in SKIP:
                        continue
                    try:
                        text = diff(frames, frames_of(out))
                    except Exception as e:  # noqa: BLE001
                        text = f"error {e}"
                    failed += text != "max diff 0"
                    results.append(f"{tool}: {text}")
                print(f"{name:15} {kind:5} {out.stat().st_size:6} bytes  " + "  ".join(results))
    print("all identical" if not failed else f"{failed} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
