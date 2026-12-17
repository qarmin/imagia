#!/usr/bin/env python3
"""Stress corpus for the own JPEG XL and JPEG 2000 decoders: many encoder option combinations of cjxl and opj_compress on small and odd-sized pictures.

Usage: python3 -I scripts/make_stress_corpus.py [jxl|j2k] ...   (output: tmp/stress_corpus/{jxl,j2k}; the differential tests read it through IMAGIA_DIFF_DIR)
"""

import shutil
import subprocess
import sys
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "tmp" / "stress_corpus"
SRC = OUT / "src"
PHOTO = ROOT / "tmp" / "bench_corpus" / "png" / "src00-2048x1536-explicit-rgb8.png"
JPEG_DIR = ROOT / "tmp" / "bench_corpus" / "jpeg"


def run(cmd: list, **kw: object) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def magick(*args: str | float | Path) -> None:
    r = run(["magick", *map(str, args)])
    if r.returncode:
        sys.exit(f"magick {args}: {r.stderr[:300]}")


def make_sources() -> None:
    SRC.mkdir(parents=True, exist_ok=True)
    if (SRC / ".done2").exists():
        return
    for name, size in [
        ("600x400", "600x400"),
        ("1x1", "1x1"),
        ("7x5", "7x5"),
        ("33x33", "33x33"),
        ("257x129", "257x129"),
        ("2100x40", "2100x40"),
        ("40x2100", "40x2100"),
        ("1100x1100", "1100x1100"),
        ("2100x2100", "2100x2100"),
    ]:
        magick(PHOTO, "-resize", f"{size}!", SRC / f"rgb{name}.png")
    base = SRC / "rgb600x400.png"
    magick(base, "-colorspace", "Gray", SRC / "gray600x400.png")
    magick(
        base,
        "(",
        "-size",
        "600x400",
        "gradient:white-black",
        ")",
        "-alpha",
        "off",
        "-compose",
        "CopyOpacity",
        "-composite",
        SRC / "rgba600x400.png",
    )
    magick(
        base,
        "-colorspace",
        "Gray",
        "(",
        "-size",
        "600x400",
        "gradient:white-black",
        ")",
        "-alpha",
        "off",
        "-compose",
        "CopyOpacity",
        "-composite",
        SRC / "graya600x400.png",
    )
    magick(base, "-depth", "16", SRC / "rgb16-600x400.png")
    magick(base, "-colorspace", "Gray", "-depth", "16", SRC / "gray16-600x400.png")
    magick(base, "-depth", "16", SRC / "rgb16-600x400.ppm")
    magick(
        base, "-colorspace", "Gray", "-depth", "12", "-define", "quantum:format=unsigned", SRC / "gray12-600x400.pgm"
    )
    magick(base, "-depth", "32", "-define", "quantum:format=floating-point", SRC / "float600x400.pfm")
    magick(base, "-colorspace", "Gray", "-depth", "16", SRC / "gray16-600x400.pgm")
    for gamma in (45455, 50000, 100000, 35714):
        plain = SRC / f"plain-gamma{gamma}.png"
        magick(base, "-strip", "-depth", "8", plain)
        data = plain.read_bytes()
        chunk = gamma.to_bytes(4, "big")
        crc = zlib.crc32(b"gAMA" + chunk).to_bytes(4, "big")
        end = 8 + 8 + 13 + 4
        plain.write_bytes(data[:end] + (4).to_bytes(4, "big") + b"gAMA" + chunk + crc + data[end:])
    magick(
        "-size",
        "600x400",
        "xc:white",
        "-font",
        "DejaVu-Sans",
        "-pointsize",
        "22",
        "-fill",
        "black",
        *[
            a
            for y in range(1, 12)
            for a in ("-annotate", f"+10+{y * 32}", "Hello patches world, the quick brown fox jumps over the lazy dog")
        ],
        SRC / "text600x400.png",
    )
    magick(
        "-size",
        "300x200",
        "xc:red",
        "-size",
        "300x200",
        "xc:green",
        "-size",
        "300x200",
        "xc:blue",
        "-size",
        "300x200",
        "xc:yellow",
        "(",
        "-clone",
        "0-3",
        "-delete",
        "0-3",
        ")",
        SRC / "unused.png",
    ) if False else None
    frames = []
    for i in range(5):
        f = SRC / f"frame{i}.png"
        magick(base, "-crop", f"200x150+{i * 30}+{i * 20}", "+repage", "-resize", "200x150!", f)
        frames.append(f)
    for disp in ("None", "Background", "Previous"):
        magick("-delay", "7", "-dispose", disp, *frames, "-loop", "0", SRC / f"anim-{disp.lower()}.gif")
    magick("-delay", "7", *frames, "-loop", "2", SRC / "anim-rgba.apng") if False else None
    run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-y",
            "-framerate",
            "10",
            "-i",
            str(SRC / "frame%d.png").replace("frame%d", "frame%d"),
            "-start_number",
            "0",
            "-plays",
            "0",
            "-f",
            "apng",
            str(SRC / "anim.apng"),
        ]
    )
    (SRC / ".done2").touch()


