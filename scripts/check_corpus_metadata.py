#!/usr/bin/env python3
"""Fails when a corpus file carries metadata that could come from the source photos (camera, GPS, dates of the shot, author, ...).
Encoder versions, dimensions and colour tags are fine. Needs exiftool. Usage: python3 -I scripts/check_corpus_metadata.py [dir]"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "tests" / "corpus"
DENY = re.compile(
    r"^(GPS.*|Make|Model|LensModel|LensMake|LensInfo|SerialNumber|BodySerialNumber|CameraOwnerName|OwnerName|Artist|Author|Creator|Copyright|"
    r"DateTimeOriginal|CreateDate|ModifyDate|DateCreated|DigitalCreationDate|SubSecTime.*|ExposureTime|FNumber|ISO|FocalLength|Flash|"
    r"UserComment|ImageDescription|XPComment|XPAuthor|XPTitle|ThumbnailImage|ThumbnailOffset|MakerNote|Location|City|Country|HostComputer|"
    r"OffsetTime.*|ImageUniqueID|DocumentID|InstanceID|OriginalDocumentID|Title|Subject|Keywords|ImageHistory|capDate)$",
    re.IGNORECASE,
)


def main() -> int:
    out = subprocess.run(["exiftool", "-j", "-G", "-r", "-q", str(TARGET)], capture_output=True, text=True, check=False)
    if not out.stdout.strip():
        print(f"no metadata output from exiftool ({out.stderr.strip()[:200]})")
        return 1
    findings = []
    for entry in json.loads(out.stdout):
        for key, value in entry.items():
            group, _, tag = key.rpartition(":")
            if group in ("System", "ExifTool", "File") or not DENY.match(tag):
                continue
            if re.fullmatch(r"[-0: ]+", str(value)):
                continue
            findings.append(f"{entry['SourceFile']}: {key} = {str(value)[:60]}")
    for path in sorted(p for p in TARGET.rglob("*") if p.is_file()):
        data = path.read_bytes()
        findings.extend(
            f"{path}: contains the path fragment {needle.decode()}"
            for needle in (b"/home/", b"/tmp/", b"/Users/")
            if needle in data
        )
    for line in findings:
        print(line)
    print(f"{len(findings)} suspicious tags")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
