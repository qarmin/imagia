#!/usr/bin/env python3
"""Compares our decode of files with OpenEXR, imagecodecs (libtiff, bcdec, zlib) and Pillow.

uv run --no-project --with OpenEXR --with imagecodecs --with pillow --with pillow-heif --with tifffile --with numpy python -I scripts/verify_writers_python.py ...
  compare <dir>    files and `.ours` dumps of `cargo run --example export_writers -- [decode] <dir>`
  write-exr <dir>  scanline and tiled EXR of every compression written by OpenEXR (then `export_writers decode <dir>`)
  write-tiff <dir> YCbCr, planar JPEG and ReferenceBlackWhite TIFF written by tifffile (then `export_writers decode <dir>`)
"""

import sys
from pathlib import Path

import imagecodecs
import numpy as np
import OpenEXR
from PIL import Image


def read_exr(path: Path) -> np.ndarray:
    with OpenEXR.File(str(path), separate_channels=True) as f:
        channels = f.channels()
        names = [n for n in ("R", "G", "B", "A") if n in channels]
        return np.stack([channels[n].pixels.astype(np.float32) for n in names], axis=-1)


def read_pillow(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("RGB") if im.mode == "YCbCr" else im)


def read_heif(path: Path) -> np.ndarray:
    import pillow_heif

    heif = pillow_heif.open_heif(str(path), convert_hdr_to_8bit=False)
    return np.asarray(heif)


def read_imagecodecs(path: Path) -> np.ndarray:
    data = path.read_bytes()
    if path.suffix == ".dds":
        return imagecodecs.dds_decode(data)
    if path.suffix == ".png":
        return imagecodecs.png_decode(data)
    return imagecodecs.tiff_decode(data)


def compare(ours: np.ndarray, theirs: np.ndarray) -> str:
    theirs = np.asarray(theirs)
    if theirs.ndim == 2:
        theirs = theirs[..., None]
    while theirs.ndim > 3:
        theirs = theirs[0]
    if theirs.shape[0] == ours.shape[2] and theirs.shape[1:] == ours.shape[:2]:
        theirs = theirs.transpose(1, 2, 0)
    if theirs.shape[:2] != ours.shape[:2]:
        return f"shape {theirs.shape} vs ours {ours.shape}"
    channels = min(theirs.shape[2], ours.shape[2])
    a = ours[..., :channels].astype(np.float64)
    b = theirs[..., :channels].astype(np.float64)
    diff = np.abs(a - b)
    return f"max {diff.max():.6g} mean {diff.mean():.3g} ch {theirs.shape[2]}/{ours.shape[2]}"


def write_exr(root: Path) -> None:
    root.mkdir(parents=True, exist_ok=True)
    h, w = 141, 203
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    rgba = np.stack([x / w * 3, y / h * 2 + 0.1, ((x * 7 + y * 13) % 97) / 40, (x + y) / (w + h)], -1)
    names = ["NO", "RLE", "ZIPS", "ZIP", "PIZ", "PXR24", "B44", "B44A", "DWAA", "DWAB"]
    for name in names:
        for dtype, depth in ((np.float16, "half"), (np.float32, "float")):
            for tiled in (False, True):
                header = {"compression": getattr(OpenEXR, f"{name}_COMPRESSION")}
                if tiled:
                    tiles = OpenEXR.TileDescription()
                    tiles.xSize, tiles.ySize = 32, 48
                    tiles.mode, tiles.roundingMode = OpenEXR.ONE_LEVEL, OpenEXR.ROUND_DOWN
                    header["type"], header["tiles"] = OpenEXR.tiledimage, tiles
                channels = {c: rgba[..., i].astype(dtype) for i, c in enumerate("RGBA")}
                path = root / f"ref_{'tile' if tiled else 'scan'}_{depth}_{name.lower()}.exr"
                with OpenEXR.File(header, channels) as f:
                    f.write(str(path))


def write_tiff(root: Path) -> None:
    import tifffile

    root.mkdir(parents=True, exist_ok=True)
    h, w = 37, 61
    y, x = np.mgrid[0:h, 0:w]
    rgb = np.stack([x * 255 // w, y * 255 // h, (x * 7 + y * 13) % 256], -1).astype(np.uint8)
    planes = np.ascontiguousarray(rgb.transpose(2, 0, 1))
    files = {
        "ycbcr_contig.tif": (rgb, {"photometric": "ycbcr"}),
        "rgb_planar_jpeg.tif": (planes, {"photometric": "rgb", "planarconfig": "separate", "compression": "jpeg"}),
        "rgb_planar_jpeg_strips.tif": (
            planes,
            {"photometric": "rgb", "planarconfig": "separate", "compression": "jpeg", "rowsperstrip": 16},
        ),
        "ycbcr_jpeg.tif": (rgb, {"photometric": "ycbcr", "compression": "jpeg"}),
        "ycbcr_planar.tif": (planes, {"photometric": "ycbcr", "planarconfig": "separate"}),
        "ycbcr_rbw.tif": (
            rgb,
            {"photometric": "ycbcr", "extratags": [(532, 5, 6, [16, 1, 235, 1, 128, 1, 240, 1, 128, 1, 240, 1], True)]},
        ),
        "gray_rbw.tif": (
            rgb[..., 0].copy(),
            {"photometric": "minisblack", "extratags": [(532, 5, 2, [16, 1, 235, 1], True)]},
        ),
        "rgb_rbw.tif": (rgb, {"photometric": "rgb", "extratags": [(532, 5, 6, [16, 1, 235, 1] * 3, True)]}),
    }
    for name, (data, options) in files.items():
        tifffile.imwrite(root / name, data, **options)


def main() -> None:
    mode, root = sys.argv[1], Path(sys.argv[2])
    if mode == "write-exr":
        return write_exr(root)
    if mode == "write-tiff":
        return write_tiff(root)
    failures = 0
    for line in (root / "manifest.tsv").read_text().splitlines():
        name, kind, w, h, c = line.split("\t")
        dtype = {"f32": np.float32, "u16": np.uint16, "u8": np.uint8}[kind]
        ours = np.fromfile(root / f"{name}.ours", dtype=dtype).reshape(int(h), int(w), int(c))
        path = root / name
        readers = {
            "exr": [("OpenEXR", read_exr)],
            "heif": [("libheif", read_heif)],
            "dds": [("imagecodecs", read_imagecodecs), ("Pillow", read_pillow)],
        }.get(path.suffix[1:], [("imagecodecs", read_imagecodecs), ("Pillow", read_pillow)])
        for reader, read in readers:
            try:
                result = compare(ours, read(path))
            except Exception as error:
                result = f"FAILED {type(error).__name__}: {error}"
                failures += 1
            print(f"{name}\t{reader}\t{result}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
