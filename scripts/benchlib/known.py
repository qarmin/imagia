"""Cases that are already understood, so a run does not report them again as problems.

skip: the implementation cannot read this file (unsupported feature or tool limitation). The item is not planned, because running it can only produce an error.
diff: the implementation decodes it, but its output differs from the in-process reference by a convention (alpha, orientation, float scaling, ...). The item runs, is timed and
is stored as `known_diff` instead of `mismatch`; it is not used as a speed reference.
Tool errors that only say "not supported" are stored as `unsupported` (UNSUPPORTED_NOTES). `--no-known` runs and reports everything. Rules that were not checked against a third decoder start their reason with "unverified".
"""

import re
import shutil
import subprocess
from dataclasses import dataclass
from functools import cache


@dataclass(frozen=True)
class Rule:
    action: str
    impl: str
    format: str
    file: str
    reason: str

    def matches(self, impl, fmt, file):
        return self.impl in ("*", impl) and self.format in ("*", fmt) and re.search(self.file, file) is not None


def skip(impl, fmt, file, reason):
    return Rule("skip", impl, fmt, file, reason)


def diff(impl, fmt, file, reason):
    return Rule("diff", impl, fmt, file, reason)


ENABLED = True

RULES = [
    skip("bmptopnm", "bmp", r"embedded-(jpeg|png)", "BMP with an embedded JPEG or PNG is not supported by Netpbm"),
    skip("ffmpeg", "bmp", r"embedded-(jpeg|png)", "BMP with an embedded JPEG or PNG is not supported by ffmpeg"),
    skip(
        "image", "bmp", r"embedded-(jpeg|png)", "BMP with an embedded JPEG or PNG is not supported by the image crate"
    ),
    skip("image", "dds", r"uncompressed", "the image crate decodes only block compressed DDS"),
    skip("image", "exr", r"(gray|uint32)", "the image crate needs RGB channels in OpenEXR"),
    skip("magick", "exr", r"uint32", "ImageMagick has no uint32 channels in OpenEXR"),
    skip("image", "ico", r"\.cur$", "the image crate does not know the CUR extension"),
    skip("image", "pnm", r"\.pfm$", "the image crate has no PFM"),
    skip("image", "pnm", r"ascii-row-comments", "the image crate fails on comments between ASCII rows"),
    skip("ffmpeg", "dpx", r"rgba-10bit", "ffmpeg has no RGBA 10-bit DPX"),
    skip("ffmpeg", "fits", r"float64", "ffmpeg has no float64 FITS"),
    skip("ffmpeg", "pcx", r"rgba", "ffmpeg has no RGBA PCX"),
    skip("ffmpeg", "psd", r".", "the ffmpeg PSD decoder fails on every file of the corpus"),
    skip("oiiotool", "tga", r"(colormapped|palette|15bit)", "oiiotool cannot write PNM for palette or 15-bit TGA"),
    skip("oiiotool", "tiff", r"(4bit|float64)", "oiiotool cannot write PNM for 4-bit or float64 TIFF"),
    skip(
        "tiff",
        "tiff",
        r"(1bit|4bit|g4|cmyk|planar|ycbcr)",
        "the benchmark refuses packed bits, separate planes and raw CMYK or YCbCr of the tiff crate (no comparable 8-bit RGB)",
    ),
    skip("pillow", "psd", r"rgb16", "Pillow has no 16-bit PSD"),
    skip("ffmpeg", "tiff", r"(32bit|float|bigtiff|lab)", "ffmpeg has no float, 32-bit, BigTIFF or CIELab TIFF"),
    skip(
        "tiff",
        "tiff",
        r"(32bit|float|g3|signed16|palette|lab)",
        "the tiff crate has no float, 32-bit, signed, Fax, palette or CIELab TIFF",
    ),
    skip("ffmpeg", "webp", r"(anmf|two-frames)", "ffmpeg does not decode animated WebP"),
    skip("sgitopnm", "sgi", r"ffmpeg\.sgi", "sgitopnm rejects the RLE stream written by ffmpeg"),
    diff("magick", "avif", r"alpha-premultiplied", "unverified: premultiplied alpha is handled differently"),
    diff("magick", "heif", r"alpha-premultiplied", "unverified: premultiplied alpha is handled differently"),
    diff("ffmpeg", "bmp", r"argb4444", "unverified: alpha channel of a 4-bit ARGB BMP"),
    diff("magick", "bmp", r"argb4444", "unverified: alpha channel of a 4-bit ARGB BMP"),
    diff("magick", "cineon", r".", "unverified: ImageMagick reads Cineon as logarithmic data"),
    diff("fitstopnm", "fits", r".", "unverified: fitstopnm scales the samples to the data range"),
    diff("ffmpeg", "fits", r"float", "float FITS samples are scaled differently"),
    diff("magick", "fits", r"float", "float FITS samples are scaled differently"),
    diff("ffmpeg", "gif", r"rgba-transparent", "unverified: transparent pixels are composed onto a background"),
    diff("jpeg-decoder", "jpeg", r"(cmyk|ycck)", "the crate returns CMYK samples, the reference converts to RGB"),
    diff("ffmpeg", "jpeg", r"exif-orientation", "ffmpeg applies the EXIF orientation, the reference does not"),
    diff("ffmpeg", "jpeg-lossless", r"ljpeg-rgb", "open question which side is right, see docs/TODO.md"),
    diff("hayro-jpeg2000", "jpeg2000", r"gray-16bit", "unverified: 16-bit gray is reduced to 8 bit differently"),
    diff("ffmpeg", "jpeg2000", r"roi", "ffmpeg ignores the ROI shift"),
    diff(
        "*",
        "jpeg2000",
        r"subsampled-420",
        "the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs)",
    ),
    diff(
        "*",
        "jpeg2000",
        r"subsampled-422",
        "the reference crate does not convert sYCC; imagia equals opj_decompress (tests/all/j2k_subsampled.rs)",
    ),
    diff("magick", "pcx", r"mono", "unverified: polarity of 1-bit PCX"),
    diff("pcxtoppm", "pcx", r"rgba", "unverified: alpha plane of RGBA PCX"),
    diff("magick", "psd", r"rgba", "unverified: alpha of PSD"),
    diff("ffmpeg", "tiff", r"jpeg-ycbcr", "ffmpeg decodes YCbCr JPEG in TIFF differently; imagia equals ImageMagick"),
    diff(
        "xwdtopnm", "xwd", r".", "xwdtopnm differs on some files; on rgb-magick.xwd imagia equals ImageMagick exactly"
    ),
    diff(
        "oiiotool",
        "*",
        r".",
        "oiiotool writes different 8-bit values than every other tool (gray files and some others, PSNR 11.8), see docs/results/BENCHMARKS.md",
    ),
    diff(
        "ffmpeg",
        "tiff",
        r"(tiled|odd-tiles|rgb-jpeg\.)",
        "unverified: ffmpeg decodes these tiled or JPEG-compressed TIFFs differently",
    ),
    diff(
        "imagia",
        "tiff",
        r"rgba-associated",
        "unverified: imagia returns straight alpha, the tiff crate returns the stored premultiplied samples",
    ),
    diff(
        "magick",
        "tiff",
        r"rgba-associated",
        "unverified: ImageMagick keeps the stored premultiplied samples, imagia returns straight alpha",
    ),
    diff("tgatoppm", "tga", r"15bit", "unverified: scaling of 15-bit TGA samples"),
]

