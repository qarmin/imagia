"""Builds docs/results/FORMATS_MATRIX.md: one table per format, one row per file variant of tests/corpus, one column per decoder
(with the version from Cargo.lock), each cell the result of that decoder on that file compared with imagia.

Also writes docs/results/FORMATS_MATRIX.tsv (folder, variant, decoder, cell; cells of both test sizes merged as `a / b`) and compares it with the
previous one: a regression (a cell that was `yes...` is now `no`, or a decoder differs from imagia on a lossless format) is printed
and makes the script exit with 1 without overwriting the files, unless `--accept` is given.

Usage: python3 -I scripts/format_matrix.py [--accept]   (runs `imagia-bench matrix`, writes docs/results/FORMATS_MATRIX.md and docs/results/FORMATS_MATRIX.tsv)
"""

import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATE_OF = {
    "imagia": "imagia",
    "zune-jpeg": "zune-jpeg",
    "jpeg-decoder": "jpeg-decoder",
    "image (jpeg)": "image",
    "image (png)": "image",
    "png": "png",
    "tiff": "tiff",
    "image-webp": "image-webp",
    "jxl-oxide": "jxl-oxide",
    "codecsls": "codecsls",
    "dcmnorm-jpegls": "dcmnorm-jpegls",
    "openjp2": "openjp2",
    "hayro-jpeg2000": "hayro-jpeg2000",
}


def versions() -> dict[str, str]:
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    found = {}
    for pkg in lock["package"]:
        name, version, source = pkg["name"], pkg["version"], pkg.get("source", "")
        label = version + (" (git " + source.rsplit("#", 1)[-1][:7] + ")" if source.startswith("git+") else "")
        key = (source.startswith("git+"), tuple(int(x) for x in re.findall(r"\d+", version)[:3]))
        if name not in found or key > found[name][0]:
            found[name] = (key, label)
    return {name: label for name, (_, label) in found.items()}


LOSSLESS_FOLDERS = {
    "bmp",
    "farbfeld",
    "fits",
    "gif",
    "pcx",
    "pnm",
    "png",
    "qoi",
    "sgi",
    "sun",
    "tga",
    "xbm",
    "xpm",
    "xwd",
}


def is_diff(cell_text: str) -> bool:
    return re.search(r"diff([1-9]\d*)", cell_text) is not None


def load_tsv(path: Path) -> dict[tuple[str, str, str], str]:
    if not path.exists():
        return {}
    table = {}
    for line in path.read_text().splitlines()[1:]:
        folder, variant, decoder, text = line.split("\t")
        table[(folder, variant, decoder)] = text
    return table


# Verified against netpbm and ImageMagick: the image crate inverts PBM (1 is black in PBM) and rescales maxval < 255 files, imagia keeps the stored depth.
KNOWN_DIFFERENCES = {("pnm", "image", re.compile(r"(pbm|maxval)"))}


def regressions(old: dict[tuple[str, str, str], str], new: dict[tuple[str, str, str], str]) -> list[str]:
    found = []
    for key, text in sorted(new.items()):
        folder, variant, decoder = key
        before = old.get(key)
        known = any(f == folder and decoder.startswith(d) and r.search(variant) for f, d, r in KNOWN_DIFFERENCES)
        if decoder != "imagia" and folder in LOSSLESS_FOLDERS and is_diff(text) and not known:
            found.append(f"{folder}/{variant}: {decoder} differs from imagia on a lossless format ({text})")
        if before is not None and before.startswith("yes") and text == "no":
            found.append(f"{folder}/{variant}: {decoder} was `{before}`, now `no`")
        elif before is not None and "no" not in before.split(" / ") and "no" in text.split(" / "):
            found.append(f"{folder}/{variant}: {decoder} was `{before}`, now `{text}`")
    return found


def cell(result: str, own: bool) -> str:
    """yes / yes (diffN) / no, the pixel difference to imagia only where both decode."""
    if result == "ok":
        return "yes"
    if result.startswith("decoded (imagia failed)"):
        return "yes"
    if result.startswith("diff"):
        return f"yes ({result})"
    if result.startswith("layout"):
        return f"yes ({result})"
    if own and result.startswith("ERR"):
        return "no"
    return "no" if result.startswith(("ERR", "panic")) else result


