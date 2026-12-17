#!/usr/bin/env python3
"""Encodes with avifenc under many option sets and compares our decoder with avifdec.

Usage: python3 -I scripts/verify_avif_libavif.py IMAGE.png...
Build first: cargo build --release --example dump_png --features common,professional,raw
"""

import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

SETS = [
    ["--lossless"],
    ["-q", "50"],
    ["-q", "90", "-s", "9"],
    ["-q", "30", "-s", "4"],
    ["-y", "444", "-q", "60"],
    ["-y", "422", "-q", "60"],
    ["-y", "420", "-q", "60"],
    ["-y", "400", "-q", "60"],
    ["-d", "10", "-q", "60"],
    ["-d", "12", "-q", "60"],
    ["-d", "10", "--lossless"],
    ["--range", "limited", "-q", "60"],
    ["--cicp", "1/13/1", "-q", "60"],
    ["--cicp", "9/16/9", "-q", "60"],
    ["--cicp", "1/1/6", "-q", "60"],
    ["--cicp", "12/1/9", "-y", "444", "-q", "60"],
    ["--grid", "2x2", "-q", "60"],
    ["--tilerowslog2", "1", "--tilecolslog2", "1", "-q", "60"],
    ["-a", "tune=ssim", "-q", "60"],
    ["--autotiling", "-q", "60"],
    ["--sharpyuv", "-q", "60"],
    ["--qalpha", "40", "-q", "60"],
    ["--irot", "1", "-q", "60"],
    ["--imir", "0", "-q", "60"],
    ["--clap", "20,20,2,2", "-q", "60"],
]


def main() -> None:
    results = []
    with tempfile.TemporaryDirectory(dir="tmp") as t:

        def p(n: str) -> str:
            return os.path.join(t, n)

        for src in sys.argv[1:]:
            name = os.path.basename(src)
            Image.open(src).convert("RGBA" if "rgba" in name or "alpha" in name else "RGB").save(p("in.png"))
            for opts in SETS:
                label = " ".join(opts)
                for f in ("o.avif", "ref.png", "ours.png"):
                    if os.path.exists(p(f)):
                        os.remove(p(f))
                subprocess.run(["avifenc", *opts, p("in.png"), p("o.avif")], capture_output=True)
                if not os.path.exists(p("o.avif")):
                    continue
                subprocess.run(["avifdec", p("o.avif"), p("ref.png")], capture_output=True)
                r = subprocess.run(
                    ["target/release/examples/dump_png", p("o.avif"), p("ours.png")], capture_output=True, text=True
                )
                if not os.path.exists(p("ref.png")):
                    results.append((name, label, "REFFAIL"))
                elif not os.path.exists(p("ours.png")):
                    results.append((name, label, "OURS FAILS " + r.stderr.split("message:")[-1].strip()[:70]))
                else:
                    a, b = Image.open(p("ours.png")), Image.open(p("ref.png"))
                    if a.size != b.size:
                        results.append(
                            (
                                name,
                                label,
                                f"SIZE ours {a.size} ref {b.size} (avifdec ignores irot, imir and clap)",
                            )
                        )
                        continue
                    d = ImageChops.difference(a.convert("RGBA"), b.convert("RGBA"))
                    m = max(e[1] for e in d.getextrema())
                    results.append(
                        (name, label, "SAME" if m == 0 else f"CLOSE max {m} mean {max(ImageStat.Stat(d).mean):.3f}")
                    )
    for r in results:
        print("\t".join(r))


main()
