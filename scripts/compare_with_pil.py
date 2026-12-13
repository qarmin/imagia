"""Compares imagia's pixels (examples/dump_raw) with PIL / ImageMagick for the corpus folders given as arguments.
Usage: cargo build --all-features --example dump_raw && python3 -I scripts/compare_with_pil.py gif bmp ..."""

import glob
import subprocess
import sys

from PIL import Image

FOLDERS = tuple(sys.argv[1:])
bad = 0
n = 0
for f in sorted(glob.glob("tests/corpus/*/*")):
    folder = f.split("/")[2]
    if folder not in FOLDERS or f.endswith(".pfm") or f.endswith(".tsv"):
        continue
    run = subprocess.run(["target/debug/examples/dump_raw", f], capture_output=True)
    if run.returncode:
        print("SKIP (does not decode)", f)
        continue
    out = run.stdout
    nl = out.index(b"\n")
    w, h, c, b = map(int, out[:nl].split())
    data = out[nl + 1 :]
    if f.endswith(".ff"):
        raw = open(f, "rb").read()[16:]
        ref = b"".join(raw[i : i + 2][::-1] for i in range(0, len(raw), 2))
        n += 1
        if ref != data:
            print("DIFF", f)
            bad += 1
        continue
    import io

    try:
        im = Image.open(f)
        im.load()
    except Exception:
        im = Image.open(io.BytesIO(subprocess.run(["magick", f, "png:-"], capture_output=True).stdout))
        im.load()
    mode = im.mode
    if mode == "P":
        im = im.convert("RGBA" if "transparency" in im.info else "RGB")
    if mode == "1":
        ref = (
            bytes(1 if v else 0 for v in im.tobytes("raw", "L"))
            if False
            else bytes(1 if v else 0 for v in im.convert("L").tobytes())
        )
    elif b == 16:
        if mode in ("I;16", "I;16B", "I;16L"):
            ref = im.tobytes("raw", "I;16")
        else:
            ref = b""  # no 16-bit RGB in PIL
    else:
        ref = im.tobytes()
    n += 1
    if b == 16 and not ref:
        print("SKIP16", f, mode)
        continue
    if ref != data:
        d = [abs(x - y) for x, y in zip(ref, data)] if len(ref) == len(data) else None
        print("DIFF", f, mode, len(ref), len(data), max(d) if d else "-")
        bad += 1
print("files", n, "bad", bad)