def jxl_cases() -> list:
    c = []
    rgb = "rgb600x400.png"

    def add(name: str, src: str, *args: str | float | Path) -> None:
        c.append((name, src, list(args)))

    for d in (0.3, 0.5, 1, 2, 4, 8, 15, 25):
        for e in (3, 5, 7, 9):
            add(f"d{d}-e{e}", rgb, "-d", d, "-e", e)
    for e in range(1, 11):
        add(f"lossless-e{e}", rgb, "-d", 0, "-e", e)
        add(f"modular-lossy-e{e}", rgb, "-m", 1, "-d", 1, "-e", e)
        add(f"vardct-d1-e{e}", rgb, "-d", 1, "-e", e)
    for i, a in enumerate(
        (
            ["-p"],
            ["--progressive_ac"],
            ["--qprogressive_ac"],
            ["--progressive_dc=1"],
            ["--progressive_dc=2"],
            ["-p", "-d", "0.5"],
            ["--progressive_dc=1", "-m", 1, "-d", 2],
            ["-m", 1, "-d", 0, "-p"],
            ["-m", 1, "-d", 0, "--responsive=1"],
        )
    ):
        add(f"progressive-{i}", rgb, *a)
    for a in (
        "--patches=1",
        "--patches=1 --dots=1",
        "--patches=1 -m 1 -d 0",
        "--patches=1 -d 4 -e 9",
        "--patches=1 --dots=1 -d 1 -e 7",
        "--patches=1 -m 1 -d 2 -e 7",
    ):
        add(
            "patches-" + a.replace(" ", "_").replace("--", ""), "text600x400.png", *a.split(), "-e", 7
        ) if "-e" not in a else add("patches-" + a.replace(" ", "_").replace("--", ""), "text600x400.png", *a.split())
    for iso in (50, 100, 800, 3200, 12800):
        add(f"photon-noise-{iso}", rgb, "-d", 1, "--photon_noise_iso", iso)
    add("noise-on", rgb, "-d", 2, "--noise=1")
    add("noise-off", rgb, "-d", 2, "--noise=0")
    for r in (2, 4, 8):
        add(f"resampling{r}-d2", rgb, "-d", 2, f"--resampling={r}")
        add(f"resampling{r}-modular", rgb, "-m", 1, "-d", 2, f"--resampling={r}")
        add(
            f"resampling{r}-already-downsampled",
            "rgb257x129.png",
            "-d",
            1,
            f"--resampling={r}",
            "--already_downsampled",
        )
        add(f"resampling{r}-alpha-ec", "rgba600x400.png", "-d", 2, f"--resampling={r}", f"--ec_resampling={r}")
    for m in (0, 1):
        add(f"upsampling-mode{m}", rgb, "-d", 3, "--resampling=4", f"--upsampling_mode={m}")
    for epf in (0, 1, 2, 3):
        add(f"epf{epf}", rgb, "-d", 3, f"--epf={epf}")
    for g in (0, 1):
        add(f"gaborish{g}", rgb, "-d", 3, f"--gaborish={g}")
    add("group-order-center", rgb, "-d", 1, "--group_order=1", "--center_x=100", "--center_y=300")
    add("group-order-center-lossless", rgb, "-d", 0, "--group_order=1", "--center_x=500", "--center_y=50")
    for f in (1, 2, 3, 4):
        add(f"faster-decoding{f}", rgb, "-d", 1, f"--faster_decoding={f}")
        add(f"faster-decoding{f}-lossless", rgb, "-d", 0, f"--faster_decoding={f}")
    sdr = (
        "RGB_D65_SRG_Rel_SRG",
        "RGB_D65_SRG_Rel_Lin",
        "RGB_D65_SRG_Per_SRG",
        "RGB_D65_SRG_Rel_709",
        "RGB_D65_202_Rel_SRG",
        "RGB_D65_202_Rel_709",
        "RGB_D65_202_Rel_Lin",
        "RGB_D65_DCI_Rel_SRG",
        "RGB_D65_DCI_Rel_709",
        "RGB_D65_DCI_Rel_Lin",
    )
    hdr = (
        "RGB_D65_202_Rel_PeQ",
        "RGB_D65_202_Rel_HLG",
        "RGB_D65_SRG_Rel_PeQ",
        "RGB_D65_DCI_Rel_PeQ",
        "RGB_D65_DCI_Rel_HLG",
        "RGB_D65_SRG_Rel_HLG",
    )
    for cs in sdr + hdr:
        targets = (1000, 4000, 255) if cs in hdr else (255,)
        for it in targets:
            add(
                f"hint-{cs}-it{it}-d1",
                "rgb16-600x400.ppm",
                "-d",
                1,
                "-x",
                f"color_space={cs}",
                f"--intensity_target={it}",
            )
            add(
                f"hint-{cs}-it{it}-modular-lossy",
                "rgb16-600x400.ppm",
                "-m",
                1,
                "-d",
                2,
                "-x",
                f"color_space={cs}",
                f"--intensity_target={it}",
            )
        add(f"hint-{cs}-lossless", "rgb16-600x400.ppm", "-d", 0, "-x", f"color_space={cs}")
    for cs in ("Gra_D65_Rel_SRG", "Gra_D65_Rel_Lin", "Gra_D65_Rel_709", "Gra_D65_Rel_PeQ", "Gra_D65_Rel_HLG"):
        for it in (255, 1000):
            add(
                f"hint-{cs}-it{it}-d1",
                "gray16-600x400.pgm",
                "-d",
                1,
                "-x",
                f"color_space={cs}",
                f"--intensity_target={it}",
            )
        add(f"hint-{cs}-lossless", "gray16-600x400.pgm", "-d", 0, "-x", f"color_space={cs}")
    for gamma in (45455, 50000, 100000, 35714):
        add(f"gamma{gamma}-d1", f"plain-gamma{gamma}.png", "-d", 1)
        add(f"gamma{gamma}-modular-lossy", f"plain-gamma{gamma}.png", "-m", 1, "-d", 2)
        add(f"gamma{gamma}-lossless", f"plain-gamma{gamma}.png", "-d", 0)
    add("intensity-target", rgb, "-d", 1, "--intensity_target=4000")
    add("premultiply", "rgba600x400.png", "-d", 1, "--premultiply=1")
    add("premultiply-lossless", "rgba600x400.png", "-d", 0, "--premultiply=1")
    add("keep-invisible", "rgba600x400.png", "-d", 1, "--keep_invisible=1")
    for a in (0, 0.5, 2, 6):
        add(f"alpha-distance{a}", "rgba600x400.png", "-d", 1, "-a", a)
    for src in ("gray600x400.png", "rgba600x400.png", "graya600x400.png", "rgb16-600x400.png", "gray16-600x400.png"):
        s = src.split("600x400")[0].replace("-", "")
        for tag, a in (
            ("lossless", ["-d", 0]),
            ("d1", ["-d", 1]),
            ("d3-e8", ["-d", 3, "-e", 8]),
            ("modular-lossy", ["-m", 1, "-d", 2]),
            ("lossless-e1", ["-d", 0, "-e", 1]),
            ("lossless-e9", ["-d", 0, "-e", 9]),
        ):
            add(f"{s}-{tag}", src, *a)
    for bd in (8, 10, 12, 14):
        add(f"bitdepth{bd}-lossless", "rgb16-600x400.png", "-d", 0, f"--override_bitdepth={bd}")
        add(f"bitdepth{bd}-lossy", "rgb16-600x400.png", "-d", 1, f"--override_bitdepth={bd}")
    add("pgm12-lossless", "gray12-600x400.pgm", "-d", 0)
    add("pgm12-lossy", "gray12-600x400.pgm", "-d", 1)
    add("float-lossless", "float600x400.pfm", "-d", 0)
    add("float-lossy", "float600x400.pfm", "-d", 1)
    for size in ("1x1", "7x5", "33x33", "257x129", "2100x40", "40x2100", "1100x1100"):
        for tag, a in (
            ("lossless", ["-d", 0, "-e", 3]),
            ("vardct", ["-d", 1, "-e", 7]),
            ("modular-lossy", ["-m", 1, "-d", 1, "-e", 5]),
            ("progressive", ["-p", "-d", 2]),
            ("lossless-e9", ["-d", 0, "-e", 9]),
            ("resampling2", ["-d", 2, "--resampling=2"]),
        ):
            add(f"size{size}-{tag}", f"rgb{size}.png", *a)
    add("size2100x2100-lossless", "rgb2100x2100.png", "-d", 0, "-e", 1)
    add("size2100x2100-vardct", "rgb2100x2100.png", "-d", 2, "-e", 3)
    add("size2100x2100-modular-lossy", "rgb2100x2100.png", "-m", 1, "-d", 3, "-e", 3)
    add("container", rgb, "-d", 1, "--container=1")
    add("no-container", rgb, "-d", 1, "--container=0")
    add("codestream-level10", rgb, "-d", 1, "--codestream_level=10")
    for gif in ("none", "background", "previous"):
        add(f"anim-gif-{gif}-lossless", f"anim-{gif}.gif", "-d", 0)
        add(f"anim-gif-{gif}-lossy", f"anim-{gif}.gif", "-d", 1)
    add("anim-apng-lossless", "anim.apng", "-d", 0)
    add("anim-apng-lossy", "anim.apng", "-d", 2)
    add("anim-frame-indexing", "anim-none.gif", "-d", 0, "--frame_indexing=10110")
    for jpg in sorted(JPEG_DIR.glob("*.jpg")):
        n = jpg.stem.split("2048x1536-")[-1]
        add(f"jpeg-recompress-{n}", jpg, "-j", 1, "-e", 3)
    for jpg in [
        JPEG_DIR / "src00-2048x1536-420-q90.jpg",
        JPEG_DIR / "src00-2048x1536-gray-q90.jpg",
        JPEG_DIR / "src00-2048x1536-444-q90.jpg",
    ]:
        n = jpg.stem.split("2048x1536-")[-1]
        add(f"jpeg-recompress-e9-{n}", jpg, "-j", 1, "-e", 9)
        add(f"jpeg-pixels-{n}", jpg, "-j", 0, "-d", 1, "-e", 5)
        add(f"jpeg-recompress-nocfl-{n}", jpg, "-j", 1, "-e", 5, "--jpeg_reconstruction_cfl=0")
    return c


