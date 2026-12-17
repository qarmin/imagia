import sys
from pathlib import Path

f, pgm, rows_n = sys.argv[1], sys.argv[2], int(sys.argv[3])
NPIX = int(sys.argv[4]) if len(sys.argv) > 4 else 3000
OFF = int(sys.argv[5])
d = Path(f).read_bytes()
hdr = Path(pgm).read_bytes().split(b"\n", 3)
pw, ph = map(int, hdr[1].split())
px = hdr[3]


def ref(x: int, y: int) -> int:
    i = 2 * (y * pw + x)
    return px[i] << 8 | px[i + 1]


W = pw
order = [(col, row) for col in range(W - 1, -1, -1) for row in [*range(0, rows_n, 2), *range(1, rows_n, 2)]]
vals = []
prev = 0
for c, r in order[:NPIX]:
    v = ref(c, r)
    vals.append(v - prev)
    prev = v
bits = "".join(format(c, "08b") for c in d[OFF : OFF + NPIX * 3])


def extra(diff: int, s: int) -> str:
    if s == 0:
        return ""
    v = diff if diff >= 0 else diff + (1 << s) - 1
    return format(v, f"0{s}b")


cats = [abs(x).bit_length() for x in vals]
print(vals[:20])
stack = [(0, 0, {})]
best = 0
bestc = None
while stack:
    i, pos, codes = stack.pop()
    while i < len(vals):
        s = cats[i]
        ex = extra(vals[i], s)
        if s in codes:
            c = codes[s]
            if bits[pos : pos + len(c)] != c or bits[pos + len(c) : pos + len(c) + s] != ex:
                break
            pos += len(c) + s
            i += 1
            continue
        cands = []
        for L in range(1, 17):
            c = bits[pos : pos + L]
            if any(c.startswith(o) or o.startswith(c) for o in codes.values()):
                continue
            if bits[pos + L : pos + L + s] != ex:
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
    if i == len(vals):
        print("SOLVED", i, pos)
        for s in sorted(codes):
            print(f"  s={s:2d} code={codes[s]}")
        break
else:
    print("no solution; best reached", best, bestc)
