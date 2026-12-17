#!/usr/bin/env python3
"""Cross-checks our WebP decoder and encoders with libwebp's cwebp and dwebp.

Usage: python3 -I scripts/verify_webp_libwebp.py IMAGE.png...
Build first: cargo build --release --example encode_to --example dump_png --features common,professional,raw
"""

import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

CWEBP = [
    [],
    ["-lossless"],
    ["-lossless", "-z", "9"],
    ["-lossless", "-z", "0"],
    ["-near_lossless", "40"],
    ["-q", "30"],
    ["-q", "90"],
    ["-q", "75", "-sns", "0", "-f", "0"],
    ["-q", "75", "-segments", "1"],
    ["-q", "75", "-sharp_yuv"],
    ["-q", "50", "-alpha_q", "50"],
    ["-lossless", "-exact"],
    ["-q", "75", "-partition_limit", "50"],
    ["-q", "75", "-pass", "10", "-m", "6"],
    ["-lossless", "-m", "0"],
    ["-lossless", "-q", "0"],
    ["-q", "75", "-af"],
    ["-q", "75", "-strong"],
    ["-q", "75", "-nostrong"],
]
OURS = ["webp", "webpl", "webpf"]


def diff(a: Image.Image, b: Image.Image) -> str:
    a, b = a.convert("RGBA"), b.convert("RGBA")
    if a.size != b.size:
        return "SIZE"
    d = ImageChops.difference(a, b)
    m = max(e[1] for e in d.getextrema())
    return "SAME" if m == 0 else f"DIFF max {m} mean {max(ImageStat.Stat(d).mean):.3f}"


def main() -> None:
    results = []
    with tempfile.TemporaryDirectory(dir="tmp") as t:

        def p(n: str) -> str:
            return os.path.join(t, n)

        for src in sys.argv[1:]:
            name = os.path.basename(src)
            Image.open(src).convert("RGBA" if "rgba" in name or "alpha" in name else "RGB").save(p("in.png"))
            for opts in CWEBP:
                label = "cwebp " + (" ".join(opts) or "default")
                for f in ("c.webp", "ref.png", "ours.png"):
                    if os.path.exists(p(f)):
                        os.remove(p(f))
                subprocess.run(["cwebp", "-quiet", *opts, p("in.png"), "-o", p("c.webp")], capture_output=True)
                if not os.path.exists(p("c.webp")):
                    continue
                subprocess.run(["dwebp", "-quiet", p("c.webp"), "-o", p("ref.png")], capture_output=True)
                subprocess.run(["target/release/examples/dump_png", p("c.webp"), p("ours.png")], capture_output=True)
                results.append(
                    (
                        name,
                        label,
                        diff(Image.open(p("ours.png")), Image.open(p("ref.png")))
                        if os.path.exists(p("ours.png")) and os.path.exists(p("ref.png"))
                        else "FAILED",
                    )
                )
            for mode in OURS:
                for f in ("o.webp", "ref.png", "ours.png"):
                    if os.path.exists(p(f)):
                        os.remove(p(f))
                subprocess.run(
                    ["target/release/examples/encode_to", p("in.png"), mode, p("o.webp")], capture_output=True
                )
                if not os.path.exists(p("o.webp")):
                    continue
                subprocess.run(["dwebp", "-quiet", p("o.webp"), "-o", p("ref.png")], capture_output=True)
                subprocess.run(["target/release/examples/dump_png", p("o.webp"), p("ours.png")], capture_output=True)
                results.append(
                    (
                        name,
                        "ours " + mode + " -> dwebp",
                        diff(Image.open(p("ours.png")), Image.open(p("ref.png")))
                        if os.path.exists(p("ours.png")) and os.path.exists(p("ref.png"))
                        else "FAILED",
                    )
                )
    for r in results:
        print("\t".join(r))


main()
