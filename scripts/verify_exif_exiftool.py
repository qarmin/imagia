"""Compares `examples/exif_dump` (read_exif) with exiftool for EXIF directories IFD0, ExifIFD, GPS, InteropIFD, IFD1.

Usage: verify_exif_exiftool.py <exif_dump binary> <exiftool> <files...>
Prints tags missing on either side and tags with different values (numbers compared with a relative tolerance).
"""

import base64
import json
import subprocess
import sys

GROUPS = {"IFD0", "ExifIFD", "GPS", "InteropIFD", "IFD1"}
# directory pointers, MakerNote, PrintIM, IPTC and GeoTIFF directories: exiftool lists their contents instead of the tag
SKIPPED = {34665, 34853, 40965, 37500, 50341, 33723, 34735, 34736, 34737}
# exiftool -n gives GPS latitude/longitude in decimal degrees and the time stamp as h:m:s
GPS_DEGREES = {2, 4, 20, 22}
GPS_TIME = 7
# JPEGInterchangeFormat: exiftool gives the offset from the file start, read_exif from the TIFF header
THUMBNAIL_OFFSET = ("IFD1", 513)
# long UNDEFINED values the dump prints only as a length
BLOBS = set()
# APEX values that exiftool -n still converts: ShutterSpeedValue to seconds, ApertureValue and MaxApertureValue to F-numbers
APEX = {37377: lambda v: 2**-v, 37378: lambda v: 2 ** (v / 2), 37381: lambda v: 2 ** (v / 2)}


def ours(binary: str, files: list[str]) -> dict:
    out = subprocess.run([binary, *files], capture_output=True, text=True, check=False).stdout
    tags = {}
    for line in out.split("\n"):
        if not line:
            continue
        path, group, tag, value = ([*line.split("\t"), ""])[:4]
        tag = int(tag)
        if tag in SKIPPED or (group, tag) == THUMBNAIL_OFFSET:
            continue
        if value.startswith("<"):
            BLOBS.add((path, group, tag))
            continue
        if group == "GPS" and tag in GPS_DEGREES and len(value.split()) == 3:
            d, m, sec = (float(x) for x in value.split())
            value = str(d + m / 60 + sec / 3600)
        elif group == "GPS" and tag == GPS_TIME:
            value = value.replace(" ", ":")
        if tag in APEX:
            try:
                value = str(APEX[tag](float(value)))
            except OverflowError:
                value = "0"
        tags.setdefault(path, {})[(group, tag)] = value
    return tags


def theirs(exiftool: str, files: list[str]) -> dict:
    out = subprocess.run(
        [exiftool, "-j", "-n", "-D", "-G1", "-u", "-b", *files], capture_output=True, text=True, check=False
    ).stdout
    tags = {}
    for record in json.loads(out or "[]"):
        path = record["SourceFile"]
        for key, entry in record.items():
            group = key.split(":")[0]
            if (
                group in GROUPS
                and isinstance(entry, dict)
                and entry.get("id") not in SKIPPED
                and isinstance(entry.get("id"), int)
            ):
                if (group, entry["id"]) == THUMBNAIL_OFFSET or (path, group, entry["id"]) in BLOBS:
                    continue
                tags.setdefault(path, {})[(group, entry["id"])] = entry["val"]
    return tags


def same(a: str, b: str) -> bool:
    if isinstance(b, str) and b.startswith("base64:") and all(x.isdigit() for x in a.split()):
        raw = base64.b64decode(b[7:])
        numbers = [int(x) for x in a.split()]
        width = len(raw) // max(1, len(numbers))
        if width in (1, 2, 4) and len(raw) == width * len(numbers):
            return any(
                numbers == [int.from_bytes(raw[i : i + width], order) for i in range(0, len(raw), width)]
                for order in ("big", "little")
            )
    if "nan" in a.lower() and b in ("", "undef", "0", "00:00:00", "0 0 0"):
        return True
    if isinstance(b, str) and b.startswith("base64:"):
        return a.startswith("<")
    if isinstance(b, str) and b and all(x.isdigit() for x in a.split()):
        found = [int(x) for x in a.split()]
        expected = [ord(c) for c in b]
        if found[: len(expected)] == expected and not any(found[len(expected) :]):
            return True
    words = a.split()
    expected = b.split()
    if len(words) != len(expected):
        return a.strip() == b.strip()
    for x, y in zip(words, expected, strict=False):
        try:
            fx, fy = float(x), float(y)
            if abs(fx - fy) > 1e-4 * max(1.0, abs(fy)):
                return False
        except ValueError:
            if x != y:
                return False
    return True


def main() -> None:
    binary, exiftool, files = sys.argv[1], sys.argv[2], sys.argv[3:]
    a, b = ours(binary, files), theirs(exiftool, files)
    problems = 0
    compared = 0
    for path in files:
        mine, ref = a.get(path, {}), b.get(path, {})
        for key in sorted(set(mine) | set(ref)):
            if key not in mine and ref[key] == "":
                continue
            if key not in mine:
                print(f"{path} {key}: only exiftool: {str(ref[key])[:80]}")
                problems += 1
            elif key not in ref:
                print(f"{path} {key}: only ours: {mine[key][:80]}")
                problems += 1
            else:
                compared += 1
                if not same(mine[key], ref[key]):
                    print(f"{path} {key}: ours {mine[key][:80]!r} exiftool {str(ref[key])[:80]!r}")
                    problems += 1
    print(f"{len(files)} files, {compared} tags compared, {problems} differences")


main()
