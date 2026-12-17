"""Decodes OpenJPH (ojph_compress, ojph_expand) streams of several shapes, depths and coding options with `examples/dicom_frame` and compares
with the tool's own decode; also decodes our encoder's output with the tool. Tools in tmp/tools/bin, examples built with
`cargo build --profile rdebug --features jpeg,jpeg-lossless,jpeg-ls,jpeg2000,htj2k,rle,png,pnm --example dicom_frame
--example encode_to`. Run: `uv run --no-project --with numpy python3 -I scripts/verify_htj2k_openjph.py`."""

import os
import subprocess
from pathlib import Path

import numpy as np

R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
B = f"{R}/tmp/tools/bin"
EX = f"{R}/target/rdebug/examples"
W = f"{R}/tmp/scratch/htj2k_reference"
os.makedirs(W, exist_ok=True)
rng = np.random.default_rng(1)


def picture(w: int, h: int, c: int, bits: int) -> np.ndarray:
    y, x = np.mgrid[0:h, 0:w]
    base = (x * 3 + y * 5)[..., None] + np.arange(c) * 17
    v = base * ((1 << bits) - 1) // (w * 3 + h * 5 + 40) + rng.integers(0, 1 << max(bits - 5, 1), (h, w, c))
    return np.clip(v, 0, (1 << bits) - 1).astype(np.uint16)


def write_pnm(path: str, a: np.ndarray, bits: int) -> None:
    h, w, c = a.shape
    with open(path, "wb") as f:
        f.write(f"P{6 if c == 3 else 5}\n{w} {h}\n{(1 << bits) - 1}\n".encode())
        f.write(a.astype(">u2" if bits > 8 else "u1").tobytes())


def read_pnm(path: str) -> np.ndarray:
    d = Path(path).read_bytes()
    parts, at = [], 0
    while len(parts) < 4:
        while d[at : at + 1].isspace():
            at += 1
        s = at
        while not d[at : at + 1].isspace():
            at += 1
        parts.append(d[s:at])
    at += 1
    w, h, mx = int(parts[1]), int(parts[2]), int(parts[3])
    c = 3 if parts[0] == b"P6" else 1
    dt = ">u2" if mx > 255 else "u1"
    return np.frombuffer(d[at:], dtype=dt, count=w * h * c).reshape(h, w, c).astype(np.int64)


def ours_decode(path: str, w: int, h: int, bits: int, c: int, uid: str) -> np.ndarray:
    out = path + ".raw"
    subprocess.run(
        [f"{EX}/dicom_frame", uid, str(w), str(h), str(bits), str(c), "RGB" if c == 3 else "MONOCHROME2", path, out],
        check=True,
    )
    return np.fromfile(out, dtype="<u2").reshape(h, w, c).astype(np.int64)


