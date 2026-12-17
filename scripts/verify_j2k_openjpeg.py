"""Decodes OpenJPEG (opj_compress, opj_decompress) streams of several shapes, depths and coding options with `examples/dicom_frame` and compares
with the tool's own decode; also decodes our encoder's output with the tool. Tools in tmp/tools/bin, examples built with
`cargo build --profile rdebug --features jpeg,jpeg-lossless,jpeg-ls,jpeg2000,htj2k,rle,png,pnm --example dicom_frame
--example encode_to`. Run: `uv run --no-project --with numpy python3 -I scripts/verify_j2k_openjpeg.py`."""

import os
import subprocess
from pathlib import Path

import numpy as np

R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
B = f"{R}/tmp/tools/bin"
EX = f"{R}/target/rdebug/examples"
W = f"{R}/tmp/scratch/j2k_reference"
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
        if d[at : at + 1] == b"#":
            at = d.index(b"\n", at)
            continue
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
    for label, extra in [
        ("rev", []),
        ("rev_rpcl_b32_n4", ["-p", "RPCL", "-b", "32,32", "-n", "4"]),
        ("rev_tiles_prec", ["-t", "32,32", "-c", "[64,64],[32,32]", "-p", "PCRL"]),
        ("rev_cprl_sop_eph", ["-p", "CPRL", "-SOP", "-EPH", "-n", "2"]),
        ("rev_modes63", ["-M", "63", "-p", "RLCP"]),
        ("rev_layers", ["-r", "40,10,1", "-p", "LRCP"]),
        ("irr_r20", ["-I", "-r", "20"]),
        ("irr_q40_tiles", ["-I", "-q", "40", "-t", "48,40"]),
        ("irr_modes_layers", ["-I", "-r", "30,10,4", "-M", "7"]),
        ("rev_nomct", ["-mct", "0"]),
    ]:
        j = f"{name}_{label}.j2k"
        r = subprocess.run([f"{B}/opj_compress", "-i", name + ext, "-o", j, *extra], capture_output=True)
        if r.returncode:
            rows.append((os.path.basename(j), "opj_compress failed", r.stderr.decode()[-200:]))
            continue
        subprocess.run([f"{B}/opj_decompress", "-i", j, "-o", j + ext], check=True, capture_output=True)
        ref = read_pnm(j + ext)
        try:
            ours = ours_decode(j, w, h, bits, c, "1.2.840.10008.1.2.4.91")
            rows.append(
                (
                    os.path.basename(j),
                    f"ours vs opj max {np.abs(ours - ref).max()} n>0 {(ours != ref).sum()}",
                    f"opj vs src max {np.abs(ref - src).max()}",
                )
            )
        except subprocess.CalledProcessError:
            rows.append((os.path.basename(j), "OURS FAILED", ""))
    for enc in ["j2kll", "j2kq90"]:
        j = f"{name}_ours_{enc}.j2k"
        subprocess.run([f"{EX}/encode_to", name + ext, enc, j], check=True)
        r = subprocess.run([f"{B}/opj_decompress", "-i", j, "-o", j + ext], capture_output=True)
        if r.returncode:
            rows.append((os.path.basename(j), "OPJ DECOMPRESS FAILED", r.stderr.decode()[-200:]))
            continue
        ref = read_pnm(j + ext)
        ours = ours_decode(j, w, h, bits, c, "1.2.840.10008.1.2.4.91")
        rows.append(
            (
                os.path.basename(j),
                f"opj(ours) vs src max {np.abs(ref - src).max()}",
                f"opj vs ours max {np.abs(ref - ours).max()}",
            )
        )
for r in rows:
    print(*r, sep="  ")
