#!/usr/bin/env python3
"""Small ICC profiles with every kind of lookup table and the colours lcms2 gives for them.

usage: python3 scripts/make_icc_lut_fixtures.py (needs Pillow with ImageCms)

Writes tests/data/icc_lut/<name>.icc and expected.tsv (profile, direction, input samples, output samples) for
tests/all/icc_lut_lcms.rs. The nodes of the colour tables are linear in the inputs, so tetrahedral and multilinear
interpolation agree; the curves, matrices, grids and encodings are not trivial.
"""

import io
import itertools
import struct
from pathlib import Path

from PIL import Image, ImageCms

OUT = Path(__file__).resolve().parent.parent / "tests/data/icc_lut"
RELATIVE_COLORIMETRIC = 1
NO_OPTIMIZE = 0x0100
INPUTS = {"RGB": 3, "CMYK": 4, "L": 1}
SPACES = {"RGB": b"RGB ", "CMYK": b"CMYK", "L": b"GRAY"}
LEVELS = (0, 37, 101, 160, 222, 255)


def fixed(value: float) -> bytes:
    return struct.pack(">i", round(value * 65536))


def pad(data: bytes) -> bytes:
    return data + bytes(-len(data) % 4)


def gamma(value: float) -> bytes:
    return pad(b"curv" + bytes(4) + struct.pack(">IH", 1, round(value * 256)))


def table(values: list[float]) -> bytes:
    data = struct.pack(f">{len(values)}H", *(round(v * 65535) for v in values))
    return pad(b"curv" + bytes(4) + struct.pack(">I", len(values)) + data)


def parametric(kind: int, *values: float) -> bytes:
    return b"para" + bytes(4) + struct.pack(">HH", kind, 0) + b"".join(map(fixed, values))


IDENTITY = b"curv" + bytes(8)
# One curve per channel and kind: a power, a table of five, the sRGB form and a segment with an offset.
CURVES = [
    gamma(1.8),
    table([0.0, 0.2, 0.45, 0.8, 1.0]),
    parametric(3, 2.4, 1 / 1.055, 0.055 / 1.055, 1 / 12.92, 0.04045),
    parametric(0, 1.3),
]
# Curves close to the identity for the Lab side, where a bend at the neutral axis would leave the gamut.
MILD = [table([0.0, 0.27, 0.5, 0.74, 1.0]), IDENTITY, parametric(4, 1.0, 0.98, 0.01, 0.96, 0.0, 0.0, 0.0)]


def nodes(grid: list[int], rows: list[list[float]]) -> list[float]:
    """rows: per output the constant and the factor of every input; the first input changes slowest."""
    out = []
    for point in itertools.product(*(range(g) for g in grid)):
        x = [p / (g - 1) for p, g in zip(point, grid, strict=True)]
        out += [min(1.0, max(0.0, row[0] + sum(k * v for k, v in zip(row[1:], x, strict=True)))) for row in rows]
    return out


def samples(values: list[float], size: int) -> bytes:
    if size == 1:
        return bytes(round(v * 255) for v in values)
    return struct.pack(f">{len(values)}H", *(round(v * 65535) for v in values))


def matrix(rows: list[list[float]], offsets: list[float]) -> bytes:
    return b"".join(fixed(v) for row in rows for v in row) + b"".join(map(fixed, offsets))


def modern(kind: bytes, inputs: int, outputs: int, parts: dict[str, bytes]) -> bytes:
    """`mAB ` or `mBA ` with the elements that `parts` names."""
    offsets, body = [], b""
    for name in ("b", "matrix", "m", "clut", "a"):
        part = parts.get(name)
        offsets.append(32 + len(body) if part else 0)
        body += pad(part or b"")
    return kind + bytes(4) + bytes([inputs, outputs, 0, 0]) + struct.pack(">5I", *offsets) + body


def clut(grid: list[int], size: int, rows: list[list[float]]) -> bytes:
    return bytes(grid).ljust(16, b"\0") + bytes([size, 0, 0, 0]) + samples(nodes(grid, rows), size)


