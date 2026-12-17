#!/usr/bin/env python3
"""Compares imagia's pixels with reference decoders (ImageMagick, djxl, oiiotool, heif-convert, avifdec, opj_decompress) for the OK rows of a survey TSV from scripts/survey_tree.py.

Usage: python3 -I scripts/compare_tree.py SURVEY.tsv OUT.tsv [PATH|@LISTFILE...]   (without paths every OK file is checked)
Build first: cargo build --release --example dump_png --features common,professional,raw
Output rows: path, verdict (SAME|CLOSE|DIFF|SIZE|REFFAIL|OURFAIL), details; CLOSE means at most 1/255 of full scale."""

import concurrent.futures as cf
import subprocess
import sys
import tempfile
from pathlib import Path

BIN = Path(__file__).resolve().parent.parent / "target/release/examples/dump_png"
TIMEOUT = 120
HEIF_PREFIX = Path(__file__).resolve().parent.parent / "tmp/tools/prefix"


def run(cmd: list[str]) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(cmd, capture_output=True, timeout=TIMEOUT)


def reference(path: str, ext: str, tmp: str) -> str | None:
    out = f"{tmp}/ref.png"
    if ext == "jxl":
        run(["djxl", path, out])
    elif ext == "exr":
        run(["oiiotool", path, "--attrib", "oiio:UnassociatedAlpha", "1", "-d", "uint16", "-o", out])
    elif ext in ("heic", "heif"):
        # libheif with libde265 built from references/: tmp/tools/prefix (see scripts/build_heif_reference.sh)
        env = ["env", f"LD_LIBRARY_PATH={HEIF_PREFIX}/lib"]
        info = run([*env, f"{HEIF_PREFIX}/bin/heif-info", path]).stdout.decode(errors="replace")
        images = [line for line in info.splitlines() if line.startswith("image:")]
        primary = next((i for i, line in enumerate(images) if "primary" in line), 0)
        run([*env, f"{HEIF_PREFIX}/bin/heif-dec", path, out])
        if len(images) > 1:
            numbered = Path(tmp) / f"ref-{primary + 1}.png"
            return str(numbered) if numbered.exists() else None
    elif ext == "avif":
        run(["avifdec", "--no-strict", path, out])
    elif ext in ("j2k", "jp2", "jpf"):
        run(["opj_decompress", "-upsample", "-i", path, "-o", out])
        if not Path(out).exists():
            hits = sorted(Path(tmp).glob("ref*.png"))
            return str(hits[0]) if hits else None
    else:
        run(["magick", path + "[0]", out])
    if not Path(out).exists() and ext in ("avif", "heic", "heif"):
        # the stock decoders reject some valid files and have no HEVC; ffmpeg's own colour conversion differs slightly
        run(["ffmpeg", "-v", "error", "-y", "-i", path, "-frames:v", "1", out])
        Path(f"{tmp}/rgb_only").touch()
    return out if Path(out).exists() else None


def measure(a: str, b: str, rgb_only: bool = False) -> tuple:
    """Largest and mean difference in 1/255 units over colour and alpha, or the size mismatch."""
    sizes = [run(["magick", "identify", "-format", "%wx%h", f + "[0]"]).stdout.decode() for f in (a, b)]
    if sizes[0] != sizes[1]:
        return None, sizes
    worst = (0.0, 0.0)
    for prep in [["-alpha", "off"]] if rgb_only else [["-alpha", "off"], ["-alpha", "extract"]]:
        r = run(
            [
                "magick",
                a + "[0]",
                b + "[0]",
                *prep,
                "-compose",
                "difference",
                "-composite",
                "-format",
                "%[fx:maxima*255] %[fx:mean*255]",
                "info:",
            ]
        )
        try:
            mx, mean = map(float, r.stdout.decode().split())
        except ValueError:
            continue
        worst = (max(worst[0], mx), max(worst[1], mean))
    return worst, sizes


def check(path: str) -> tuple[str, str, str]:
    ext = path.rsplit(".", 1)[-1].lower()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            ours = f"{tmp}/ours.png"
            if run([str(BIN), path, ours]).returncode:
                return path, "OURFAIL", ""
            ref = reference(path, ext, tmp)
            if ref is None:
                return path, "REFFAIL", ""
            worst, sizes = measure(ours, ref, Path(f"{tmp}/rgb_only").exists())
            if worst is None:
                return path, "SIZE", f"ours {sizes[0]} ref {sizes[1]}"
            mx, mean = worst
            verdict = "SAME" if mx == 0 else "CLOSE" if mx <= 1.0 else "DIFF"
            if Path(f"{tmp}/rgb_only").exists() and verdict != "SAME":
                verdict += "-ffmpeg"
            return path, verdict, f"max {mx:.2f} mean {mean:.3f}"
    except Exception as e:
        return path, "ERROR", repr(e)[:100]


def main() -> None:
    out = sys.argv[2]
    rows = [l.split("\t") for l in Path(sys.argv[1]).read_text().splitlines()]
    only = set()
    for arg in sys.argv[3:]:
        only |= set(Path(arg[1:]).read_text().split("\n")) if arg.startswith("@") else {arg}
    paths = [
        r[0]
        for r in rows
        if len(r) > 1 and r[1] == "OK" and r[2:4] != ["0", "0"] and int(r[2]) * int(r[3]) < 40_000_000
    ]
    if only:
        paths = [p for p in paths if p in only]
    results = []
    with cf.ThreadPoolExecutor(8) as ex, open(out + ".partial", "w") as partial:
        for r in ex.map(check, paths):
            results.append(r)
            partial.write("\t".join(r) + "\n")
            partial.flush()
    Path(out).write_text("\n".join("\t".join(r) for r in sorted(results)) + "\n")
    counts = {}
    for _, v, _ in results:
        counts[v] = counts.get(v, 0) + 1
    print(counts)


main()
