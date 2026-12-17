#!/usr/bin/env python3
"""Recovers the prefix code of each difference category of a compressed NEF from the file and a reference decode.

Usage: python3 -I scripts/nef_prefix_codes.py FILE.NEF REFERENCE.pgm [PIXELS] [SPLIT_ROW]
REFERENCE.pgm is the unprocessed mosaic of the same file from `tmp/tools/bin/libraw_dump` (black box). PIXELS limits the
number of samples walked (0 = all). The script computes each sample's difference against the predictor (two columns to
the left, or the previous value of the column and row parity for the first two columns, starting at the predictors of
maker note tag 0x96), takes its bit length as the category, and walks the bit stream with a backtracking search for a
prefix-free code per category whose following bits equal the difference. With SPLIT_ROW the rows before it are walked
with the lossy 12-bit code and the search starts there, dropping the low `min(category - 5, 3)` bits of the difference
(D5000). Prints the code of every category seen. Used
to write the tables in `src/codecs/raw_own/nikon.rs` (see `docs/FORMATS.md`).
"""

import struct
import sys
from pathlib import Path

f, pgm = sys.argv[1], sys.argv[2]
NPIX = int(sys.argv[3]) if len(sys.argv) > 3 else 4000
d = Path(f).read_bytes()


def tiff_ifds(d: bytes) -> tuple:
    le = d[:2] == b"II"
    E = "<" if le else ">"
    out = []

    def walk(off: int, depth: int) -> None:
        while off and depth < 4 and off + 2 <= len(d):
            n = struct.unpack_from(E + "H", d, off)[0]
            tags = {}
            for i in range(n):
                tag, typ, cnt, v = struct.unpack_from(E + "HHII", d, off + 2 + 12 * i)
                if typ == 3 and cnt == 1:
                    v = struct.unpack_from(E + "H", d, off + 2 + 12 * i + 8)[0]
                tags[tag] = (typ, cnt, v, off + 2 + 12 * i + 8)
            out.append(tags)
            if 330 in tags:
                typ, cnt, v, _at = tags[330]
                subs = [v] if cnt == 1 else list(struct.unpack_from(E + f"{cnt}I", d, v))
                for s in subs:
                    walk(s, depth + 1)
            if 34665 in tags:
                walk(tags[34665][2], depth + 1)
            off = struct.unpack_from(E + "I", d, off + 2 + 12 * n)[0]

    walk(struct.unpack_from(E + "I", d, 4)[0], 0)
    return E, out


E, ifds = tiff_ifds(d)
raw = next(t for t in ifds if t.get(259, (0, 0, 0))[2] == 34713)
W, H = raw[256][2], raw[257][2]
off = raw[273][2]
cnt = raw[279][2]
mo = d.find(b"Nikon\x00\x02")
b = mo + 10
ME = "<" if d[b : b + 2] == b"II" else ">"
o = struct.unpack_from(ME + "I", d, b + 4)[0]
n = struct.unpack_from(ME + "H", d, b + o)[0]
t96 = None
for i in range(n):
    tag, typ, c, v = struct.unpack_from(ME + "HHII", d, b + o + 2 + 12 * i)
    if tag == 0x96:
        t96 = d[b + v : b + v + c]
if t96 is None:
    sys.exit("maker note tag 0x96 not found")
ver0, ver1 = t96[0], t96[1]
vpred = struct.unpack_from(ME + "4H", t96, 2)
csize = struct.unpack_from(ME + "H", t96, 10)[0]
if ver0 == 0x46 or csize > 1000:
    csize = 2
    curve_pts = (0, 16384)
else:
    curve_pts = struct.unpack_from(ME + f"{csize}H", t96, 12)
step = 0
print(
    "ver",
    hex(ver0),
    hex(ver1),
    "vpred",
    vpred,
    "csize",
    csize,
    "W H",
    W,
    H,
    "tail",
    t96[12 + 2 * csize : 12 + 2 * csize + 16].hex(),
    "at 562",
    t96[562:570].hex(),
)
hdr = Path(pgm).read_bytes().split(b"\n", 3)
pw, ph = map(int, hdr[1].split())
px = hdr[3]


def ref(x: int, y: int) -> int:
    i = 2 * (y * pw + x)
    return px[i] << 8 | px[i + 1]


