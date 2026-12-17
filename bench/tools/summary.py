"""Condensed table from a benchmark's encode.csv / decode.csv: the default configuration of each
implementation, compression ratio per image category and speeds over the whole corpus.

Usage: python3 -I tools/summary.py <results dir>   (writes <results dir>/summary.md)
"""

import csv
import sys
from collections import defaultdict
from pathlib import Path

ROWS = [
    ("lossless JPEG SV1", "imagia sv1"),
    ("lossless JPEG SV1", "libjpeg-turbo sv1"),
    ("lossless JPEG SV7", "imagia sv7"),
    ("lossless JPEG SV7", "libjpeg-turbo sv7"),
    ("JPEG-LS", "imagia jpeg-ls"),
    ("JPEG-LS", "dcmnorm-jpegls"),
    ("JPEG-LS", "charls"),
    ("JPEG 2000", "imagia j2k r6 cb64"),
    ("JPEG 2000", "openjpeg-c r6 cb64"),
    ("HTJ2K", "imagia htj2k d5 rpcl"),
    ("HTJ2K", "openjph-cpp d5 b64x64 rpcl"),
    ("JPEG XL", "imagia jxl"),
    ("JPEG XL", "jxl-encoder e1"),
    ("JPEG XL", "libjxl e1"),
    ("JPEG XL", "libjxl e3"),
    ("JPEG XL", "libjxl e7"),
    ("JPEG XL", "libjxl e9"),
    ("RLE", "imagia rle"),
    ("Deflate", "deflate l6"),
]


def reference_decoder(fmt: str) -> str:
    return "zlib-rs" if fmt == "Deflate" else "imagia"


def matches(row_name: str, encoder: str) -> bool:
    # colour JPEG-LS encoders carry the interleave mode; line interleave is the default
    return encoder in (row_name, f"{row_name} ilv1")


def main() -> int:
    out = Path(sys.argv[1])
    enc = list(csv.DictReader(Path(out / "encode.csv").read_text().splitlines()))
    dec = list(csv.DictReader(Path(out / "decode.csv").read_text().splitlines()))
    categories = sorted({r["category"] for r in enc})
    native: dict[tuple[str, str], int] = defaultdict(int)
    packed: dict[tuple[str, str], int] = defaultdict(int)
    pixels: dict[str, float] = defaultdict(float)
    seconds: dict[str, float] = defaultdict(float)
    slow: set[tuple[str, str]] = set()
    lang: dict[str, str] = {}
    fmt: dict[str, str] = {}
    for r in enc:
        row = next((n for _, n in ROWS if matches(n, r["encoder"])), None)
        if row is None:
            continue
        if r["error"].startswith("TOO SLOW"):
            slow.add((row, r["category"]))
        if not r["size"]:
            continue
        native[(row, r["category"])] += int(r["native_bytes"])
        packed[(row, r["category"])] += int(r["size"])
        px = int(r["width"]) * int(r["height"])
        pixels[row] += px
        seconds[row] += float(r["encode_ms"]) / 1e3
        lang[row] = r["lang"]
        fmt[row] = r["format"]
    dpx: dict[str, float] = defaultdict(float)
    dsec: dict[str, float] = defaultdict(float)
    sizes = {(r["sample"], r["encoder"]): int(r["width"]) * int(r["height"]) for r in enc}
    for r in dec:
        row = next((n for _, n in ROWS if matches(n, r["encoder"])), None)
        if row is None or not r["decode_ms"] or r["decoder"] != reference_decoder(fmt.get(row, "")):
            continue
        dpx[row] += sizes[(r["sample"], r["encoder"])]
        dsec[row] += float(r["decode_ms"]) / 1e3

    lines = [
        "# Podsumowanie",
        "",
        (
            "Współczynnik kompresji (bajty natywne / skompresowane) na kategorię; MP/s po całym korpusie, "
            "dekodowanie dekoderem imagia (Deflate: zlib-rs). Pogrubione: najlepszy współczynnik w kolumnie. 'za wolny': jedno kodowanie obrazu tej kategorii przekracza limit czasu."
        ),
        "",
        "| format | koder | język | " + " | ".join(categories) + " | kodowanie MP/s | dekodowanie MP/s |",
        "|---|---|---|" + "---|" * len(categories) + "---|---|",
    ]
    best = {c: max((native[(n, c)] / packed[(n, c)] for _, n in ROWS if packed[(n, c)]), default=0) for c in categories}
    for label, name in ROWS:
        if name not in lang:
            continue
        cells = []
        for c in categories:
            if (name, c) in slow:
                cells.append("za wolny")
            elif packed[(name, c)]:
                ratio = native[(name, c)] / packed[(name, c)]
                cells.append(f"**{ratio:.3f}**" if ratio == best[c] else f"{ratio:.3f}")
            else:
                cells.append("-")
        enc_mps = pixels[name] / seconds[name] / 1e6 if seconds[name] else 0
        dec_mps = dpx[name] / dsec[name] / 1e6 if dsec[name] else 0
        lines.append(
            f"| {label} | `{name}` | {lang[name]} | " + " | ".join(cells) + f" | {enc_mps:.1f} | {dec_mps:.1f} |"
        )
    (out / "summary.md").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
