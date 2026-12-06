#!/usr/bin/env python3
"""Encodes with opj_compress using many option sets and compares our decoder with opj_decompress.

Usage: python3 -I scripts/verify_j2k_openjpeg.py IMAGE.png...
Build first: cargo build --release --example dump_png --features all
"""
import os, subprocess, sys, tempfile
from PIL import Image, ImageChops, ImageStat

SETS = [
    [], ["-I"], ["-n", "3"], ["-n", "1"], ["-b", "32,32"], ["-b", "16,64"], ["-p", "RLCP"], ["-p", "RPCL"], ["-p", "PCRL"], ["-p", "CPRL"],
    ["-t", "32,32"], ["-t", "50,40", "-I"], ["-SOP"], ["-EPH"], ["-SOP", "-EPH"], ["-M", "1"], ["-M", "2"], ["-M", "4"], ["-M", "8"],
    ["-M", "16"], ["-M", "32"], ["-M", "63"], ["-r", "20,10,1"], ["-r", "40,20,5", "-I"], ["-c", "[32,32],[32,32],[16,16]"],
    ["-TP", "R"], ["-TP", "L", "-r", "10,1"], ["-mct", "0"], ["-ROI", "c=0,U=5"], ["-C", "comment"], ["-d", "7,5"],
    ["-POC", "T1=0,0,0,3,3,CPRL/T1=0,0,0,6,3,CPRL"], ["-jpip"], ["-cinema2K", "24"],
]


def main():
    results = []
    with tempfile.TemporaryDirectory(dir="tmp") as t:
        p = lambda n: os.path.join(t, n)
        for src in sys.argv[1:]:
            Image.open(src).convert("RGB").save(p("in.ppm"))
            for opts in SETS:
                label = " ".join(opts) or "default"
                for f in ("o.j2k", "ref.png", "ours.png"):
                    if os.path.exists(p(f)):
                        os.remove(p(f))
                c = subprocess.run(["opj_compress", "-i", p("in.ppm"), "-o", p("o.j2k"), *opts], capture_output=True)
                if c.returncode or not os.path.exists(p("o.j2k")):
                    continue
                subprocess.run(["opj_decompress", "-upsample", "-i", p("o.j2k"), "-o", p("ref.png")], capture_output=True)
                o = subprocess.run(["target/release/examples/dump_png", p("o.j2k"), p("ours.png")], capture_output=True, text=True)
                if not os.path.exists(p("ref.png")):
                    results.append((os.path.basename(src), label, "REFFAIL"))
                elif not os.path.exists(p("ours.png")):
                    results.append((os.path.basename(src), label, "OURS FAILS " + (o.stderr.split("message:")[-1].strip()[:60])))
                else:
                    a, b = Image.open(p("ours.png")).convert("RGB"), Image.open(p("ref.png")).convert("RGB")
                    if a.size != b.size:
                        results.append((os.path.basename(src), label, "SIZE"))
                    else:
                        d = ImageChops.difference(a, b)
                        m = max(e[1] for e in d.getextrema())
                        results.append((os.path.basename(src), label, "SAME" if m == 0 else "CLOSE max %d" % m if m <= 1 else "DIFF max %d mean %.2f" % (m, max(ImageStat.Stat(d).mean))))
    for r in results:
        print("\t".join(r))


main()
