"""Helpers that wrap codestreams in DICOM files so DCMTK (and the codecs behind it) can be used as a reference."""

import struct
import subprocess
from pathlib import Path

from PIL import Image, ImageChops

TS_RAW = "1.2.840.10008.1.2.1"
TS_LS = "1.2.840.10008.1.2.4.80"


def el(g: int, e: int, vr: bytes, val: bytes) -> bytes:
    return struct.pack("<HH2sH", g, e, vr, len(val)) + val


def ui(s: str) -> bytes:
    b = s.encode()
    return b + (b"\0" if len(b) % 2 else b"")


def dicom(
    path: str,
    rows: int,
    cols: int,
    spp: int,
    bits: int,
    pixel_data: bytes,
    ts: str,
    encapsulated: bool,
    photometric: str | None = None,
) -> None:
    meta = el(2, 2, b"UI", ui("1.2.840.10008.5.1.4.1.1.7")) + el(2, 3, b"UI", ui("1.2.3.4"))
    meta += el(2, 0x10, b"UI", ui(ts)) + el(2, 0x12, b"UI", ui("1.2.3"))
    out = b"\0" * 128 + b"DICM" + el(2, 0, b"UL", struct.pack("<I", len(meta))) + meta

    def us(g: int, e: int, v: int) -> bytes:
        return el(g, e, b"US", struct.pack("<H", v))

    body = el(8, 0x16, b"UI", ui("1.2.840.10008.5.1.4.1.1.7")) + el(8, 0x18, b"UI", ui("1.2.3.4"))
    body += us(0x28, 2, spp) + el(
        0x28,
        4,
        b"CS",
        (photometric or ("RGB" if spp == 3 else "MONOCHROME2"))
        .encode()
        .ljust(12 if photometric is None and spp == 1 else len(photometric or "RGB") + len(photometric or "RGB") % 2),
    )
    if spp == 3:
        body += us(0x28, 6, 0)
    body += us(0x28, 0x10, rows) + us(0x28, 0x11, cols) + us(0x28, 0x100, bits) + us(0x28, 0x101, bits)
    body += us(0x28, 0x102, bits - 1) + us(0x28, 0x103, 0)
    if encapsulated:
        if len(pixel_data) % 2:
            pixel_data += b"\0"
        px = b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff\xfe\xff\x00\xe0\0\0\0\0"
        px += b"\xfe\xff\x00\xe0" + struct.pack("<I", len(pixel_data)) + pixel_data + b"\xfe\xff\xdd\xe0\0\0\0\0"
    else:
        px = b"\xe0\x7f\x10\x00OW\x00\x00" + struct.pack("<I", len(pixel_data)) + pixel_data
    Path(path).write_bytes(out + body + px)


def fragment(path: str) -> bytes:
    d = Path(path).read_bytes()
    i = d.find(b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff")
    i += 12 + 8 + struct.unpack("<I", d[i + 16 : i + 20])[0]
    length = struct.unpack("<I", d[i + 4 : i + 8])[0]
    return d[i + 8 : i + 8 + length]


def run(*cmd: str) -> bool:
    r = subprocess.run(cmd, capture_output=True, text=True)
    return r.returncode == 0


def png_of(path: str, out: str) -> Image.Image:
    run("dcm2img", "+on", path, out)
    return Image.open(out)


def same(a: Image.Image, b: Image.Image) -> bool:
    a, b = a.convert("RGB"), b.convert("RGB")
    return a.size == b.size and ImageChops.difference(a, b).getbbox() is None
