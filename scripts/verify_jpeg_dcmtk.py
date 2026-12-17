#!/usr/bin/env python3
"""Cross-checks our JPEG decoders and encoders (baseline, extended, progressive, lossless) with DCMTK's libijg in both directions.

Usage: python3 -I scripts/verify_jpeg_dcmtk.py IMAGE.png...
Build first: cargo build --release --example encode_to --example dump_png --features common,professional,raw
Lossless must be identical; lossy prints the largest and mean sample difference (upsampling and IDCT rounding differ a little).
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageStat

_spec = importlib.util.spec_from_file_location(
    "dicom_wrap", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dicom_wrap.py")
)
_w = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_w)
dicom, fragment, run, png_of = _w.dicom, _w.fragment, _w.run, _w.png_of

EX = "target/release/examples/"


def difference(a: Image.Image, b: Image.Image) -> tuple | None:
    a, b = a.convert("RGB"), b.convert("RGB")
    if a.size != b.size:
        return None
    d = ImageChops.difference(a, b)
    return max(e[1] for e in d.getextrema()), max(ImageStat.Stat(d).mean)


def verdict(d: tuple | str | None, lossless: bool) -> str:
    if isinstance(d, str):
        return d
    if d is None:
        return "SIZE"
    if lossless:
        return "SAME" if d[0] == 0 else f"DIFF max {d[0]}"
    return "SAME" if d[0] == 0 else f"CLOSE max {d[0]} mean {d[1]:.2f}"


def main() -> None:
    results = []
    with tempfile.TemporaryDirectory(dir="tmp") as t:

        def p(n: str) -> str:
            return os.path.join(t, n)

        for src in sys.argv[1:]:
            ref = Image.open(src)
            if ref.mode not in ("L", "RGB"):
                ref = ref.convert("RGB")
            ref.save(p("in.png"))
            cols, rows = ref.size
            spp = 3 if ref.mode == "RGB" else 1
            name = os.path.basename(src)
            raw = ref.tobytes()
            dicom(p("raw.dcm"), rows, cols, spp, 8, raw + (b"\0" if len(raw) % 2 else b""), _w.TS_RAW, False)
            cases = [(f"lossless sv{n}", ["+eb" if False else "+el", "+sv", str(n)], True) for n in range(1, 8)]
            cases += [
                ("baseline 422", ["+eb"], False),
                ("baseline 444", ["+eb", "+s4"], False),
                ("extended", ["+ee", "+s4"], False),
                ("progressive", ["+ep", "+s4"], False),
            ]
            for label, flags, lossless in cases:
                if not run("dcmcjpeg", *flags, p("raw.dcm"), p("c.dcm")):
                    results.append((name, "DCMTK->ours " + label, "encode failed"))
                    continue
                Path(p("c.jpg")).write_bytes(fragment(p("c.dcm")))
                subprocess.run([EX + "dump_png", p("c.jpg"), p("ours.png")], capture_output=True)
                run("dcmdjpeg", p("c.dcm"), p("c-dec.dcm"))
                try:
                    d = difference(png_of(p("c-dec.dcm"), p("ref.png")), Image.open(p("ours.png")))
                except OSError:
                    d = "ours failed"
                results.append((name, "DCMTK->ours " + label, verdict(d, lossless)))
            for label, mode, ts, lossless in [
                ("baseline", "jpegn", "1.2.840.10008.1.2.4.50", False),
                ("optimized", "jpego", "1.2.840.10008.1.2.4.50", False),
            ] + [(f"lossless sv{n}", f"jpegll{n}", "1.2.840.10008.1.2.4.70", True) for n in range(1, 8)]:
                subprocess.run([EX + "encode_to", p("in.png"), mode, p("o.jpg")], capture_output=True)
                if not os.path.exists(p("o.jpg")):
                    results.append((name, "ours->DCMTK " + label, "ours failed"))
                    continue
                dicom(
                    p("o.dcm"),
                    rows,
                    cols,
                    spp,
                    8,
                    Path(p("o.jpg")).read_bytes(),
                    ts,
                    True,
                    "YBR_FULL_422" if spp == 3 and not lossless else None,
                )
                ok = run("dcmdjpeg", p("o.dcm"), p("o-dec.dcm"))
                subprocess.run([EX + "dump_png", p("o.jpg"), p("ours2.png")], capture_output=True)
                try:
                    d = (
                        difference(png_of(p("o-dec.dcm"), p("ref2.png")), Image.open(p("ours2.png")))
                        if ok
                        else "dcmdjpeg failed"
                    )
                except OSError:
                    d = "dcmdjpeg failed"
                results.append((name, "ours->DCMTK " + label, verdict(d, lossless)))
                os.remove(p("o.jpg"))
    for name, what, v in results:
        print(f"{v}\t{name}\t{what}")


main()
