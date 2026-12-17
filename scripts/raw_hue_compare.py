"""Colour of the own raw decoder and of rawler against LibRaw's development: median hue angle (degrees) between block
means of the linear developments after a per-channel gain fit (so white balance and brightness do not count, only the
colour matrix does).

Usage: uv run --no-project --with numpy python -I scripts/raw_hue_compare.py FILE...
Build first: scripts/build_raw_tools.sh and cargo build --release --features raw --example raw_inspect && cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
Writes only below tmp/test_out/hue/.
"""

import os
import subprocess
import sys
from pathlib import Path

import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIB = ROOT + "/tmp/tools/bin/libraw_dump"
INS = ROOT + "/target/release/examples/raw_inspect"
RAWLER_DUMP = ROOT + "/verify/target/release/examples/rawler_dump"
W = ROOT + "/tmp/test_out/hue"
os.makedirs(W, exist_ok=True)


def pnm(p: str) -> np.ndarray:
    d = Path(p).read_bytes()
    parts = d.split(b"\n", 3)
    w, h = map(int, parts[1].split())
    mx = int(parts[2])
    a = np.frombuffer(parts[3], dtype=">u2" if mx > 255 else "u1").astype(np.float64)
    return a.reshape(h, w, 3) / mx


def grid(img: np.ndarray, gx: int = 48, gy: int = 32) -> np.ndarray:
    h, w, _ = img.shape
    out = np.zeros((gy, gx, 3))
    for j in range(gy):
        for i in range(gx):
            out[j, i] = img[j * h // gy : (j + 1) * h // gy, i * w // gx : (i + 1) * w // gx].reshape(-1, 3).mean(0)
    return out.reshape(-1, 3)


def ang(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    a = a / np.linalg.norm(a, axis=1, keepdims=True)
    b = b / np.linalg.norm(b, axis=1, keepdims=True)
    return np.degrees(np.arccos(np.clip((a * b).sum(1), -1, 1)))


def score(A: np.ndarray, L: np.ndarray, mask: np.ndarray) -> float:
    g = np.array([(A[mask, c] * L[mask, c]).sum() / max((A[mask, c] ** 2).sum(), 1e-12) for c in range(3)])
    return np.median(ang(A[mask] * g, L[mask]))


res = []
for f in sys.argv[1:]:
    n = os.path.basename(f)
    lib = W + "/lib.ppm"
    own = W + "/own.ppm"
    rw = W + "/rw.ppm"
    for p in (lib, own, rw):
        if os.path.exists(p):
            os.remove(p)
    subprocess.run([LIB, f, W + "/m.pgm", lib], capture_output=True)
    subprocess.run([INS, f, W + "/m2.pgm", own, "linear", "own"], capture_output=True)
    subprocess.run([RAWLER_DUMP, f, W + "/m3.pgm", rw], capture_output=True)
    if not (os.path.exists(lib) and os.path.exists(own)):
        print(n[:44], "missing")
        continue
    L = pnm(lib)
    O = pnm(own)
    R = pnm(rw) if os.path.exists(rw) else None
    if (L.shape[0] > L.shape[1]) != (O.shape[0] > O.shape[1]):
        print(n[:44], "rotated")
        continue
    Lg = grid(L)
    Og = grid(O)
    mask = (Lg.max(1) < 0.85 * Lg.max()) & (Lg.sum(1) > 0.02 * Lg.sum(1).max())
    mask &= Og.max(1) < 0.85 * Og.max()
    so = score(Og, Lg, mask)
    sr = float("nan")
    if R is not None and (R.shape[0] > R.shape[1]) == (L.shape[0] > L.shape[1]):
        Rg = grid(R)
        m2 = mask & (Rg.max(1) < 0.85 * Rg.max())
        sr = score(Rg, Lg, m2)
    print(f"{n[:44]:<44} own {so:.2f} rawler {sr:.2f}", flush=True)
    res.append((so, sr))
r = np.array(res)
print(
    f"median own {np.nanmedian(r[:, 0]):.2f} rawler {np.nanmedian(r[:, 1]):.2f}; "
    f"mean own {np.nanmean(r[:, 0]):.2f} rawler {np.nanmean(r[:, 1]):.2f}; "
    f"own better in {int((r[:, 0] <= r[:, 1]).sum())} of {len(r)}"
)
