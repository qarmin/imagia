#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools", "blackrenderer", "skia-python", "pillow"]
# ///
"""Writes tests/data/svg_colr: a COLR version 1 and a COLR version 0 font with one glyph per paint kind, and the grid of all glyphs drawn by blackrenderer (Skia)."""

from pathlib import Path

import skia
from blackrenderer.backends.skia import SkiaCanvas
from blackrenderer.font import BlackRendererFont
from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables import otTables

OUT = Path(__file__).resolve().parent.parent / "tests/data/svg_colr"
UPEM = 1000
CELL = 48
COLUMNS = 8
FIRST_CODEPOINT = 0xE000
FOREGROUND = 0xFFFF
FOREGROUND_RGB = (0x20, 0x80, 0x40)
PALETTE = [
    (0.9, 0.1, 0.1, 1.0),
    (0.1, 0.2, 0.9, 1.0),
    (1.0, 0.8, 0.0, 1.0),
    (0.0, 0.6, 0.5, 0.5),
]
F = otTables.PaintFormat


def polygon(*points: tuple[int, int]) -> object:
    pen = TTGlyphPen(None)
    pen.moveTo(points[0])
    for point in points[1:]:
        pen.lineTo(point)
    pen.closePath()
    return pen.glyph()


def solid(index: int, alpha: float = 1.0) -> dict:
    return {"Format": F.PaintSolid, "PaletteIndex": index, "Alpha": alpha}


def line(stops: list[tuple], extend: str = "pad") -> dict:
    return {
        "ColorStop": [{"StopOffset": s[0], "PaletteIndex": s[1], "Alpha": s[2] if len(s) > 2 else 1.0} for s in stops],
        "Extend": extend,
    }


def glyph(name: str, paint: dict) -> dict:
    return {"Format": F.PaintGlyph, "Glyph": name, "Paint": paint}


def layers(*paints: dict) -> dict:
    return {"Format": F.PaintColrLayers, "Layers": list(paints)}


def linear(stops: list[tuple], extend: str, p0: tuple, p1: tuple, p2: tuple) -> dict:
    names = ("x0", "y0", "x1", "y1", "x2", "y2")
    return {
        "Format": F.PaintLinearGradient,
        "ColorLine": line(stops, extend),
        **dict(zip(names, (*p0, *p1, *p2), strict=True)),
    }


def radial(stops: list[tuple], extend: str, c0: tuple, c1: tuple) -> dict:
    names = ("x0", "y0", "r0", "x1", "y1", "r1")
    return {
        "Format": F.PaintRadialGradient,
        "ColorLine": line(stops, extend),
        **dict(zip(names, (*c0, *c1), strict=True)),
    }


def sweep(stops: list[tuple], extend: str, start: float, end: float) -> dict:
    return {
        "Format": F.PaintSweepGradient,
        "ColorLine": line(stops, extend),
        "centerX": 500,
        "centerY": 400,
        "startAngle": start,
        "endAngle": end,
    }


def square(paint: dict) -> dict:
    return glyph("square", paint)


def paints() -> list[dict]:
    two = [(0.0, 0), (1.0, 1)]
    three = [(0.1, 0), (0.5, 2, 0.6), (0.8, 1)]
    bar = glyph("bar", solid(1))
    result = [
        square(solid(0)),
        layers(square(solid(3)), glyph("triangle", solid(FOREGROUND, 0.5))),
        square(linear(three, "pad", (200, 100), (800, 100), (200, 700))),
        # The third point turns the lines of equal colour.
        square(linear(two, "repeat", (200, 200), (500, 200), (400, 700))),
        square(linear(two, "reflect", (300, 200), (400, 450), (200, 300))),
        square(radial(three, "pad", (400, 500, 50), (500, 400, 380))),
        square(radial(two, "repeat", (500, 400, 40), (500, 400, 200))),
        square(radial(two, "reflect", (300, 400, 0), (450, 400, 200))),
        square(sweep(two, "pad", 0, 360)),
        square(sweep(three, "pad", 45, 270)),
        square(sweep(two, "repeat", 30, 120)),
        square(sweep(two, "reflect", 30, 120)),
        {"Format": F.PaintTranslate, "dx": 150, "dy": -80, "Paint": bar},
        {"Format": F.PaintRotateAroundCenter, "angle": 30, "centerX": 500, "centerY": 400, "Paint": bar},
        {
            "Format": F.PaintSkewAroundCenter,
            "xSkewAngle": 20,
            "ySkewAngle": 10,
            "centerX": 500,
            "centerY": 400,
            "Paint": bar,
        },
        {
            "Format": F.PaintScaleAroundCenter,
            "scaleX": 1.5,
            "scaleY": 0.5,
            "centerX": 500,
            "centerY": 400,
            "Paint": bar,
        },
        {
            "Format": F.PaintTransform,
            "Transform": (0.8, 0.3, -0.2, 0.9, 120, -60),
            "Paint": square(linear(two, "pad", (100, 100), (900, 900), (0, 200))),
        },
        # A clip of a transformed fill and another colour glyph inside.
        glyph(
            "triangle",
            {"Format": F.PaintRotate, "angle": 20, "Paint": linear(two, "pad", (300, 0), (800, 0), (300, 500))},
        ),
        layers({"Format": F.PaintColrGlyph, "Glyph": "c0"}, {"Format": F.PaintColrGlyph, "Glyph": "c12"}),
    ]
    result.extend(
        {
            "Format": F.PaintComposite,
            "CompositeMode": mode,
            "SourcePaint": glyph("bar", linear([(0.0, 1, 0.9), (1.0, 2, 0.4)], "pad", (400, 0), (600, 0), (400, 100))),
            "BackdropPaint": glyph("triangle", solid(0, 0.8)),
        }
        for mode in otTables.CompositeMode
    )
    return result