def run_jxl_case(case: tuple) -> tuple[str, str | None]:
    name, src, args = case
    out = OUT / "jxl" / f"{name}.jxl"
    path = Path(src) if Path(src).is_absolute() else SRC / src
    r = run(["cjxl", str(path), str(out), "--quiet", "--num_threads=1", *map(str, args)])
    if r.returncode or not out.exists():
        out.unlink(missing_ok=True)
        return name, (r.stderr.strip().splitlines() or ["failed"])[-1][:120]
    return name, None


def j2k_cases() -> list:
    c = []

    def add(name: str, src: str, *args: str | float | Path, ext: str = "j2k") -> None:
        c.append((name, src, [str(a) for a in args], ext))

    rgb, gray, rgb16 = "rgb600x400.png", "gray600x400.png", "rgb16-600x400.ppm"
    for n in range(1, 9):
        add(f"res{n}-lossless", rgb, "-n", n)
        add(f"res{n}-lossy", rgb, "-n", n, "-I", "-r", 20)
        add(f"res{n}-gray-lossy", gray, "-n", n, "-I", "-q", 38)
    for b in ("4,4", "8,8", "16,16", "32,32", "64,64", "32,128", "128,32", "4,1024", "1024,4", "64,16", "16,64"):
        add(f"cblk{b.replace(',', 'x')}-lossless", rgb, "-b", b)
        add(f"cblk{b.replace(',', 'x')}-lossy", rgb, "-b", b, "-I", "-r", 15)
    for p in (
        "[32,32]",
        "[64,64],[128,128]",
        "[16,16],[32,32],[64,64]",
        "[128,32],[32,128]",
        "[256,256]",
        "[2,2]" if False else "[16,32]",
    ):
        add(f"precinct-{p.replace('[', '').replace(']', '').replace(',', 'x')}", rgb, "-c", p, "-b", "16,16")
    for t in ("64,64", "100,100", "128,32", "1000,1000", "599,399", "300,200", "37,53"):
        add(f"tiles{t.replace(',', 'x')}-lossless", rgb, "-t", t)
        add(f"tiles{t.replace(',', 'x')}-lossy", rgb, "-t", t, "-I", "-r", 12)
    for p in ("LRCP", "RLCP", "RPCL", "PCRL", "CPRL"):
        add(f"prog{p}-layers", rgb, "-p", p, "-r", "40,20,10,1", "-n", 5)
        add(
            f"prog{p}-tiles-precincts",
            rgb,
            "-p",
            p,
            "-t",
            "200,150",
            "-c",
            "[64,64],[64,64],[32,32]",
            "-n",
            4,
            "-b",
            "16,16",
        )
        add(f"prog{p}-gray-lossless", gray, "-p", p, "-n", 6)
        add(f"prog{p}-tile-parts-R", rgb, "-p", p, "-t", "200,200", "-TP", "R", "-n", 4)
    for tp in ("R", "L", "C"):
        add(f"tileparts{tp}", rgb, "-t", "150,150", "-TP", tp, "-r", "30,10,1", "-n", 4)
    for r in ("1", "2", "4", "8", "16", "50,25,10", "100,50,20,10,5,1", "8,4,2,1"):
        add(f"rate-{r.replace(',', '_')}", rgb, "-r", r, "-I")
        add(f"rate-lossless-last-{r.replace(',', '_')}", rgb, "-r", r + ",1" if "," in r else r)
    for q in ("30", "35,40", "28,32,36,40", "45"):
        add(f"psnr-{q.replace(',', '_')}", rgb, "-q", q)
    for m in (1, 2, 4, 8, 16, 32, 3, 5, 6, 9, 17, 33, 21, 63, 36, 12, 48):
        add(f"mode{m}-lossless", rgb, "-M", m)
        add(f"mode{m}-lossy", rgb, "-M", m, "-I", "-r", 20)
        add(f"mode{m}-gray16", "gray16-600x400.png", "-M", m)
    for a in (
        ["-SOP"],
        ["-EPH"],
        ["-SOP", "-EPH"],
        ["-SOP", "-EPH", "-t", "128,128", "-p", "RPCL", "-r", "20,5,1"],
        ["-PLT"],
        ["-TLM", "-t", "200,200", "-TP", "R"],
        ["-PLT", "-TLM", "-t", "200,200", "-TP", "R", "-SOP"],
    ):
        add("markers-" + "_".join(x.strip("-").replace(",", "x") for x in a), rgb, *a)
    layers = ("-n", 5, "-r", "30,15,8,4,1")
    for i, poc in enumerate(
        (
            "T0=0,0,2,3,3,RLCP/T0=0,0,5,5,3,LRCP",
            "T0=0,0,5,3,3,RPCL/T0=3,0,5,5,3,CPRL",
            "T0=0,0,5,5,1,LRCP/T0=0,1,5,5,3,RLCP",
            "T0=0,0,1,5,3,PCRL/T0=0,0,3,3,3,RLCP/T0=0,0,5,5,3,CPRL",
        )
    ):
        add(f"poc-{i}", rgb, "-POC", poc, *layers)
        add(f"poc-{i}-lossy", rgb, "-POC", poc, "-I", "-n", 5, "-r", "40,20,10,5,2")
    tiled = ("-t", "300,200", *layers)
    add("poc-tiles", rgb, "-POC", "T0=0,0,3,5,3,RPCL/T0=0,0,5,5,3,LRCP/T3=0,0,2,5,3,PCRL/T3=0,0,5,5,3,CPRL", *tiled)
    add("poc-tiles-parts", rgb, "-POC", "T1=0,0,3,5,3,RLCP/T1=0,0,5,5,3,LRCP", *tiled, "-TP", "R")
    for roi in ("c=0,U=5", "c=1,U=11", "c=2,U=20"):
        add("roi-" + roi.replace(",", "_").replace("=", ""), rgb, "-ROI", roi, "-mct", 0)
        add("roi-lossy-" + roi.replace(",", "_").replace("=", ""), rgb, "-ROI", roi, "-I", "-r", 10)
    for mct in (0, 1):
        add(f"mct{mct}-lossless", rgb, "-mct", mct)
        add(f"mct{mct}-lossy", rgb, "-mct", mct, "-I", "-r", 10)
    for off in ("3,7", "1,1", "100,50", "17,0"):
        add(f"offset{off.replace(',', '_')}", rgb, "-d", off)
        add(
            f"offset{off.replace(',', '_')}-tiles",
            rgb,
            "-d",
            off,
            "-t",
            "128,128",
            "-T",
            "0,0" if off == "17,0" else off,
        )
    add("tile-offset", rgb, "-d", "50,60", "-T", "30,40", "-t", "200,200")
    add("subsampling-2x2", rgb, "-s", "2,2")
    add("subsampling-2x1", rgb, "-s", "2,1")
    add("subsampling-1x3", rgb, "-s", "1,3")
    for g in (1, 2, 3, 4, 5):
        add(f"guard{g}", rgb, "-GuardBits", g, "-I", "-r", 8)
    for tbd in (4, 6, 8):
        add(f"target-bitdepth{tbd}", rgb16, "-TargetBitDepth", tbd)
    add("rgb16-lossless", rgb16)
    add("rgb16-lossy", rgb16, "-I", "-r", 12)
    add("gray12-lossless", "gray12-600x400.pgm")
    add("gray12-lossy", "gray12-600x400.pgm", "-I", "-r", 10)
    add("gray16-lossless", "gray16-600x400.png")
    add("gray-lossy", gray, "-I", "-r", 12)
    add("rgba-lossless", "rgba600x400.png")
    add("rgba-lossy", "rgba600x400.png", "-I", "-r", 10)
    add("graya-lossless", "graya600x400.png")
    for size in ("1x1", "7x5", "33x33", "257x129", "2100x40", "40x2100", "1100x1100"):
        add(f"size{size}-lossless", f"rgb{size}.png")
        add(f"size{size}-lossy", f"rgb{size}.png", "-I", "-r", 8)
        add(f"size{size}-tiles-layers", f"rgb{size}.png", "-t", "32,32", "-r", "20,5,1", "-p", "RPCL")
        add(f"size{size}-res1", f"rgb{size}.png", "-n", 1)
    add("size2100x2100-lossless", "rgb2100x2100.png")
    add("size2100x2100-tiles", "rgb2100x2100.png", "-t", "1024,1024", "-I", "-r", 20)
    for fmt in ("JP2", "J2C"):
        add(f"container-{fmt.lower()}", rgb, "-OutFor", fmt, ext="jp2" if fmt == "JP2" else "j2c")
    add("comment", rgb, "-C", "stress comment")
    add("jp2-lossy", rgb, "-I", "-r", 20, ext="jp2")
    add("jp2-gray", gray, ext="jp2")
    add("jp2-rgba", "rgba600x400.png", ext="jp2")
    add("jp2-gray16", "gray16-600x400.png", ext="jp2")
    add(
        "combo-everything",
        rgb,
        "-t",
        "128,96",
        "-c",
        "[64,64],[32,32]",
        "-b",
        "32,16",
        "-p",
        "PCRL",
        "-r",
        "40,10,1",
        "-SOP",
        "-EPH",
        "-M",
        5,
        "-n",
        4,
        "-TP",
        "R",
        "-PLT",
    )
    add(
        "combo-lossy-everything",
        rgb,
        "-I",
        "-t",
        "200,150",
        "-c",
        "[64,64],[32,32],[32,32]",
        "-b",
        "16,32",
        "-p",
        "RLCP",
        "-r",
        "40,10,3",
        "-SOP",
        "-EPH",
        "-M",
        2,
        "-n",
        4,
        "-TP",
        "L",
    )
    add("combo-roi-tiles", rgb, "-ROI", "c=0,U=6", "-t", "200,200", "-n", 4, "-p", "RPCL")
    return c


