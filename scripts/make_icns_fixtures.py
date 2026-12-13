#!/usr/bin/env python3
"""Writes tests/corpus/icns/*.icns from the committed PNG corpus files and appends their manifest rows (run once)."""

import struct
from pathlib import Path

root = Path(__file__).resolve().parent.parent / "tests" / "corpus"
out = root / "icns"
out.mkdir(exist_ok=True)


def chunk(kind: bytes, payload: bytes) -> bytes:
    return kind + struct.pack(">I", 8 + len(payload)) + payload


def icns(chunks: list[bytes]) -> bytes:
    body = b"".join(chunks)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


rgba = (root / "png" / "src00-61x37-rgba.png").read_bytes()
rgb = (root / "png" / "src00-61x37-rgb.png").read_bytes()
larger = (rgba, 4) if len(rgba) > len(rgb) else (rgb, 3)
files = {
    "src00-61x37-rgb.icns": (icns([chunk(b"ic07", rgb)]), 3),
    "src00-61x37-two-icons.icns": (icns([chunk(b"TOC ", b""), chunk(b"ic07", rgb), chunk(b"ic08", rgba)]), larger[1]),
}
rows = []
for name, (data, channels) in files.items():
    (out / name).write_bytes(data)
    rows.append(f"icns/{name}\ticns\t61\t37\t{channels}\t8\n")
manifest = root / "manifest.tsv"
text = manifest.read_text()
manifest.write_text(text + "".join(r for r in rows if r not in text))
