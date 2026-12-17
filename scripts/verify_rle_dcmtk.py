"""DICOM RLE Lossless against DCMTK in both directions: dcmcrle frames decoded by `examples/dicom_frame`, our
`Encode::Rle` frames decoded by dcmdrle; 8/10/12/16-bit samples, Bits Allocated above Bits Stored, gray and RGB, widths
around the 128-byte run limit, noise, flat and long-run pictures. Build `cargo build --profile rdebug --features
jpeg,jpeg-lossless,jpeg-ls,jpeg2000,htj2k,rle,png,pnm --example dicom_frame --example encode_to`, run
`uv run --no-project --with pydicom --with numpy --with pillow python3 -I scripts/verify_rle_dcmtk.py`."""

import os
import struct
import subprocess
import sys

import numpy as np
import pydicom

R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EX = f"{R}/target/rdebug/examples"
W = f"{R}/tmp/scratch/rle_dcmtk"
os.makedirs(W, exist_ok=True)
sys.path.insert(0, f"{R}/scripts")
from pathlib import Path

import dicom_wrap as dw

el, ui = dw.el, dw.ui


def wrap(
    path: str,
    rows: int,
    cols: int,
    spp: int,
    stored: int,
    alloc: int,
    data: bytes,
    ts: str,
    encapsulated: bool,
    photometric: str,
) -> None:
    meta = (
        el(2, 2, b"UI", ui("1.2.840.10008.5.1.4.1.1.7"))
        + el(2, 3, b"UI", ui("1.2.3.4"))
        + el(2, 0x10, b"UI", ui(ts))
        + el(2, 0x12, b"UI", ui("1.2.3"))
    )
    out = b"\0" * 128 + b"DICM" + el(2, 0, b"UL", struct.pack("<I", len(meta))) + meta

    def us(g: int, e: int, v: int) -> bytes:
        return el(g, e, b"US", struct.pack("<H", v))

    pi = photometric.encode()
    pi += b" " * (len(pi) % 2)
    body = (
        el(8, 0x16, b"UI", ui("1.2.840.10008.5.1.4.1.1.7"))
        + el(8, 0x18, b"UI", ui("1.2.3.4"))
        + us(0x28, 2, spp)
        + el(0x28, 4, b"CS", pi)
    )
    if spp == 3:
        body += us(0x28, 6, 0)
    body += (
        us(0x28, 0x10, rows)
        + us(0x28, 0x11, cols)
        + us(0x28, 0x100, alloc)
        + us(0x28, 0x101, stored)
        + us(0x28, 0x102, stored - 1)
        + us(0x28, 0x103, 0)
    )
    if len(data) % 2:
        data += b"\0"
    if encapsulated:
        px = (
            b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff\xfe\xff\x00\xe0\0\0\0\0\xfe\xff\x00\xe0"
            + struct.pack("<I", len(data))
            + data
            + b"\xfe\xff\xdd\xe0\0\0\0\0"
        )
    else:
        px = b"\xe0\x7f\x10\x00" + (b"OW" if alloc > 8 else b"OB") + b"\x00\x00" + struct.pack("<I", len(data)) + data
    Path(path).write_bytes(out + body + px)


rng = np.random.default_rng(5)


def picture(w: int, h: int, spp: int, stored: int, kind: str) -> np.ndarray:
    mx = (1 << stored) - 1
    if kind == "noise":
        a = rng.integers(0, mx + 1, (h, w, spp))
    elif kind == "flat":
        a = np.full((h, w, spp), mx // 3)
    else:
        y, x = np.mgrid[0:h, 0:w]
        a = ((x // 7 * 13 + y * 3)[..., None] + np.arange(spp) * 50) % (mx + 1)
        a[:, : w // 3] = mx  # long runs
    return a.astype(np.uint16).squeeze(axis=2) if spp == 1 else a.astype(np.uint16)


rows = []
for w, h, spp, stored, alloc in [
    (1, 1, 1, 8, 8),
    (129, 3, 1, 8, 8),
    (300, 5, 1, 8, 8),
    (131, 7, 3, 8, 8),
    (64, 9, 1, 12, 16),
    (257, 4, 1, 16, 16),
    (33, 17, 3, 16, 16),
    (50, 6, 1, 8, 16),
    (77, 5, 1, 10, 16),
]:
    for kind in ["noise", "flat", "runs"]:
        src = picture(w, h, spp, stored, kind)
        pi = "RGB" if spp == 3 else "MONOCHROME2"
        raw = src.astype("<u2" if alloc > 8 else "u1").tobytes()
        wrap(f"{W}/raw.dcm", h, w, spp, stored, alloc, raw, "1.2.840.10008.1.2.1", False, pi)
        name = f"{w}x{h}x{spp} {stored}/{alloc} {kind}"
        r = subprocess.run(["dcmcrle", f"{W}/raw.dcm", f"{W}/c.dcm"], capture_output=True, text=True)
        if r.returncode:
            rows.append(f"{name}: dcmcrle failed {r.stderr[-150:]}")
            continue
        Path(f"{W}/f.rle").write_bytes(dw.fragment(f"{W}/c.dcm"))
        r = subprocess.run(
            [
                f"{EX}/dicom_frame",
                "1.2.840.10008.1.2.5",
                str(w),
                str(h),
                str(stored),
                str(spp),
                pi,
                f"{W}/f.rle",
                f"{W}/f.raw",
            ],
            capture_output=True,
            text=True,
        )
        if r.returncode:
            rows.append(f"{name}: OURS FAILED on dcmcrle {r.stderr[-200:]}")
            continue
        o = np.fromfile(f"{W}/f.raw", dtype="<u2").reshape(src.shape)
        d1 = int(np.abs(o.astype(int) - src).max())
        d2 = "-"
        if alloc == 8 or stored > 8:
            pnm = f"{W}/in.{'ppm' if spp == 3 else 'pgm'}"
            with open(pnm, "wb") as f:
                f.write(f"P{6 if spp == 3 else 5}\n{w} {h}\n{(1 << stored) - 1}\n".encode())
                f.write(src.astype(">u2" if stored > 8 else "u1").tobytes())
            subprocess.run([f"{EX}/encode_to", pnm, "rle", f"{W}/o.rle"], check=True)
            wrap(
                f"{W}/o.dcm", h, w, spp, stored, alloc, Path(f"{W}/o.rle").read_bytes(), "1.2.840.10008.1.2.5", True, pi
            )
            r = subprocess.run(["dcmdrle", f"{W}/o.dcm", f"{W}/od.dcm"], capture_output=True, text=True)
            if r.returncode:
                d2 = "dcmdrle FAILED " + r.stderr[-150:]
            else:
                d2 = int(np.abs(pydicom.dcmread(f"{W}/od.dcm").pixel_array.astype(int) - src).max())
        rows.append(f"{name}: ours(dcmcrle) vs src {d1}; dcmdrle(ours) vs src {d2}")
print("\n".join(rows))