def run_j2k_case(case: tuple) -> tuple[str, str | None]:
    name, src, args, ext = case
    out = OUT / "j2k" / f"{name}.{ext}"
    path = SRC / src
    r = run(["opj_compress", "-i", str(path), "-o", str(out), *args])
    if r.returncode or not out.exists() or out.stat().st_size == 0:
        out.unlink(missing_ok=True)
        return name, ((r.stdout + r.stderr).strip().splitlines() or ["failed"])[-1][:120]
    return name, None


def ffmpeg_j2k_cases() -> list:
    out = []
    for name, args in [
        ("ffmpeg-pred0", ["-pred", "0"]),
        ("ffmpeg-pred1", ["-pred", "1"]),
        ("ffmpeg-gray-tiles", ["-tile_width", "128", "-tile_height", "128"]),
        ("ffmpeg-layers", ["-layer_rates", "100,50,1"]),
        ("ffmpeg-prog-rpcl", ["-prog", "rpcl"]),
        ("ffmpeg-nopreds-sops", ["-sop", "1", "-eph", "1"]),
    ]:
        for srcname in ("rgb600x400.png", "gray600x400.png"):
            f = OUT / "j2k" / f"{name}-{srcname.split('600')[0]}.jp2"
            r = run(["ffmpeg", "-v", "error", "-y", "-i", str(SRC / srcname), "-c", "jpeg2000", *args, str(f)])
            if r.returncode:
                f.unlink(missing_ok=True)
                out.append((f.stem, (r.stderr.strip().splitlines() or ["failed"])[-1][:120]))
    return out


