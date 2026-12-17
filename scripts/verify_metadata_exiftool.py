#!/usr/bin/env python3
"""Checks that exiftool finds the EXIF, XMP and ICC of a source file in the files `embed_metadata` wrote.

python3 -I scripts/verify_metadata_exiftool.py <exiftool> <source> <file>...
(files from `cargo run --features common,professional,raw --example embed_metadata_files -- <source> <dir> [container...]`)
"""

import json
import subprocess
import sys

TAGS = [
    "IFD0:Make",
    "IFD0:Model",
    "IFD0:Orientation",
    "ExifIFD:DateTimeOriginal",
    "ExifIFD:ExposureTime",
    "ExifIFD:FNumber",
    "ExifIFD:ISO",
    "GPS:GPSLatitude",
    "GPS:GPSLongitude",
    "XMP-dc:Title",
    "XMP-dc:Creator",
    "ICC_Profile:ProfileDescription",
]


def tags(exiftool: str, path: str, *options: str) -> dict:
    out = subprocess.run(
        [exiftool, "-j", "-G1", "-n", "-a", *options, path], check=True, capture_output=True, text=True
    )
    return json.loads(out.stdout)[0]


def main() -> None:
    exiftool, source, files = sys.argv[1], sys.argv[2], sys.argv[3:]
    want = tags(exiftool, source)
    missing_in_source = [t for t in TAGS if t not in want]
    if missing_in_source:
        sys.exit(f"source lacks {missing_in_source}")
    failures = 0
    for path in files:
        got = tags(exiftool, path)
        wrong = [f"{t}={got.get(t)!r} (want {want[t]!r})" for t in TAGS if got.get(t) != want[t]]
        warnings = [
            f"{v}" for k, v in tags(exiftool, path, "-validate", "-warning", "-error").items() if k != "SourceFile"
        ]
        failures += bool(wrong)
        print(f"{path}\t{'OK' if not wrong else 'WRONG ' + '; '.join(wrong)}\t{' | '.join(map(str, warnings))}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
