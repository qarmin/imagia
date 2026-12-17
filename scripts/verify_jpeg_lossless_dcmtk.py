"""Lossless JPEG (DICOM .57/.70) against DCMTK in both directions: dcmcjpeg +el with predictors 1 to 7 and point
transforms 0 and 2 decoded by `examples/dicom_frame` and dcmdjpeg, our `Encode::JpegLossless` streams of every predictor
decoded by dcmdjpeg; 8, 12 and 16-bit gray and 8-bit RGB. Build `cargo build --profile rdebug --features
jpeg,jpeg-lossless,jpeg-ls,jpeg2000,htj2k,rle,png,pnm --example dicom_frame --example encode_to`, run
`uv run --no-project --with pydicom --with numpy --with pillow python3 -I scripts/verify_jpeg_lossless_dcmtk.py`."""

import os
import struct
import subprocess
import sys

import numpy as np
import pydicom

R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EX = f"{R}/target/rdebug/examples"
W = f"{R}/tmp/scratch/lossless_dcmtk"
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


rng = np.random.default_rng(9)
for w, h, spp, bits in [(45, 31, 1, 8), (45, 31, 1, 12), (45, 31, 1, 16), (33, 20, 3, 8)]:
    y, x = np.mgrid[0:h, 0:w]
    mx = (1 << bits) - 1
    src = (
        (
            (x * 5 + y * 3)[..., None] * (mx // 300)
            + np.arange(spp) * 17
            + rng.integers(0, 1 << max(bits - 6, 1), (h, w, spp))
        )
        % (mx + 1)
    ).astype(np.uint16)
    if spp == 1:
        src = src[..., 0]
    alloc = 16 if bits > 8 else 8
    pi = "RGB" if spp == 3 else "MONOCHROME2"
    wrap(
        f"{W}/raw.dcm",
        h,
        w,
        spp,
        bits,
        alloc,
        src.astype("<u2" if alloc > 8 else "u1").tobytes(),
        "1.2.840.10008.1.2.1",
        False,
        pi,
    )
    res = []
    for sv in range(1, 8):
        for pt in [0, 2]:
            flags = ["+el", "+sv", str(sv), "+pt", str(pt)]
            r = subprocess.run(["dcmcjpeg", *flags, f"{W}/raw.dcm", f"{W}/c.dcm"], capture_output=True, text=True)
            if r.returncode:
                res.append(f"sv{sv}pt{pt}:enc-fail")
                continue
            subprocess.run(["dcmdjpeg", f"{W}/c.dcm", f"{W}/d.dcm"], check=True, capture_output=True)
            ref = pydicom.dcmread(f"{W}/d.dcm").pixel_array.astype(int)
            Path(f"{W}/f.jpg").write_bytes(dw.fragment(f"{W}/c.dcm"))
            r = subprocess.run(
                [
                    f"{EX}/dicom_frame",
                    "1.2.840.10008.1.2.4.57",
                    str(w),
                    str(h),
                    str(bits),
                    str(spp),
                    pi,
                    f"{W}/f.jpg",
                    f"{W}/f.raw",
                ],
                capture_output=True,
                text=True,
            )
            if r.returncode:
                res.append(f"sv{sv}pt{pt}:OURS-FAIL {r.stderr.strip().splitlines()[-1][-80:]}")
                continue
            o = np.fromfile(f"{W}/f.raw", "<u2").astype(int).reshape(ref.shape)
            res.append(f"sv{sv}pt{pt}:{np.abs(o - ref).max()}")
    pnm = f"{W}/in.{'ppm' if spp == 3 else 'pgm'}"
    with open(pnm, "wb") as f:
        f.write(f"P{6 if spp == 3 else 5}\n{w} {h}\n{mx}\n".encode())
        f.write(src.astype(">u2" if bits > 8 else "u1").tobytes())
    for sv in range(1, 8):
        subprocess.run([f"{EX}/encode_to", pnm, f"jpegll{sv}", f"{W}/o.jpg"], check=True)
        wrap(f"{W}/o.dcm", h, w, spp, bits, alloc, Path(f"{W}/o.jpg").read_bytes(), "1.2.840.10008.1.2.4.57", True, pi)
        r = subprocess.run(["dcmdjpeg", f"{W}/o.dcm", f"{W}/od.dcm"], capture_output=True, text=True)
        if r.returncode:
            res.append(f"ours-sv{sv}:DCMDJPEG-FAIL")
            continue
        res.append(f"ours-sv{sv}:{np.abs(pydicom.dcmread(f'{W}/od.dcm').pixel_array.astype(int) - src).max()}")
    print(f"{w}x{h}x{spp} {bits}b", " ".join(res))