def jp2_box(kind: bytes, payload: bytes) -> bytes:
    return (8 + len(payload)).to_bytes(4, "big") + kind + payload


def jp2_file(
    codestream: bytes, width: int, height: int, components: int, bpc: int, enumcs: int, *extra_boxes: bytes
) -> bytes:
    header = jp2_box(
        b"ihdr",
        height.to_bytes(4, "big") + width.to_bytes(4, "big") + components.to_bytes(2, "big") + bytes([bpc, 7, 0, 0]),
    )
    header += jp2_box(b"colr", bytes([1, 0, 0]) + enumcs.to_bytes(4, "big")) + b"".join(extra_boxes)
    return (
        jp2_box(b"jP  ", bytes([0x0D, 0x0A, 0x87, 0x0A]))
        + jp2_box(b"ftyp", b"jp2 " + bytes(4) + b"jp2 ")
        + jp2_box(b"jp2h", header)
        + jp2_box(b"jp2c", codestream)
    )


def raw_codestream(png: Path | str, *args: str | float | Path, cache: Path | None = None) -> bytes:
    """Lossless codestream of `png` made by opj_compress (JP2 wrappers are written by hand around it)."""
    if cache is None:
        cache = []
    out = SRC / (Path(png).stem + ".cs.j2k")
    r = run(["opj_compress", "-i", str(png), "-o", str(out), *map(str, args)])
    if r.returncode:
        sys.exit(f"opj_compress {png}: {r.stderr[:200]}")
    return out.read_bytes()


