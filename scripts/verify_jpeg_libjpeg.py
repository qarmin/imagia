#!/usr/bin/env python3
"""Decodes the output of our JPEG encoders (arithmetic, progressive, restart intervals, conditioned tables) with djpeg and with our decoder.

Usage: python3 -I scripts/verify_jpeg_libjpeg.py IMAGE.png...
Build first: cargo build --release --example encode_to --example dump_png --features common,professional,raw
"""

import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

KINDS = "aApcrRP"


def main() -> None:
    with tempfile.TemporaryDirectory(dir="tmp") as t:

        def p(n: str) -> str:
            return os.path.join(t, n)

        for src in sys.argv[1:]:
            Image.open(src).convert("RGB").save(p("in.png"))
            for kind in KINDS:
                for sub in "420":
                    mode = "jx" + kind + sub
                    for f in ("o.jpg", "ref.ppm", "ours.png"):
                        if os.path.exists(p(f)):
                            os.remove(p(f))
                    subprocess.run(
                        ["target/release/examples/encode_to", p("in.png"), mode, p("o.jpg")], capture_output=True
                    )
                    if not os.path.exists(p("o.jpg")):
                        print(os.path.basename(src), mode, "ENCODE FAILED")
                        continue
                    subprocess.run(["djpeg", "-ppm", "-outfile", p("ref.ppm"), p("o.jpg")], capture_output=True)
                    subprocess.run(["target/release/examples/dump_png", p("o.jpg"), p("ours.png")], capture_output=True)
                    if not os.path.exists(p("ref.ppm")) or not os.path.exists(p("ours.png")):
                        print(
                            os.path.basename(src),
                            mode,
                            "djpeg",
                            os.path.exists(p("ref.ppm")),
                            "ours",
                            os.path.exists(p("ours.png")),
                        )
                        continue
                    d = ImageChops.difference(
                        Image.open(p("ours.png")).convert("RGB"), Image.open(p("ref.ppm")).convert("RGB")
                    )
                    m = max(e[1] for e in d.getextrema())
                    print(
                        os.path.basename(src),
                        mode,
                        "SAME" if m == 0 else f"CLOSE max {m} mean {max(ImageStat.Stat(d).mean):.3f}",
                    )


main()