# error messages of tools that are limits of the tool or of this machine, not defects: the row becomes `unsupported` (kept, so it is not run again)
UNSUPPORTED_NOTES = [
    (
        "oiiotool",
        r"(?i)pnm does not support|could not find a format|ERROR: read|error reading",
        "oiiotool cannot read the file or write it as PNM (sample type or channel count)",
    ),
    ("dwebp", r"animated WebP", "dwebp does not decode animated WebP"),
    ("heif-dec", r"No decoding plugin", "libheif has no decoding plugin for this payload on this machine"),
    ("magick", r"No decoding plugin", "ImageMagick's libheif has no decoding plugin for this payload on this machine"),
    ("ojph_expand", r"Rsiz bit", "ojph_expand does not read this codestream profile"),
]

# format name that `magick -list format` must list as readable for our format
MAGICK_MODULES = {"jxl": "JXL", "avif": "AVIF", "heif": "HEIC", "webp": "WEBP", "exr": "EXR", "jpeg2000": "J2K"}


@cache
def magick_modules():
    if not shutil.which("magick"):
        return set()
    out = subprocess.run(["magick", "-list", "format"], capture_output=True, text=True).stdout
    rows = [line.split() for line in out.splitlines()[2:]]
    return {r[0].rstrip("*") for r in rows if len(r) > 2 and r[2].startswith("r")}


def find(action, impl, fmt, file):
    return next((r for r in RULES if r.action == action and r.matches(impl, fmt, file)), None)


def no_delegate(impl, fmt):
    module = MAGICK_MODULES.get(fmt)
    return impl == "magick" and module is not None and module not in magick_modules()


def skipped(impl, op, fmt, file):
    """Why this decode item is not run, or None."""
    if not ENABLED or op != "decode":
        return None
    if no_delegate(impl, fmt):
        return f"ImageMagick on this machine has no {MAGICK_MODULES[fmt]} delegate"
    rule = find("skip", impl, fmt, file)
    return rule.reason if rule else None


def reclassify(row):
    """The row as it counts now: a failed row of a skipped item disappears, a known mismatch becomes `known_diff`."""
    if not ENABLED or row["operation"] != "decode":
        return row
    if row["status"] == "error" and skipped(row["implementation"], "decode", row["format"], row["file"]):
        return None
    if row["status"] == "error":
        for impl, pattern, reason in UNSUPPORTED_NOTES:
            if impl == row["implementation"] and re.search(pattern, row["note"]):
                return {**row, "status": "unsupported", "note": f"known: {reason}"}
    if row["status"] == "mismatch":
        rule = find("diff", row["implementation"], row["format"], row["file"])
        if rule:
            return {**row, "status": "known_diff", "note": f"known: {rule.reason}"}
    return row
