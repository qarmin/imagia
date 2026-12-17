"""Compares our JPEG 2000 decoder with the OpenJPEG-drawn references of hayro-jpeg2000: python3 -I scripts/compare_hayro_j2k.py <hayro-jpeg2000/tests>.
Build first: cargo build --release --example dump_png --features common,professional,raw. References are 8-bit, one channel per component; FAILS means we return an error.
"""

import glob
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageStat

T = sys.argv[1].rstrip("/") + "/"
pairs = {}
for f in glob.glob(T + "*.rs"):
    s = Path(f).read_text()
    for m in re.finditer(r'check\(\s*"(\w+)",\s*reference\("(\w+)"\)', s):
        pairs[m.group(1)] = m.group(2)
TMP = tempfile.TemporaryDirectory(dir="tmp")
OUT = os.path.join(TMP.name, "h.png")
res = {}
for n, r in sorted(pairs.items()):
    sp = glob.glob(T + "streams/" + n + ".*")
    if not sp:
        continue
    if os.path.exists("OUT"):
        os.remove("OUT")
    subprocess.run(["target/release/examples/dump_png", sp[0], "OUT"], capture_output=True)
    if not os.path.exists("OUT"):
        print(n, "OURS FAILS")
        continue
    try:
        a = Image.open("OUT")
        b = Image.open(T + "references/" + r + ".png")
    except Exception as e:
        print(n, "ERR", e)
        continue
    if a.mode.startswith("I;16"):
        a = Image.frombytes("L", a.size, bytes((v + 128) // 257 for v in a.getdata()))
    if a.size != b.size or a.mode != b.mode:
        a2 = a.convert(b.mode) if a.size == b.size else None
        if a2 is None:
            print(n, "SIZE/MODE", a.size, a.mode, b.size, b.mode)
            continue
        a = a2
    d = ImageStat.Stat(ImageChops.difference(a, b)).mean
    print(n, "SAME" if max(d) == 0 else f"DIFF {max(d):.2f}")
