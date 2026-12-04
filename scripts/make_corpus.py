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
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SOURCES = ROOT / "corpuss"
TOOLS = {}

LOCAL_TOOLS = ROOT / "tmp" / "ljt" / "bin"
if LOCAL_TOOLS.is_dir():
    os.environ["PATH"] = f"{LOCAL_TOOLS}{os.pathsep}{os.environ['PATH']}"


def have(tool: str) -> bool:
    if tool not in TOOLS:
        TOOLS[tool] = shutil.which(tool) is not None
    return TOOLS[tool]


def run(*cmd: str) -> None:
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def ffmpeg_encoders() -> str:
    if "ffmpeg-enc" not in TOOLS:
        TOOLS["ffmpeg-enc"] = subprocess.run(
            ["ffmpeg", "-hide_banner", "-encoders"], capture_output=True, text=True
        ).stdout if have("ffmpeg") else ""
    return TOOLS["ffmpeg-enc"]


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

    def record(self, fmt, path: Path, width, height, channels, bits):
        self.rows.append((str(path.relative_to(self.root)), fmt, width, height, channels, bits))

    def skip(self, fmt: str, why: str):
        self.skipped.setdefault(fmt, why)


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
    save("jpeg", "444-q95-progressive-optimized", "jpg", m.rgb, 3, subsampling=0, quality=95, progressive=True, optimize=True)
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
    save("jpeg2000", "rgb-tiles-layers", "jp2", m.rgb, 3, tile_size=(32, 32), quality_mode="rates", quality_layers=[40, 10, 3])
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
    conv("tiff", "rgb-tiled-deflate", "tif", m.files["rgb"], 3, 8, "-define", "tiff:tile-geometry=16x16", "-compress", "Zip")
    conv("tiff", "rgb-planar", "tif", m.files["rgb"], 3, 8, "-interlace", "Plane", "-compress", "None")
    conv("tiff", "rgb-bigtiff", "tif", m.files["rgb"], 3, 8, prefix="TIFF64:")
    conv("tiff", "gray-predictor", "tif", m.files["gray"], 1, 8, "-define", "tiff:predictor=2", "-compress", "LZW")
    conv("tiff", "cmyk-lzw", "tif", m.files["rgb"], 4, 8, "-colorspace", "CMYK", "-compress", "LZW")
    conv("tiff", "rgb-jpeg", "tif", m.files["rgb"], 3, 8, "-compress", "JPEG", "-quality", "85")
    conv("tiff", "rgb-lzw-lsb-fill-order", "tif", m.files["rgb"], 3, 8, "-compress", "LZW", "-endian", "MSB")
    conv("tiff", "rgb-little-endian", "tif", m.files["rgb"], 3, 8, "-endian", "LSB", "-compress", "None")
    conv("tiff", "gray-float32", "tif", m.files["gray"], 1, 32, "-define", "quantum:format=floating-point", "-depth", "32", "-compress", "None")
    conv("bmp", "rgb-bmp3", "bmp", m.files["rgb"], 3, 8, prefix="BMP3:")
    conv("bmp", "rgb-rle8", "bmp", m.files["rgb"], 3, 8, "-colors", "256", "-compress", "RLE", prefix="BMP:")
    conv("bmp", "rgb-bitfields565", "bmp", m.files["rgb"], 3, 8, "-define", "bmp:format=bmp4", "-define", "bmp3:alpha=false")
    conv("gif", "gray", "gif", m.files["gray"], 1, 8, "-colors", "256")
    conv("gif", "rgb-interlaced", "gif", m.files["rgb"], 3, 8, "-colors", "200", "-interlace", "GIF")
    conv("hdr", "rgb-radiance", "hdr", m.files["rgb"], 3, 32)
    conv("pnm", "ppm-ascii", "ppm", m.files["rgb"], 3, 8, "-compress", "None", prefix="PPM:")
    conv("pnm", "ppm-16bit", "ppm", m.files["rgb"], 3, 16, "-depth", "16")
    conv("pnm", "pgm-16bit", "pgm", m.files["gray"], 1, 16, "-depth", "16")
    conv("pnm", "pfm-gray-float", "pfm", m.files["gray"], 1, 32, "-depth", "32", "-define", "quantum:format=floating-point")
    conv("png", "gray2bit", "png", m.files["gray"], 1, 2, "-depth", "2", "-define", "png:bit-depth=2", "-define", "png:color-type=0")
    conv("png", "gray4bit", "png", m.files["gray"], 1, 4, "-depth", "4", "-define", "png:bit-depth=4", "-define", "png:color-type=0")
    conv("png", "palette4bit", "png", m.files["rgb"], 3, 8, "-colors", "16", "-define", "png:bit-depth=4", "-define", "png:color-type=3", prefix="PNG8:")
    conv("png", "palette-trns", "png", m.files["rgba"], 4, 8, "-colors", "64", "-define", "png:color-type=3", prefix="PNG8:")
    conv("png", "rgba16-interlaced", "png", m.files["rgba"], 4, 16, "-depth", "16", "-interlace", "PNG", prefix="PNG64:")
    conv("png", "gray16-interlaced", "png", m.files["gray"], 1, 16, "-depth", "16", "-interlace", "PNG", "-define", "png:bit-depth=16")
    conv("tiff", "gray-g4", "tif", m.files["gray"], 1, 1, "-monochrome", "-compress", "Group4")
    conv("tiff", "gray-g3", "tif", m.files["gray"], 1, 1, "-monochrome", "-compress", "Fax")
    conv("tiff", "gray-packbits", "tif", m.files["gray"], 1, 8, "-compress", "RLE")
    conv("tiff", "rgb-zip-predictor", "tif", m.files["rgb"], 3, 8, "-compress", "Zip", "-define", "tiff:predictor=2")
    conv("tiff", "rgb16-zip-predictor", "tif", m.files["rgb"], 3, 16, "-depth", "16", "-compress", "Zip", "-define", "tiff:predictor=2")
    conv("tiff", "rgba-assoc-alpha", "tif", m.files["rgba"], 4, 8, "-compress", "LZW")
    conv("tiff", "gray-4bit", "tif", m.files["gray"], 1, 4, "-depth", "4", "-compress", "None")
    conv("tiff", "gray-32bit", "tif", m.files["gray"], 1, 32, "-depth", "32", "-compress", "None")
    conv("tiff", "rgb-lab", "tif", m.files["rgb"], 3, 8, "-colorspace", "Lab", "-compress", "None")
    conv("tiff", "rgb-strips-rows1", "tif", m.files["rgb"], 3, 8, "-define", "tiff:rows-per-strip=1", "-compress", "LZW")
    conv("tiff", "rgb-jpeg-ycbcr", "tif", m.files["rgb"], 3, 8, "-compress", "JPEG", "-sampling-factor", "2x2", "-quality", "80")
    conv("tiff", "rgb-lzw-bigendian16", "tif", m.files["rgb"], 3, 16, "-depth", "16", "-endian", "MSB", "-compress", "LZW")
    conv("pnm", "pfm-rgb-float", "pfm", m.files["rgb"], 3, 32, "-depth", "32", "-define", "quantum:format=floating-point")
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

    ff("avif", "libaom-420-8bit", "avif", None, 3, 8, "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "30", enc_name="libaom-av1", pix="yuv420p")
    ff("avif", "libaom-444-8bit", "avif", None, 3, 8, "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "20", enc_name="libaom-av1", pix="yuv444p")
    ff("avif", "libaom-420-10bit", "avif", None, 3, 10, "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "30", enc_name="libaom-av1", pix="yuv420p10le")
    ff("avif", "libaom-gray", "avif", None, 1, 8, "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "25", enc_name="libaom-av1", pix="gray", source=m.files["gray"])
    ff("avif", "libaom-alpha", "avif", None, 4, 8, "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "30", enc_name="libaom-av1", pix="yuva420p", source=m.files["rgba"])
    ff("avif", "svtav1-420", "avif", None, 3, 8, "-c:v", "libsvtav1", "-crf", "35", enc_name="libsvtav1", pix="yuv420p")
    ff("avif", "rav1e-420", "avif", None, 3, 8, "-c:v", "librav1e", "-qp", "100", enc_name="librav1e", pix="yuv420p")
    ff("webp", "ffmpeg-lossy", "webp", None, 3, 8, "-c:v", "libwebp", "-quality", "70", enc_name="libwebp")
    ff("webp", "ffmpeg-lossless-alpha", "webp", None, 4, 8, "-c:v", "libwebp", "-lossless", "1", enc_name="libwebp", source=m.files["rgba"])
    ff("jxl", "lossless", "jxl", None, 3, 8, "-c:v", "libjxl", "-distance", "0", enc_name="libjxl")
    ff("jxl", "lossy-d1", "jxl", None, 3, 8, "-c:v", "libjxl", "-distance", "1", enc_name="libjxl")
    ff("jxl", "lossy-d3-effort3", "jxl", None, 3, 8, "-c:v", "libjxl", "-distance", "3", "-effort", "3", enc_name="libjxl")
    ff("jxl", "lossless-alpha", "jxl", None, 4, 8, "-c:v", "libjxl", "-distance", "0", enc_name="libjxl", source=m.files["rgba"])
    ff("jxl", "gray-lossless", "jxl", None, 1, 8, "-c:v", "libjxl", "-distance", "0", enc_name="libjxl", source=m.files["gray"], pix="gray")
    ff("jxl", "lossless-16bit", "jxl", None, 3, 16, "-c:v", "libjxl", "-distance", "0", enc_name="libjxl", source=m.png16["rgb"], pix="rgb48le")
    ff("jpeg2000", "ffmpeg-jpeg2000-lossless", "jp2", None, 3, 8, "-c:v", "jpeg2000", "-pred", "1", enc_name="jpeg2000")
    ff("jpeg-ls", "ffmpeg-lossless-rgb", "jls", None, 3, 8, "-c:v", "jpegls", enc_name="jpegls")
    ff("jpeg-ls", "ffmpeg-near-lossless-gray", "jls", None, 1, 8, "-c:v", "jpegls", "-pred", "2", enc_name="jpegls", source=m.files["gray"], pix="gray")
    ff("jpeg-lossless", "ffmpeg-ljpeg-rgb", "ljpg", None, 3, 8, "-c:v", "ljpeg", enc_name="ljpeg", pix="bgr24")
    ff("exr", "half-rgb", "exr", None, 3, 16, "-c:v", "exr", "-format", "half", enc_name="exr")
    ff("exr", "float-rgb-zip16", "exr", None, 3, 32, "-c:v", "exr", "-format", "float", "-compression", "zip16", enc_name="exr")
    ff("exr", "half-rgb-none", "exr", None, 3, 16, "-c:v", "exr", "-format", "half", "-compression", "none", enc_name="exr")
    ff("exr", "half-rgb-zip1", "exr", None, 3, 16, "-c:v", "exr", "-format", "half", "-compression", "zip1", enc_name="exr")
    ff("exr", "float-rgba-rle", "exr", None, 4, 32, "-c:v", "exr", "-format", "float", "-compression", "rle", enc_name="exr", source=m.files["rgba"])
    ff("exr", "half-rgba-rle", "exr", None, 4, 16, "-c:v", "exr", "-format", "half", "-compression", "rle", enc_name="exr", source=m.files["rgba"])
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
    cli("avif", "avifenc-420-q60", "avif", "avifenc", lambda p: ["avifenc", "-q", "60", "-y", "420", str(rgb), str(p)], 3, 8)
    cli("avif", "avifenc-444-lossless", "avif", "avifenc", lambda p: ["avifenc", "--lossless", str(rgb), str(p)], 3, 8)
    cli("avif", "avifenc-422-10bit", "avif", "avifenc", lambda p: ["avifenc", "-d", "10", "-y", "422", "-q", "50", str(rgb), str(p)], 3, 10)
    cli("avif", "avifenc-12bit", "avif", "avifenc", lambda p: ["avifenc", "-d", "12", "-q", "50", str(rgb), str(p)], 3, 12)
    cli("avif", "avifenc-alpha", "avif", "avifenc", lambda p: ["avifenc", "-q", "60", str(rgba), str(p)], 4, 8)
    cli("avif", "avifenc-gray-yuv400", "avif", "avifenc", lambda p: ["avifenc", "-y", "400", "-q", "60", str(gray), str(p)], 1, 8)
    cli("avif", "avifenc-bt2020-pq-10bit", "avif", "avifenc", lambda p: ["avifenc", "-d", "10", "--cicp", "9/16/9", "-q", "50", str(rgb), str(p)], 3, 10)
    cli("avif", "avifenc-matrix-identity", "avif", "avifenc", lambda p: ["avifenc", "--cicp", "1/13/0", "-y", "444", "-q", "70", str(rgb), str(p)], 3, 8)
    cli("heif", "heif-enc-hevc-420", "heic", "heif-enc", lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(rgb)], 3, 8)
    cli("heif", "heif-enc-hevc-lossless", "heic", "heif-enc", lambda p: ["heif-enc", "-L", "-o", str(p), str(rgb)], 3, 8)
    cli("heif", "heif-enc-hevc-alpha", "heic", "heif-enc", lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(rgba)], 4, 8)
    cli("heif", "heif-enc-hevc-10bit", "heic", "heif-enc", lambda p: ["heif-enc", "-b", "10", "-q", "60", "-o", str(p), str(m.png16["rgb"])], 3, 10)
    cli("heif", "heif-enc-hevc-gray", "heic", "heif-enc", lambda p: ["heif-enc", "-q", "60", "-o", str(p), str(gray)], 1, 8)
    cli("jxl", "cjxl-lossless", "jxl", "cjxl", lambda p: ["cjxl", str(rgb), str(p), "-d", "0", "--quiet"], 3, 8)
    cli("jxl", "cjxl-d1-e9", "jxl", "cjxl", lambda p: ["cjxl", str(rgb), str(p), "-d", "1", "-e", "9", "--quiet"], 3, 8)
    cli("jxl", "cjxl-vardct-d2-progressive", "jxl", "cjxl", lambda p: ["cjxl", str(rgb), str(p), "-d", "2", "-p", "--quiet"], 3, 8)
    cli("jxl", "cjxl-modular-alpha", "jxl", "cjxl", lambda p: ["cjxl", str(rgba), str(p), "-d", "0", "-m", "1", "--quiet"], 4, 8)
    cli("jxl", "cjxl-gray", "jxl", "cjxl", lambda p: ["cjxl", str(gray), str(p), "-d", "0", "--quiet"], 1, 8)
    cli("jxl", "cjxl-16bit-lossless", "jxl", "cjxl", lambda p: ["cjxl", str(m.png16["rgb"]), str(p), "-d", "0", "--quiet"], 3, 16)
    cli("jxl", "cjxl-lossless-jpeg-recompress", "jxl", "cjxl", lambda p: ["cjxl", str(m.workdir / "recompress.jpg"), str(p), "--quiet"], 3, 8)
    cli("webp", "cwebp-lossy-q50", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-q", "50", str(rgb), "-o", str(p)], 3, 8)
    cli("webp", "cwebp-near-lossless", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-near_lossless", "60", str(rgb), "-o", str(p)], 3, 8)
    cli("webp", "cwebp-lossy-alpha-q", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-q", "60", "-alpha_q", "50", str(rgba), "-o", str(p)], 4, 8)
    cli("webp", "cwebp-sharp-yuv", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-sharp_yuv", "-q", "80", str(rgb), "-o", str(p)], 3, 8)
    cli("webp", "cwebp-lossless-z0", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-lossless", "-z", "0", str(rgb), "-o", str(p)], 3, 8)
    cli("webp", "cwebp-lossless-z9-m6", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-lossless", "-z", "9", "-m", "6", str(rgb), "-o", str(p)], 3, 8)
    cli("webp", "cwebp-lossless-exact-alpha", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-lossless", "-exact", str(rgba), "-o", str(p)], 4, 8)
    m.rgb.quantize(40).save(m.workdir / f"{m.name}_pal.png")
    cli("webp", "cwebp-lossless-palette", "webp", "cwebp", lambda p: ["cwebp", "-quiet", "-lossless", "-z", "9", str(m.workdir / f"{m.name}_pal.png"), "-o", str(p)], 3, 8)
    cli("jpeg2000", "opj-rgb-lossless-rpcl", "j2k", "opj_compress", lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_rgb.ppm"), "-o", str(p), "-p", "RPCL"], 3, 8)
    cli("jpeg2000", "opj-rgb-lossy-r30-mct", "jp2", "opj_compress", lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_rgb.ppm"), "-o", str(p), "-r", "30", "-I"], 3, 8)
    cli("jpeg2000", "opj-gray-precincts", "j2k", "opj_compress", lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_gray.pgm"), "-o", str(p), "-c", "[32,32],[32,32]", "-n", "3"], 1, 8)
    cli("jpeg2000", "opj-gray-16bit-lossless", "j2k", "opj_compress", lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_gray16.pgm"), "-o", str(p)], 1, 16)
    cli("jpeg2000", "opj-tiles-eph-sop", "j2k", "opj_compress", lambda p: ["opj_compress", "-i", str(m.workdir / f"{m.name}_rgb.ppm"), "-o", str(p), "-t", "32,32", "-EPH", "-SOP"], 3, 8)
    cli("jpeg", "cjpeg-arithmetic", "jpg", "cjpeg", lambda p: ["cjpeg", "-arithmetic", "-quality", "85", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-420-dct-float-progressive", "jpg", "cjpeg", lambda p: ["cjpeg", "-dct", "float", "-progressive", "-sample", "2x2", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-sampling-1x2-440", "jpg", "cjpeg", lambda p: ["cjpeg", "-sample", "1x2", "-quality", "80", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-sampling-4x1-411", "jpg", "cjpeg", lambda p: ["cjpeg", "-sample", "4x1", "-quality", "80", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-restart-blocks-baseline-noopt", "jpg", "cjpeg", lambda p: ["cjpeg", "-restart", "3", "-baseline", "-quality", "70", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-12bit", "jpg", "cjpeg", lambda p: ["cjpeg", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-12bit-gray", "jpg", "cjpeg", lambda p: ["cjpeg", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")], 1, 12)
    cli("jpeg", "cjpeg-12bit-422", "jpg", "cjpeg", lambda p: ["cjpeg", "-precision", "12", "-sample", "2x1", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-12bit-restart", "jpg", "cjpeg", lambda p: ["cjpeg", "-precision", "12", "-restart", "3", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-12bit-progressive", "jpg", "cjpeg", lambda p: ["cjpeg", "-progressive", "-precision", "12", "-sample", "2x1", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-arithmetic-progressive", "jpg", "cjpeg", lambda p: ["cjpeg", "-progressive", "-arithmetic", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-arithmetic-12bit-progressive-restart", "jpg", "cjpeg", lambda p: ["cjpeg", "-progressive", "-arithmetic", "-precision", "12", "-restart", "3", "-sample", "2x2", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-arithmetic-gray", "jpg", "cjpeg", lambda p: ["cjpeg", "-arithmetic", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")], 1, 8)
    cli("jpeg", "cjpeg-arithmetic-420-restart", "jpg", "cjpeg", lambda p: ["cjpeg", "-arithmetic", "-sample", "2x2", "-restart", "2", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg", "cjpeg-arithmetic-12bit", "jpg", "cjpeg", lambda p: ["cjpeg", "-arithmetic", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 12)
    cli("jpeg", "cjpeg-arithmetic-12bit-gray", "jpg", "cjpeg", lambda p: ["cjpeg", "-arithmetic", "-precision", "12", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")], 1, 12)
    cli("jpeg-lossless", "cjpeg-lossless-psv1", "jpg", "cjpeg", lambda p: ["cjpeg", "-lossless", "1", "-outfile", str(p), str(m.workdir / f"{m.name}_rgb.ppm")], 3, 8)
    cli("jpeg-lossless", "cjpeg-lossless-psv4-pt1", "jpg", "cjpeg", lambda p: ["cjpeg", "-lossless", "4,1", "-outfile", str(p), str(m.workdir / f"{m.name}_gray.pgm")], 1, 8)
    cli("jpeg-lossless", "cjpeg-lossless-psv7-16bit", "jpg", "cjpeg", lambda p: ["cjpeg", "-precision", "16", "-lossless", "7", "-outfile", str(p), str(m.workdir / f"{m.name}_gray16.pgm")], 1, 16)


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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bench", action="store_true", help="large files into tmp/bench_corpus (not committed)")
    ap.add_argument("--only", default="", help="only formats containing this substring")
    args = ap.parse_args()

    sources = sorted(p for p in SOURCES.iterdir() if p.suffix.lower() in {".jpg", ".jpeg", ".png", ".webp", ".tif", ".tiff", ".bmp"})
    if not sources:
        sys.exit("corpuss/ has no images")
    if args.bench:
        root, sizes = ROOT / "tmp" / "bench_corpus", [(2048, 1536)]
    else:
        root, sizes = ROOT / "tests" / "corpus", [(64, 48), (61, 37)]
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)
    out = Output(root, not args.bench)
    with tempfile.TemporaryDirectory() as tmp:
        for i, source in enumerate(sources):
            for size in sizes if args.bench else [sizes[i % len(sizes)]] if len(sources) > 1 else sizes:
                work = Path(tmp) / f"{i}-{size[0]}x{size[1]}"
                work.mkdir()
                m = Master(source, i, size, work)
                prepare_extras(m)
                for gen in (gen_pillow, gen_magick, gen_ffmpeg, gen_cli, gen_dicom):
                    gen(out, m)
    rows = [r for r in out.rows if args.only in r[1]]
    for r in out.rows:
        if r not in rows:
            (root / r[0]).unlink(missing_ok=True)
    with open(root / "manifest.tsv", "w") as f:
        f.write("path\tformat\twidth\theight\tchannels\tbits\n")
        for r in sorted(rows):
            f.write("\t".join(map(str, r)) + "\n")
    with open(root / "bench.tsv", "w") as f:
        f.write("# category<TAB>path, input of `imgalifier-bench --manifest`\n")
        for r in sorted(rows):
            f.write(f"{r[1]}\t{r[0]}\n")
    total = sum((root / r[0]).stat().st_size for r in rows)
    print(f"{len(rows)} files, {total / 1024:.0f} KiB in {root}")
    for what, why in sorted(out.skipped.items()):
        print(f"skipped {what}: {why}")


if __name__ == "__main__":
    main()
