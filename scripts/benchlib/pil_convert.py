"""Pillow as a reference decoder: `pil_convert.py in out.ppm` writes the first frame as binary PNM (gray stays gray, everything else RGB)."""

import sys

from PIL import Image

with Image.open(sys.argv[1]) as im:
    im.load()
    if im.mode in ("I;16", "I;16L", "I;16B", "I"):
        im = im.point(lambda v: v / 256).convert("L")
    elif im.mode not in ("L", "RGB"):
        im = im.convert("L" if im.mode in ("1", "LA") else "RGB")
    im.save(sys.argv[2], "PPM")