def build(version: int, color_glyphs: dict) -> Path:
    shapes = {
        ".notdef": polygon((100, 0), (100, 100), (200, 100), (200, 0)),
        "square": polygon((100, 0), (100, 800), (900, 800), (900, 0)),
        "bar": polygon((350, 50), (350, 750), (650, 750), (650, 50)),
        "triangle": polygon((100, 100), (500, 780), (900, 100)),
    }
    names = list(color_glyphs)
    builder = FontBuilder(UPEM, isTTF=True)
    builder.setupGlyphOrder([*shapes, *names])
    builder.setupCharacterMap({FIRST_CODEPOINT + i: name for i, name in enumerate(names)})
    # The outline of a colour glyph bounds it where a renderer asks for the box.
    builder.setupGlyf({**shapes, **{name: polygon((0, -200), (0, 1000), (1000, 1000), (1000, -200)) for name in names}})
    glyphs = builder.font["glyf"].glyphs
    builder.setupHorizontalMetrics({name: (UPEM, glyphs[name].xMin) for name in [*shapes, *names]})
    builder.setupHorizontalHeader(ascent=1000, descent=-200)
    builder.setupNameTable({"familyName": f"Imagia Colr {version}", "styleName": "Regular"})
    builder.setupOS2(sTypoAscender=1000, sTypoDescender=-200, usWinAscent=1000, usWinDescent=200)
    builder.setupPost()
    builder.font["COLR"] = buildCOLR(color_glyphs, version=version, glyphMap=builder.font.getReverseGlyphMap())
    builder.font["CPAL"] = buildCPAL([PALETTE])
    builder.font["head"].created = builder.font["head"].modified = 0
    builder.font.recalcTimestamp = False
    path = OUT / f"colr{version}.ttf"
    builder.save(path)
    return path


def draw(path: Path, names: list[str]) -> None:
    rows = -(-len(names) // COLUMNS)
    surface = skia.Surface(CELL * COLUMNS, CELL * rows)
    font = BlackRendererFont(path)
    with surface as canvas:
        canvas.clear(skia.ColorTRANSPARENT)
        for i, name in enumerate(names):
            canvas.save()
            canvas.translate(i % COLUMNS * CELL, i // COLUMNS * CELL + CELL * 0.8)
            canvas.scale(CELL / UPEM, -CELL / UPEM)
            canvas.clipRect(skia.Rect.MakeLTRB(0, -200, UPEM, 800))
            font.drawGlyph(name, SkiaCanvas(canvas), textColor=(*(c / 255 for c in FOREGROUND_RGB), 1.0))
            canvas.restore()
    surface.makeImageSnapshot().save(str(path.with_suffix(".png")), skia.kPNG)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    version1 = {f"c{i}": paint for i, paint in enumerate(paints())}
    draw(build(1, version1), list(version1))
    version0 = {
        "c0": [("square", 0), ("triangle", 3), ("bar", FOREGROUND)],
        "c1": [("bar", 1)],
    }
    draw(build(0, version0), list(version0))


if __name__ == "__main__":
    main()
