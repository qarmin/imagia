"""PSD files with the same picture as raw (0), ZIP (2) and ZIP with prediction (3) merged image data, 8 and 16 bit, gray and RGB.

Usage: python3 -I scripts/make_psd_zip_fixtures.py   (writes tests/data/psd_zip_*.psd)
"""

import os
import struct
import zlib

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tests", "data")
W, H = 37, 23


def planes(depth: int, channels: int) -> list[bytes]:
    bps = depth // 8
    data = []
    for c in range(channels):
        plane = bytearray()
        for y in range(H):
            for x in range(W):
                v = (x * 7 + y * 13 + c * 61 + (x * y) % 11) % (256 if depth == 8 else 65536)
                if depth == 16:
                    v = (v * 257 + x) % 65536
                plane += v.to_bytes(bps, "big")
        data.append(bytes(plane))
    return data


def predict(plane: bytes, bps: int) -> bytes:
    res = bytearray()
    for y in range(H):
        row = plane[y * W * bps : (y + 1) * W * bps]
        samples = [int.from_bytes(row[i * bps : (i + 1) * bps], "big") for i in range(W)]
        res += samples[0].to_bytes(bps, "big")
        for i in range(1, W):
            res += ((samples[i] - samples[i - 1]) % (1 << (8 * bps))).to_bytes(bps, "big")
    return bytes(res)


def psd(depth: int, channels: int, mode: int, compression: int) -> bytes:
    ps = planes(depth, channels)
    bps = depth // 8
    head = b"8BPS" + struct.pack(">H6xHIIHH", 1, channels, H, W, depth, mode) + struct.pack(">III", 0, 0, 0)
    if compression == 0:
        body = b"".join(ps)
    elif compression == 2:
        body = zlib.compress(b"".join(ps))
    else:
        body = zlib.compress(b"".join(predict(p, bps) for p in ps))
    return head + struct.pack(">H", compression) + body


for depth in (8, 16):
    for name, channels, mode in (("gray", 1, 1), ("rgb", 3, 3)):
        for compression, tag in ((0, "raw"), (2, "zip"), (3, "zippred")):
            with open(os.path.join(out, f"psd_{name}{depth}_{tag}.psd"), "wb") as f:
                f.write(psd(depth, channels, mode, compression))
print("done")