def palette_boxes(colors: list, depth: int, columns: int) -> tuple[bytes, bytes]:
    """pclr and cmap for `columns` columns of 8-bit (or `depth`-bit) entries; entries are 3 or 4 byte rows."""
    pclr = (
        len(colors).to_bytes(2, "big")
        + bytes([columns])
        + bytes([depth - 1] * columns)
        + b"".join(bytes(row[:columns]) for row in colors)
    )
    cmap = b"".join((0).to_bytes(2, "big") + bytes([1, c]) for c in range(columns))
    return jp2_box(b"pclr", pclr), jp2_box(b"cmap", cmap)


def jp2_special_cases() -> None:
    from PIL import Image

    out = OUT / "j2k"
    base = Image.open(SRC / "rgb600x400.png").convert("RGB")
    for name, colors in (("256", 256), ("16", 16), ("2", 2)):
        indexed = base.quantize(colors=colors)
        palette = indexed.getpalette()[: colors * 3]
        rows = [palette[i : i + 3] for i in range(0, len(palette), 3)]
        pgm = SRC / f"indices{name}.pgm"
        pgm.write_bytes(b"P5\n600 400\n255\n" + indexed.tobytes())
        cs = raw_codestream(pgm)
        pclr, cmap = palette_boxes(rows, 8, 3)
        (out / f"palette-rgb-{name}.jp2").write_bytes(jp2_file(cs, 600, 400, 1, 7, 16, pclr, cmap))
        pclr, cmap = palette_boxes([[r[0]] for r in rows], 8, 1)
        (out / f"palette-gray-{name}.jp2").write_bytes(jp2_file(cs, 600, 400, 1, 7, 17, pclr, cmap))
        rgba_rows = [[*r, 255 - i * 7 % 256] for i, r in enumerate(rows)]
        pclr, cmap = palette_boxes(rgba_rows, 8, 4)
        (out / f"palette-rgba-{name}.jp2").write_bytes(jp2_file(cs, 600, 400, 1, 7, 16, pclr, cmap))
    deep_rows = [[(i * 257) % 65536, (i * 509) % 65536, (i * 31) % 65536] for i in range(256)]
    cs = raw_codestream(SRC / "indices256.pgm")
    pclr = (
        (256).to_bytes(2, "big")
        + bytes([3, 15, 15, 15])
        + b"".join(b"".join(v.to_bytes(2, "big") for v in row) for row in deep_rows)
    )
    cmap = b"".join((0).to_bytes(2, "big") + bytes([1, c]) for c in range(3))
    (out / "palette-rgb-16bit.jp2").write_bytes(
        jp2_file(cs, 600, 400, 1, 7, 16, jp2_box(b"pclr", pclr), jp2_box(b"cmap", cmap))
    )
    rgba = raw_codestream(SRC / "rgba600x400.png")
    for name, order in (
        ("rgba", [(0, 0, 1), (1, 0, 2), (2, 0, 3), (3, 1, 0)]),
        ("bgra", [(0, 0, 3), (1, 0, 2), (2, 0, 1), (3, 1, 0)]),
        ("argb", [(0, 1, 0), (1, 0, 1), (2, 0, 2), (3, 0, 3)]),
        ("abgr", [(0, 1, 0), (1, 0, 3), (2, 0, 2), (3, 0, 1)]),
        ("premultiplied", [(0, 0, 1), (1, 0, 2), (2, 0, 3), (3, 2, 0)]),
        ("unspecified", [(0, 0, 1), (1, 0, 2), (2, 0, 3), (3, 65535, 65535)]),
    ):
        cdef = len(order).to_bytes(2, "big") + b"".join(
            c.to_bytes(2, "big") + t.to_bytes(2, "big") + a.to_bytes(2, "big") for c, t, a in order
        )
        (out / f"cdef-{name}.jp2").write_bytes(jp2_file(rgba, 600, 400, 4, 7, 16, jp2_box(b"cdef", cdef)))
    graya = raw_codestream(SRC / "graya600x400.png")
    cdef = (
        (2).to_bytes(2, "big")
        + (0).to_bytes(2, "big")
        + (1).to_bytes(2, "big")
        + (0).to_bytes(2, "big")
        + (1).to_bytes(2, "big")
        + (0).to_bytes(2, "big")
        + (1).to_bytes(2, "big")
    )
    (out / "cdef-alpha-first.jp2").write_bytes(jp2_file(graya, 600, 400, 2, 7, 17, jp2_box(b"cdef", cdef)))


def main() -> None:
    which = sys.argv[1:] or ["jxl", "j2k"]
    make_sources()
    failed = []
    for kind in which:
        d = OUT / kind
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
        cases, worker = (jxl_cases(), run_jxl_case) if kind == "jxl" else (j2k_cases(), run_j2k_case)
        with ThreadPoolExecutor(8) as pool:
            failed += [(kind, *r) for r in pool.map(worker, cases) if r[1]]
        if kind == "j2k":
            failed += [("j2k", *r) for r in ffmpeg_j2k_cases()]
            jp2_special_cases()
        print(
            f"{kind}: {len(list(d.iterdir()))} files, {sum(1 for f in failed if f[0] == kind)} cases the encoder refused"
        )
    for kind, name, why in failed:
        print(f"  refused {kind} {name}: {why}")


if __name__ == "__main__":
    main()
