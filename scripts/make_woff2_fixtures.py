#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools", "brotli"]
# ///
"""Writes tests/data/svg_fonts/shapes.ttf, a font of drawn shapes, and shapes.woff2, the same font packed by fontTools with the glyf, loca and hmtx transforms."""

import random
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables.ttProgram import Program
from fontTools.ttLib.woff2 import WOFF2FlavorData

OUT = Path(__file__).resolve().parent.parent / "tests/data/svg_fonts"
UPEM = 2000
# The largest step between two points of a glyph, one per size class of the point coding of WOFF2.
STEPS = {"A": 12, "B": 60, "C": 700, "D": 1900}
FIXED_WIDTH = 1500
TIMESTAMP = 3_600_000_000


def curves(seed: int, step: int) -> object:
    """Closed contours of straight and curved segments, one of them with points in every direction."""
    rng = random.Random(seed)
    pen = TTGlyphPen(None)
    for contour in range(3):
        x, y = 600 + 150 * contour, 700
        points = []
        for _ in range(14):
            x = min(max(x + rng.randint(-step, step), 0), UPEM)
            y = min(max(y + rng.choice([0, rng.randint(-step, step)]), -400), UPEM)
            points.append((x, y))
        pen.moveTo(points[0])
        pen.lineTo(points[1])
        pen.qCurveTo(*points[2:5])
        pen.lineTo(points[5])
        pen.qCurveTo(*points[6:9])
        for point in points[9:]:
            pen.lineTo(point)
        pen.closePath()
    glyph = pen.glyph()
    glyph.program = Program()
    glyph.program.fromBytecode([0xB0, seed & 0x7F, 0x21])
    return glyph


def main() -> None:
    glyphs = {".notdef": TTGlyphPen(None).glyph(), "space": TTGlyphPen(None).glyph()}
    for seed, (name, step) in enumerate(STEPS.items(), 1):
        glyphs[name] = curves(seed, step)
    glyphs["D"].flags[0] |= 0x40  # overlapping contours

    pen = TTGlyphPen(glyphs)
    pen.addComponent("C", (0.5, 0, 0, 0.5, 100, 50))
    pen.addComponent("B", (0.6, 0.3, -0.3, 0.6, 700, 200))
    pen.addComponent("A", (1, 0, 0, 1, 300, 900))
    glyphs["E"] = pen.glyph()
    order = list(glyphs)

    builder = FontBuilder(UPEM, isTTF=True)
    builder.setupGlyphOrder(order)
    builder.setupCharacterMap({0x20 if name == "space" else ord(name): name for name in order[1:]})
    builder.setupGlyf(glyphs)
    glyf = builder.font["glyf"]
    # different advances first, then a tail of equal ones; every side bearing is the edge of its glyph
    advances = {name: FIXED_WIDTH if name in "CDE" else 700 + 100 * i for i, name in enumerate(order)}
    builder.setupHorizontalMetrics({name: (advances[name], getattr(glyf[name], "xMin", 0)) for name in order})
    builder.setupHorizontalHeader(ascent=1600, descent=-400)
    builder.setupNameTable({"familyName": "Imagia Shapes", "styleName": "Regular"})
    builder.setupOS2(sTypoAscender=1600, sTypoDescender=-400, usWinAscent=1600, usWinDescent=400)
    builder.setupPost()
    builder.font["head"].created = builder.font["head"].modified = TIMESTAMP
    builder.font.recalcTimestamp = False
    builder.save(OUT / "shapes.ttf")

    font = TTFont(OUT / "shapes.ttf", recalcTimestamp=False)
    font.flavor = "woff2"
    font.flavorData = WOFF2FlavorData(transformedTables={"glyf", "loca", "hmtx"})
    font.save(OUT / "shapes.woff2")


if __name__ == "__main__":
    main()
