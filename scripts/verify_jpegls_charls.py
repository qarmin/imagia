#!/usr/bin/env python3
"""Cross-checks our JPEG-LS coder with CharLS through DCMTK (dcmcjpls/dcmdjpls/dcm2img), in both directions.

Usage: python3 -I scripts/verify_jpegls_charls.py IMAGE.png...
Build first: cargo build --release --example encode_to --example dump_png --features all
ffmpeg is not usable as the reference: it decodes sample-interleaved (ILV 2) streams wrongly.
"""
import os, struct, subprocess, sys, tempfile
from PIL import Image, ImageChops

EX = "target/release/examples/"
TS_RAW = "1.2.840.10008.1.2.1"
TS_LS = "1.2.840.10008.1.2.4.80"


def el(g, e, vr, val):
    return struct.pack("<HH2sH", g, e, vr, len(val)) + val


def ui(s):
    b = s.encode()
    return b + (b"\0" if len(b) % 2 else b"")


def dicom(path, rows, cols, spp, bits, pixel_data, ts, encapsulated):
    meta = el(2, 2, b"UI", ui("1.2.840.10008.5.1.4.1.1.7")) + el(2, 3, b"UI", ui("1.2.3.4"))
    meta += el(2, 0x10, b"UI", ui(ts)) + el(2, 0x12, b"UI", ui("1.2.3"))
    out = b"\0" * 128 + b"DICM" + el(2, 0, b"UL", struct.pack("<I", len(meta))) + meta
    us = lambda g, e, v: el(g, e, b"US", struct.pack("<H", v))
    body = el(8, 0x16, b"UI", ui("1.2.840.10008.5.1.4.1.1.7")) + el(8, 0x18, b"UI", ui("1.2.3.4"))
    body += us(0x28, 2, spp) + el(0x28, 4, b"CS", b"RGB " if spp == 3 else b"MONOCHROME2 ")
    if spp == 3:
        body += us(0x28, 6, 0)
    body += us(0x28, 0x10, rows) + us(0x28, 0x11, cols) + us(0x28, 0x100, bits) + us(0x28, 0x101, bits)
    body += us(0x28, 0x102, bits - 1) + us(0x28, 0x103, 0)
    if encapsulated:
        if len(pixel_data) % 2:
            pixel_data += b"\0"
        px = b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff\xfe\xff\x00\xe0\0\0\0\0"
        px += b"\xfe\xff\x00\xe0" + struct.pack("<I", len(pixel_data)) + pixel_data + b"\xfe\xff\xdd\xe0\0\0\0\0"
    else:
        px = b"\xe0\x7f\x10\x00OW\x00\x00" + struct.pack("<I", len(pixel_data)) + pixel_data
    open(path, "wb").write(out + body + px)


def fragment(path):
    d = open(path, "rb").read()
    i = d.find(b"\xe0\x7f\x10\x00OB\x00\x00\xff\xff\xff\xff")
    i += 12 + 8 + struct.unpack("<I", d[i + 16 : i + 20])[0]
    length = struct.unpack("<I", d[i + 4 : i + 8])[0]
    return d[i + 8 : i + 8 + length]


def run(*cmd):
    r = subprocess.run(cmd, capture_output=True, text=True)
    return r.returncode == 0


def png_of(path, out):
    run("dcm2img", "+on", path, out)
    return Image.open(out)


def same(a, b):
    a, b = a.convert("RGB"), b.convert("RGB")
    return a.size == b.size and ImageChops.difference(a, b).getbbox() is None


def main():
    results = []
    with tempfile.TemporaryDirectory(dir="tmp") as t:
        p = lambda n: os.path.join(t, n)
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
                dicom(p("o.dcm"), rows, cols, spp, 8, open(p("o.jls"), "rb").read(), TS_LS, True)
                ok = run("dcmdjpls", p("o.dcm"), p("o-dec.dcm"))
                subprocess.run([EX + "dump_png", p("o.jls"), p("ours.png")], capture_output=True)
                verdict = ok and same(png_of(p("o-dec.dcm"), p("charls.png")), Image.open(p("ours.png")))
                results.append((name, "ours->CharLS " + mode, verdict))
            raw = ref.tobytes()
            dicom(p("raw.dcm"), rows, cols, spp, 8, raw if len(raw) % 2 == 0 else raw + b"\0", TS_RAW, False)
            for label, flags in (("lossless", ["+el"]), ("near2", ["+en"]), ("sample", ["+el", "+is"]), ("none", ["+el", "+in"])):
                if spp == 1 and label in ("sample", "none"):
                    continue
                if not run("dcmcjpls", *flags, p("raw.dcm"), p("c.dcm")):
                    results.append((name, "CharLS->ours " + label, "encode failed"))
                    continue
                open(p("c.jls"), "wb").write(fragment(p("c.dcm")))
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
