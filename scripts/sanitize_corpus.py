"""Strips all metadata from the images in corpuss/ in place (originals are copied to tmp/backups/corpus_originals first).

JPEG: lossless, only the entropy-coded image and its tables stay (EXIF, XMP, ICC, thumbnails, maker notes, comments
and everything after EOI such as motion-photo trailers are dropped). PNG: only IHDR, PLTE, tRNS, IDAT, IEND stay.
Anything else is re-encoded by ImageMagick with -strip.

Files whose name is not `photo_NN.<ext>` are renamed to the next free number, so camera names and dates in file names
never reach the repository (the original name stays only in the git-ignored backup).

Usage: python3 -I scripts/sanitize_corpus.py [dir]   (default: corpuss)
"""

import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

KEEP_PNG = {b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND"}
JPEG_SUFFIXES = {".jpg", ".jpeg"}


def strip_jpeg(data: bytes) -> bytes:
    if data[:2] != b"\xff\xd8":
        msg = "not a JPEG"
        raise ValueError(msg)
    out = bytearray(b"\xff\xd8")
    i = 2
    while i < len(data):
        if data[i] != 0xFF:
            msg = f"marker expected at {i}"
            raise ValueError(msg)
        marker = data[i + 1]
        if marker == 0xFF:
            i += 1
            continue
        if marker == 0xD9:
            out += b"\xff\xd9"
            return bytes(out)
        if 0xD0 <= marker <= 0xD7 or marker in (0x01, 0x00):
            out += data[i : i + 2]
            i += 2
            continue
        (length,) = struct.unpack(">H", data[i + 2 : i + 4])
        segment = data[i : i + 2 + length]
        drop = 0xE0 <= marker <= 0xEF or marker == 0xFE
        if not drop:
            out += segment
        i += 2 + length
        if marker == 0xDA:
            j = i
            while j < len(data) - 1:
                if data[j] == 0xFF and data[j + 1] not in (0x00, 0xFF) and not 0xD0 <= data[j + 1] <= 0xD7:
                    break
                j += 1
            out += data[i:j]
            i = j
    return bytes(out)


def strip_png(data: bytes) -> bytes:
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        msg = "not a PNG"
        raise ValueError(msg)
    out = bytearray(data[:8])
    i = 8
    while i < len(data):
        (length,) = struct.unpack(">I", data[i : i + 4])
        kind = data[i + 4 : i + 8]
        if kind in KEEP_PNG:
            out += data[i : i + 12 + length]
        i += 12 + length
    return bytes(out)


def sanitize(path: Path) -> None:
    suffix = path.suffix.lower()
    if suffix in JPEG_SUFFIXES:
        path.write_bytes(strip_jpeg(path.read_bytes()))
    elif suffix == ".png":
        path.write_bytes(strip_png(path.read_bytes()))
    else:
        subprocess.run(["magick", str(path), "-strip", str(path)], check=True)


def rename_to_photo_number(root: Path, path: Path) -> Path:
    if re.fullmatch(r"photo_\d{2,}", path.stem):
        return path
    taken = {int(m.group(1)) for p in root.iterdir() if (m := re.fullmatch(r"photo_(\d+)", p.stem))}
    number = next(n for n in range(1, len(taken) + 2) if n not in taken)
    target = root / f"photo_{number:02d}{path.suffix.lower()}"
    path.rename(target)
    return target


def main() -> None:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else "corpuss")
    backup = Path("tmp/backups/corpus_originals")
    backup.mkdir(parents=True, exist_ok=True)
    for path in sorted(p for p in root.iterdir() if p.is_file() and not p.name.startswith(".")):
        if not (backup / path.name).exists():
            shutil.copy2(path, backup / path.name)
        before = path.stat().st_size
        sanitize(path)
        renamed = rename_to_photo_number(root, path)
        print(f"{path.name} -> {renamed.name}: {before} -> {renamed.stat().st_size} bytes")


if __name__ == "__main__":
    main()