def legacy(size: int, grid: int, rows: list[list[float]], curves: tuple[list[float], list[float]]) -> bytes:
    """`mft1` or `mft2`; `curves` are the input and output tables, the same for every channel."""
    inputs, outputs = len(rows[0]) - 1, len(rows)
    head = (b"mft1" if size == 1 else b"mft2") + bytes(4) + bytes([inputs, outputs, grid, 0])
    head += matrix([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [])
    if size == 2:
        head += struct.pack(">HH", len(curves[0]), len(curves[1]))
    return (
        head
        + samples(curves[0] * inputs, size)
        + samples(nodes([grid] * inputs, rows), size)
        + samples(curves[1] * outputs, size)
    )


def profile(space: bytes, pcs: bytes, tag: bytes, data: bytes, version: int) -> bytes:
    data = pad(data)
    head = bytearray(128)
    head[0:4] = struct.pack(">I", 128 + 16 + len(data))
    head[8] = version
    head[12:16] = b"prtr"
    head[16:20] = space
    head[20:24] = pcs
    head[36:40] = b"acsp"
    head[68:80] = fixed(0.9642) + fixed(1.0) + fixed(0.8249)
    return bytes(head) + struct.pack(">I4sII", 1, tag, 144, len(data)) + data


LAB_OF_RGB = [[0.08, 0.4, 0.35, 0.1], [0.5, 0.18, -0.2, 0.05], [0.5, 0.06, 0.12, -0.2]]
XYZ_OF_RGB = [[0.01, 0.2, 0.17, 0.06], [0.01, 0.1, 0.33, 0.03], [0.01, 0.01, 0.05, 0.3]]
LAB_OF_CMYK = [[0.95, -0.2, -0.25, -0.05, -0.35], [0.5, -0.15, 0.25, -0.02, 0.0], [0.5, -0.15, -0.03, 0.28, 0.0]]
RGB_OF_LAB = [[-0.6, 1.0, 1.1, 0.1], [0.1, 1.0, -0.5, 0.3], [0.7, 0.9, 0.1, -1.3]]
CMYK_OF_LAB = [[1.4, -0.9, -0.9, -0.3], [0.5, -0.8, 1.1, 0.1], [-0.2, -0.7, 0.2, 1.4], [0.6, -0.7, 0.0, 0.0]]
RGB_OF_XYZ = [[0.0, 1.9, 0.2, -0.2], [0.02, -0.3, 2.1, 0.1], [0.01, 0.1, -0.2, 2.2]]
NEAR_UNIT = matrix([[0.92, 0.02, 0.01], [0.03, 0.95, -0.02], [-0.01, 0.02, 0.9]], [0.02, 0.01, 0.05])

BENT = [round((i / 15) ** 1.5, 6) for i in range(16)]
BYTES_BENT = [(i / 255) ** 1.2 for i in range(256)]
BYTES = [i / 255 for i in range(256)]
LEVEL = [0.0, 1.0]


def cases() -> dict[str, tuple[str, bytes]]:
    rgb = b"".join(CURVES[:3])
    full = {"a": rgb, "matrix": NEAR_UNIT}
    return {
        "mab-lab-rgb": (
            "RGB",
            profile(
                b"RGB ",
                b"Lab ",
                b"A2B0",
                modern(
                    b"mAB ",
                    3,
                    3,
                    full | {"clut": clut([3, 4, 5], 2, LAB_OF_RGB), "m": b"".join(MILD), "b": IDENTITY * 3},
                ),
                4,
            ),
        ),
        "mab-xyz-rgb-bytes": (
            "RGB",
            profile(
                b"RGB ",
                b"XYZ ",
                b"A2B0",
                modern(
                    b"mAB ",
                    3,
                    3,
                    full | {"clut": clut([2, 5, 3], 1, XYZ_OF_RGB), "m": IDENTITY * 3, "b": b"".join(MILD)},
                ),
                4,
            ),
        ),
        "mab-xyz-matrix-only": (
            "RGB",
            profile(
                b"RGB ",
                b"XYZ ",
                b"A2B0",
                modern(
                    b"mAB ",
                    3,
                    3,
                    {"m": rgb, "b": IDENTITY * 3, "matrix": matrix([r[1:] for r in XYZ_OF_RGB], [0.01] * 3)},
                ),
                4,
            ),
        ),
        "mab-lab-cmyk": (
            "CMYK",
            profile(
                b"CMYK",
                b"Lab ",
                b"A2B0",
                modern(
                    b"mAB ",
                    4,
                    3,
                    {"a": b"".join(CURVES), "clut": clut([3, 2, 4, 5], 2, LAB_OF_CMYK), "b": b"".join(MILD)},
                ),
                4,
            ),
        ),
        "mab-lab-gray": (
            "L",
            profile(
                b"GRAY",
                b"Lab ",
                b"A2B0",
                modern(
                    b"mAB ",
                    1,
                    3,
                    {"a": gamma(0.8), "clut": clut([6], 2, [[0.1, 0.8], [0.45, 0.1], [0.55, -0.1]]), "b": IDENTITY * 3},
                ),
                4,
            ),
        ),
        "mft1-lab-rgb": ("RGB", profile(b"RGB ", b"Lab ", b"A2B0", legacy(1, 5, LAB_OF_RGB, (BYTES_BENT, BYTES)), 2)),
        "mft2-lab-cmyk": ("CMYK", profile(b"CMYK", b"Lab ", b"A2B0", legacy(2, 3, LAB_OF_CMYK, (BENT, LEVEL)), 2)),
        "mft2-xyz-rgb": ("RGB", profile(b"RGB ", b"XYZ ", b"A2B0", legacy(2, 4, XYZ_OF_RGB, (BENT, LEVEL)), 2)),
        "mba-lab-rgb": (
            "RGB",
            profile(
                b"RGB ",
                b"Lab ",
                b"B2A0",
                modern(
                    b"mBA ",
                    3,
                    3,
                    full | {"b": b"".join(MILD), "m": IDENTITY * 3, "clut": clut([5, 3, 4], 2, RGB_OF_LAB)},
                ),
                4,
            ),
        ),
        "mba-xyz-matrix-only": (
            "RGB",
            profile(
                b"RGB ",
                b"XYZ ",
                b"B2A0",
                modern(
                    b"mBA ",
                    3,
                    3,
                    {"b": IDENTITY * 3, "m": rgb, "matrix": matrix([r[1:] for r in RGB_OF_XYZ], [0.02, 0.0, 0.01])},
                ),
                4,
            ),
        ),
        "mba-lab-cmyk-bytes": (
            "CMYK",
            profile(
                b"CMYK",
                b"Lab ",
                b"B2A0",
                modern(
                    b"mBA ", 3, 4, {"b": IDENTITY * 3, "clut": clut([4, 5, 3], 1, CMYK_OF_LAB), "a": b"".join(CURVES)}
                ),
                4,
            ),
        ),
        "mba-lab-gray": (
            "L",
            profile(
                b"GRAY",
                b"Lab ",
                b"B2A0",
                modern(
                    b"mBA ",
                    3,
                    1,
                    {"b": IDENTITY * 3, "clut": clut([3, 2, 2], 2, [[0.0, 0.9, 0.2, -0.1]]), "a": gamma(1.8)},
                ),
                4,
            ),
        ),
        "mft1-lab-cmyk-out": (
            "CMYK",
            profile(b"CMYK", b"Lab ", b"B2A0", legacy(1, 5, CMYK_OF_LAB, (BYTES, BYTES_BENT)), 2),
        ),
        "mft2-lab-rgb-out": ("RGB", profile(b"RGB ", b"Lab ", b"B2A0", legacy(2, 4, RGB_OF_LAB, (LEVEL, BENT)), 2)),
        "mft2-xyz-rgb-out": ("RGB", profile(b"RGB ", b"XYZ ", b"B2A0", legacy(2, 3, RGB_OF_XYZ, (LEVEL, BENT)), 2)),
    }


def convert(source: tuple[str, object], target: tuple[str, object], colour: tuple[int, ...]) -> tuple[int, ...]:
    transform = ImageCms.buildTransform(
        source[1], target[1], source[0], target[0], renderingIntent=RELATIVE_COLORIMETRIC, flags=NO_OPTIMIZE
    )
    image = Image.new(source[0], (1, 1), colour if len(colour) > 1 else colour[0])
    result = ImageCms.applyTransform(image, transform).getpixel((0, 0))
    return result if isinstance(result, tuple) else (result,)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    srgb = ("RGB", ImageCms.createProfile("sRGB"))
    lines = ["# profile\tdirection\tinput\toutput of lcms2 (relative colorimetric, no optimization)"]
    for name, (mode, data) in cases().items():
        (OUT / f"{name}.icc").write_bytes(data)
        device = (mode, ImageCms.ImageCmsProfile(io.BytesIO(data)))
        to_srgb = b"A2B0" in data[128:148]
        source, target = (device, srgb) if to_srgb else (srgb, device)
        channels = INPUTS[source[0]]
        colours = [
            colour
            for i, level in enumerate(LEVELS)
            for colour in (
                (level,) * channels,
                tuple(LEVELS[(i * (c + 1) + 2 * c + 1) % len(LEVELS)] for c in range(channels)),
            )
        ]
        direction = "to-srgb" if to_srgb else "from-srgb"
        lines += [
            "\t".join(
                (name, direction, " ".join(map(str, colour)), " ".join(map(str, convert(source, target, colour))))
            )
            for colour in dict.fromkeys(colours)
        ]
    (OUT / "expected.tsv").write_text("\n".join(lines) + "\n")
    print(f"{len(lines) - 1} colours, lcms {ImageCms.core.littlecms_version}")


if __name__ == "__main__":
    main()
