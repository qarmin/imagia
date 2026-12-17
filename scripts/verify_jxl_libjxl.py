#!/usr/bin/env python3
"""Encodes with cjxl under many option sets and compares our decoder with djxl.

Usage: python3 -I scripts/verify_jxl_libjxl.py IMAGE.png...
Build first: cargo build --release --example dump_png --features common,professional,raw
Lossless sets must be identical; lossy ones print the largest and mean difference.
"""

import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

SETS = [
    ["-d", "0"],
    ["-d", "0", "-e", "1"],
    ["-d", "0", "-e", "3"],
    ["-d", "0", "-e", "9"],
    ["-d", "0", "-m", "1"],
    ["-d", "0", "-m", "1", "-P", "0"],
    ["-d", "0", "-m", "1", "-P", "5"],
    ["-d", "0", "-m", "1", "-g", "0"],
    ["-d", "0", "-m", "1", "-g", "3"],
    ["-d", "0", "-I", "1"],
    ["-d", "0", "--patches=1"],
    ["-d", "0", "-R", "1"],
    ["-d", "0", "-C", "0"],
    ["-d", "0", "--faster_decoding=4"],
    ["-d", "0", "-p"],
    ["-d", "0", "-e", "5", "--brotli_effort=11"],
    ["-d", "0", "-m", "1", "-X", "0", "-Y", "0"],
    ["-d", "0", "-m", "1", "-E", "3"],
    ["-d", "1"],
    ["-d", "0.5"],
    ["-d", "3"],
    ["-d", "8"],
    ["-q", "50"],
    ["-d", "1", "-e", "3"],
    ["-d", "1", "-e", "7"],
    ["-d", "1", "--epf=3"],
    ["-d", "1", "--gaborish=0"],
    ["-d", "1", "--noise=1"],
    ["-d", "1", "--dots=1"],
    ["-d", "1", "-p"],
    ["-d", "1", "--progressive_ac"],
    ["-d", "1", "--qprogressive_ac=1"],
    ["-d", "1", "--progressive_dc=2"],
    ["-d", "1", "-m", "1"],
    ["-d", "1", "--group_order=1"],
    ["-d", "1", "--resampling=2"],
    ["-d", "1", "--faster_decoding=2"],
    ["-d", "1", "--photon_noise_iso=3200"],
    ["-d", "1", "-x", "color_space=RGB_D65_SRG_Rel_SRG"],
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
                for f in ("o.jxl", "ref.png", "ours.png"):
                    if os.path.exists(p(f)):
                        os.remove(p(f))
                subprocess.run(["cjxl", "--quiet", p("in.png"), p("o.jxl"), *opts], capture_output=True)
                if not os.path.exists(p("o.jxl")):
                    continue
                subprocess.run(["djxl", p("o.jxl"), p("ref.png"), "--quiet"], capture_output=True)
                r = subprocess.run(
                    ["target/release/examples/dump_png", p("o.jxl"), p("ours.png")], capture_output=True, text=True
                )
                if not os.path.exists(p("ref.png")):
                    results.append((name, label, "REFFAIL"))
                elif not os.path.exists(p("ours.png")):
                    results.append((name, label, "OURS FAILS " + r.stderr.split("message:")[-1].strip()[:70]))
                else:
                    a, b = Image.open(p("ours.png")).convert("RGBA"), Image.open(p("ref.png")).convert("RGBA")
                    if a.size != b.size:
                        results.append((name, label, "SIZE"))
                        continue
                    d = ImageChops.difference(a, b)
                    m = max(e[1] for e in d.getextrema())
                    results.append(
                        (name, label, "SAME" if m == 0 else f"CLOSE max {m} mean {max(ImageStat.Stat(d).mean):.3f}")
                    )
    for r in results:
        print("\t".join(r))


main()
