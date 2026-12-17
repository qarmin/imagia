"""Compares examples/dump_frames output with Pillow's frames (RGBA) for the files given as arguments.
Usage: cargo build --all-features --example dump_frames && python3 -I scripts/compare_frames.py file.gif ..."""

import subprocess
import sys

from PIL import Image, ImageSequence

for path in sys.argv[1:]:
    out = subprocess.run(["target/debug/examples/dump_frames", path], capture_output=True)
    if out.returncode:
        print("FAIL", path, out.stderr.decode()[-200:])
        continue
    data, ours = out.stdout, []
    while data:
        head, _, data = data.partition(b"\n")
        delay, w, h = map(int, head.split())
        ours.append((delay, data[: w * h * 4]))
        data = data[w * h * 4 :]
    im = Image.open(path)
    ref = [(f.info.get("duration", 0), f.convert("RGBA").tobytes()) for f in ImageSequence.Iterator(im)]
    status = "ok" if len(ours) == len(ref) else f"frame count {len(ours)} vs {len(ref)}"
    worst = 0
    for (d1, a), (d2, b) in zip(ours, ref, strict=False):
        if len(a) != len(b):
            status = "size mismatch"
            break
        diff = max(
            (abs(a[i + c] - b[i + c]) for i in range(0, len(a), 4) if a[i + 3] or b[i + 3] for c in range(4)), default=0
        )
        worst = max(worst, diff)
        if abs(d1 - d2) > 10:
            status = f"delay {d1} vs {d2}"
    print(path, status, "maxdiff", worst, "frames", len(ours))
