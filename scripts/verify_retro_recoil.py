"""Encodes test pictures with our retro writers and decodes each file with our reader and with RECOIL's recoil2png
(and ImageMagick for Sixel; its PIX reader up to 7.1.2-18 fails on every file, so PIX is left out). Palettes differ between decoders, so a file passes when the two decodes map
colours one to one (same structure) and the colour pairs are reported with their largest difference.

Usage: uv run --no-project --with numpy --with pillow python3 -I scripts/verify_retro_recoil.py [recoil2png] [magick]
Needs `cargo build --profile rdebug --features all --example encode_to --example dump_decoded` first.
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "target" / "rdebug" / "examples"
RECOIL = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "tmp" / "tools" / "bin" / "recoil2png")
MAGICK = sys.argv[2] if len(sys.argv) > 2 else "magick"

# (our encoder name, file extension, width, height, kind of picture, reference tool)
CASES = [
    ("scr", "scr", 256, 192, "zx", "recoil"),
    ("koala", "kla", 320, 200, "c64multi", "recoil"),
    ("artstudio", "art", 320, 200, "c64hires", "recoil"),
    ("doodle", "dd", 320, 200, "c64hires", "recoil"),
    ("msx", "sc2", 256, 192, "cells", "recoil"),
    ("macpaint", "mac", 576, 720, "bilevel", "recoil"),
    ("gem", "img", 64, 40, "bilevel", "recoil"),
    ("gem", "img", 77, 33, "colours16", "recoil"),
    ("degas", "pi1", 320, 200, "colours16", "recoil"),
    ("degas", "pi2", 640, 200, "colours4", "recoil"),
    ("degas", "pi3", 640, 400, "bilevel8", "recoil"),
    ("degaspacked", "pc1", 320, 200, "colours16", "recoil"),
    ("degaspacked", "pc2", 640, 200, "colours4", "recoil"),
    ("degaspacked", "pc3", 640, 400, "bilevel8", "recoil"),
    ("neochrome", "neo", 320, 200, "colours16", "recoil"),
    ("neochrome", "neo", 640, 200, "colours4", "recoil"),
    ("neochrome", "neo", 640, 400, "bilevel8", "recoil"),
    # RECOIL wants TIM rows without padding (4-bit widths divisible by 4, 24-bit even widths)
    ("tim", "tim", 36, 20, "colours16", "recoil"),
    ("tim", "tim", 40, 21, "colours256", "recoil"),
    ("tim", "tim", 30, 17, "rgb", "recoil"),
    ("sixel", "six", 61, 25, "colours16", "magick"),
    ("sixel", "six", 40, 30, "rgb", "magick"),
]


C64 = np.array(
    [0x000000, 0xFFFFFF, 0x68372B, 0x70A4B2, 0x6F3D86, 0x588D43, 0x352879, 0xB8C76F]
    + [0x6F4F25, 0x433900, 0x9A6759, 0x444444, 0x6C6C6C, 0x9AD284, 0x6C5EB5, 0x959595]
)
C64 = np.stack([C64 >> 16, (C64 >> 8) & 255, C64 & 255], axis=-1).astype(np.uint8)


def picture(w: int, h: int, kind: str, rng: np.random.Generator) -> Image.Image:
    yy, xx = np.mgrid[0:h, 0:w]
    if kind.startswith("c64"):
        multi = kind == "c64multi"
        cells = rng.integers(1, 16, (h // 8, w // 8, 3))
        pick = rng.integers(0, 4 if multi else 2, (h, w // (2 if multi else 1))).repeat(2 if multi else 1, axis=1)
        cell = cells[yy // 8, xx // 8]
        ids = np.where(pick == 0, 0, np.take_along_axis(cell, np.maximum(pick - 1, 0)[..., None], -1)[..., 0])
        if not multi:
            ids = np.where(pick == 0, cell[..., 0], cell[..., 1])
        return Image.fromarray(C64[ids], "RGB")
    if kind == "zx":
        level = np.array([0xD7, 0xFF])[rng.integers(0, 2, (h // 8, w // 8))][yy // 8, xx // 8]
        cells = rng.integers(0, 8, (h // 8, w // 8, 2))[yy // 8, xx // 8]
        ids = np.where(rng.random((h, w)) < 0.5, cells[..., 0], cells[..., 1])
        bits = np.stack([(ids >> 1) & 1, (ids >> 2) & 1, ids & 1], axis=-1)
        return Image.fromarray((bits * level[..., None]).astype(np.uint8), "RGB")
    if kind in ("bilevel", "bilevel8"):
        v = ((xx // 3 + yy // 5) % 2 ^ (rng.random((h, w)) < 0.1)).astype(np.uint8) * 255
        return Image.fromarray(v, "L").convert("1") if kind == "bilevel" else Image.fromarray(v, "L")
    if kind == "gray":
        return Image.fromarray(((xx * 7 + yy * 3) % 256).astype(np.uint8), "L")
    if kind == "rgb":
        a = np.stack([(xx * 5) % 256, (yy * 9) % 256, (xx * yy) % 256], axis=-1).astype(np.uint8)
        return Image.fromarray(a, "RGB")
    if kind.startswith("colours"):
        n = int(kind[7:])
        # 5-bit levels so TIM writes a CLUT; the ST encoders round them to 3 bits
        palette = (rng.integers(0, 32, (n, 3)) * 8).astype(np.uint8)
        idx = ((xx // 4 + (yy // 3) * 7) + rng.integers(0, 2, (h, w))) % n
        return Image.fromarray(palette[idx], "RGB")
    # cells / pairs: random colour blocks, the encoders pick their palette entries
    cw = 2 if kind == "pairs" else 1
    a = rng.integers(0, 256, (h // 4 + 1, w // (8 * cw) + 1, 3)).astype(np.uint8)
    blocks = a[yy // 4, xx // (8 * cw)]
    noise = (rng.random((h, w // cw)) < 0.3).repeat(cw, axis=1)[:, :w]
    blocks[noise] = 255 - blocks[noise]
    return Image.fromarray(blocks, "RGB")


def run(*args: str) -> None:
    subprocess.run(args, check=True, capture_output=True)


def load_rgb(path: Path) -> np.ndarray:
    a = np.asarray(Image.open(path).convert("RGB")).astype(np.int32)
    # our 1-bit gray images are dumped with their 0/1 values unchanged
    return a * 255 if a.max() == 1 else a


def fit(ref: np.ndarray, h: int, w: int) -> np.ndarray | None:
    """RECOIL doubles pixels for non-square modes; take every k-th sample back."""
    rh, rw = ref.shape[:2]
    if rh % h or rw % w:
        return None
    return ref[:: rh // h, :: rw // w]


def compare(ours: np.ndarray, ref: np.ndarray) -> tuple[bool, str]:
    if ours.shape != ref.shape:
        return False, f"size {ours.shape[1]}x{ours.shape[0]} vs {ref.shape[1]}x{ref.shape[0]}"
    a = ours.reshape(-1, 3) @ np.array([1 << 16, 1 << 8, 1])
    b = ref.reshape(-1, 3) @ np.array([1 << 16, 1 << 8, 1])
    pairs = np.unique(np.stack([a, b], axis=1), axis=0)
    one_to_one = len(np.unique(pairs[:, 0])) == len(pairs) == len(np.unique(pairs[:, 1]))

    def rgb(v: int) -> np.ndarray:
        return np.array([v >> 16, (v >> 8) & 255, v & 255])

    worst = max(int(np.abs(rgb(x) - rgb(y)).max()) for x, y in pairs)
    exact = int((ours == ref).all(axis=-1).mean() * 10000) / 100
    shown = ", ".join(f"{x:06x}->{y:06x}" for x, y in pairs[:4]) if len(pairs) <= 4 else ""
    return (
        one_to_one,
        f"{shown} {len(pairs)} colour pairs, one-to-one {one_to_one}, max colour diff {worst}, {exact}% exact",
    )


def main() -> int:
    rng = np.random.default_rng(7)
    failed = 0
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as tmp:
        tmp = Path(tmp)
        for i, (name, ext, w, h, kind, tool) in enumerate(CASES):
            # XBM sources decode as 1-bit gray, which MacPaint and monochrome GEM need
            src = tmp / f"{i}.{'xbm' if kind == 'bilevel' else 'png'}"
            enc, ours, ref = (tmp / f"{i}.{ext}", tmp / f"{i}_ours.png", tmp / f"{i}_ref.png")
            picture(w, h, kind, rng).save(src)
            label = f"{name} {ext} {w}x{h} {kind}"
            try:
                run(str(BIN / "encode_to"), str(src), name, str(enc))
                run(str(BIN / "dump_decoded"), str(enc), str(ours))
                if tool == "recoil":
                    run(RECOIL, "-o", str(ref), str(enc))
                else:
                    run(MAGICK, f"{ext}:{enc}" if ext == "six" else str(enc), str(ref))
            except subprocess.CalledProcessError as e:
                print(
                    f"FAIL {label}: {' '.join(map(str, e.cmd[:2]))}: {e.stderr.decode(errors='replace').strip()[:200]}"
                )
                failed += 1
                continue
            mine = load_rgb(ours)
            other = fit(load_rgb(ref), h, w)
            if other is None:
                ok, text = False, f"reference size {load_rgb(ref).shape[1::-1]}"
            else:
                ok, text = compare(mine, other)
            failed += not ok
            print(f"{'ok  ' if ok else 'DIFF'} {label}: {text}")
    print(f"{len(CASES) - failed} of {len(CASES)} agree")
    return 1 if failed else 0


if __name__ == "__main__":
    os.chdir(ROOT)
    sys.exit(main())
