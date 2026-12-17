#!/usr/bin/env python3 -I
"""Writes tests/data/bc7.dds, bc7.rgba, bc6h.dds, bc6h.rgb, bc6h_signed.dds and bc6h_signed.rgb: random BC7 and BC6H blocks (PER_MODE per mode) and the Pillow decoding of them."""

import io
import random
import struct
import sys
import warnings
from pathlib import Path

from PIL import Image

warnings.simplefilter("ignore")
OUT = sys.argv[1] if len(sys.argv) > 1 else "tests/data"
PER_MODE = int(sys.argv[2]) if len(sys.argv) > 2 else 64


def dds(dxgi: int, w: int, h: int, data: bytes) -> bytes:
    hdr = b"DDS " + struct.pack("<7I", 124, 0x1 | 0x2 | 0x4 | 0x1000, h, w, 0, 0, 1) + bytes(44)
    hdr += struct.pack("<8I", 32, 4, 0x30315844, 0, 0, 0, 0, 0)
    hdr += struct.pack("<5I", 0x1000, 0, 0, 0, 0)
    hdr += struct.pack("<5I", dxgi, 3, 0, 1, 0)
    return hdr + data


def main() -> None:
    rng = random.Random(7)
    blocks = b""
    for mode in range(8):
        for _ in range(PER_MODE):
            b = bytearray(rng.randbytes(16))
            b[0] = (b[0] & ~((1 << (mode + 1)) - 1) & 0xFF) | (1 << mode)
            blocks += bytes(b)
    w, h = 64, 2 * PER_MODE
    d = dds(98, w, h, blocks)
    im = Image.open(io.BytesIO(d))
    im.load()
    Path(f"{OUT}/bc7.dds").write_bytes(d)
    Path(f"{OUT}/bc7.rgba").write_bytes(im.convert("RGBA").tobytes())

    bc6h_modes = [0b00, 0b01, 2, 6, 10, 14, 18, 22, 26, 30, 3, 7, 11, 15]
    bc6h_bits = [2, 2] + [5] * 12
    blocks = b""
    for mode, nbits in zip(bc6h_modes, bc6h_bits, strict=False):
        for _ in range(PER_MODE):
            b = bytearray(rng.randbytes(16))
            mask = (1 << nbits) - 1
            b[0] = (b[0] & ~mask & 0xFF) | mode
            blocks += bytes(b)
    h = 14 * PER_MODE // 16 * 4
    for name, dxgi in (("bc6h", 95), ("bc6h_signed", 96)):
        d = dds(dxgi, w, h, blocks)
        im = Image.open(io.BytesIO(d))
        im.load()
        Path(f"{OUT}/{name}.dds").write_bytes(d)
        Path(f"{OUT}/{name}.rgb").write_bytes(im.convert("RGB").tobytes())


main()