rows = []
for w, h, c, bits in [
    (67, 45, 1, 8),
    (67, 45, 1, 12),
    (67, 45, 1, 16),
    (67, 45, 3, 8),
    (130, 70, 3, 10),
    (31, 300, 1, 16),
]:
    src = picture(w, h, c, bits)
    name = f"{W}/s_{w}x{h}_{c}_{bits}"
    ext = ".ppm" if c == 3 else ".pgm"
    write_pnm(name + ext, src, bits)
    for label, extra, uid in [
        ("rev", ["-reversible", "true"], "1.2.840.10008.1.2.4.201"),
        (
            "rev_rpcl_blk32_d3",
            ["-reversible", "true", "-prog_order", "RPCL", "-block_size", "{32,32}", "-num_decomps", "3"],
            "1.2.840.10008.1.2.4.202",
        ),
        (
            "rev_tiles",
            ["-reversible", "true", "-tile_size", "{32,32}", "-precincts", "{64,64},{32,32}"],
            "1.2.840.10008.1.2.4.201",
        ),
        ("irr", ["-qstep", "0.002"], "1.2.840.10008.1.2.4.203"),
    ]:
        j = f"{name}_{label}.j2c"
        r = subprocess.run([f"{B}/ojph_compress", "-i", name + ext, "-o", j, *extra], capture_output=True)
        if r.returncode:
            rows.append((os.path.basename(j), "ojph_compress failed", r.stderr.decode()[-200:]))
            continue
        subprocess.run([f"{B}/ojph_expand", "-i", j, "-o", j + ext], check=True, capture_output=True)
        ref = read_pnm(j + ext)
        try:
            ours = ours_decode(j, w, h, bits, c, uid)
            rows.append(
                (
                    os.path.basename(j),
                    f"ours vs ojph max {np.abs(ours - ref).max()}",
                    f"ojph vs src max {np.abs(ref - src).max()}",
                )
            )
        except subprocess.CalledProcessError:
            rows.append((os.path.basename(j), "OURS FAILED", ""))
    for enc in ["htj2k", "htj2kr", "htj2kq90"]:
        j = f"{name}_ours_{enc}.j2c"
        subprocess.run([f"{EX}/encode_to", name + ext, enc, j], check=True)
        r = subprocess.run([f"{B}/ojph_expand", "-i", j, "-o", j + ext], capture_output=True)
        if r.returncode:
            rows.append((os.path.basename(j), "OJPH EXPAND FAILED", r.stderr.decode()[-200:]))
            continue
        ref = read_pnm(j + ext)
        ours = ours_decode(j, w, h, bits, c, "1.2.840.10008.1.2.4.203")
        rows.append(
            (
                os.path.basename(j),
                f"ojph(ours) vs src max {np.abs(ref - src).max()}",
                f"ojph vs ours max {np.abs(ref - ours).max()}",
            )
        )
for r in rows:
    print(*r, sep="  ")

rng = np.random.default_rng(2)
for bits, w, h, rev in [(12, 40, 30, True), (16, 33, 17, True), (12, 40, 30, False), (16, 64, 64, False)]:
    y, x = np.mgrid[0:h, 0:w]
    lo, hi = -(1 << (bits - 1)), (1 << (bits - 1)) - 1
    src = np.clip((x * 97 - y * 61) * (1 << (bits - 9)) // 8 + rng.integers(-20, 20, (h, w)), lo, hi).astype(np.int16)
    raw = f"{W}/signed_{bits}_{rev}.rawl"
    src.astype("<i2").tofile(raw[:-1])
    j = raw[:-5] + ".j2c"
    extra = ["-reversible", "true"] if rev else ["-qstep", "0.001"]
    r = subprocess.run(
        [
            f"{B}/ojph_compress",
            "-i",
            raw[:-1],
            "-o",
            j,
            "-dims",
            f"{{{w},{h}}}",
            "-num_comps",
            "1",
            "-signed",
            "true",
            "-bit_depth",
            str(bits),
            "-downsamp",
            "{1,1}",
            *extra,
        ],
        capture_output=True,
    )
    if r.returncode:
        print("compress failed", r.stderr.decode()[-300:])
        continue
    subprocess.run([f"{B}/ojph_expand", "-i", j, "-o", j + ".raw"], check=True, capture_output=True)
    ref = np.fromfile(j + ".raw", dtype="<i2")[: w * h].reshape(h, w).astype(np.int64)
    subprocess.run(
        [f"{EX}/dicom_frame", "1.2.840.10008.1.2.4.201", str(w), str(h), str(bits), "1", "MONOCHROME2", j, j + ".ours"],
        check=True,
    )
    ours = np.fromfile(j + ".ours", dtype="<u2").reshape(h, w).astype(np.int64)
    ours = np.where(ours >= 1 << (bits - 1), ours - (1 << bits), ours)
    # ojph_expand writes raw samples without clamping: +32767 overshooting wraps to -32768, we clamp
    keep = ~((src == hi) & (ref == lo))
    print(
        f"signed {bits} reversible={rev}: ours vs ojph max {np.abs(ours - ref)[keep].max()}, ojph vs src max {np.abs(ref - src)[keep].max()}"
    )
