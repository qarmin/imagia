#!/usr/bin/env python3
"""Compares imgalifier's pixels with ImageMagick for the OK rows of a survey TSV (scripts/survey_tree.py), tolerant of 8/16-bit rounding.

Usage: python3 -I scripts/compare_tree.py SURVEY.tsv OUT.tsv
Build first: cargo build --release --example dump_raw --features all
Output rows: path, verdict (SAME|CLOSE|DIFF|SIZE|REFFAIL|FLOAT), details."""
import concurrent.futures as cf
import io
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageStat

BIN = Path(__file__).resolve().parent.parent / "target/release/examples/dump_raw"
MODES = {1: "L", 2: "LA", 3: "RGB", 4: "RGBA"}


def ours(path):
    run = subprocess.run([str(BIN), path], capture_output=True, timeout=120)
    if run.returncode:
        return None
    out = run.stdout
    nl = out.index(b"\n")
    w, h, c, b = map(int, out[:nl].split())
    data = out[nl + 1 :]
    if b == 16:
        data = data[1::2]
    elif b != 8:
        return (w, h, None, b)
    if c not in MODES:
        return (w, h, None, b)
    return (w, h, Image.frombytes(MODES[c], (w, h), data).convert("RGBA"), b)


def check(path):
    try:
        mine = ours(path)
        if mine is None:
            return path, "OURFAIL", ""
        w, h, img, bits = mine
        ref = subprocess.run(["magick", path + "[0]", "-depth", "8", "png:-"], capture_output=True, timeout=120)
        if ref.returncode or not ref.stdout:
            return path, "REFFAIL", ""
        ref_img = Image.open(io.BytesIO(ref.stdout))
        ref_img.load()
        if ref_img.size != (w, h):
            return path, "SIZE", f"ours {w}x{h} ref {ref_img.size[0]}x{ref_img.size[1]}"
        if img is None:
            return path, "FLOAT", f"bits {bits}"
        ref_img = ref_img.convert("RGBA")
        diff = ImageChops.difference(img, ref_img)
        if not diff.getbbox():
            return path, "SAME", ""
        mean = sum(ImageStat.Stat(diff).mean) / 4
        peak = max(hi for _, hi in diff.getextrema())
        return path, "CLOSE" if mean < 1.0 else "DIFF", f"mean {mean:.2f} max {peak}"
    except Exception as e:
        return path, "ERROR", repr(e)[:100]


def main():
    rows = [l.split("\t") for l in Path(sys.argv[1]).read_text().splitlines()]
    paths = [r[0] for r in rows if len(r) > 1 and r[1] == "OK" and r[2:4] != ["0", "0"] and int(r[2]) * int(r[3]) < 40_000_000]
    results = []
    with cf.ThreadPoolExecutor(8) as ex, open(sys.argv[2] + ".partial", "w") as partial:
        for r in ex.map(check, paths):
            results.append(r)
            partial.write("\t".join(r) + "\n")
            partial.flush()
    Path(sys.argv[2]).write_text("\n".join("\t".join(r) for r in sorted(results)) + "\n")
    counts = {}
    for _, v, _ in results:
        counts[v] = counts.get(v, 0) + 1
    print(counts)


main()
