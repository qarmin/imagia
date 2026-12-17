#!/usr/bin/env python3
"""Cross-checks our JPEG-LS coder with CharLS through DCMTK (dcmcjpls/dcmdjpls/dcm2img), in both directions.

Usage: python3 -I scripts/verify_jpegls_charls.py IMAGE.png...
Build first: cargo build --release --example encode_to --example dump_png --features common,professional,raw
ffmpeg is not usable as the reference: it decodes sample-interleaved (ILV 2) streams wrongly.
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

_spec = importlib.util.spec_from_file_location(
    "dicom_wrap", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dicom_wrap.py")
)
_w = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_w)
dicom, fragment, run, png_of, same, TS_RAW, TS_LS = (
    _w.dicom,
    _w.fragment,
    _w.run,
    _w.png_of,
    _w.same,
    _w.TS_RAW,
    _w.TS_LS,
)

EX = "target/release/examples/"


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
            for mode in ("jls", "jls3", "jls7", "jlsp3", "jlss0", "jlss3"):
                if spp == 1 and mode.startswith(("jlsp", "jlss")):
                    continue
                subprocess.run([EX + "encode_to", p("in.png"), mode, p("o.jls")], capture_output=True)
                dicom(p("o.dcm"), rows, cols, spp, 8, Path(p("o.jls")).read_bytes(), TS_LS, True)
                ok = run("dcmdjpls", p("o.dcm"), p("o-dec.dcm"))
                subprocess.run([EX + "dump_png", p("o.jls"), p("ours.png")], capture_output=True)
                verdict = ok and same(png_of(p("o-dec.dcm"), p("charls.png")), Image.open(p("ours.png")))
                results.append((name, "ours->CharLS " + mode, verdict))
            raw = ref.tobytes()
            dicom(p("raw.dcm"), rows, cols, spp, 8, raw if len(raw) % 2 == 0 else raw + b"\0", TS_RAW, False)
            for label, flags in (
                ("lossless", ["+el"]),
                ("near2", ["+en"]),
                ("sample", ["+el", "+is"]),
                ("none", ["+el", "+in"]),
            ):
                if spp == 1 and label in ("sample", "none"):
                    continue
                if not run("dcmcjpls", *flags, p("raw.dcm"), p("c.dcm")):
                    results.append((name, "CharLS->ours " + label, "encode failed"))
                    continue
                Path(p("c.jls")).write_bytes(fragment(p("c.dcm")))
                subprocess.run([EX + "dump_png", p("c.jls"), p("ours2.png")], capture_output=True)
                run("dcmdjpls", p("c.dcm"), p("c-dec.dcm"))
                try:
                    verdict = same(png_of(p("c-dec.dcm"), p("charls2.png")), Image.open(p("ours2.png")))
                except OSError:
                    verdict = "ours failed"
                results.append((name, "CharLS->ours " + label, verdict))
    for name, what, verdict in results:
        print(f"{'SAME' if verdict is True else 'DIFF' if verdict is False else verdict}\t{name}\t{what}")
    sys.exit(0 if all(v is True for *_, v in results) else 1)


main()