def main() -> None:
    out = subprocess.run(
        [
            "cargo",
            "run",
            "--release",
            "-q",
            "-p",
            "imagia-bench",
            "--",
            "matrix",
            "--manifest",
            "tests/corpus/bench.tsv",
        ],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    rows = [line.split("\t") for line in out.splitlines()[1:]]
    ver = versions()
    head = subprocess.run(
        ["git", "describe", "--always", "--dirty", "--abbrev=7"], cwd=ROOT, capture_output=True, text=True
    ).stdout.strip()

    def label(decoder: str) -> str:
        if decoder == "imagia":
            return f"imagia (repo {head})"
        return f"{decoder} {ver.get(CRATE_OF.get(decoder, 'image'), '?')}"

    folders = defaultdict(lambda: defaultdict(dict))
    decoders_of = defaultdict(list)
    for path, decoder, result in rows:
        folder, name = path.split("/", 1)
        variant = re.sub(r"^src\d+-\d+x\d+-", "", name)
        variant = variant.rsplit(".", 1)[0] + "." + name.rsplit(".", 1)[1]
        folders[folder][variant].setdefault(decoder, []).append(cell(result, decoder == "imagia"))
        if decoder not in decoders_of[folder]:
            decoders_of[folder].append(decoder)
    lines = [
        "# Decoder comparison",
        "",
        "Generated by `just matrix` (`scripts/format_matrix.py`) from the files in `tests/corpus`. Each cell is the result of one decoder on one file variant, compared with imagia on 8-bit samples: `yes` the decoder reads the file, `no` it rejects it or panics, `yes (diffN)` it reads it and the largest 8-bit sample difference to imagia is N (lossy codecs and different IDCT or upsampling differ by a few levels, that is not an error), `yes (layout WxHxC)` it reads it but returns another size or channel count. A `-` means the decoder does not read that format. Where the two test sizes (64x48 and 61x37) behave differently both results are shown.",
        "",
        "Encoders (jpeg-encoder, mozjpeg-rs, zenjpeg, ...) are compared by `just bench-codecs`, see `bench/`.",
        "",
    ]
    for folder in sorted(folders):
        decs = decoders_of[folder]
        lines += [
            f"## {folder}",
            "",
            "| variant | " + " | ".join(label(d) for d in decs) + " |",
            "|---|" + "---|" * len(decs),
        ]
        for variant in sorted(folders[folder]):
            cells = []
            for d in decs:
                res = folders[folder][variant].get(d)
                cells.append("-" if res is None else " / ".join(dict.fromkeys(res)))
            lines.append(f"| {variant} | " + " | ".join(cells) + " |")
        lines.append("")
    table = {}
    for folder in folders:
        for variant in folders[folder]:
            for decoder, res in folders[folder][variant].items():
                table[(folder, variant, decoder)] = " / ".join(dict.fromkeys(res))
    tsv_path = ROOT / "docs/results/FORMATS_MATRIX.tsv"
    problems = regressions(load_tsv(tsv_path), table)
    for problem in problems:
        print("REGRESSION", problem)
    if problems and "--accept" not in sys.argv[1:]:
        print(
            f"{len(problems)} regressions, docs/results/FORMATS_MATRIX.md and .tsv not written (rerun with --accept to store them anyway)"
        )
        sys.exit(1)
    tsv_lines = ["folder\tvariant\tdecoder\tcell"] + [
        "\t".join(key) + "\t" + text for key, text in sorted(table.items())
    ]
    tsv_path.write_text("\n".join(tsv_lines) + "\n")
    (ROOT / "docs/results/FORMATS_MATRIX.md").write_text("\n".join(lines))
    print(
        f"wrote docs/results/FORMATS_MATRIX.md: {sum(len(v) for v in folders.values())} variants in {len(folders)} formats"
    )


if __name__ == "__main__":
    main()
