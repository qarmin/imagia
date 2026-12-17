#!/usr/bin/env python3
"""Compares the own raw decoder (`examples/raw_inspect`) with LibRaw (`scripts/libraw_dump.c`) and with rawler.

Usage: python3 -I scripts/verify_raw_libraw.py [--stride N] [--no-rawler] FILE_OR_DIR...
Build first: scripts/build_raw_tools.sh and cargo build --release --features raw --example raw_inspect && cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
(a mosaic that differs from LibRaw's is compared with rawler's too, for files LibRaw cannot read)
Samples: scripts/fetch_raw_samples.py (CC0 files from raw.pixls.us into tmp/raw_samples/).

Per file it checks, in order of strictness:
  mosaic   the unprocessed sensor samples must equal LibRaw's `raw_image` exactly (the bit-exact check of the decoder);
           files with lossy DCT JPEG data may differ in a few samples by IDCT rounding (reported as near)
  levels   black and white level against LibRaw (informational: LibRaw folds camera presets into them)
  cfa      the 6x6 colour grid must equal LibRaw's
  develop  linear development against LibRaw's linear output: PSNR (dB) after a per-channel gain fit, so the white
           balance and brightness conventions do not matter; demosaicing differs (bilinear vs AHD), expect 25..40 dB
  rawler   our sRGB output against rawler's (same fit, informational)
Exit status 1 when any mosaic differs or any file fails to decode while LibRaw reads it.
"""

import argparse
import array
import math
import os
import shutil
import subprocess
import sys
import sys as _sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIBRAW = os.path.join(ROOT, "tmp/tools/bin/libraw_dump")
INSPECT = os.path.join(ROOT, "target/release/examples/raw_inspect")
RAWLER_DUMP = os.path.join(ROOT, "verify/target/release/examples/rawler_dump")
WORK = os.path.join(ROOT, "tmp/test_out/raw_verify", str(os.getpid()))


def run(cmd: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, capture_output=True, text=True, timeout=600)


def shifted_grid(own: dict, ref: dict) -> list:
    """Our 6x6 colour grid (origin at our active area) moved to LibRaw's origin (its left and top margins)."""
    grid = own["cfa6"].split()
    try:
        top, left = (int(v) for v in own.get("active_area", "0 0").split()[:2])
        dx, dy = int(ref.get("left_margin", 0)) - left, int(ref.get("top_margin", 0)) - top
    except ValueError:
        return grid
    return [grid[((y + dy) % 6) * 6 + (x + dx) % 6] for y in range(6) for x in range(6)]


def parse_report(text: str) -> dict:
    fields = {}
    for line in text.splitlines():
        if "=" in line:
            key, _, value = line.partition("=")
            fields[key.strip()] = value.strip()
    return fields


def read_pnm(path: str) -> tuple:
    with open(path, "rb") as f:
        data = f.read()
    parts, pos = [], 0
    while len(parts) < 4:
        while data[pos : pos + 1].isspace():
            pos += 1
        end = pos
        while not data[end : end + 1].isspace():
            end += 1
        parts.append(data[pos:end])
        pos = end
    pos += 1
    magic, w, h, _maxval = parts[0], int(parts[1]), int(parts[2]), int(parts[3])
    channels = 3 if magic == b"P6" else 1
    samples = array.array("H")
    samples.frombytes(data[pos : pos + w * h * channels * 2])
    if _sys.byteorder == "little":
        samples.byteswap()
    return w, h, channels, samples


def unflip(w: int, h: int, samples: list[int], flip: int) -> tuple:
    """LibRaw's developed picture (turned by `flip`: 3 half turn, 5 quarter left, 6 quarter right) in sensor orientation."""
    if flip not in (3, 5, 6):
        return w, h, samples
    ow, oh = (w, h) if flip == 3 else (h, w)
    out = array.array("H", bytes(len(samples) * 2))
    for y in range(oh):
        for x in range(ow):
            if flip == 3:
                rx, ry = ow - 1 - x, oh - 1 - y
            elif flip == 6:
                rx, ry = oh - 1 - y, x
            else:
                rx, ry = y, ow - 1 - x
            src, dst = (ry * w + rx) * 3, (y * ow + x) * 3
            out[dst : dst + 3] = samples[src : src + 3]
    return ow, oh, out


