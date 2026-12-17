"""12-bit lossy JPEG (DICOM .51) against DCMTK's 12-bit libijg in both directions: dcmcjpeg +ee/+ep/+es streams
decoded by `examples/dicom_frame` and by dcmdjpeg, and our `Encode::Jpeg12` stream decoded by both. Build
`cargo build --profile rdebug --features jpeg,jpeg-lossless,jpeg-ls,jpeg2000,htj2k,rle,png,pnm --example dicom_frame
--example encode_to`, run `uv run --no-project --with pydicom --with numpy --with pillow python3 -I scripts/verify_jpeg12_dcmtk.py`."""

import os
import struct
import subprocess
import sys

import numpy as np
import pydicom

R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EX = f"{R}/target/rdebug/examples"
W = f"{R}/tmp/scratch/jpeg12_dcmtk"
os.makedirs(W, exist_ok=True)
sys.path.insert(0, f"{R}/scripts")
from pathlib import Path

import dicom_wrap as dw

el, ui = dw.el, dw.ui


def wrap(
    path: str, rows: int, cols: int, spp: int, stored: int, data: bytes, ts: str, encapsulated: bool, photometric: str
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
        + us(0x28, 0x100, 16)
        + us(0x28, 0x101, stored)
        + us(0x28, 0x102, stored - 1)
        + us(0x28, 0x103, 0)
    )
    if encapsulated:
        if len(data) % 2:
            data += b"\0"
        px = (
            b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff\xfe\xff\x00\xe0\0\0\0\0\xfe\xff\x00\xe0"
            + struct.pack("<I", len(data))
            + data
            + b"\xfe\xff\xdd\xe0\0\0\0\0"
        )
    else:
        px = b"\xe0\x7f\x10\x00OW\x00\x00" + struct.pack("<I", len(data)) + data
    Path(path).write_bytes(out + body + px)


def native(path: str) -> np.ndarray:
    return pydicom.dcmread(path).pixel_array.astype(np.int64)


def ours(frame: bytes, w: int, h: int, spp: int, pi: str, ts: str = "1.2.840.10008.1.2.4.51") -> np.ndarray:
    Path(f"{W}/f.jpg").write_bytes(frame)
    subprocess.run(
        [f"{EX}/dicom_frame", ts, str(w), str(h), "12", str(spp), pi, f"{W}/f.jpg", f"{W}/f.raw"], check=True
    )
    return np.fromfile(f"{W}/f.raw", dtype="<u2").astype(np.int64).reshape(h, w, spp).squeeze()


rng = np.random.default_rng(3)
for w, h, spp in [(64, 48, 1), (37, 29, 1), (61, 43, 3)]:
    y, x = np.mgrid[0:h, 0:w]
    src = ((x * 40 + y * 30)[..., None] + np.arange(spp) * 300 + rng.integers(0, 64, (h, w, spp))) % 4096
    src = src.astype("<u2").squeeze()
    pi = "RGB" if spp == 3 else "MONOCHROME2"
    wrap(f"{W}/raw.dcm", h, w, spp, 12, src.tobytes(), "1.2.840.10008.1.2.1", False, pi)
    for flag in ["+ee", "+ep", "+es"]:
        r = subprocess.run(["dcmcjpeg", flag, "+bt", f"{W}/raw.dcm", f"{W}/c.dcm"], capture_output=True, text=True)
        if r.returncode:
            print(w, h, spp, flag, "dcmcjpeg failed", r.stderr[-200:])
            continue
        subprocess.run(["dcmdjpeg", f"{W}/c.dcm", f"{W}/d.dcm"], check=True)
        ref = native(f"{W}/d.dcm")
        cpi = pydicom.dcmread(f"{W}/c.dcm").PhotometricInterpretation
        o = ours(dw.fragment(f"{W}/c.dcm"), w, h, spp, cpi)
        print(
            f"{w}x{h}x{spp} dcmcjpeg {flag}: ours vs dcmdjpeg max {np.abs(o - ref).max()} mean {np.abs(o - ref).mean():.3f}; dcmdjpeg vs src max {np.abs(ref - src).max()}"
        )
    pgm = f"{W}/in.{'ppm' if spp == 3 else 'pgm'}"
    with open(pgm, "wb") as f:
        f.write(f"P{6 if spp == 3 else 5}\n{w} {h}\n4095\n".encode())
        f.write(src.astype(">u2").tobytes())
    subprocess.run([f"{EX}/encode_to", pgm, "jpeg12", f"{W}/o.jpg"], check=True)
    frame = Path(f"{W}/o.jpg").read_bytes()
    wrap(
        f"{W}/o.dcm",
        h,
        w,
        spp,
        12,
        frame,
        "1.2.840.10008.1.2.4.51",
        True,
        "YBR_FULL_422" if spp == 3 else "MONOCHROME2",
    )
    r = subprocess.run(["dcmdjpeg", f"{W}/o.dcm", f"{W}/od.dcm"], capture_output=True, text=True)
    if r.returncode:
        print(w, h, spp, "dcmdjpeg of ours failed", r.stderr[-300:])
        continue
    ref = native(f"{W}/od.dcm")
    o = ours(frame, w, h, spp, "YBR_FULL_422" if spp == 3 else "MONOCHROME2")
    print(
        f"{w}x{h}x{spp} ours jpeg12: dcmdjpeg vs ours max {np.abs(o - ref).max()} mean {np.abs(o - ref).mean():.3f}; dcmdjpeg vs src max {np.abs(ref - src).max()}"
    )
