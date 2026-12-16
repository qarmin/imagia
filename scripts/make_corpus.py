"""Generates test files in every format we can produce from the (metadata-free) photos in corpuss/.

Small files (default 61x37 and 64x48) go to tests/corpus/<format>/ and are committed together with manifest.tsv, which
records what each file must decode to. Large files for benchmarks (--bench) go to tmp/bench_corpus/ and are not
committed. Missing external tools are skipped and reported at the end, never silently.

Missing channels are invented (radial alpha gradient, 10/12/16-bit values widened from 8 bit), images are shrunk
with a box filter, so nothing recognisable remains.

Usage: python3 -I scripts/make_corpus.py [--bench] [--only FORMAT_SUBSTRING]
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from functools import cache
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SOURCES = ROOT / "corpuss"
TOOLS: dict[str, bool] = {}

LOCAL_TOOLS = ROOT / "tmp" / "tools" / "ljt" / "bin"
if LOCAL_TOOLS.is_dir():
    os.environ["PATH"] = f"{LOCAL_TOOLS}{os.pathsep}{os.environ['PATH']}"


def have(tool: str) -> bool:
    if tool not in TOOLS:
        TOOLS[tool] = shutil.which(tool) is not None
    return TOOLS[tool]


def run(*cmd: str) -> None:
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


@cache
def ffmpeg_encoders() -> str:
    if not have("ffmpeg"):
        return ""
    return subprocess.run(["ffmpeg", "-hide_banner", "-encoders"], capture_output=True, text=True).stdout


def have_encoder(name: str) -> bool:
    return f" {name} " in ffmpeg_encoders()


def radial_alpha(size) -> Image.Image:
    w, h = size
    a = Image.radial_gradient("L").resize(size)
    return Image.eval(a, lambda v: 255 - v)


class Master:
    """One shrunk source photo in every pixel layout the writers need, saved as lossless PNG/PPM files."""

    def __init__(self, source: Path, index: int, size, workdir: Path):
        self.size = size
        self.name = f"src{index:02d}"
        rgb = Image.open(source).convert("RGB")
        rgb.draft("RGB", (size[0] * 2, size[1] * 2))
        self.rgb = rgb.resize(size, Image.BOX)
        self.gray = self.rgb.convert("L")
        alpha = radial_alpha(size)
        self.rgba = self.rgb.copy()
        self.rgba.putalpha(alpha)
        self.gray_alpha = self.gray.copy()
        self.gray_alpha.putalpha(alpha)
        self.workdir = workdir
        self.files = {}
        for key, im in (("rgb", self.rgb), ("gray", self.gray), ("rgba", self.rgba), ("graya", self.gray_alpha)):
            path = workdir / f"{self.name}_{key}.png"
            im.save(path)
            self.files[key] = path
        self.png16 = {}
        prefixes = {"gray": "", "graya": "PNG64:", "rgb": "PNG48:", "rgba": "PNG64:"}
        for key, prefix in prefixes.items():
            path = workdir / f"{self.name}_{key}_16.png"
            run("magick", str(self.files[key]), "-depth", "16", "-define", "png:bit-depth=16", f"{prefix}{path}")
            self.png16[key] = path

    def tag(self) -> str:
        return f"{self.name}-{self.size[0]}x{self.size[1]}"


class Output:
    def __init__(self, root: Path, small: bool):
        self.root = root
        self.small = small
        self.rows = []
        self.skipped = {}

    def path(self, fmt: str, name: str, ext: str) -> Path:
        d = self.root / fmt
        d.mkdir(parents=True, exist_ok=True)
        return d / f"{name}.{ext}"

    def record(self, fmt: str, path: Path, width: int, height: int, channels: int, bits: int):
        if fmt in ("avif", "heif") and bits > 8:
            bits = 16
        self.rows.append((str(path.relative_to(self.root)), fmt, width, height, channels, bits))

    def skip(self, fmt: str, why: str):
        self.skipped.setdefault(fmt, why)


def scrub_png(data: bytes) -> bytes:
    """Drops tIME and the date:* text chunks ImageMagick adds, so regenerating gives the same bytes."""
    out, at = [data[:8]], 8
    while at + 12 <= len(data):
        n = int.from_bytes(data[at : at + 4], "big")
        kind, body = data[at + 4 : at + 8], data[at + 8 : at + 8 + n]
        keep = kind != b"tIME" and not (kind in (b"tEXt", b"zTXt", b"iTXt") and body.startswith(b"date:"))
        if keep:
            out.append(data[at : at + 12 + n])
        at += 12 + n
    return b"".join(out)


def scrub_exr(data: bytes) -> bytes:
    """Overwrites the oiiotool history, software and capture date (with paths and the time) in place."""
    out = bytearray(data)
    at = 8
    while at < len(out) and out[at] != 0:
        name_end = out.index(0, at)
        name = bytes(out[at:name_end])
        type_end = out.index(0, name_end + 1)
        size = int.from_bytes(out[type_end + 1 : type_end + 5], "little")
        start = type_end + 5
        if name in (b"Exif:ImageHistory", b"Software", b"capDate", b"DateTimeOriginal") or name.startswith(b"date:"):
            out[start : start + size] = b"-" * size
        at = start + size
    return bytes(out)


def scrub_isobmff(data: bytes) -> bytes:
    """Zeroes the creation and modification times of movie, track and media headers."""
    out = bytearray(data)

    def walk(start, end):
        at = start
        while at + 8 <= end:
            size = int.from_bytes(out[at : at + 4], "big")
            kind = bytes(out[at + 4 : at + 8])
            if size < 8 or at + size > end:
                return
            if kind in (b"moov", b"trak", b"mdia"):
                walk(at + 8, at + size)
            elif kind in (b"mvhd", b"tkhd", b"mdhd"):
                version = out[at + 8]
                width = 8 if version == 1 else 4
                out[at + 12 : at + 12 + 2 * width] = bytes(2 * width)
            at += size

    walk(0, len(out))
    return bytes(out)


PATH_NEEDLES: list[bytes] = [str(ROOT).encode()]


def scrub_miff(data: bytes) -> bytes:
    """Drops the date:* properties ImageMagick stamps into the header (the header ends at ':' and Ctrl-Z)."""
    end = data.find(b":\x1a")
    if end < 0:
        return data
    header = re.sub(rb"date:[a-z]+=[^\n ]*\n?", b"", data[:end])
    return header + data[end:]


def scrub_film_header(data: bytes) -> bytes:
    """Fixes the creation dates and times DPX and Cineon headers carry (the first 2048 bytes are header)."""
    head = re.sub(rb"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}", b"1970-01-01T00:00:00", data[:2048])
    head = re.sub(rb"(?<![\d:])\d{4}:\d{2}:\d{2}(?![\d:])", b"1970:01:01", head)
    head = re.sub(rb"(?<![\d:])\d{2}:\d{2}:\d{2}(?![\d:])", b"00:00:00", head)
    return head + data[2048:]


def scrub(path: Path):
    data = path.read_bytes()
    for needle in PATH_NEEDLES:
        data = data.replace(needle, b"." * len(needle))
    if data.startswith(b"\x89PNG"):
        new = scrub_png(data)
    elif data.startswith(b"v/1\x01"):
        new = scrub_exr(data)
    elif data[:4] in (b"SDPX", b"XPDS", b"\x80\x2a\x5f\xd7", b"\xd7\x5f\x2a\x80"):
        new = scrub_film_header(data)
    elif data.startswith(b"id=ImageMagick"):
        new = scrub_miff(data)
    elif data[4:8] == b"ftyp":
        new = scrub_isobmff(data)
    else:
        new = data
    if new != path.read_bytes():
        path.write_bytes(new)


def gen_pillow(out: Output, m: Master):
    t = m.tag()
    w, h = m.size

    def save(fmt, name, ext, image, channels, bits=8, **kwargs):
        p = out.path(fmt, f"{t}-{name}", ext)
        try:
            image.save(p, **kwargs)
        except (ValueError, OSError, KeyError) as e:
            out.skip(f"{fmt}/{name}", f"Pillow: {e}")
            p.unlink(missing_ok=True)
            return
        out.record(fmt, p, w, h, channels, bits)

    for sub, label in ((0, "444"), (1, "422"), (2, "420")):
        save("jpeg", f"{label}-q90", "jpg", m.rgb, 3, subsampling=sub, quality=90)
    save("jpeg", "420-q50-progressive", "jpg", m.rgb, 3, subsampling=2, quality=50, progressive=True)
    save(
        "jpeg",
        "444-q95-progressive-optimized",
        "jpg",
        m.rgb,
        3,
        subsampling=0,
        quality=95,
        progressive=True,
        optimize=True,
    )
    save("jpeg", "420-restart-rows", "jpg", m.rgb, 3, subsampling=2, quality=85, restart_marker_rows=1)
    save("jpeg", "gray-q90", "jpg", m.gray, 1, quality=90)
    save("jpeg", "gray-progressive", "jpg", m.gray, 1, quality=75, progressive=True)
    save("jpeg", "cmyk", "jpg", m.rgb.convert("CMYK"), 4, quality=90)
    save("jpeg", "420-q10-qtables-standard", "jpg", m.rgb, 3, subsampling=2, quality=10)
    save("jpeg", "444-q100", "jpg", m.rgb, 3, subsampling=0, quality=100)

    save("png", "rgb", "png", m.rgb, 3)
    save("png", "rgba", "png", m.rgba, 4)
    save("png", "gray", "png", m.gray, 1)
    save("png", "graya", "png", m.gray_alpha, 2)
    save("png", "palette", "png", m.rgb.quantize(64), 3)
    save("png", "palette-transparent", "png", m.rgba.quantize(32, method=Image.FASTOCTREE), 4)
    save("png", "gray1bit", "png", m.gray.convert("1"), 1, 1)
    save("png", "gray16", "png", Image.open(m.png16["gray"]), 1, 16)
    save("png", "rgb-optimized", "png", m.rgb, 3, optimize=True, compress_level=9)

    save("webp", "lossy-q80", "webp", m.rgb, 3, quality=80)
    save("webp", "lossy-alpha", "webp", m.rgba, 4, quality=75)
    save("webp", "lossless", "webp", m.rgb, 3, lossless=True)
    save("webp", "lossless-alpha", "webp", m.rgba, 4, lossless=True)
    save("webp", "lossy-gray-as-rgb", "webp", m.gray.convert("RGB"), 3, quality=60, method=6)

    for comp in ("raw", "tiff_lzw", "packbits", "tiff_adobe_deflate", "tiff_deflate", "jpeg"):
        save("tiff", f"rgb-{comp}", "tif", m.rgb, 3, compression=comp)
    save("tiff", "gray-lzw", "tif", m.gray, 1, compression="tiff_lzw")
    save("tiff", "gray1bit-ccitt-g4", "tif", m.gray.convert("1"), 1, 1, compression="group4")
    save("tiff", "rgba-lzw", "tif", m.rgba, 4, compression="tiff_lzw")
    save("tiff", "gray16-lzw", "tif", Image.open(m.png16["gray"]), 1, 16, compression="tiff_lzw")
    save("tiff", "palette", "tif", m.rgb.quantize(256), 3)

    save("gif", "palette", "gif", m.rgb.quantize(128), 3)
    save("bmp", "rgb24", "bmp", m.rgb, 3)
    save("bmp", "rgba32", "bmp", m.rgba, 4)
    save("bmp", "gray8-palette", "bmp", m.gray, 1)
    save("bmp", "palette-4bit", "bmp", m.rgb.quantize(16), 3)
    save("bmp", "mono-1bit", "bmp", m.gray.convert("1"), 1, 1)
    save("tga", "rgb-rle", "tga", m.rgb, 3, compression="tga_rle")
    save("tga", "gray", "tga", m.gray, 1)
    save("ico", "rgba", "ico", m.rgba.resize((min(w, 256), min(h, 256))), 4, sizes=[(min(w, 256), min(h, 256))])
    save("tiff", "gray-1bit", "tif", m.gray.convert("1"), 1, 1, compression="raw")
    save("png", "rgb-trns", "png", m.rgb, 4, transparency=tuple(m.rgb.getpixel((0, 0))))
    save("pcx", "rgb", "pcx", m.rgb, 3)
    save("pcx", "gray", "pcx", m.gray, 1)
    save("pnm", "ppm-binary", "ppm", m.rgb, 3)
    save("pnm", "pgm-binary", "pgm", m.gray, 1)
    save("pnm", "pbm-binary", "pbm", m.gray.convert("1"), 1, 1)
    save("sgi", "rgb-rle", "sgi", m.rgb, 3)
    save("jpeg2000", "rgb-lossy", "jp2", m.rgb, 3, quality_mode="rates", quality_layers=[20])
    save("jpeg2000", "rgb-lossless", "jp2", m.rgb, 3, irreversible=False)
    save("jpeg2000", "gray-lossless", "j2k", m.gray, 1, irreversible=False)
    save("jpeg2000", "rgba-lossless", "jp2", m.rgba, 4, irreversible=False)
    save(
        "jpeg2000",
        "rgb-tiles-layers",
        "jp2",
        m.rgb,
        3,
        tile_size=(32, 32),
        quality_mode="rates",
        quality_layers=[40, 10, 3],
    )
    save("dds", "rgb-uncompressed", "dds", m.rgba, 4)


def gen_magick(out: Output, m: Master):
    if not have("magick"):
        out.skip("imagemagick formats", "magick not found")
        return
    t = m.tag()
    w, h = m.size

    def conv(fmt, name, ext, src, channels, bits, *args, prefix=""):
        p = out.path(fmt, f"{t}-{name}", ext)
        try:
            run("magick", str(src), *args, f"{prefix}{p}")
        except subprocess.CalledProcessError:
            out.skip(f"{fmt}/{name}", "magick failed")
            return
        out.record(fmt, p, w, h, channels, bits)

    conv("dds", "dxt1", "dds", m.files["rgb"], 3, 8, "-define", "dds:compression=dxt1", "-define", "dds:mipmaps=0")
    conv("dds", "dxt3", "dds", m.files["rgba"], 4, 8, "-define", "dds:compression=dxt3", "-define", "dds:mipmaps=0")
    conv("dds", "dxt5", "dds", m.files["rgba"], 4, 8, "-define", "dds:compression=dxt5", "-define", "dds:mipmaps=0")
    conv("png", "rgb16", "png", m.files["rgb"], 3, 16, "-depth", "16", prefix="PNG48:")
    conv("png", "rgba16", "png", m.files["rgba"], 4, 16, "-depth", "16", prefix="PNG64:")
    conv("png", "rgb-interlaced", "png", m.files["rgb"], 3, 8, "-interlace", "PNG")
    conv("png", "rgb-filter-none", "png", m.files["rgb"], 3, 8, "-define", "png:compression-filter=0")
    conv("png", "rgb-filter-paeth", "png", m.files["rgb"], 3, 8, "-define", "png:compression-filter=4")
    conv("tiff", "rgb16-lzw", "tif", m.files["rgb"], 3, 16, "-depth", "16", "-compress", "LZW")
    conv(
        "tiff",
        "rgb-tiled-deflate",
        "tif",
        m.files["rgb"],
        3,
        8,
        "-define",
        "tiff:tile-geometry=16x16",
        "-compress",
        "Zip",
    )
    conv("tiff", "rgb-planar", "tif", m.files["rgb"], 3, 8, "-interlace", "Plane", "-compress", "None")
    conv("tiff", "rgb-bigtiff", "tif", m.files["rgb"], 3, 8, prefix="TIFF64:")
    conv("tiff", "gray-predictor", "tif", m.files["gray"], 1, 8, "-define", "tiff:predictor=2", "-compress", "LZW")
    conv("tiff", "cmyk-lzw", "tif", m.files["rgb"], 4, 8, "-colorspace", "CMYK", "-compress", "LZW")
    conv("tiff", "rgb-jpeg", "tif", m.files["rgb"], 3, 8, "-compress", "JPEG", "-quality", "85")
    conv("tiff", "rgb-lzw-lsb-fill-order", "tif", m.files["rgb"], 3, 8, "-compress", "LZW", "-endian", "MSB")
    conv("tiff", "rgb-little-endian", "tif", m.files["rgb"], 3, 8, "-endian", "LSB", "-compress", "None")
    conv(
        "tiff",
        "gray-float32",
        "tif",
        m.files["gray"],
        1,
        32,
        "-define",
        "quantum:format=floating-point",
        "-depth",
        "32",
        "-compress",
        "None",
    )
    conv("bmp", "rgb-bmp3", "bmp", m.files["rgb"], 3, 8, prefix="BMP3:")
    conv("bmp", "rgb-rle8", "bmp", m.files["rgb"], 3, 8, "-colors", "256", "-compress", "RLE", prefix="BMP:")
    conv(
        "bmp",
        "rgb-bitfields565",
        "bmp",
        m.files["rgb"],
        3,
        8,
        "-define",
        "bmp:format=bmp4",
        "-define",
        "bmp3:alpha=false",
    )
    conv("gif", "gray", "gif", m.files["gray"], 1, 8, "-colors", "256")
    conv("gif", "rgb-interlaced", "gif", m.files["rgb"], 3, 8, "-colors", "200", "-interlace", "GIF")
    conv("hdr", "rgb-radiance", "hdr", m.files["rgb"], 3, 32)
    conv("pnm", "ppm-ascii", "ppm", m.files["rgb"], 3, 8, "-compress", "None", prefix="PPM:")
    conv("pnm", "ppm-16bit", "ppm", m.files["rgb"], 3, 16, "-depth", "16")
    conv("pnm", "pgm-16bit", "pgm", m.files["gray"], 1, 16, "-depth", "16")
    conv(
        "pnm",
        "pfm-gray-float",
        "pfm",
        m.files["gray"],
        1,
        32,
        "-depth",
        "32",
        "-define",
        "quantum:format=floating-point",
    )
    conv(
        "png",
        "gray2bit",
        "png",
        m.files["gray"],
        1,
        2,
        "-depth",
        "2",
        "-define",
        "png:bit-depth=2",
        "-define",
        "png:color-type=0",
    )
    conv(
        "png",
        "gray4bit",
        "png",
        m.files["gray"],
        1,
        4,
        "-depth",
        "4",
        "-define",
        "png:bit-depth=4",
        "-define",
        "png:color-type=0",
    )
    conv(
        "png",
        "palette4bit",
        "png",
        m.files["rgb"],
        3,
        8,
        "-colors",
        "16",
        "-define",
        "png:bit-depth=4",
        "-define",
        "png:color-type=3",
        prefix="PNG8:",
    )
    conv(
        "png",
        "palette-trns",
        "png",
        m.files["rgba"],
        4,
        8,
        "-colors",
        "64",
        "-define",
        "png:color-type=3",
        prefix="PNG8:",
    )
    conv(
        "png", "rgba16-interlaced", "png", m.files["rgba"], 4, 16, "-depth", "16", "-interlace", "PNG", prefix="PNG64:"
    )
    conv(
        "png",
        "gray16-interlaced",
        "png",
        m.files["gray"],
        1,
        16,
        "-depth",
        "16",
        "-interlace",
        "PNG",
        "-define",
        "png:bit-depth=16",
    )
    conv("tiff", "gray-g4", "tif", m.files["gray"], 1, 1, "-monochrome", "-compress", "Group4")
    conv("tiff", "gray-g3", "tif", m.files["gray"], 1, 1, "-monochrome", "-compress", "Fax")
    conv("tiff", "gray-packbits", "tif", m.files["gray"], 1, 8, "-compress", "RLE")
    conv("tiff", "rgb-zip-predictor", "tif", m.files["rgb"], 3, 8, "-compress", "Zip", "-define", "tiff:predictor=2")
    conv(
        "tiff",
        "rgb16-zip-predictor",
        "tif",
        m.files["rgb"],
        3,
        16,
        "-depth",
        "16",
        "-compress",
        "Zip",
        "-define",
        "tiff:predictor=2",
    )
    conv("tiff", "rgba-assoc-alpha", "tif", m.files["rgba"], 4, 8, "-compress", "LZW")
    conv("tiff", "gray-4bit", "tif", m.files["gray"], 1, 4, "-depth", "4", "-compress", "None")
    conv("tiff", "gray-32bit", "tif", m.files["gray"], 1, 32, "-depth", "32", "-compress", "None")
    conv("tiff", "rgb-lab", "tif", m.files["rgb"], 3, 8, "-colorspace", "Lab", "-compress", "None")
    conv(
        "tiff", "rgb-strips-rows1", "tif", m.files["rgb"], 3, 8, "-define", "tiff:rows-per-strip=1", "-compress", "LZW"
    )
    conv(
        "tiff",
        "rgb-jpeg-ycbcr",
        "tif",
        m.files["rgb"],
        3,
        8,
        "-compress",
        "JPEG",
        "-sampling-factor",
        "2x2",
        "-quality",
        "80",
    )
    conv(
        "tiff",
        "rgb-lzw-bigendian16",
        "tif",
        m.files["rgb"],
        3,
        16,
        "-depth",
        "16",
        "-endian",
        "MSB",
        "-compress",
        "LZW",
    )
    conv(
        "pnm", "pfm-rgb-float", "pfm", m.files["rgb"], 3, 32, "-depth", "32", "-define", "quantum:format=floating-point"
    )
    conv("qoi", "rgb", "qoi", m.files["rgb"], 3, 8)
    conv("qoi", "rgba", "qoi", m.files["rgba"], 4, 8)
    conv("farbfeld", "rgba16", "ff", m.files["rgba"], 4, 16)
    conv("tga", "rgba", "tga", m.files["rgba"], 4, 8)
    conv("tga", "rgb-rle", "tga", m.files["rgb"], 3, 8, "-compress", "RLE")
    conv("dpx", "rgb10", "dpx", m.files["rgb"], 3, 10, "-depth", "10")
    conv("dpx", "rgb16", "dpx", m.files["rgb"], 3, 16, "-depth", "16")
    conv("mtv", "rgb", "mtv", m.files["rgb"], 3, 8)
    conv("viff", "rgb", "xv", m.files["rgb"], 3, 8)
    conv("viff", "rgba", "xv", m.files["rgba"], 4, 8)
    conv("viff", "palette", "xv", m.files["rgb"], 3, 8, "-colors", "16", prefix="VIFF:")
    conv("dcx", "two-pages", "dcx", m.files["rgb"], 3, 8)
    conv("cineon", "rgb8", "cin", m.files["rgb"], 3, 8, "-depth", "8")
    conv("cineon", "rgb10", "cin", m.files["rgb"], 3, 10, "-depth", "10")
    conv("cineon", "rgb12", "cin", m.files["rgb"], 3, 12, "-depth", "12")
    conv("cineon", "rgb16", "cin", m.files["rgb"], 3, 16, "-depth", "16")
    conv("cineon", "gray8", "cin", m.files["gray"], 3, 8, "-depth", "8")
    conv("cineon", "gray10", "cin", m.files["gray"], 3, 10, "-depth", "10")
    conv("cineon", "rgb12-le", "cin", m.files["rgb"], 3, 12, "-depth", "12", "-endian", "LSB")
    conv("fits", "gray16", "fits", m.files["gray"], 1, 16, "-depth", "16")
    conv("psd", "rgb", "psd", m.files["rgb"], 3, 8)
    conv("psd", "rgba", "psd", m.files["rgba"], 4, 8)
    conv("sun", "rgb-rasterfile", "ras", m.files["rgb"], 3, 8)
    conv("sun", "rgb-rle", "ras", m.files["rgb"], 3, 8, "-compress", "RLE")
    conv("pix", "rgb", "pix", m.files["rgb"], 3, 8)
    conv("miff", "rgb-rle", "miff", m.files["rgb"], 3, 8, "-compress", "RLE")
    conv("dpx", "rgb12", "dpx", m.files["rgb"], 3, 12, "-depth", "12")
    conv("bmp", "palette-rle8", "bmp", m.files["rgb"], 3, 8, "-colors", "64", "-compress", "RLE")
    conv("xpm", "palette", "xpm", m.files["rgb"], 3, 8, "-colors", "32")
    conv("xpm", "colors256", "xpm", m.files["rgb"], 3, 8, "-colors", "256")
    conv("xpm", "rgba-transparent", "xpm", m.files["rgba"], 4, 8, "-colors", "64")
    conv("xwd", "rgb-magick", "xwd", m.files["rgb"], 3, 8)
    conv("xwd", "palette-magick", "xwd", m.files["rgb"], 3, 8, "-colors", "64", "-type", "Palette")
    conv("xwd", "gray-magick", "xwd", m.files["gray"], 1, 8)
    conv("xbm", "mono", "xbm", m.files["gray"], 1, 1, "-monochrome")
    conv("wbmp", "mono", "wbmp", m.files["gray"], 1, 1, "-monochrome")
    conv("pnm", "pam-rgba", "pam", m.files["rgba"], 4, 8)
    conv("avs", "rgba", "avs", m.files["rgba"], 4, 8)
    conv("miff", "rgb16", "miff", m.files["rgb"], 3, 16, "-depth", "16")
    conv("bmp", "rgb-rle4", "bmp", m.files["rgb"], 3, 8, "-colors", "16", "-compress", "RLE", prefix="BMP:")
    conv("bmp", "rgb555", "bmp", m.files["rgb"], 3, 8, "-define", "bmp:subtype=RGB555")
    conv("bmp", "rgb565", "bmp", m.files["rgb"], 3, 8, "-define", "bmp:subtype=RGB565")
    conv("bmp", "argb4444", "bmp", m.files["rgba"], 4, 8, "-define", "bmp:subtype=ARGB4444")
    conv("bmp", "bmp2-os2", "bmp", m.files["rgb"], 3, 8, "-colors", "256", prefix="BMP2:")
    conv("bmp", "rgba-v5", "bmp", m.files["rgba"], 4, 8, "-define", "bmp:format=bmp5")
    conv("gif", "gif87", "gif", m.files["rgb"], 3, 8, "-colors", "100", prefix="GIF87:")
    conv("gif", "rgba-transparent", "gif", m.files["rgba"], 4, 8, "-colors", "64")
    conv("tga", "gray-rle", "tga", m.files["gray"], 1, 8, "-compress", "RLE")
    conv("tga", "palette", "tga", m.files["rgb"], 3, 8, "-colors", "64", "-type", "Palette")
    conv("tga", "rgba-rle", "tga", m.files["rgba"], 4, 8, "-compress", "RLE")
    conv("pcx", "palette16", "pcx", m.files["rgb"], 3, 8, "-colors", "16")
    conv("pcx", "rgba", "pcx", m.files["rgba"], 4, 8)
    conv("pcx", "mono", "pcx", m.files["gray"], 1, 1, "-monochrome")
    conv("sgi", "gray16", "sgi", m.files["gray"], 1, 16, "-depth", "16")
    conv("sgi", "rgba-uncompressed", "sgi", m.files["rgba"], 4, 8, "-compress", "None")
    conv("sun", "rgb-rle", "ras", m.files["rgb"], 3, 8, "-compress", "RLE")
    conv("sun", "mono", "ras", m.files["gray"], 1, 1, "-monochrome")
    conv("sun", "palette", "ras", m.files["rgb"], 3, 8, "-colors", "64", "-type", "Palette")
    conv("pnm", "pgm-ascii", "pgm", m.files["gray"], 1, 8, "-compress", "None", prefix="PGM:")
    conv("pnm", "pbm-ascii", "pbm", m.files["gray"], 1, 1, "-monochrome", "-compress", "None", prefix="PBM:")
    conv("pnm", "ppm-maxval-100", "ppm", m.files["rgb"], 3, 7, "-depth", "7")
    conv("dpx", "gray8", "dpx", m.files["gray"], 1, 8)
    conv("dpx", "rgba8", "dpx", m.files["rgba"], 4, 8)
    conv("psd", "gray", "psd", m.files["gray"], 1, 8)
    conv("psd", "rgb16", "psd", m.files["rgb"], 3, 16, "-depth", "16")
    conv("fits", "gray8", "fits", m.files["gray"], 1, 8)
    conv("miff", "rgba8", "miff", m.files["rgba"], 4, 8)
    conv("miff", "rgb-zip", "miff", m.files["rgb"], 3, 8, "-compress", "Zip")
    conv("miff", "rgba16-zip", "miff", m.files["rgba"], 4, 16, "-depth", "16", "-compress", "Zip")
    conv("miff", "gray-zip", "miff", m.files["gray"], 1, 8, "-compress", "Zip")
    conv("miff", "palette-zip", "miff", m.files["rgb"], 3, 8, "-colors", "64", "-type", "Palette", "-compress", "Zip")
    conv("miff", "palette-256", "miff", m.files["rgb"], 3, 8, "-colors", "200", "-type", "Palette")
    conv("avs", "rgb", "avs", m.files["rgb"], 4, 8)


def gen_ffmpeg(out: Output, m: Master):
    if not have("ffmpeg"):
        out.skip("ffmpeg formats", "ffmpeg not found")
        return
    t = m.tag()
    w, h = m.size
    src = m.files["rgb"]

    def ff(fmt, name, ext, encoder, channels, bits, *args, enc_name=None, source=None, pix=None):
        if enc_name and not have_encoder(enc_name):
            out.skip(f"{fmt}/{name}", f"ffmpeg has no {enc_name}")
            return
        p = out.path(fmt, f"{t}-{name}", ext)
        cmd = ["ffmpeg", "-y", "-v", "error", "-i", str(source or src)]
        if pix:
            cmd += ["-pix_fmt", pix]
        cmd += list(args) + [str(p)]
        try:
            run(*cmd)
        except subprocess.CalledProcessError:
            out.skip(f"{fmt}/{name}", "ffmpeg failed")
            if p.exists():
                p.unlink()
            return
        out.record(fmt, p, w, h, channels, bits)

    ff(
        "avif",
        "libaom-420-8bit",
        "avif",
        None,
        3,
        8,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "30",
        enc_name="libaom-av1",
        pix="yuv420p",
    )
    ff(
        "avif",
        "libaom-444-8bit",
        "avif",
        None,
        3,
        8,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "20",
        enc_name="libaom-av1",
        pix="yuv444p",
    )
    ff(
        "avif",
        "libaom-420-10bit",
        "avif",
        None,
        3,
        10,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "30",
        enc_name="libaom-av1",
        pix="yuv420p10le",
    )
    ff(
        "avif",
        "libaom-gray",
        "avif",
        None,
        1,
        8,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "25",
        enc_name="libaom-av1",
        pix="gray",
        source=m.files["gray"],
    )
    ff(
        "avif",
        "libaom-alpha",
        "avif",
        None,
        4,
        8,
        "-c:v",
        "libaom-av1",
        "-still-picture",
        "1",
        "-crf",
        "30",
        enc_name="libaom-av1",
        pix="yuva420p",
        source=m.files["rgba"],
    )
    ff("avif", "svtav1-420", "avif", None, 3, 8, "-c:v", "libsvtav1", "-crf", "35", enc_name="libsvtav1", pix="yuv420p")
    ff("avif", "rav1e-420", "avif", None, 3, 8, "-c:v", "librav1e", "-qp", "100", enc_name="librav1e", pix="yuv420p")
    ff("webp", "ffmpeg-lossy", "webp", None, 3, 8, "-c:v", "libwebp", "-quality", "70", enc_name="libwebp")
    ff(
        "webp",
        "ffmpeg-lossless-alpha",
        "webp",
        None,
        4,
        8,
        "-c:v",
        "libwebp",
        "-lossless",
        "1",
        enc_name="libwebp",
        source=m.files["rgba"],
    )
    ff("jxl", "lossless", "jxl", None, 3, 8, "-c:v", "libjxl", "-distance", "0", enc_name="libjxl")
    ff("jxl", "lossy-d1", "jxl", None, 3, 8, "-c:v", "libjxl", "-distance", "1", enc_name="libjxl")
    ff(
        "jxl",
        "lossy-d3-effort3",
        "jxl",
        None,
        3,
        8,
        "-c:v",
        "libjxl",
        "-distance",
        "3",
        "-effort",
        "3",
        enc_name="libjxl",
    )
    ff(
        "jxl",
        "lossless-alpha",
        "jxl",
        None,
        4,
        8,
        "-c:v",
        "libjxl",
        "-distance",
        "0",
        enc_name="libjxl",
        source=m.files["rgba"],
    )
    ff(
        "jxl",
        "gray-lossless",
        "jxl",
        None,
        1,
        8,
        "-c:v",
        "libjxl",
        "-distance",
        "0",
        enc_name="libjxl",
        source=m.files["gray"],
        pix="gray",
    )
    ff(
        "jxl",
        "lossless-16bit",
        "jxl",
        None,
        3,
        16,
        "-c:v",
        "libjxl",
        "-distance",
        "0",
        enc_name="libjxl",
        source=m.png16["rgb"],
        pix="rgb48le",
    )
    ff("jpeg2000", "ffmpeg-jpeg2000-lossless", "jp2", None, 3, 8, "-c:v", "jpeg2000", "-pred", "1", enc_name="jpeg2000")
    ff("jpeg-ls", "ffmpeg-lossless-rgb", "jls", None, 3, 8, "-c:v", "jpegls", enc_name="jpegls")
    ff(
        "jpeg-ls",
        "ffmpeg-near-lossless-gray",
        "jls",
        None,
        1,
        8,
        "-c:v",
        "jpegls",
        "-pred",
        "2",
        enc_name="jpegls",
        source=m.files["gray"],
        pix="gray",
    )
    ff("jpeg-lossless", "ffmpeg-ljpeg-rgb", "ljpg", None, 3, 8, "-c:v", "ljpeg", enc_name="ljpeg", pix="bgr24")
    ff("exr", "half-rgb", "exr", None, 3, 16, "-c:v", "exr", "-format", "half", enc_name="exr")
    ff(
        "exr",
        "float-rgb-zip16",
        "exr",
        None,
        3,
        32,
        "-c:v",
        "exr",
        "-format",
        "float",
        "-compression",
        "zip16",
        enc_name="exr",
    )
    ff(
        "exr",
        "half-rgb-none",
        "exr",
        None,
        3,
        16,
        "-c:v",
        "exr",
        "-format",
        "half",
        "-compression",
        "none",
        enc_name="exr",
    )
    ff(
        "exr",
        "half-rgb-zip1",
        "exr",
        None,
        3,
        16,
        "-c:v",
        "exr",
        "-format",
        "half",
        "-compression",
        "zip1",
        enc_name="exr",
    )
    ff(
        "exr",
        "float-rgba-rle",
        "exr",
        None,
        4,
        32,
        "-c:v",
        "exr",
        "-format",
        "float",
        "-compression",
        "rle",
        enc_name="exr",
        source=m.files["rgba"],
    )
    ff(
        "exr",
        "half-rgba-rle",
        "exr",
        None,
        4,
        16,
        "-c:v",
        "exr",
        "-format",
        "half",
        "-compression",
        "rle",
        enc_name="exr",
        source=m.files["rgba"],
    )
    ff("hdr", "radiance-ffmpeg", "hdr", None, 3, 32, "-c:v", "hdr", enc_name="hdr")
    ff("qoi", "ffmpeg-rgba", "qoi", None, 4, 8, "-c:v", "qoi", enc_name="qoi", source=m.files["rgba"])
    ff("dpx", "rgb10-ffmpeg", "dpx", None, 3, 10, "-c:v", "dpx", enc_name="dpx", pix="gbrp10le")
    ff("fits", "gray-ffmpeg", "fits", None, 1, 8, "-c:v", "fits", enc_name="fits", source=m.files["gray"], pix="gray")
    ff("sgi", "rgb-ffmpeg", "sgi", None, 3, 8, "-c:v", "sgi", enc_name="sgi")
    ff("xwd", "rgb", "xwd", None, 3, 8, "-c:v", "xwd", enc_name="xwd", pix="rgb24")


def gen_cli(out: Output, m: Master):
    t = m.tag()
    w, h = m.size

    def cli(fmt, name, ext, tool, cmdfn, channels, bits):
        if not have(tool):
            out.skip(f"{fmt}/{name}", f"{tool} not installed")
            return
        p = out.path(fmt, f"{t}-{name}", ext)
        try:
            run(*cmdfn(p))
        except subprocess.CalledProcessError:
            out.skip(f"{fmt}/{name}", f"{tool} failed")
            if p.exists():
                p.unlink()
            return
        out.record(fmt, p, w, h, channels, bits)

    rgb, gray, rgba = m.files["rgb"], m.files["gray"], m.files["rgba"]
    cli(
        "avif",
        "avifenc-420-q60",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "-q", "60", "-y", "420", str(rgb), str(p)],
        3,
        8,
    )
    cli("avif", "avifenc-444-lossless", "avif", "avifenc", lambda p: ["avifenc", "--lossless", str(rgb), str(p)], 3, 8)
    cli(
        "avif",
        "avifenc-422-10bit",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "-d", "10", "-y", "422", "-q", "50", str(rgb), str(p)],
        3,
        10,
    )
    cli(
        "avif",
        "avifenc-12bit",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "-d", "12", "-q", "50", str(rgb), str(p)],
        3,
        12,
    )
    cli("avif", "avifenc-alpha", "avif", "avifenc", lambda p: ["avifenc", "-q", "60", str(rgba), str(p)], 4, 8)
    cli(
        "avif",
        "avifenc-gray-yuv400",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "-y", "400", "-q", "60", str(gray), str(p)],
        1,
        8,
    )
    cli(
        "avif",
        "avifenc-bt2020-pq-10bit",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "-d", "10", "--cicp", "9/16/9", "-q", "50", str(rgb), str(p)],
        3,
        10,
    )
    cli(
        "avif",
        "avifenc-matrix-identity",
        "avif",
        "avifenc",
        lambda p: ["avifenc", "--cicp", "1/13/0", "-y", "444", "-q", "70", str(rgb), str(p)],
        3,
        8,
    )
    cli(
        "heif",
        "heif-enc-hevc-420",
        "heic",
        "heif-enc",
        lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(rgb)],
        3,
        8,
    )
    cli(
        "heif", "heif-enc-hevc-lossless", "heic", "heif-enc", lambda p: ["heif-enc", "-L", "-o", str(p), str(rgb)], 3, 8
    )
    cli(
        "heif",
        "heif-enc-hevc-alpha",
        "heic",
        "heif-enc",
        lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(rgba)],
        4,
        8,
    )
    cli(
        "heif",
        "heif-enc-hevc-10bit",
        "heic",
        "heif-enc",
        lambda p: ["heif-enc", "-b", "10", "-q", "60", "-o", str(p), str(m.png16["rgb"])],
        3,
        10,
    )
    cli(
        "heif",
        "heif-enc-hevc-gray",
        "heic",
        "heif-enc",
        lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(gray)],
        1,
        8,
    )
    cli("jxl", "cjxl-lossless", "jxl", "cjxl", lambda p: ["cjxl", str(rgb), str(p), "-d", "0", "--quiet"], 3, 8)
    cli("jxl", "cjxl-d1-e9", "jxl", "cjxl", lambda p: ["cjxl", str(rgb), str(p), "-d", "1", "-e", "9", "--quiet"], 3, 8)
    cli(
        "jxl",
        "cjxl-vardct-d2-progressive",
        "jxl",
        "cjxl",
        lambda p: ["cjxl", str(rgb), str(p), "-d", "2", "-p", "--quiet"],
        3,
        8,
    )
    cli(
        "jxl",
        "cjxl-modular-alpha",
        "jxl",
        "cjxl",
        lambda p: ["cjxl", str(rgba), str(p), "-d", "0", "-m", "1", "--quiet"],
        4,
        8,
    )
    cli("jxl", "cjxl-gray", "jxl", "cjxl", lambda p: ["cjxl", str(gray), str(p), "-d", "0", "--quiet"], 1, 8)
    cli(
        "jxl",
        "cjxl-16bit-lossless",
        "jxl",
        "cjxl",
        lambda p: ["cjxl", str(m.png16["rgb"]), str(p), "-d", "0", "--quiet"],
        3,
        16,
    )
    cli(
        "jxl",
        "cjxl-lossless-jpeg-recompress",
        "jxl",
        "cjxl",
        lambda p: ["cjxl", str(m.workdir / "recompress.jpg"), str(p), "--quiet"],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-lossy-q50",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-q", "50", str(rgb), "-o", str(p)],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-near-lossless",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-near_lossless", "60", str(rgb), "-o", str(p)],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-lossy-alpha-q",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-q", "60", "-alpha_q", "50", str(rgba), "-o", str(p)],
        4,
        8,
    )
    cli(
        "webp",
        "cwebp-sharp-yuv",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-sharp_yuv", "-q", "80", str(rgb), "-o", str(p)],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-lossless-z0",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-lossless", "-z", "0", str(rgb), "-o", str(p)],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-lossless-z9-m6",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-lossless", "-z", "9", "-m", "6", str(rgb), "-o", str(p)],
        3,
        8,
    )
    cli(
        "webp",
        "cwebp-lossless-exact-alpha",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-lossless", "-exact", str(rgba), "-o", str(p)],
        4,
        8,
    )
    m.rgb.quantize(40).save(m.workdir / f"{m.name}_pal.png")
    cli(
        "webp",
        "cwebp-lossless-palette",
        "webp",
        "cwebp",
        lambda p: ["cwebp", "-quiet", "-lossless", "-z", "9", str(m.workdir / f"{m.name}_pal.png"), "-o", str(p)],
        3,
        8,
    )
    cli(
        "jpeg2000",
        "opj-rgb-lossless-rpcl",
        "j2k",
        "opj_compress",
        lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_rgb.ppm"), "-o", str(p), "-p", "RPCL"],
        3,
        8,
    )
    cli(
        "jpeg2000",
        "opj-rgb-lossy-r30-mct",
        "jp2",
        "opj_compress",
        lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_rgb.ppm"), "-o", str(p), "-r", "30", "-I"],
        3,
        8,
    )
    cli(
        "jpeg2000",
        "opj-gray-precincts",
        "j2k",
        "opj_compress",
        lambda p: [
            "opj_compress",
            "-i",
            str(m.workdir / f"{m.name}_gray.pgm"),
            "-o",
            str(p),
            "-c",
            "[32,32],[32,32]",
            "-n",
            "3",
        ],
        1,
        8,
    )
    cli(
        "jpeg2000",
        "opj-gray-16bit-lossless",
        "j2k",
        "opj_compress",
        lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_gray16.pgm"), "-o", str(p)],
        1,
        16,
    )
    cli(
        "jpeg2000",
        "opj-tiles-eph-sop",
        "j2k",
        "opj_compress",
        lambda p: [
            "opj_compress",
            "-i",
            str(m.workdir / f"{m.name}_rgb.ppm"),
            "-o",
            str(p),
            "-t",
            "32,32",
            "-EPH",
            "-SOP",
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-arithmetic", "-quality", "85", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-420-dct-float-progressive",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-dct",
            "float",
            "-progressive",
            "-sample",
            "2x2",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-sampling-1x2-440",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-sample",
            "1x2",
            "-quality",
            "80",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-sampling-4x1-411",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-sample",
            "4x1",
            "-quality",
            "80",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-restart-blocks-baseline-noopt",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-restart",
            "3",
            "-baseline",
            "-quality",
            "70",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-12bit",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-12bit-gray",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")],
        1,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-12bit-422",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-precision",
            "12",
            "-sample",
            "2x1",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-12bit-restart",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-precision",
            "12",
            "-restart",
            "3",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-12bit-progressive",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-progressive",
            "-precision",
            "12",
            "-sample",
            "2x1",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-progressive",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-progressive", "-arithmetic", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-12bit-progressive-restart",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-progressive",
            "-arithmetic",
            "-precision",
            "12",
            "-restart",
            "3",
            "-sample",
            "2x2",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-gray",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-arithmetic", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")],
        1,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-420-restart",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-arithmetic",
            "-sample",
            "2x2",
            "-restart",
            "2",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        8,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-12bit",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-arithmetic",
            "-precision",
            "12",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_rgb.ppm"),
        ],
        3,
        12,
    )
    cli(
        "jpeg",
        "cjpeg-arithmetic-12bit-gray",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-arithmetic",
            "-precision",
            "12",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_gray.pgm"),
        ],
        1,
        12,
    )
    cli(
        "jpeg-lossless",
        "cjpeg-lossless-psv1",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-lossless", "1", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")],
        3,
        8,
    )
    cli(
        "jpeg-lossless",
        "cjpeg-lossless-psv4-pt1",
        "jpg",
        "cjpeg",
        lambda p: ["cjpeg", "-lossless", "4,1", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")],
        1,
        8,
    )
    cli(
        "jpeg-lossless",
        "cjpeg-lossless-psv7-16bit",
        "jpg",
        "cjpeg",
        lambda p: [
            "cjpeg",
            "-precision",
            "16",
            "-lossless",
            "7",
            "-outfile",
            str(p),
            str(m.workdir / f"{m.name}_gray16.pgm"),
        ],
        1,
        16,
    )


def gen_more(out: Output, m: Master):
    """Further variants from the missing-variant list of docs/TODO.md: scans, progressions, layers, filters, compressions."""
    t = m.tag()
    w, h = m.size
    rgb, gray, rgba, graya = m.files["rgb"], m.files["gray"], m.files["rgba"], m.files["graya"]
    ppm = m.workdir / f"{m.name}_rgb.ppm"
    pgm = m.workdir / f"{m.name}_gray.pgm"
    pgm16 = m.workdir / f"{m.name}_gray16.pgm"

    def tool(fmt, name, ext, exe, args, channels, bits, stdout=False, size=None):
        if not have(exe):
            out.skip(f"{fmt}/{name}", f"{exe} not installed")
            return
        p = out.path(fmt, f"{t}-{name}", ext)
        cmd = [exe, *[str(a(p) if callable(a) else a) for a in args]]
        try:
            if stdout:
                with open(p, "wb") as f:
                    subprocess.run(cmd, check=True, stdout=f, stderr=subprocess.DEVNULL)
            else:
                run(*cmd)
        except subprocess.CalledProcessError:
            out.skip(f"{fmt}/{name}", f"{exe} failed")
            p.unlink(missing_ok=True)
            return
        if not p.exists() or p.stat().st_size == 0:
            out.skip(f"{fmt}/{name}", f"{exe} wrote nothing")
            p.unlink(missing_ok=True)
            return
        width, height = size or (w, h)
        out.record(fmt, p, width, height, channels, bits)

    def magick(fmt, name, ext, src, channels, bits, *args, prefix="", size=None):
        tool(fmt, name, ext, "magick", [src, *args, lambda p: f"{prefix}{p}"], channels, bits, size=size)

    scans = m.workdir / "scans.txt"
    scans.write_text(
        "0 1 2: 0 0 0 1;\n0: 1 5 0 2;\n2: 1 63 0 1;\n1: 1 63 0 1;\n0: 6 63 0 2;\n0: 1 63 2 1;\n0: 0 0 1 0;\n2: 0 0 1 0;\n1: 0 0 1 0;\n"
    )
    noninterleaved = m.workdir / "scans-baseline.txt"
    noninterleaved.write_text("0;\n1;\n2;\n")
    for q in (30, 75):
        tool(
            "jpeg",
            f"cjpeg-q{q}-optimize",
            "jpg",
            "cjpeg",
            ["-quality", q, "-optimize", "-outfile", lambda p: p, ppm],
            3,
            8,
        )
    tool(
        "jpeg", "cjpeg-scans-spectral-successive", "jpg", "cjpeg", ["-scans", scans, "-outfile", lambda p: p, ppm], 3, 8
    )
    tool(
        "jpeg",
        "cjpeg-scans-non-interleaved-baseline",
        "jpg",
        "cjpeg",
        ["-baseline", "-scans", noninterleaved, "-outfile", lambda p: p, ppm],
        3,
        8,
    )
    tool("jpeg", "cjpeg-gray-restart1", "jpg", "cjpeg", ["-restart", "1", "-outfile", lambda p: p, pgm], 1, 8)
    tool(
        "jpeg",
        "cjpeg-quality100-444-noopt",
        "jpg",
        "cjpeg",
        ["-quality", "100", "-sample", "1x1", "-baseline", "-outfile", lambda p: p, ppm],
        3,
        8,
    )
    tool("jpeg", "cjpeg-sampling-2x4", "jpg", "cjpeg", ["-sample", "2x4", "-outfile", lambda p: p, ppm], 3, 8)
    tool("jpeg", "cjpeg-rgb-adobe", "jpg", "cjpeg", ["-rgb", "-outfile", lambda p: p, ppm], 3, 8)
    tool(
        "jpeg",
        "cjpeg-12bit-444-q100",
        "jpg",
        "cjpeg",
        ["-precision", "12", "-quality", "100", "-sample", "1x1", "-outfile", lambda p: p, ppm],
        3,
        12,
    )
    for psv in (2, 3, 5, 6):
        tool(
            "jpeg-lossless",
            f"cjpeg-lossless-psv{psv}",
            "jpg",
            "cjpeg",
            ["-lossless", psv, "-outfile", lambda p: p, pgm],
            1,
            8,
        )
    tool(
        "jpeg-lossless",
        "cjpeg-lossless-psv1-restart",
        "jpg",
        "cjpeg",
        ["-lossless", "1", "-restart", "2", "-outfile", lambda p: p, pgm],
        1,
        8,
    )
    tool(
        "jpeg-lossless",
        "cjpeg-lossless-psv1-pt3-rgb",
        "jpg",
        "cjpeg",
        ["-lossless", "1,3", "-outfile", lambda p: p, ppm],
        3,
        8,
    )
    tool(
        "jpeg-lossless",
        "cjpeg-lossless-12bit-psv7",
        "jpg",
        "cjpeg",
        ["-precision", "12", "-lossless", "7", "-outfile", lambda p: p, pgm],
        1,
        12,
    )

    ppm_in = lambda p: ppm  # noqa: E731
    for name, args, ch, bits in (
        ("lrcp-layers", ["-p", "LRCP", "-r", "20,10,1"], 3, 8),
        ("rlcp", ["-p", "RLCP", "-n", "4"], 3, 8),
        ("pcrl-precincts", ["-p", "PCRL", "-c", "[16,16],[16,16],[16,16]", "-n", "3"], 3, 8),
        ("cprl-tiles-parts", ["-p", "CPRL", "-t", "32,32", "-TP", "R"], 3, 8),
        ("roi", ["-ROI", "c=0,U=6", "-r", "20"], 3, 8),
        ("lossy-r5", ["-r", "5"], 3, 8),
        ("lossy-r50-mct", ["-r", "50", "-I"], 3, 8),
        ("irreversible-q40", ["-q", "40"], 3, 8),
        ("selective-arithmetic-bypass", ["-M", "1"], 3, 8),
        ("reset-termall-segsym", ["-M", "46"], 3, 8),
        ("codeblock-8x8", ["-b", "8,8"], 3, 8),
        ("subsampled-422", ["-s", "1,1", "-n", "2"], 3, 8),
        ("sop", ["-SOP"], 3, 8),
    ):
        tool("jpeg2000", f"opj-{name}", "j2k", "opj_compress", ["-i", ppm, "-o", lambda p: p, *args], ch, bits)
    tool("jpeg2000", "opj-jp2-rgb", "jp2", "opj_compress", ["-i", ppm, "-o", lambda p: p], 3, 8)
    for name, args, ch, bits, src in (
        ("lossless", [], 3, 8, ppm),
        ("lossless-rpcl", ["-prog_order", "RPCL"], 3, 8, ppm),
        ("lossy-qstep", ["-qstep", "0.02"], 3, 8, ppm),
        ("gray-lossless", [], 1, 8, pgm),
        ("gray-16bit", [], 1, 16, pgm16),
        ("tiles", ["-tile_size", "{32,32}"], 3, 8, ppm),
        ("precincts-layers", ["-num_decomps", "3", "-block_size", "{32,32}"], 3, 8, ppm),
    ):
        tool("htj2k", f"ojph-{name}", "j2c", "ojph_compress", ["-i", src, "-o", lambda p: p, *args], ch, bits)

    for name, ct, bits, ch, src in (
        ("gray16", 0, 16, 1, gray),
        ("graya8", 4, 8, 2, graya),
        ("graya16", 4, 16, 2, graya),
        ("rgb8", 2, 8, 3, rgb),
        ("rgba8", 6, 8, 4, rgba),
    ):
        magick(
            "png",
            f"explicit-{name}",
            "png",
            src,
            ch,
            bits,
            "-define",
            f"png:color-type={ct}",
            "-define",
            f"png:bit-depth={bits}",
        )
    for flt in (1, 2, 3):
        magick("png", f"rgb-filter-{flt}", "png", rgb, 3, 8, "-define", f"png:compression-filter={flt}")
    magick(
        "png",
        "rgb-filter-mixed-level9",
        "png",
        rgb,
        3,
        8,
        "-define",
        "png:compression-filter=5",
        "-define",
        "png:compression-level=9",
    )
    magick(
        "png",
        "rgb-idat-split",
        "png",
        rgb,
        3,
        8,
        "-define",
        "png:compression-strategy=1",
        "-define",
        "png:compression-level=1",
    )
    tool(
        "png",
        "pnmtopng-gamma-bkgd-trns",
        "png",
        "pnmtopng",
        ["-gamma", "0.45455", "-background", "#102030", "-transparent", "#000000", ppm],
        4,
        8,
        stdout=True,
    )
    tool("png", "pnmtopng-gray-trns", "png", "pnmtopng", ["-transparent", "#808080", pgm], 2, 8, stdout=True)
    tool("png", "pnmtopng-interlaced-rgb", "png", "pnmtopng", ["-interlace", ppm], 3, 8, stdout=True)

    magick("tiff", "multipage", "tif", rgb, 3, 8, "(", "+clone", "-negate", ")", "-compress", "LZW")
    magick("tiff", "rgba-associated", "tif", rgba, 4, 8, "-define", "tiff:alpha=associated", "-compress", "None")
    magick("tiff", "rgba-unassociated", "tif", rgba, 4, 8, "-define", "tiff:alpha=unassociated", "-compress", "None")
    magick(
        "tiff",
        "gray-float32-predictor3",
        "tif",
        gray,
        1,
        32,
        "-depth",
        "32",
        "-define",
        "quantum:format=floating-point",
        "-define",
        "tiff:predictor=3",
        "-compress",
        "LZW",
    )
    magick(
        "tiff",
        "gray-float16",
        "tif",
        gray,
        1,
        16,
        "-depth",
        "16",
        "-define",
        "quantum:format=floating-point",
        "-compress",
        "None",
    )
    magick(
        "tiff",
        "rgb-float64",
        "tif",
        rgb,
        3,
        64,
        "-depth",
        "64",
        "-define",
        "quantum:format=floating-point",
        "-compress",
        "None",
    )
    magick(
        "tiff",
        "gray-signed16",
        "tif",
        gray,
        1,
        16,
        "-depth",
        "16",
        "-define",
        "quantum:format=signed",
        "-compress",
        "None",
    )
    magick("tiff", "rgb-odd-tiles", "tif", rgb, 3, 8, "-define", "tiff:tile-geometry=48x32", "-compress", "Zip")
    magick("tiff", "rgb-deflate-predictor", "tif", rgb, 3, 8, "-define", "tiff:predictor=2", "-compress", "Zip")
    magick(
        "tiff",
        "rgb16-deflate-predictor",
        "tif",
        rgb,
        3,
        16,
        "-depth",
        "16",
        "-define",
        "tiff:predictor=2",
        "-compress",
        "Zip",
    )
    magick("tiff", "rgb-packbits", "tif", rgb, 3, 8, "-compress", "RLE")
    magick("tiff", "gray-g3", "tif", gray, 1, 1, "-monochrome", "-compress", "Fax")
    magick("tiff", "gray-g4", "tif", gray, 1, 1, "-monochrome", "-compress", "Group4")
    magick("tiff", "rgb-bigendian-bigtiff", "tif", rgb, 3, 8, "-endian", "MSB", prefix="TIFF64:")

    for name, args, ch, bits, src in (
        ("lossy-m0", ["-q", "70", "-m", "0"], 3, 8, rgb),
        ("lossy-m6-sns100", ["-q", "70", "-m", "6", "-sns", "100"], 3, 8, rgb),
        ("lossy-segments1-nostrong", ["-q", "70", "-segments", "1", "-nostrong"], 3, 8, rgb),
        ("lossy-filter0", ["-q", "70", "-f", "0"], 3, 8, rgb),
        ("lossy-filter100-sharpness7", ["-q", "70", "-f", "100", "-sharpness", "7"], 3, 8, rgb),
        ("lossy-q100", ["-q", "100"], 3, 8, rgb),
        ("lossy-q1", ["-q", "1"], 3, 8, rgb),
        ("lossy-partitions3", ["-q", "70", "-partition_limit", "50"], 3, 8, rgb),
        ("lossy-alpha-filter-best", ["-q", "70", "-alpha_filter", "best", "-alpha_method", "1"], 4, 8, rgba),
        ("lossy-alpha-nofilter-method0", ["-q", "70", "-alpha_filter", "none", "-alpha_method", "0"], 4, 8, rgba),
        ("lossless-q100", ["-lossless", "-q", "100"], 3, 8, rgb),
        ("lossless-gray", ["-lossless"], 3, 8, gray),
        ("lossless-alpha-noexact", ["-lossless", "-alpha_cleanup"], 4, 8, rgba),
        ("lossless-hint-photo", ["-lossless", "-hint", "photo"], 3, 8, rgb),
        ("lossless-hint-graph", ["-lossless", "-hint", "graph"], 3, 8, rgb),
        ("lossless-multithread", ["-lossless", "-mt"], 3, 8, rgb),
    ):
        tool("webp", f"cwebp-{name}", "webp", "cwebp", ["-quiet", *args, src, "-o", lambda p: p], ch, bits)
    tool(
        "webp",
        "img2webp-lossless-two-frames",
        "webp",
        "img2webp",
        ["-lossless", rgb, "-d", "100", rgb, "-o", lambda p: p],
        3,
        8,
    )
    tool(
        "webp",
        "img2webp-lossy-two-frames",
        "webp",
        "img2webp",
        ["-lossy", "-q", "60", rgb, "-d", "100", rgba, "-o", lambda p: p],
        4,
        8,
    )

    for name, args, ch, bits, src in (
        ("444-10bit", ["-d", "10", "-y", "444", "-q", "60"], 3, 10, rgb),
        ("400-10bit", ["-d", "10", "-y", "400", "-q", "60"], 1, 10, gray),
        ("420-12bit", ["-d", "12", "-y", "420", "-q", "60"], 3, 12, rgb),
        ("alpha-premultiplied", ["--premultiply", "-q", "60"], 4, 8, rgba),
        ("irot-imir", ["--irot", "1", "--imir", "0", "-q", "60"], 3, 8, rgb),
        ("clap", ["--clap", f"{w - 2},1,{h - 2},1,0,1,0,1", "-q", "60"], 3, 8, rgb),
        ("bt709-limited", ["--cicp", "1/1/1", "--range", "limited", "-q", "60"], 3, 8, rgb),
        ("hlg-10bit", ["-d", "10", "--cicp", "9/18/9", "-q", "60"], 3, 10, rgb),
        ("film-grain", ["-a", "film-grain-test=3", "-q", "60"], 3, 8, rgb),
        ("speed0-q20", ["-s", "0", "-q", "20"], 3, 8, rgb),
        ("tune-ssim-tiles", ["--tilerowslog2", "1", "--tilecolslog2", "1", "-q", "60"], 3, 8, rgb),
        ("sequence-two-frames", ["-q", "60", "--timescale", "10", "--duration", "5"], 3, 8, rgb),
    ):
        extra = [rgba if name.startswith("sequence") else None]
        files = [src, rgba] if name.startswith("sequence") else [src]
        tool(
            "avif",
            f"avifenc-{name}",
            "avif",
            "avifenc",
            [*args, *files, lambda p: p],
            ch,
            bits,
            size={"clap": (w - 2, h - 2), "irot-imir": (h, w)}.get(name),
        )

    for name, args, ch, bits, src in (
        ("444", ["-p", "chroma=444", "-q", "60"], 3, 8, rgb),
        ("422-12bit", ["-p", "chroma=422", "-b", "12", "-q", "60"], 3, 12, m.png16["rgb"]),
        ("thumbnail", ["--thumb", "16", "-q", "60"], 3, 8, rgb),
        ("no-thumbnail", ["--no-thumb", "-q", "60"], 3, 8, rgb),
        ("matrix-identity-lossless", ["-L", "-p", "chroma=444"], 3, 8, rgb),
        ("alpha-premultiplied", ["--premultiplied-alpha", "-q", "60"], 4, 8, rgba),
        ("gray-10bit", ["-b", "10", "-q", "60"], 1, 10, m.png16["gray"]),
    ):
        tool("heif", f"heif-enc-{name}", "heic", "heif-enc", [*args, "-o", lambda p: p, src], ch, bits)

    gif_a, gif_b = m.workdir / f"{m.name}_a.gif", m.workdir / f"{m.name}_b.gif"
    run("magick", str(rgb), str(gif_a))
    run("magick", str(gray), str(gif_b))
    rgba_gif = m.workdir / f"{m.name}_rgba.gif"
    run("magick", str(rgba), str(rgba_gif))
    tool(
        "gif",
        "gifsicle-animated-delay",
        "gif",
        "gifsicle",
        ["--delay", "10", "--loopcount=3", "--colors", "64", gif_a, gif_b, "-o", lambda p: p],
        3,
        8,
    )
    tool(
        "gif",
        "gifsicle-interlaced-transparent",
        "gif",
        "gifsicle",
        ["--interlace", "--transparent", "#000000", "--colors", "32", gif_a, "-o", lambda p: p],
        4,
        8,
    )
    tool(
        "gif",
        "gifsicle-disposal-background",
        "gif",
        "gifsicle",
        ["--disposal", "background", "--delay", "5", "--colors", "16", gif_a, rgba_gif, "-o", lambda p: p],
        3,
        8,
    )
    tool(
        "gif",
        "gifsicle-optimized-frames",
        "gif",
        "gifsicle",
        ["-O3", "--delay", "5", "--colors", "16", gif_a, gif_a, "-o", lambda p: p],
        3,
        8,
    )
    magick("gif", "comment-extension", "gif", rgb, 3, 8, "-colors", "16", "-set", "comment", "hello")
    magick(
        "gif", "local-palettes", "gif", rgb, 3, 8, "(", "+clone", "-negate", ")", "-colors", "32", "-layers", "optimize"
    )

    magick("bmp", "bmp3", "bmp", rgb, 3, 8, prefix="BMP3:")
    magick("bmp", "bmp4-rgba", "bmp", rgba, 4, 8, "-define", "bmp:format=bmp4")
    magick("bmp", "bitfields-rgb888", "bmp", rgb, 3, 8, "-define", "bmp:format=bmp4", "-define", "bmp3:alpha=false")
    magick("bmp", "palette-1bit", "bmp", rgb, 3, 8, "-colors", "2", "-type", "palette")
    magick("bmp", "palette-8bit-few-entries", "bmp", rgb, 3, 8, "-colors", "5", "-type", "palette")
    magick("bmp", "palette-rle4", "bmp", rgb, 3, 8, "-colors", "16", "-compress", "RLE")
    magick("ico", "multi-size", "ico", rgba, 4, 8, "-define", "icon:auto-resize=48,32,16", size=(48, 48))
    magick("ico", "palette-4bit", "ico", rgb, 3, 8, "-colors", "16", "-type", "palette")
    magick("ico", "palette-1bit", "ico", rgb, 3, 8, "-colors", "2", "-type", "palette")
    magick("tga", "uncompressed-rgb", "tga", rgb, 3, 8, "-compress", "None")
    magick("tga", "rgba-rle", "tga", rgba, 4, 8, "-compress", "RLE")
    magick("tga", "gray-rle", "tga", gray, 1, 8, "-compress", "RLE")
    magick("tga", "colormapped", "tga", rgb, 3, 8, "-colors", "64", "-type", "palette", "-compress", "None")
    magick("tga", "origin-top", "tga", rgb, 3, 8, "-flip", "-compress", "None")
    magick("pnm", "p3-ascii", "ppm", rgb, 3, 8, "-compress", "None")
    magick("pnm", "p2-ascii", "pgm", gray, 1, 8, "-compress", "None")
    magick("pnm", "p1-ascii", "pbm", gray, 1, 1, "-monochrome", "-compress", "None")
    magick("pnm", "p6-16bit", "ppm", rgb, 3, 16, "-depth", "16")
    magick("pnm", "p5-16bit", "pgm", gray, 1, 16, "-depth", "16")
    magick("pnm", "p6-maxval100", "ppm", rgb, 3, 7, "-depth", "7")
    magick("pnm", "pam-rgba", "pam", rgba, 4, 8)
    magick("pnm", "pam-gray-alpha", "pam", graya, 2, 8)
    magick("pnm", "pfm-gray", "pfm", gray, 1, 32, "-depth", "32", "-define", "quantum:format=floating-point")
    magick(
        "pnm",
        "pfm-rgb-bigendian",
        "pfm",
        rgb,
        3,
        32,
        "-depth",
        "32",
        "-endian",
        "MSB",
        "-define",
        "quantum:format=floating-point",
    )

    for comp in ("none", "rle", "zips", "zip", "piz", "pxr24", "b44", "b44a", "dwaa", "dwab"):
        for depth, label in (("half", "half"), ("float", "float")):
            if comp in ("pxr24", "b44", "b44a") and depth == "float" and comp != "pxr24":
                continue
            tool(
                "exr",
                f"oiio-{label}-rgb-{comp}",
                "exr",
                "oiiotool",
                [rgb, "-d", depth, "--compression", comp, "-o", lambda p: p],
                3,
                16 if depth == "half" else 32,
            )
    tool(
        "exr",
        "oiio-half-rgb-tiled32",
        "exr",
        "oiiotool",
        [rgb, "-d", "half", "--tile", "32", "32", "--compression", "zip", "-o", lambda p: p],
        3,
        16,
    )
    tool(
        "exr",
        "oiio-float-gray-tiled-b44",
        "exr",
        "oiiotool",
        [gray, "-d", "half", "--tile", "16", "16", "--compression", "b44", "-o", lambda p: p],
        1,
        16,
    )
    tool(
        "exr",
        "oiio-uint32-gray",
        "exr",
        "oiiotool",
        [gray, "-d", "uint32", "--compression", "zip", "-o", lambda p: p],
        1,
        16,
    )
    tool(
        "exr",
        "oiio-half-rgba-piz",
        "exr",
        "oiiotool",
        [rgba, "-d", "half", "--compression", "piz", "-o", lambda p: p],
        4,
        16,
    )

    magick("dds", "dxt1-mipmaps", "dds", rgb, 3, 8, "-define", "dds:compression=dxt1", "-define", "dds:mipmaps=3")
    magick("dds", "dxt5-mipmaps", "dds", rgba, 4, 8, "-define", "dds:compression=dxt5", "-define", "dds:mipmaps=3")
    magick("dds", "uncompressed-rgb", "dds", rgb, 3, 8, "-define", "dds:compression=none", "-define", "dds:mipmaps=0")
    magick(
        "dds", "uncompressed-mipmaps", "dds", rgba, 4, 8, "-define", "dds:compression=none", "-define", "dds:mipmaps=2"
    )
    magick("psd", "rgb16", "psd", rgb, 3, 16, "-depth", "16")
    magick("psd", "cmyk", "psd", rgb, 3, 8, "-colorspace", "CMYK")
    magick("psd", "gray-rle", "psd", gray, 1, 8)
    magick("psd", "layers", "psd", rgb, 3, 8, "(", "+clone", "-negate", ")")
    magick("psd", "rgba", "psd", rgba, 4, 8)
    magick("dpx", "gray16", "dpx", gray, 1, 16, "-depth", "16")
    magick("dpx", "rgb8", "dpx", rgb, 3, 8, "-depth", "8")
    magick("dpx", "rgba-10bit", "dpx", rgba, 4, 10, "-depth", "10")
    magick("dpx", "rgb12-lsb", "dpx", rgb, 3, 12, "-depth", "12", "-endian", "LSB")
    magick("fits", "gray32", "fits", gray, 1, 16, "-depth", "32")
    magick("fits", "float32", "fits", gray, 1, 32, "-depth", "32", "-define", "quantum:format=floating-point")
    magick("fits", "float64", "fits", gray, 1, 64, "-depth", "64", "-define", "quantum:format=floating-point")
    magick("fits", "gray8", "fits", gray, 1, 8, "-depth", "8")
    magick("sun", "rgb-rle", "sun", rgb, 3, 8, "-compress", "RLE")
    magick("sun", "gray", "sun", gray, 1, 8)
    magick("pcx", "palette-4bit", "pcx", rgb, 3, 8, "-colors", "16", "-type", "palette")
    magick("pcx", "mono", "pcx", gray, 1, 1, "-monochrome")
    magick("sgi", "gray", "sgi", gray, 1, 8)
    magick("sgi", "rgba-16bit", "sgi", rgba, 4, 16, "-depth", "16")
    magick("xpm", "palette-64", "xpm", rgb, 3, 8, "-colors", "64")
    magick("xbm", "mono", "xbm", gray, 1, 1, "-monochrome")
    magick("wbmp", "mono", "wbmp", gray, 1, 1, "-monochrome")
    magick("qoi", "gray", "qoi", gray, 3, 8)
    magick("farbfeld", "rgb16", "ff", rgb, 4, 16, "-depth", "16")
    magick("hdr", "rgb-float", "hdr", rgb, 3, 32, "-depth", "32", "-define", "quantum:format=floating-point")

    icc = ROOT / "tests" / "metadata" / "icc.bin"
    for orientation in range(1, 9):
        base = m.workdir / f"{m.name}_orientation_source.jpg"
        m.rgb.save(base, quality=85)
        target = out.path("jpeg", f"{t}-exif-orientation{orientation}", "jpg")
        if have("exiftool"):
            subprocess.run(
                ["exiftool", "-q", "-n", f"-Orientation={orientation}", "-o", str(target), str(base)], check=False
            )
            if target.exists():
                out.record("jpeg", target, w, h, 3, 8)
        else:
            out.skip("jpeg/exif-orientation", "exiftool not installed")
    for bits in (2, 5, 10):
        raw = m.workdir / f"{m.name}_gray{bits}.pgm"
        scale = (1 << bits) - 1
        raw.write_bytes(
            f"P5\n{w} {h}\n{scale}\n".encode()
            + b"".join((p * scale // 255).to_bytes(1 if scale < 256 else 2, "big") for p in m.gray.tobytes())
        )
        tool(
            "jpeg-lossless",
            f"cjpeg-lossless-{bits}bit-psv1",
            "jpg",
            "cjpeg",
            ["-precision", max(bits, 2), "-lossless", "1", "-outfile", lambda p: p, raw],
            1,
            bits,
        )
    tool("htj2k", "opj-ht-lossless", "j2k", "opj_compress", ["-i", ppm, "-o", lambda p: p, "-M", "64"], 3, 8)
    signed = m.workdir / f"{m.name}_signed.raw"
    signed.write_bytes(bytes((p - 128) & 255 for p in m.gray.tobytes()))
    tool(
        "jpeg2000",
        "opj-signed-gray",
        "j2k",
        "opj_compress",
        ["-i", signed, "-o", lambda p: p, "-F", f"{w},{h},1,8,s@1x1"],
        1,
        8,
    )
    ycc = m.rgb.convert("YCbCr")
    y_plane, cb_plane, cr_plane = (b.tobytes() for b in ycc.split())
    half = lambda band: band.resize(((w + 1) // 2, (h + 1) // 2), Image.BOX).tobytes()  # noqa: E731
    sub = m.workdir / f"{m.name}_ycc420.raw"
    sub.write_bytes(y_plane + half(ycc.split()[1]) + half(ycc.split()[2]))
    tool(
        "jpeg2000",
        "opj-subsampled-420",
        "j2k",
        "opj_compress",
        ["-i", sub, "-o", lambda p: p, "-F", f"{w},{h},3,8,u@1x1:2x2:2x2", "-n", "2"],
        3,
        8,
    )

    for name, args, ch, bits, src in (
        ("effort1", ["-d", "1", "-e", "1"], 3, 8, rgb),
        ("effort3-lossless", ["-d", "0", "-e", "3"], 3, 8, rgb),
        ("effort7-modular-lossy", ["-m", "1", "-d", "1", "-e", "7"], 3, 8, rgb),
        ("noise-patches", ["-d", "2", "--noise=1", "--patches=1"], 3, 8, rgb),
        ("progressive-dc", ["-d", "2", "--progressive_dc=1"], 3, 8, rgb),
        ("squeeze-responsive", ["-d", "0", "-m", "1", "-R", "1"], 3, 8, rgb),
        ("resampling2", ["-d", "2", "--resampling=2"], 3, 8, rgb),
        ("gray-alpha-lossless", ["-d", "0"], 2, 8, graya),
        ("rgba-vardct", ["-d", "1"], 4, 8, rgba),
        ("faster-decoding", ["-d", "1", "--faster_decoding=2"], 3, 8, rgb),
    ):
        tool("jxl", f"cjxl-{name}", "jxl", "cjxl", [src, lambda p: p, *args, "--quiet"], ch, bits)
    anim_gif = m.workdir / f"{m.name}_anim.gif"
    if have("gifsicle"):
        run("gifsicle", "--delay", "10", "--loopcount=0", "--colors", "64", str(gif_a), str(gif_b), "-o", str(anim_gif))
        tool("jxl", "cjxl-animation-from-gif", "jxl", "cjxl", [anim_gif, lambda p: p, "-d", "0", "--quiet"], 4, 8)

    for fmt, ext in (("png", "png"), ("webp", "webp")):
        target = out.path(fmt, f"{t}-icc-profile", ext)
        m.rgb.save(target, icc_profile=icc.read_bytes(), **({"lossless": True} if fmt == "webp" else {}))
        out.record(fmt, target, w, h, 3, 8)
    tool(
        "png",
        "ffmpeg-apng-two-frames",
        "png",
        "ffmpeg",
        ["-v", "error", "-y", "-i", anim_gif, "-plays", "0", "-f", "apng", lambda p: p],
        4,
        8,
    )
    if have("magick"):
        edge = m.workdir / "edge16383.png"
        run("magick", "-size", "16383x1", "gradient:red-blue", str(edge))
        edge_out = out.path("webp", f"{t}-edge-16383x1-lossless", "webp")
        if (
            have("cwebp")
            and subprocess.run(
                ["cwebp", "-quiet", "-lossless", str(edge), "-o", str(edge_out)], capture_output=True
            ).returncode
            == 0
        ):
            out.record("webp", edge_out, 16383, 1, 3, 8)
    tool("avif", "avifenc-icc-profile", "avif", "avifenc", ["--icc", icc, "-q", "60", rgb, lambda p: p], 3, 8)
    magick(
        "ico", "png-256", "ico", rgba, 4, 8, "-resize", "256x256!", "-define", "icon:auto-resize=256", size=(256, 256)
    )

    if have("ppmtoilbm"):
        tool("ilbm", "ppmtoilbm-rgb24", "iff", "sh", ["-c", f"ppmtoilbm -24force {ppm} > $0", lambda p: p], 3, 8)
        tool("ilbm", "ppmtoilbm-palette", "iff", "sh", ["-c", f"ppmtoilbm -maxplanes 5 {ppm} > $0", lambda p: p], 3, 8)
        tool("ilbm", "ppmtoilbm-ham", "iff", "sh", ["-c", f"ppmtoilbm -ham {ppm} > $0", lambda p: p], 3, 8)


def png_insert(data: bytes, chunks) -> bytes:
    """Inserts the (type, body) chunks right before the first IDAT."""
    import zlib

    def pack(kind, body):
        return len(body).to_bytes(4, "big") + kind + body + zlib.crc32(kind + body).to_bytes(4, "big")

    out, at, done = [data[:8]], 8, False
    while at + 12 <= len(data):
        n = int.from_bytes(data[at : at + 4], "big")
        if data[at + 4 : at + 8] == b"IDAT" and not done:
            out.extend(pack(k, b) for k, b in chunks)
            done = True
        out.append(data[at : at + 12 + n])
        at += 12 + n
    return b"".join(out)


def plte_entries(data: bytes) -> int:
    at = 8
    while at + 12 <= len(data):
        n = int.from_bytes(data[at : at + 4], "big")
        if data[at + 4 : at + 8] == b"PLTE":
            return n // 3
        at += 12 + n
    return 0


def gen_extra(out: Output, m: Master):
    """Hand-built and patched files: PNG chunks, PNM comments, PFM scale, CUR, TGA, BMP, XBM, PCX."""
    import io
    import struct

    t = m.tag()
    w, h = m.size
    rgb8 = m.rgb.tobytes()
    gray8 = m.gray.tobytes()
    triples = list(zip(rgb8[0::3], rgb8[1::3], rgb8[2::3]))

    def put(fmt, name, ext, data, channels, bits, size=None):
        p = out.path(fmt, f"{t}-{name}", ext)
        p.write_bytes(data)
        width, height = size or (w, h)
        out.record(fmt, p, width, height, channels, bits)

    def magick_bytes(name, *args):
        p = m.workdir / name
        run("magick", *args[:-1], args[-1] + str(p))
        return p.read_bytes()

    if have("magick"):
        rgb16 = magick_bytes("rgb16_chunks.png", str(m.files["rgb"]), "-depth", "16", "PNG48:")
        gray16 = magick_bytes(
            "gray16_chunks.png", str(m.files["gray"]), "-depth", "16", "-define", "png:bit-depth=16", "PNG:"
        )
        pal = magick_bytes("pal_hist.png", str(m.files["rgb"]), "-colors", "16", "PNG8:")
        chrm = b"".join(v.to_bytes(4, "big") for v in (31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000))
        put(
            "png",
            "rgb16-chrm-srgb-phys",
            "png",
            png_insert(
                rgb16, [(b"cHRM", chrm), (b"sRGB", b"\x00"), (b"pHYs", (2835).to_bytes(4, "big") * 2 + b"\x01")]
            ),
            3,
            16,
        )
        put("png", "rgb16-sbit", "png", png_insert(rgb16, [(b"sBIT", bytes([14, 14, 14]))]), 3, 16)
        put("png", "rgb16-trns", "png", png_insert(rgb16, [(b"tRNS", bytes(6))]), 4, 16)
        put("png", "gray16-trns", "png", png_insert(gray16, [(b"tRNS", bytes(2))]), 2, 16)
        put(
            "png",
            "gray16-sbit-gama",
            "png",
            png_insert(gray16, [(b"gAMA", (45455).to_bytes(4, "big")), (b"sBIT", bytes([12]))]),
            1,
            16,
        )
        hist = b"".join((100 + i).to_bytes(2, "big") for i in range(plte_entries(pal)))
        put("png", "palette-hist", "png", png_insert(pal, [(b"hIST", hist)]), 3, 8)

    put(
        "pnm",
        "ppm-header-comments",
        "ppm",
        b"P6\n# first comment\n# second comment\n" + f"{w} # width\n{h}\n# before maxval\n255\n".encode() + rgb8,
        3,
        8,
    )
    put("pnm", "pgm-header-comments", "pgm", b"P5\n# c\n" + f"{w} {h}\n255\n".encode() + gray8, 1, 8)
    ascii_body = "\n".join("# row comment\n" + " ".join(str(v) for v in gray8[y * w : (y + 1) * w]) for y in range(h))
    put("pnm", "pgm-ascii-row-comments", "pgm", f"P2\n{w} {h}\n255\n{ascii_body}\n".encode(), 1, 8)
    floats = [v / 255 for v in rgb8]
    for name, scale, order in (("scale-2p5-le", -2.5, "<"), ("scale-0p5-be", 0.5, ">")):
        rows = [floats[y * w * 3 : (y + 1) * w * 3] for y in reversed(range(h))]
        body = b"".join(struct.pack(f"{order}{len(r)}f", *r) for r in rows)
        put("pnm", f"pfm-rgb-{name}", "pfm", f"PF\n{w} {h}\n{scale}\n".encode() + body, 3, 32)

    if have("magick"):
        side = (min(w, 48), min(h, 48))
        data = bytearray(magick_bytes("hotspot.ico", str(m.files["rgba"]), "-resize", f"{side[0]}x{side[1]}!", "ICO:"))
        data[2:4] = (2).to_bytes(2, "little")
        data[10:12] = (5).to_bytes(2, "little")
        data[12:14] = (7).to_bytes(2, "little")
        put("ico", "cur-hotspot", "cur", bytes(data), 4, 8, size=side)

    def tga(pixel_type, bpp, pixels, descriptor, extension=None):
        head = (
            bytes([0, 0, pixel_type])
            + bytes(9)
            + w.to_bytes(2, "little")
            + h.to_bytes(2, "little")
            + bytes([bpp, descriptor])
        )
        data = head + pixels
        if extension is not None:
            data += extension + len(data).to_bytes(4, "little") + bytes(4) + b"TRUEVISION-XFILE.\x00"
        return data

    bgr = b"".join(bytes([b, g, r]) for r, g, b in triples)
    a1r5g5b5 = b"".join((0x8000 | (r >> 3) << 10 | (g >> 3) << 5 | b >> 3).to_bytes(2, "little") for r, g, b in triples)
    extension = (495).to_bytes(2, "little") + b"imagia corpus".ljust(41, b"\0") + bytes(495 - 2 - 41 - 1) + bytes([3])
    bgra = b"".join(bytes([b, g, r, 255 - i * 3 % 256]) for i, (r, g, b) in enumerate(triples))
    put("tga", "rgb-15bit", "tga", tga(2, 16, a1r5g5b5, 0x20 | 1), 3, 8)
    put("tga", "rgb-extension-area", "tga", tga(2, 24, bgr, 0x20, extension), 3, 8)
    put("tga", "rgba-extension-alpha", "tga", tga(2, 32, bgra, 0x20 | 8, extension), 4, 8)

    def bmp(header_size, bit_count, compression, pixels, masks=b"", height=None):
        info = (
            struct.pack(
                "<IiiHHIIiiII",
                header_size,
                w,
                height if height is not None else h,
                1,
                bit_count,
                compression,
                len(pixels),
                2835,
                2835,
                0,
                0,
            )
            + masks
        )
        offset = 14 + len(info)
        return b"BM" + struct.pack("<IHHI", offset + len(pixels), 0, 0, offset) + info + pixels

    stride24 = (w * 3 + 3) // 4 * 4
    top_down = b"".join(bgr[y * w * 3 : (y + 1) * w * 3].ljust(stride24, b"\0") for y in range(h))
    put("bmp", "rgb24-top-down", "bmp", bmp(40, 24, 0, top_down, height=-h), 3, 8)
    px32 = b"".join(bytes([b, g, r, 0]) for r, g, b in triples)
    bottom_up = b"".join(px32[y * w * 4 : (y + 1) * w * 4] for y in reversed(range(h)))
    put(
        "bmp",
        "bitfields32-rgb888-header40",
        "bmp",
        bmp(40, 32, 3, bottom_up, struct.pack("<III", 0xFF0000, 0x00FF00, 0x0000FF)),
        3,
        8,
    )
    pxa = b"".join(bytes([b, g, r, 255 - i * 5 % 256]) for i, (r, g, b) in enumerate(triples))
    put(
        "bmp",
        "bitfields32-argb-top-down",
        "bmp",
        bmp(56, 32, 3, pxa, struct.pack("<IIII", 0xFF0000, 0x00FF00, 0x0000FF, 0xFF000000), height=-h),
        4,
        8,
    )
    for kind, compression, fmt, kwargs in (("png", 5, "PNG", {}), ("jpeg", 4, "JPEG", {"quality": 90})):
        buf = io.BytesIO()
        m.rgb.save(buf, fmt, **kwargs)
        put("bmp", f"embedded-{kind}", "bmp", bmp(40, 0, compression, buf.getvalue()), 3, 8)

    if have("magick"):
        for colours in (3, 5, 7, 17):
            p = out.path("gif", f"{t}-magick-{colours}-colours", "gif")
            run("magick", str(m.files["rgb"]), "-colors", str(colours), f"GIF:{p}")
            out.record("gif", p, w, h, 3, 8)
    if have("magick") and have("cwebp") and have("webpmux"):
        parts = []
        for n, (fw, fh, x, y) in enumerate(((w, h, 0, 0), (w // 2, h // 2, 8, 6), (w // 3, h // 3, 16, 10))):
            png = m.workdir / f"mux{n}.png"
            webp = m.workdir / f"mux{n}.webp"
            run("magick", str(m.files["rgba"]), "-crop", f"{fw}x{fh}+{n * 3}+{n * 2}", "+repage", str(png))
            run("cwebp", "-quiet", "-lossless", "-exact", str(png), "-o", str(webp))
            parts.append((webp, x, y))
        for name, flags in (
            ("blend-dispose-none", ("+50+{x}+{y}+0+b", "+50+{x}+{y}+0+b", "+50+{x}+{y}+0+b")),
            ("noblend-dispose-bg", ("+50+{x}+{y}+1-b", "+50+{x}+{y}+1-b", "+50+{x}+{y}+1-b")),
            ("mixed", ("+50+{x}+{y}+0+b", "+50+{x}+{y}+1+b", "+50+{x}+{y}+0-b")),
        ):
            p = out.path("webp", f"{t}-webpmux-anmf-{name}", "webp")
            cmd = ["webpmux"]
            for (webp, x, y), flag in zip(parts, flags):
                cmd += ["-frame", str(webp), flag.format(x=x, y=y)]
            run(*cmd, "-o", str(p))
            out.record("webp", p, w, h, 4, 8)

    cmyk = out.path("jpeg", f"{t}-pillow-cmyk-adobe", "jpg")
    m.rgb.convert("CMYK").save(cmyk, quality=90)
    out.record("jpeg", cmyk, w, h, 3, 8)
    if have("magick"):
        ycck = out.path("jpeg", f"{t}-magick-ycck", "jpg")
        run("magick", str(m.files["rgb"]), "-colorspace", "CMYK", "-quality", "90", str(ycck))
        out.record("jpeg", ycck, w, h, 3, 8)
    if have("cjpeg"):
        tables = m.workdir / "qtables16.txt"
        tables.write_text("\n".join(" ".join(["300"] * 8) for _ in range(8)) + "\n")
        p16 = out.path("jpeg", f"{t}-cjpeg-16bit-qtables", "jpg")
        subprocess.run(
            ["cjpeg", "-qtables", str(tables), "-outfile", str(p16), str(m.workdir / f"{m.name}_rgb.ppm")],
            check=True,
            stderr=subprocess.DEVNULL,
        )
        out.record("jpeg", p16, w, h, 3, 8)

    def tiff(samples_per_pixel, bits_per_sample, photometric, data, extra=()):
        entries = [
            (256, 4, 1, w),
            (257, 4, 1, h),
            (258, 3, samples_per_pixel, bits_per_sample),
            (259, 3, 1, 1),
            (262, 3, 1, photometric),
            (273, 4, 1, 0),
            (277, 3, 1, samples_per_pixel),
            (278, 4, 1, h),
            (279, 4, 1, len(data)),
            (284, 3, 1, 1),
        ]
        if extra:
            entries.append((338, 3, len(extra), tuple(extra)))
        entries.sort()
        ifd_at = 8 + len(data) + len(data) % 2
        tail_at = ifd_at + 2 + 12 * len(entries) + 4
        tail = b""
        rows = []
        for tag, kind, count, value in entries:
            values = value if isinstance(value, tuple) else (value,)
            if isinstance(value, int) and tag == 258:
                values = (bits_per_sample,) * samples_per_pixel
                count = samples_per_pixel
            if tag == 273:
                values = (8,)
            fmt = "<H" if kind == 3 else "<I"
            raw = b"".join(struct.pack(fmt, v) for v in values)
            if len(raw) <= 4:
                field = raw.ljust(4, b"\0")
            else:
                field = struct.pack("<I", tail_at + len(tail))
                tail += raw
            rows.append(struct.pack("<HHI", tag, kind, count) + field)
        ifd = struct.pack("<H", len(entries)) + b"".join(rows) + bytes(4)
        return b"II*\0" + struct.pack("<I", ifd_at) + data + bytes(len(data) % 2) + ifd + tail

    def rgbe(r, g, b):
        peak = max(r, g, b)
        if peak < 1e-32:
            return bytes(4)
        import math

        mantissa, exponent = math.frexp(peak)
        scale = mantissa * 256 / peak
        return bytes([int(r * scale), int(g * scale), int(b * scale), exponent + 128])

    flat = b"".join(rgbe(*(v / 255 * 2.0 for v in px)) for px in triples)
    for name, fmt in (("flat-rgbe", "32-bit_rle_rgbe"), ("flat-xyze", "32-bit_rle_xyze")):
        header = f"#?RADIANCE\nFORMAT={fmt}\nEXPOSURE=1.0\n\n-Y {h} +X {w}\n".encode()
        put("hdr", name, "hdr", header + flat, 3, 32)

    for pf in ("BC2", "BC3", "BC5"):
        target = out.path("dds", f"{t}-pillow-{pf.lower()}", "dds")
        (m.rgb if pf == "BC5" else m.rgba).save(target, pixel_format=pf)
        out.record("dds", target, w, h, 3 if pf == "BC5" else 4, 8)

    def tiff_ycbcr(data, luma=None, reference=None):
        rat = lambda vals: b"".join(struct.pack("<II", round(v * 10000), 10000) for v in vals)  # noqa: E731
        items: list[tuple[int, int, int, list[int] | bytes]] = [
            (256, 4, 1, [w]),
            (257, 4, 1, [h]),
            (258, 3, 3, [8, 8, 8]),
            (259, 3, 1, [1]),
            (262, 3, 1, [6]),
            (273, 4, 1, [8]),
            (277, 3, 1, [3]),
            (278, 4, 1, [h]),
            (279, 4, 1, [len(data)]),
            (284, 3, 1, [1]),
            (530, 3, 2, [1, 1]),
        ]
        if luma:
            items.append((529, 5, 3, rat(luma)))
        if reference:
            items.append((532, 5, 6, rat(reference)))
        items.sort(key=lambda t: t[0])
        ifd_at = 8 + len(data) + len(data) % 2
        tail_at = ifd_at + 2 + 12 * len(items) + 4
        tail, rows = b"", b""
        for tag, kind, count, val in items:
            if isinstance(val, bytes):
                field, tail = struct.pack("<I", tail_at + len(tail)), tail + val
            else:
                raw = b"".join(struct.pack("<H" if kind == 3 else "<I", v) for v in val)
                if len(raw) <= 4:
                    field = raw.ljust(4, b"\0")
                else:
                    field, tail = struct.pack("<I", tail_at + len(tail)), tail + raw
            rows += struct.pack("<HHI", tag, kind, count) + field
        return (
            b"II*\0"
            + struct.pack("<I", ifd_at)
            + data
            + bytes(len(data) % 2)
            + struct.pack("<H", len(items))
            + rows
            + bytes(4)
            + tail
        )

    ycc = m.rgb.convert("YCbCr").tobytes()
    studio = bytes(
        round(16 + v * 219 / 255) if i % 3 == 0 else round(128 + (v - 128) * 224 / 255) for i, v in enumerate(ycc)
    )
    put("tiff", "ycbcr-444-default", "tif", tiff_ycbcr(ycc), 3, 8)
    put("tiff", "ycbcr-444-bt709", "tif", tiff_ycbcr(ycc, luma=(0.2126, 0.7152, 0.0722)), 3, 8)
    put("tiff", "ycbcr-444-studio-range", "tif", tiff_ycbcr(studio, reference=(16, 235, 128, 240, 128, 240)), 3, 8)

    def pack12(values):
        out = bytearray()
        for i in range(0, len(values), 2):
            a = values[i]
            b = values[i + 1] if i + 1 < len(values) else 0
            out += bytes([a >> 4, (a & 15) << 4 | b >> 8, b & 255])
        return bytes(out)

    for name, spp, photometric, source in (("gray12", 1, 1, gray8), ("rgb12", 3, 2, rgb8)):
        row = w * spp
        rows12 = b"".join(pack12([v << 4 | v >> 4 for v in source[y * row : (y + 1) * row]]) for y in range(h))
        put("tiff", f"{name}-packed", "tif", tiff(spp, 12, photometric, rows12), spp, 12)
    extra_rgb = b"".join(bytes([r, g, b, 255 - r, g ^ 0x55]) for r, g, b in triples)
    put("tiff", "rgb-two-extra-samples", "tif", tiff(5, 8, 2, extra_rgb, extra=(0, 0)), 3, 8)
    put(
        "tiff",
        "rgb-alpha-unassociated",
        "tif",
        tiff(4, 8, 2, b"".join(bytes([r, g, b, 200]) for r, g, b in triples), extra=(2,)),
        4,
        8,
    )

    row_bytes = (w + 7) // 8
    bits = m.gray.convert("1").tobytes()
    reverse = lambda b: int(f"{b:08b}"[::-1], 2)  # noqa: E731
    words = []
    for y in range(h):
        row = bits[y * row_bytes : (y + 1) * row_bytes].ljust((row_bytes + 1) // 2 * 2, b"\0")
        for i in range(0, len(row), 2):
            words.append(f"0x{reverse(~row[i + 1] & 255) << 8 | reverse(~row[i] & 255):04x}")
    x10 = (
        f"#define corpus_width {w}\n#define corpus_height {h}\nstatic short corpus_bits[] = {{\n"
        + ",".join(words)
        + "};\n"
    )
    put("xbm", "x10-short", "xbm", x10.encode(), 1, 1)

    planes = 4
    bpl = (row_bytes + 1) // 2 * 2
    palette16 = [(i * 17, 255 - i * 17, i * 85 % 256) for i in range(16)]
    q = m.rgb.quantize(16)
    q.putpalette([c for rgbv in palette16 for c in rgbv])
    idx = q.tobytes()
    pcx = (
        bytearray([10, 5, 1, 1, 0, 0, 0, 0])
        + (w - 1).to_bytes(2, "little")
        + (h - 1).to_bytes(2, "little")
        + (72).to_bytes(2, "little") * 2
    )
    pcx += (
        bytes(c for rgbv in palette16 for c in rgbv)
        + bytes([0, planes])
        + bpl.to_bytes(2, "little")
        + (1).to_bytes(2, "little")
        + bytes(58)
    )
    for y in range(h):
        for plane in range(planes):
            line = bytearray(bpl)
            for x in range(w):
                if idx[y * w + x] >> plane & 1:
                    line[x // 8] |= 0x80 >> (x % 8)
            for b in line:
                pcx += bytes([0xC1, b]) if b >= 0xC0 else bytes([b])
    put("pcx", "four-planes-16-colour", "pcx", bytes(pcx), 3, 8)


def patch_dpx_packing(out: Output, m: Master):
    t = m.tag()
    w, h = m.size
    src = out.root / "dpx" / f"{t}-rgb10.dpx"
    if not src.exists():
        return
    data = src.read_bytes()
    order = "big" if data[:4] == b"SDPX" else "little"
    current = int.from_bytes(data[804:806], order)
    offset = int.from_bytes(data[4:8], order)
    for target, name in ((1, "pack-method-a"), (2, "pack-method-b")):
        copy = bytearray(data)
        if target != current:
            copy[804:806] = target.to_bytes(2, order)
            for i in range(offset, len(copy) - 3, 4):
                word = int.from_bytes(copy[i : i + 4], order)
                word = word >> 2 if current == 1 else word << 2 & 0xFFFFFFFF
                copy[i : i + 4] = word.to_bytes(4, order)
        p = out.path("dpx", f"{t}-rgb10-{name}", "dpx")
        p.write_bytes(bytes(copy))
        out.record("dpx", p, w, h, 3, 10)


def jp2_with_icc(data: bytes, icc: bytes) -> bytes:
    """Replaces the enumerated colr box of a JP2 file with a restricted ICC profile (colr method 2)."""
    import struct

    at = 0
    while at + 8 <= len(data):
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        if kind == b"jp2h":
            inner, end = at + 8, at + size
            while inner + 8 <= end:
                isize, ikind = struct.unpack(">I4s", data[inner : inner + 8])
                if ikind == b"colr":
                    colr = struct.pack(">I4sBBB", 11 + len(icc), b"colr", 2, 0, 0) + icc
                    new_jp2h = data[at + 8 : inner] + colr + data[inner + isize : end]
                    return data[:at] + struct.pack(">I4s", 8 + len(new_jp2h), b"jp2h") + new_jp2h + data[end:]
                inner += isize
        at += max(size, 8)
    return data


def gen_closeout(out: Output, m: Master):
    """The remaining corpus gaps of docs/TODO.md that tools in the container can fill."""

    t = m.tag()
    w, h = m.size
    rgb, rgba = m.files["rgb"], m.files["rgba"]
    ppm = m.workdir / f"{m.name}_rgb.ppm"
    ppm16 = m.workdir / f"{m.name}_rgb16.ppm"
    pgm16 = m.workdir / f"{m.name}_gray16.pgm"
    icc_png = m.workdir / f"{m.name}_icc.png"

    def tool(fmt, name, ext, exe, args, channels, bits, size=None, stdout=False):
        if not have(exe):
            out.skip(f"{fmt}/{name}", f"{exe} not installed")
            return None
        p = out.path(fmt, f"{t}-{name}", ext)
        cmd = [exe, *[str(a(p) if callable(a) else a) for a in args]]
        try:
            if stdout:
                with open(p, "wb") as f:
                    subprocess.run(cmd, check=True, stdout=f, stderr=subprocess.DEVNULL)
            else:
                run(*cmd)
        except subprocess.CalledProcessError:
            out.skip(f"{fmt}/{name}", f"{exe} failed")
            p.unlink(missing_ok=True)
            return None
        if not p.exists() or p.stat().st_size == 0:
            out.skip(f"{fmt}/{name}", f"{exe} wrote nothing")
            p.unlink(missing_ok=True)
            return None
        width, height = size or (w, h)
        out.record(fmt, p, width, height, channels, bits)
        return p

    if have("magick"):
        run("magick", str(rgb), "-depth", "16", str(ppm16))
    icc_data = (ROOT / "tests" / "metadata" / "icc.bin").read_bytes()

    tool("jpeg2000", "opj-rgb16-lossless", "j2k", "opj_compress", ["-i", ppm16, "-o", lambda p: p], 3, 16)
    tool("jpeg2000", "opj-rgb16-lossy", "jp2", "opj_compress", ["-i", ppm16, "-o", lambda p: p, "-r", "20"], 3, 16)
    base = tool("jpeg2000", "opj-jp2-base", "jp2", "opj_compress", ["-i", ppm, "-o", lambda p: p], 3, 8)
    if base is not None:
        out.rows.pop()
        target = out.path("jpeg2000", f"{t}-opj-jp2-icc-profile", "jp2")
        target.write_bytes(jp2_with_icc(base.read_bytes(), icc_data))
        base.unlink()
        out.record("jpeg2000", target, w, h, 3, 8)
    tool(
        "htj2k", "opj-ht-lossy-r20", "j2k", "opj_compress", ["-i", ppm, "-o", lambda p: p, "-M", "64", "-r", "20"], 3, 8
    )
    tool("htj2k", "opj-ht-rgb16", "j2k", "opj_compress", ["-i", ppm16, "-o", lambda p: p, "-M", "64"], 3, 16)
    tool("htj2k", "ojph-rgb16", "j2c", "ojph_compress", ["-i", ppm16, "-o", lambda p: p], 3, 16)

    rgb16_png = m.workdir / f"{m.name}_rgb16.png"
    if have("magick"):
        run("magick", str(rgb), "-depth", "16", f"PNG48:{rgb16_png}")
    tool("jxl", "cjxl-rgb16-lossy", "jxl", "cjxl", [rgb16_png, lambda p: p, "-d", "1", "--quiet"], 3, 16)
    tool("jxl", "cjxl-rgb16-lossless", "jxl", "cjxl", [rgb16_png, lambda p: p, "-d", "0", "--quiet"], 3, 16)
    if have("cjpeg"):
        for sample in ("2x2", "2x1", "1x2", "1x1"):
            jpg = m.workdir / f"sampling_{sample}.jpg"
            try:
                run("cjpeg", "-sample", sample, "-outfile", str(jpg), str(ppm))
            except subprocess.CalledProcessError:
                continue
            tool("jxl", f"cjxl-jpeg-recompression-{sample}", "jxl", "cjxl", [jpg, lambda p: p, "--quiet"], 3, 8)
    m.rgb.save(icc_png, icc_profile=icc_data)
    tool("jxl", "cjxl-icc-profile", "jxl", "cjxl", [icc_png, lambda p: p, "-d", "1", "--quiet"], 3, 8)

    if have("magick") and have("cwebp") and have("webpmux"):
        parts = []
        for n, (fw, fh, x, y) in enumerate(((w, h, 0, 0), (w // 2, h // 2, 8, 6), (w // 3, h // 3, 16, 10))):
            png, webp = m.workdir / f"lossy{n}.png", m.workdir / f"lossy{n}.webp"
            run("magick", str(rgba), "-crop", f"{fw}x{fh}+{n * 3}+{n * 2}", "+repage", str(png))
            run("cwebp", "-quiet", "-q", "70", "-alpha_q", "80", str(png), "-o", str(webp))
            parts.append((webp, x, y))
        for name, flags in (
            ("lossy-alpha-blend", ("+50+{x}+{y}+0+b",) * 3),
            ("lossy-alpha-noblend-bg", ("+50+{x}+{y}+1-b",) * 3),
        ):
            p = out.path("webp", f"{t}-webpmux-{name}", "webp")
            cmd = ["webpmux"]
            for (webp, x, y), flag in zip(parts, flags):
                cmd += ["-frame", str(webp), flag.format(x=x, y=y)]
            run(*cmd, "-o", str(p))
            out.record("webp", p, w, h, 4, 8)

    for name, args in (
        ("palette-screen-content", ["-a", "enable-palette=1", "-a", "tune-content=screen"]),
        ("intrabc-screen-content", ["-a", "enable-intrabc=1", "-a", "tune-content=screen"]),
        ("no-cdef", ["-a", "enable-cdef=0"]),
        ("no-restoration", ["-a", "enable-restoration=0"]),
        ("restoration-only", ["-a", "enable-cdef=0", "-a", "enable-restoration=1"]),
        ("no-cfl", ["-a", "enable-cfl-intra=0"]),
        ("smooth-intra-off", ["-a", "enable-smooth-intra=0", "-a", "enable-paeth-intra=0"]),
        ("tx64-off", ["-a", "enable-tx64=0"]),
        ("superres", ["-a", "superres-mode=1", "-a", "superres-denominator=10"]),
        ("speed0-aq", ["-s", "0", "-a", "aq-mode=1"]),
        ("tiles-2x2", ["--tilerowslog2", "1", "--tilecolslog2", "1"]),
    ):
        tool("avif", f"avifenc-tool-{name}", "avif", "avifenc", [*args, "-q", "60", rgb, lambda p: p], 3, 8)

    if have("magick") and have("avifenc"):
        big = m.workdir / "grid128.png"
        run("magick", str(rgb), "-resize", "128x128!", str(big))
        tool(
            "avif",
            "avifenc-grid-2x2",
            "avif",
            "avifenc",
            ["--grid", "2x2", "-q", "60", big, lambda p: p],
            3,
            8,
            size=(128, 128),
        )
        tool(
            "avif",
            "avifenc-grid-1x2",
            "avif",
            "avifenc",
            ["--grid", "1x2", "-q", "60", big, lambda p: p],
            3,
            8,
            size=(128, 128),
        )

    if have("heif-enc"):
        for name, flags, exts in (
            ("jpeg-payload", ["--jpeg", "-q", "85"], "heic"),
            ("jpeg2000-payload", ["--jpeg2000", "-q", "85"], "heic"),
            ("unci-none", ["-U", "--unci-compression", "none"], "heic"),
            ("unci-deflate", ["-U", "--unci-compression", "deflate"], "heic"),
            ("unci-zlib", ["-U", "--unci-compression", "zlib"], "heic"),
            ("unci-brotli", ["-U", "--unci-compression", "brotli"], "heic"),
        ):
            tool("heif", f"heif-enc-{name}", exts, "heif-enc", [*flags, rgb, "-o", lambda p: p], 3, 8)
        tool("heif", "heif-enc-unci-rgba", "heic", "heif-enc", ["-U", rgba, "-o", lambda p: p], 4, 8)

    if have("maketx"):
        tool(
            "exr", "maketx-mipmapped", "exr", "maketx", ["--format", "exr", "-d", "half", rgb, "-o", lambda p: p], 3, 16
        )
    if have("oiiotool"):
        tool("exr", "oiiotool-multipart", "exr", "oiiotool", [rgb, rgb, "--siappend", "-o", lambda p: p], 3, 16)

    if have("magick"):
        tool("psd", "magick-lab", "psd", "magick", [rgb, "-colorspace", "Lab", lambda p: f"PSD:{p}"], 3, 8)

    dxt1 = out.root / "dds" / f"{t}-dxt1.dds"
    if dxt1.exists():
        data = bytearray(dxt1.read_bytes())
        header, payload = bytes(data[:128]), bytes(data[128:])
        header = bytearray(header)
        header[8:12] = (int.from_bytes(header[8:12], "little") & ~0x20000).to_bytes(4, "little")
        header[28:32] = bytes(4)
        caps2 = 0x200 | 0xFC00
        header[112:116] = caps2.to_bytes(4, "little")
        p = out.path("dds", f"{t}-dxt1-cubemap", "dds")
        p.write_bytes(bytes(header) + payload * 6)
        out.record("dds", p, w, h, 3, 8)


def dicom_first_frame(path: Path) -> bytes:
    """The first encapsulated fragment of an explicit VR little endian DICOM file with compressed pixel data."""
    data = path.read_bytes()
    at = data.find(b"\xe0\x7f\x10\x00OB")
    if at < 0:
        raise ValueError("no encapsulated pixel data")
    pos = at + 12
    items = []
    while data[pos : pos + 4] == b"\xfe\xff\x00\xe0":
        length = int.from_bytes(data[pos + 4 : pos + 8], "little")
        items.append(data[pos + 8 : pos + 8 + length])
        pos += 8 + length
    return items[1]


def gen_dicom(out: Output, m: Master):
    """DCMTK encoders produce the JPEG, JPEG-LS and lossless JPEG variants; the codestream is taken out of the DICOM
    wrapper and stored with the other files of its format, so DICOM files themselves are not part of the corpus."""
    if not (have("img2dcm") and have("dcmcjpeg") and have("dcmcjpls")):
        out.skip("dcmtk variants", "dcmtk (img2dcm, dcmcjpeg, dcmcjpls) not installed")
        return
    t = m.tag()
    w, h = m.size
    base = m.workdir / "base.dcm"
    try:
        run("img2dcm", "-i", "BMP", str(m.workdir / f"{m.name}_rgb.bmp"), str(base))
    except subprocess.CalledProcessError:
        out.skip("dcmtk variants", "img2dcm failed")
        return

    def enc(fmt, name, ext, bits, tool, *args):
        wrapped = m.workdir / f"{name}.dcm"
        try:
            run(tool, *args, str(base), str(wrapped))
            frame = dicom_first_frame(wrapped)
        except (subprocess.CalledProcessError, ValueError):
            out.skip(f"{fmt}/{name}", f"{tool} failed")
            return
        p = out.path(fmt, f"{t}-{name}", ext)
        p.write_bytes(frame)
        out.record(fmt, p, w, h, 3, bits)

    enc("jpeg-ls", "dcmtk-lossless", "jls", 8, "dcmcjpls")
    enc("jpeg-ls", "dcmtk-near-lossless-2", "jls", 8, "dcmcjpls", "--encode-nearlossless", "--max-deviation", "2")
    enc("jpeg-lossless", "dcmtk-sv1", "jpg", 8, "dcmcjpeg", "+e1")
    enc("jpeg", "dcmtk-baseline", "jpg", 8, "dcmcjpeg", "+eb")
    enc("jpeg", "dcmtk-progressive", "jpg", 8, "dcmcjpeg", "+ep")


def prepare_extras(m: Master):
    m.rgb.save(m.workdir / f"{m.name}_rgb.ppm")
    m.rgb.save(m.workdir / f"{m.name}_rgb.bmp")
    m.rgb.save(m.workdir / "recompress.jpg", quality=90)
    m.gray.save(m.workdir / f"{m.name}_gray.pgm")
    run("magick", str(m.files["gray"]), "-depth", "16", str(m.workdir / f"{m.name}_gray16.pgm"))


def write_broken_set(target: Path, root: Path, rows):
    """One truncated and one damaged copy of the smallest 61x37 file of every format (`tests/all/corpus_hostile.rs` reads them)."""
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)
    chosen = {}
    for r in sorted(rows):
        if "61x37" in r[0]:
            size = (root / r[0]).stat().st_size
            if r[1] not in chosen or size < chosen[r[1]][0]:
                chosen[r[1]] = (size, r[0])
    for fmt, (_, rel) in sorted(chosen.items()):
        data = (root / rel).read_bytes()
        name, ext = Path(rel).stem, Path(rel).suffix
        (target / f"{name}.truncated{ext}").write_bytes(data[: max(len(data) * 55 // 100, 1)])
        damaged = bytearray(data)
        at = len(damaged) * 40 // 100
        for i in range(at, min(at + 16, len(damaged))):
            damaged[i] ^= 0xA5 if i % 2 else 0xFF
        (target / f"{name}.damaged{ext}").write_bytes(bytes(damaged))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bench", action="store_true", help="large files into tmp/bench_corpus (not committed)")
    ap.add_argument(
        "--bench-sizes", default="2048x1536", help="with --bench: comma separated WxH list, e.g. 4000x3000,10000x10000"
    )
    ap.add_argument("--only", default="", help="only formats containing this substring")
    args = ap.parse_args()

    sources = sorted(
        p for p in SOURCES.iterdir() if p.suffix.lower() in {".jpg", ".jpeg", ".png", ".webp", ".tif", ".tiff", ".bmp"}
    )
    if not sources:
        sys.exit("corpuss/ has no images")
    if args.bench:
        root, sizes = (
            ROOT / "tmp" / "bench_corpus",
            [tuple(map(int, v.split("x"))) for v in args.bench_sizes.split(",")],
        )
    else:
        root, sizes = ROOT / "tests" / "corpus", [(64, 48), (61, 37)]
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)
    out = Output(root, not args.bench)
    with tempfile.TemporaryDirectory() as tmp:
        PATH_NEEDLES.append(tmp.encode())
        for i, source in enumerate(sources):
            for size in sizes if args.bench else [sizes[i % len(sizes)]] if len(sources) > 1 else sizes:
                work = Path(tmp) / f"{i}-{size[0]}x{size[1]}"
                work.mkdir()
                m = Master(source, i, size, work)
                prepare_extras(m)
                for gen in (
                    gen_pillow,
                    gen_magick,
                    gen_ffmpeg,
                    gen_cli,
                    gen_more,
                    gen_extra,
                    patch_dpx_packing,
                    gen_closeout,
                    gen_dicom,
                ):
                    gen(out, m)
    for r in out.rows:
        scrub(root / r[0])
    rows = [r for r in out.rows if args.only in r[1]]
    for r in out.rows:
        if r not in rows:
            (root / r[0]).unlink(missing_ok=True)
    with open(root / "manifest.tsv", "w") as f:
        f.write("path\tformat\twidth\theight\tchannels\tbits\n")
        for r in sorted(rows):
            f.write("\t".join(map(str, r)) + "\n")
    with open(root / "bench.tsv", "w") as f:
        f.write("# category<TAB>path, input of `imagia-bench --manifest`\n")
        for r in sorted(rows):
            f.write(f"{r[1]}\t{r[0]}\n")
    if not args.bench:
        write_broken_set(root.parent / "corpus_broken", root, rows)
    total = sum((root / r[0]).stat().st_size for r in rows)
    print(f"{len(rows)} files, {total / 1024:.0f} KiB in {root}")
    for what, why in sorted(out.skipped.items()):
        print(f"skipped {what}: {why}")


if __name__ == "__main__":
    main()