# inverse curve hypothesis: identity (decode value -> curve, linear interpolation)
maxv = curve_pts[-1]
bits_total = 4096 if maxv < 4096 else 16384
stepw = bits_total // (csize - 1) if csize > 1 else 1
curve = []
for i in range(bits_total):
    a = i // stepw
    r = i % stepw
    if a + 1 < csize:
        curve.append(curve_pts[a] + (curve_pts[a + 1] - curve_pts[a]) * r // stepw)
    else:
        curve.append(curve_pts[-1])
inv = {}
for i, v in enumerate(curve):
    inv.setdefault(v, i)
u = {}


def U(x: int, y: int) -> int | None:
    v = ref(x, y)
    return inv.get(v)


stream = d[off : off + cnt]
bits = "".join(format(c, "08b") for c in stream)
diffs = []
vp = [list(vpred[0:2]), list(vpred[2:4])]
rows = {}
NPIX = NPIX or W * H
for k in range(NPIX):
    y, x = divmod(k, W)
    val = U(x, y)
    if val is None:
        print("not invertible at", x, y, ref(x, y))
        break
    if x < 2:
        pred = vp[y & 1][x]
        vp[y & 1][x] = val
    else:
        pred = U(x - 2, y)
        if pred is None:
            msg = f"predictor at {x - 2},{y} is not invertible"
            raise ValueError(msg)
    diffs.append(val - pred)


def extra(diff: int, s: int, shift: int = 0) -> str:
    if s == 0:
        return ""
    v = diff if diff >= 0 else diff + (1 << s) - 1
    return format(v, f"0{s}b")[: s - shift]


cats = [abs(dd).bit_length() for dd in diffs]
# backtracking search
SPLIT = int(sys.argv[4]) if len(sys.argv) > 4 else 0
import json
import os

known = {int(k): v for k, v in json.loads(os.environ.get("KNOWN", "{}")).items()} or {
    0: "11110",
    1: "1110",
    2: "101",
    3: "011",
    4: "010",
    5: "00",
    6: "100",
    7: "110",
    8: "111110",
    9: "1111110",
    10: "111111110",
}
start_i, start_pos = 0, 0
if SPLIT:
    for k in range(SPLIT * W):
        start_pos += len(known[cats[k]]) + cats[k]
    start_i = SPLIT * W
    print("phase 1 done at bit", start_pos)
    import os

    if os.environ.get("ALIGN"):
        start_pos = (start_pos + 7) // 8 * 8 + 8 * int(os.environ.get("SKIPBYTES", "0"))
    if os.environ.get("RESETV"):
        vp2 = [list(vpred[0:2]), list(vpred[2:4])]
        for yy in range(SPLIT, SPLIT + 2):
            for xx in range(2):
                k = yy * W + xx
                diffs[k] = U(xx, yy) - vp2[yy & 1][xx]
                vp2[yy & 1][xx] = U(xx, yy)
        cats[:] = [abs(dd).bit_length() for dd in diffs]
stack = [(start_i, start_pos, {})]
best = 0
bestc: dict[int, str] = {}
bestpos = 0
while stack:
    i, pos, codes = stack.pop()
    while i < len(diffs):
        s = cats[i]
        ex = extra(diffs[i], s, min(max(s - 5, 0), 3) if SPLIT else 0)
        if s in codes:
            c = codes[s]
            if bits[pos : pos + len(c)] != c or bits[pos + len(c) : pos + len(c) + len(ex)] != ex:
                break
            pos += len(c) + len(ex)
            i += 1
            continue
        cands = []
        for L in range(1, 17):
            c = bits[pos : pos + L]
            if any(c.startswith(o) or o.startswith(c) for o in codes.values()):
                continue
            if bits[pos + L : pos + L + len(ex)] != ex:
                continue
            cands.append(c)
        if not cands:
            break
        for c in cands[1:]:
            nc = dict(codes)
            nc[s] = c
            stack.append((i, pos, nc))
        codes = dict(codes)
        codes[s] = cands[0]
    if i > best:
        best = i
        bestc = codes
        bestpos = pos
    if i == len(diffs):
        print("SOLVED", NPIX, "pixels, bits used", pos)
        for s in sorted(codes):
            print(f"  s={s:2d} code={codes[s]}")
        break
else:
    print("no solution; best reached", best, bestc)
if os.environ.get("SHOW") and SPLIT:
    print("bits:", bits[start_pos : start_pos + 260])
    print("diffs:", diffs[start_i : start_i + 25])
    print("cats:", cats[start_i : start_i + 25])
    print(
        "vals:",
        [U(x, SPLIT) for x in range(12)],
        [U(x, SPLIT - 1) for x in range(12)],
        [U(x, SPLIT - 2) for x in range(4)],
    )
if os.environ.get("SHOW") and best < len(diffs):
    print("stuck at pixel", best, "row/col", divmod(best, W), "bit", bestpos, "cat", cats[best], "diff", diffs[best])
    print("bits:", bits[bestpos - 40 : bestpos], "|", bits[bestpos : bestpos + 60])