def fit_psnr(a: list[int], b: list[int], stride: int) -> tuple:
    """PSNR of a against b after scaling each of the three channels of a by the least squares gain; also returns the gains."""
    channel_psnr, gains = [], []
    for c in range(3):
        xs = a[c::3][::stride]
        ys = b[c::3][::stride]
        num = sum(float(x) * y for x, y in zip(xs, ys, strict=False))
        den = sum(float(x) * x for x in xs)
        gain = num / den if den else 1.0
        mse = sum((x * gain - y) ** 2 for x, y in zip(xs, ys, strict=False)) / max(1, len(xs))
        channel_psnr.append(99.0 if mse == 0 else 10 * math.log10(65535.0**2 / mse))
        gains.append(gain)
    return min(channel_psnr), gains


def compare_mosaic(ours_path: str, ref_path: str) -> tuple[str, str]:
    """Returns (verdict, text); verdict is "same", "near" (rare rounding differences of a DCT decoder) or "differs"."""
    ow, oh, _oc, ours = read_pnm(ours_path)
    rw, rh, _rc, ref = read_pnm(ref_path)
    if (ow, oh) != (rw, rh):
        return "differs", f"size {ow}x{oh} (ours) vs {rw}x{rh}"
    if ours == ref:
        return "same", ""
    diff = [i for i, (x, y) in enumerate(zip(ours, ref, strict=False)) if x != y]
    biggest = max(abs(ours[i] - ref[i]) for i in diff)
    first = diff[0]
    text = f"{len(diff)} of {len(ours)} samples differ (max {biggest}), first at ({first % ow},{first // ow}): ours {ours[first]} libraw {ref[first]}"
    zero_rows = {i // ow for i in diff}
    if all(not any(ref[r * ow : (r + 1) * ow]) for r in zero_rows):
        return "same", f"only in {len(zero_rows)} rows LibRaw leaves zero"
    near = len(diff) <= len(ours) * 0.005 and biggest <= 700
    return ("near" if near else "differs"), text


def check(path: str, args: argparse.Namespace, summary: dict) -> bool:
    os.makedirs(WORK, exist_ok=True)
    name = os.path.basename(path)
    mosaic_ref, mosaic_own = os.path.join(WORK, "ref.pgm"), os.path.join(WORK, "own.pgm")
    ref_dev, own_dev = os.path.join(WORK, "ref.ppm"), os.path.join(WORK, "own.ppm")
    ref = parse_report(run([LIBRAW, path, mosaic_ref, ref_dev]).stdout)
    own = parse_report(run([INSPECT, path, mosaic_own, own_dev, "linear"]).stdout)
    lines = []
    status = "ok"
    if "error" in ref:
        summary["libraw_fails"] += 1
        lines.append(f"libraw cannot read it ({ref['error']})")
        status = "skip"
    elif "error" in own:
        summary["own_fails"] += 1
        lines.append(f"OWN DECODER FAILS: {own['error']}")
        status = "FAIL"
    else:
        if ref.get("mosaic") == "raw_image":
            verdict, text = compare_mosaic(mosaic_own, mosaic_ref)
            if verdict == "differs" and os.path.exists(RAWLER_DUMP):
                rawler_mosaic = os.path.join(WORK, "rawler_mosaic.pgm")
                run([RAWLER_DUMP, path, rawler_mosaic])
                if os.path.exists(rawler_mosaic) and compare_mosaic(mosaic_own, rawler_mosaic)[0] == "same":
                    verdict = "rawler"
            if verdict == "rawler":
                lines.append(f"mosaic identical to rawler's (LibRaw differs: {text})")
            elif verdict == "differs":
                summary["mosaic_diff"] += 1
                status = "FAIL"
                lines.append(f"mosaic differs: {text}")
            elif verdict == "near":
                summary["mosaic_near"] += 1
                lines.append(f"mosaic near (DCT rounding): {text}")
            else:
                lines.append(f"mosaic identical {text}".rstrip())
        else:
            lines.append(f"mosaic not compared (libraw: {ref.get('mosaic')})")
        if ref.get("cfa6") and own.get("cfa6") and ref["cfa6"].split() != shifted_grid(own, ref):
            summary["cfa_diff"] += 1
            lines.append(f"cfa differs: ours {own['cfa6']} libraw {ref['cfa6']}")
        lines.append(
            f"levels: ours black {own.get('black')} white {own.get('white')} | libraw black {ref.get('black')} cblack {ref.get('cblack')} maximum {ref.get('maximum')}"
        )
        flip = int(ref.get("flip", 0) or 0)
        ref_size = ref.get("developed", "")
        if flip in (5, 6) and "x" in ref_size:
            ref_size = "x".join(reversed(ref_size.split("x")))
        lines.append(f"size: ours {own.get('developed')} | libraw {ref_size} (flip {flip} undone)")
        if own.get("developed") == ref_size and os.path.exists(own_dev) and os.path.exists(ref_dev):
            _, _, _, a = read_pnm(own_dev)
            rw, rh, _, b = read_pnm(ref_dev)
            _, _, b = unflip(rw, rh, b, flip)
            quality, gains = fit_psnr(a, b, args.stride)
            summary["psnr"].append(quality)
            lines.append(f"develop vs libraw: {quality:.1f} dB (gain fit {gains[0]:.3f} {gains[1]:.3f} {gains[2]:.3f})")
        if not args.no_rawler:
            rawler_dev = os.path.join(WORK, "rawler.ppm")
            out = run([RAWLER_DUMP, path, os.path.join(WORK, "rawler_dev_mosaic.pgm"), rawler_dev])
            if os.path.exists(rawler_dev) and out.returncode == 0:
                srgb = os.path.join(WORK, "own_srgb.ppm")
                run([INSPECT, path, mosaic_own, srgb, "srgb"])
                _, _, _, theirs = read_pnm(rawler_dev)
                for label, mine in (("linear", own_dev), ("srgb", srgb)):
                    _w, _h, _, m = read_pnm(mine)
                    if len(m) == len(theirs):
                        quality, _ = fit_psnr(m, theirs, args.stride)
                        lines.append(f"develop vs rawler ({label}): {quality:.1f} dB")
                    else:
                        lines.append(f"develop vs rawler ({label}): size differs ({len(m)} vs {len(theirs)} samples)")
            else:
                lines.append("rawler: no output")
    print(f"[{status}] {name}")
    for line in lines:
        print("    " + line)
    return status != "FAIL"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("paths", nargs="+")
    parser.add_argument("--stride", type=int, default=13, help="compare every Nth sample of the developed pictures")
    parser.add_argument("--no-rawler", action="store_true")
    args = parser.parse_args()
    for tool in (LIBRAW, INSPECT):
        if not os.path.exists(tool):
            sys.exit(f"missing {tool}, see the usage line")
    files = []
    for p in args.paths:
        if os.path.isdir(p):
            files += sorted(os.path.join(p, f) for f in os.listdir(p))
        else:
            files.append(p)
    summary = {"libraw_fails": 0, "own_fails": 0, "mosaic_diff": 0, "mosaic_near": 0, "cfa_diff": 0, "psnr": []}
    ok = all(check(f, args, summary) for f in files)
    psnr = summary["psnr"]
    print(
        f"\n{len(files)} files: own decoder failed on {summary['own_fails']}, mosaic differs in {summary['mosaic_diff']} (near: {summary['mosaic_near']}), "
        f"cfa differs in {summary['cfa_diff']}, libraw failed on {summary['libraw_fails']}; "
        + (f"develop PSNR min {min(psnr):.1f} mean {sum(psnr) / len(psnr):.1f}" if psnr else "no develop comparison")
    )
    shutil.rmtree(WORK, ignore_errors=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
