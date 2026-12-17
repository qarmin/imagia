"""Registry of every benchmarked implementation: who it is, whether it can use threads and how to run it."""

import importlib.util
import os
import re
import shutil
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LJT = ROOT / "tmp" / "tools" / "ljt"
TOOLS_BIN = ROOT / "tmp" / "tools" / "bin"
if TOOLS_BIN.is_dir():
    os.environ["PATH"] = f"{TOOLS_BIN}:{os.environ['PATH']}"
PIL_CONVERT = Path(__file__).resolve().parent / "pil_convert.py"

# kind: own = code in this repository; wrapper = our API over third-party code (htj2k, vendored rav1d);
# dependency = that third-party crate called directly; external = reference that imagia does not use.
# mt: yes / partial (only some stages or modes) / no. It is the declared capability, the measured proof is cpu_wall_ratio.


BuildFn = Callable[..., tuple[list[str], dict[str, str]]]


class Impl:
    def __init__(
        self,
        name: str,
        op: str,
        formats: list[str],
        kind: str,
        mt: str,
        group: str = "decode",
        rust_id: str = "",
        rust_fmt: str = "",
        tool: str = "",
        build: BuildFn | None = None,
        out_ext: str = "",
        alt_ext: str = "",
        kind_by_format: dict[str, str] | None = None,
        note: str = "",
        threads_how: str = "",
        env: dict[str, str] | None = None,
        probe: Callable[[], bool] | None = None,
        version_cmd: tuple[list[str], str] | tuple[()] = (),
    ) -> None:
        self.name = name
        self.op = op
        self.formats = formats
        self.kind = kind
        self.mt = mt
        self.group = group
        self.rust_id = rust_id
        self.rust_fmt = rust_fmt
        self.tool = tool
        self.build = build
        self.out_ext = out_ext
        # comma separated extensions tried in order when the first output extension fails
        self.alt_ext = alt_ext
        self.kind_by_format = kind_by_format if kind_by_format is not None else {}
        self.note = note
        # how a thread count reaches the implementation, shown in the docs and the CSV note column
        self.threads_how = threads_how
        # environment needed to run the tool (also for its version query) and an extra availability test
        self.env = env if env is not None else {}
        self.probe = probe
        self.version_cmd = version_cmd

    def kind_for(self, fmt: str) -> str:
        return self.kind_by_format.get(fmt, self.kind)

    def available(self) -> bool:
        return (not self.tool or shutil.which(self.tool) is not None) and (self.probe is None or self.probe())


ALL_DECODE_FORMATS = [
    "avif",
    "bmp",
    "dds",
    "dpx",
    "exr",
    "gif",
    "hdr",
    "heif",
    "htj2k",
    "ico",
    "jpeg",
    "jpeg-lossless",
    "jpeg-ls",
    "jpeg2000",
    "jxl",
    "png",
    "pnm",
    "psd",
    "qoi",
    "tga",
    "tiff",
    "webp",
]
IMAGE_CRATE_FORMATS = ["bmp", "gif", "ico", "tga", "pnm", "qoi", "hdr", "exr", "dds"]
MAGICK_FORMATS = [f for f in ALL_DECODE_FORMATS if f not in ("htj2k", "jpeg-lossless", "jpeg-ls")]
OIIO_FORMATS = [
    "jpeg",
    "png",
    "tiff",
    "webp",
    "bmp",
    "gif",
    "tga",
    "pnm",
    "hdr",
    "exr",
    "dds",
    "dpx",
    "ico",
    "jpeg2000",
    "heif",
    "avif",
    "psd",
]
FFMPEG_DECODE_FORMATS = [
    "jpeg",
    "png",
    "tiff",
    "webp",
    "jpeg2000",
    "bmp",
    "gif",
    "tga",
    "pnm",
    "qoi",
    "dpx",
    "exr",
    "dds",
    "jpeg-lossless",
    "jpeg-ls",
    "psd",
]

# in-process reference used for the correctness column of decode items (default: imagia itself)
DECODE_REF = {
    "jpeg": "zune-jpeg",
    "png": "png",
    "tiff": "tiff",
    "webp": "image-webp",
    "jxl": "jxl-oxide",
    "jpeg-ls": "codecsls",
    "jpeg2000": "openjp2",
}
for _f in IMAGE_CRATE_FORMATS:
    DECODE_REF[_f] = "image"


def n(t: int) -> str:
    return str(t)


def tool_threads(t: int, single: int = 0) -> str:
    return str(single if t == 1 else t)


def b_djxl(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["djxl", i, o, f"--num_threads={tool_threads(t)}"], {}


def b_opj_dec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["opj_decompress", "-i", i, "-o", o, "-threads", n(t)], {}


def b_ojph_dec(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["ojph_expand", "-i", i, "-o", o], {}


def b_djpeg(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["djpeg", "-pnm", "-outfile", o, i], {}


def b_dwebp(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["dwebp", "-ppm", "-o", o, i] + ([] if t == 1 else ["-mt"]), {}


def b_avifdec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["avifdec", "-j", n(t), i, o], {}


def b_heifdec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["heif-dec", "--codec-threads", n(t), i, o], {}


def b_ffmpeg_dec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    ft = "1" if t == 1 else n(t)
    return [
        "ffmpeg",
        "-v",
        "error",
        "-y",
        "-threads",
        n(t),
        "-filter_threads",
        ft,
        "-i",
        i,
        "-frames:v",
        "1",
        "-pix_fmt",
        "rgb24",
        "-update",
        "1",
        o,
    ], {}


def b_magick_dec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["magick", "-limit", "thread", n(t), i + "[0]", "-depth", "8", o], {
        "MAGICK_THREAD_LIMIT": n(t),
        "OMP_NUM_THREADS": n(t),
    }


def b_oiio_dec(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["oiiotool", "--threads", n(t), i, "-o", o], {}


MAGICK_ENC_ARGS = {
    "jpeg": ["-quality", "90", "-sampling-factor", "4:2:0"],
    "png": [],
    "tiff": ["-compress", "zip"],
    "webp": ["-define", "webp:lossless=true"],
    "webp-fast": ["-define", "webp:lossless=true", "-define", "webp:method=0"],
    "webp-lossy": ["-quality", "75"],
    "jpeg2000": ["-define", "jp2:quality=100"],
}
ENC_EXT = {
    "jpeg": "jpg",
    "png": "png",
    "tiff": "tif",
    "webp": "webp",
    "webp-fast": "webp",
    "webp-lossy": "webp",
    "jxl": "jxl",
    "jpeg2000": "j2k",
    "htj2k": "j2c",
    "jpeg-ls": "jls",
    "qoi": "qoi",
    "bmp": "bmp",
    "tga": "tga",
    "pnm": "ppm",
    "psd": "psd",
    "dds": "dds",
}


def real_format(variant: str) -> str:
    return "webp" if variant in ("webp-lossy", "webp-fast") else variant


def magick_enc(fmt: str) -> BuildFn:
    def build(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
        return ["magick", "-limit", "thread", n(t), i, "-strip", *MAGICK_ENC_ARGS.get(fmt, []), o], {
            "MAGICK_THREAD_LIMIT": n(t),
            "OMP_NUM_THREADS": n(t),
        }

    return build


def ffmpeg_enc(*codec_args: str) -> BuildFn:
    def build(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
        return ["ffmpeg", "-v", "error", "-y", "-threads", n(t), "-i", i, *codec_args, o], {}

    return build


def b_cjxl(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["cjxl", i, o, "-d", "0", "-e", "3", "--quiet", f"--num_threads={tool_threads(t)}"], {}


def b_cwebp(lossy: bool) -> BuildFn:
    def build(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
        return [
            "cwebp",
            "-quiet",
            *(["-q", "75"] if lossy else ["-lossless"]),
            *([] if t == 1 else ["-mt"]),
            "-o",
            o,
            i,
        ], {}

    return build


def b_cjpeg(*extra: str) -> BuildFn:
    def build(_i: str, o: str, _t: int, ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
        return ["cjpeg", "-quality", "90", "-sample", "2x2", *extra, "-outfile", o, ctx["pnm"]], {}

    return build


def b_opj_enc(_i: str, o: str, t: int, ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["opj_compress", "-i", ctx["pnm"], "-o", o, "-threads", n(t)], {}


def b_ojph_enc(_i: str, o: str, _t: int, ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["ojph_compress", "-i", ctx["pnm"], "-o", o, "-reversible", "true"], {}


def b_oxipng(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["oxipng", "-o", "2", "--threads", n(t), "--out", o, i], {}


def b_cjpegli(i: str, o: str, t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["cjpegli", i, o, "-q", "90", "--num_threads=" + tool_threads(t)], {}


def b_piped(tool: str) -> BuildFn:
    """Netpbm style tool that reads a file and writes the picture to stdout."""

    def build(i: str, o: str, _t: int, ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
        return ["sh", "-c", '"$0" "$1" > "$2"', tool, ctx.get("pnm", i), o], {}

    return build


def b_optipng(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["optipng", "-quiet", "-o2", "-out", o, i], {}


def b_pngcrush(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return ["pngcrush", "-q", i, o], {}


def b_ljt_djpeg(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return [str(LJT / "bin" / "djpeg"), "-pnm", "-outfile", o, i], {"LD_LIBRARY_PATH": str(LJT / "lib")}


def b_pillow(i: str, o: str, _t: int, _ctx: dict[str, str]) -> tuple[list[str], dict[str, str]]:
    return [sys.executable, "-I", str(PIL_CONVERT), i, o], {}


def rust_dec(
    name: str,
    formats: list[str],
    kind: str,
    mt: str,
    rust_id: str,
    how: str,
    kind_by_format: dict[str, str] | None = None,
    note: str = "",
) -> Impl:
    return Impl(
        name,
        "decode",
        formats,
        kind,
        mt,
        "decode",
        rust_id=rust_id,
        threads_how=how,
        kind_by_format=kind_by_format or {},
        note=note,
    )


def tool_dec(
    name: str, tool: str, formats: list[str], mt: str, build: BuildFn, ext: str, how: str, note: str = ""
) -> Impl:
    return Impl(
        name,
        "decode",
        formats,
        "external",
        mt,
        "decode",
        tool=tool,
        build=build,
        out_ext=ext,
        threads_how=how,
        note=note,
    )


# (op, group) per imagia encoder name: lossless targets are `encode`, lossy ones `encode-lossy`
OURS_ENCODERS = [
    ("jpeg", "encode-lossy", "jpeg-baseline", "jpeg", "own", "partial"),
    ("jpeg-optimized", "encode-lossy", "jpeg-optimized", "jpeg", "own", "partial"),
    ("jpeg-progressive", "encode-lossy", "jpeg-progressive", "jpeg", "own", "partial"),
    ("png", "encode", "png-default", "png", "own", "yes"),
    ("png-optimized", "encode", "png-optimized", "png", "own", "yes"),
    ("tiff", "encode", "tiff-deflate", "tiff", "own", "yes"),
    ("webp", "encode", "webp-lossless", "webp", "own", "partial"),
    ("webp-fast", "encode", "webp-lossless-fast", "webp", "own", "partial"),
    ("webp-lossy", "encode-lossy", "webp-lossy", "webp", "own", "no"),
    ("jxl", "encode", "jxl-lossless", "jxl", "own", "yes"),
    ("jpeg2000", "encode", "jpeg2000-lossless", "jpeg2000", "wrapper", "partial"),
    ("htj2k", "encode", "htj2k-lossless", "htj2k", "wrapper", "partial"),
    ("jpeg-ls", "encode", "jpeg-ls-lossless", "jpeg-ls", "own", "no"),
] + [(f, "encode", f + "-default", f, "own", "no") for f in ("qoi", "bmp", "tga", "pnm", "psd", "dds")]

SIMPLE_ENC = ["qoi", "bmp", "tga", "pnm", "psd", "dds"]


def build_registry() -> list[Impl]:
    r = []
    r.append(
        rust_dec(
            "imagia",
            ALL_DECODE_FORMATS,
            "own",
            "partial",
            "imagia",
            "Decode::threads(N)",
            {"jpeg2000": "own", "jxl": "own", "htj2k": "wrapper", "avif": "wrapper"},
            "htj2k: htj2k crate, avif: vendored rav1d",
        )
    )
    r.append(rust_dec("zune-jpeg", ["jpeg"], "external", "no", "zune-jpeg", "single-threaded crate"))
    r.append(
        rust_dec(
            "jpeg-decoder",
            ["jpeg"],
            "external",
            "no",
            "jpeg-decoder",
            "single-threaded here (its rayon feature is off)",
        )
    )
    r.append(rust_dec("png", ["png"], "external", "no", "png", "single-threaded crate"))
    r.append(rust_dec("tiff", ["tiff"], "external", "no", "tiff", "single-threaded crate"))
    r.append(
        rust_dec(
            "image-webp",
            ["webp"],
            "dependency",
            "no",
            "image-webp",
            "single-threaded crate (used by imagia for animated WebP)",
        )
    )
    r.append(
        rust_dec("jxl-oxide", ["jxl"], "dependency", "yes", "jxl-oxide", "JxlThreadPool::none() or rayon pool of N")
    )
    r.append(
        rust_dec(
            "openjp2",
            ["jpeg2000"],
            "dependency",
            "partial",
            "openjp2",
            "supports threads, the harness leaves them off (used by imagia for JPEG 2000)",
        )
    )
    r.append(rust_dec("hayro-jpeg2000", ["jpeg2000"], "external", "no", "hayro-jpeg2000", "single-threaded crate"))
    r.append(rust_dec("codecsls", ["jpeg-ls"], "external", "no", "codecsls", "single-threaded crate"))
    r.append(rust_dec("dcmnorm-jpegls", ["jpeg-ls"], "external", "no", "dcmnorm-jpegls", "single-threaded crate"))
    r.append(rust_dec("image", IMAGE_CRATE_FORMATS, "external", "no", "image", "single-threaded crate"))
    r.append(tool_dec("djxl", "djxl", ["jxl"], "yes", b_djxl, "ppm", "--num_threads=0 (none) or N"))
    r[-1].alt_ext = "pgm,pam"
    r.append(tool_dec("opj_decompress", "opj_decompress", ["jpeg2000", "htj2k"], "yes", b_opj_dec, "pnm", "-threads N"))
    r.append(tool_dec("ojph_expand", "ojph_expand", ["htj2k"], "no", b_ojph_dec, "ppm", "no thread option"))
    r[-1].alt_ext = "pgm"
    r.append(tool_dec("djpeg", "djpeg", ["jpeg"], "no", b_djpeg, "pnm", "no thread option (libjpeg-turbo)"))
    r.append(tool_dec("dwebp", "dwebp", ["webp"], "partial", b_dwebp, "ppm", "-mt or nothing"))
    r.append(tool_dec("avifdec", "avifdec", ["avif"], "yes", b_avifdec, "png", "-j N"))
    r.append(tool_dec("heif-dec", "heif-dec", ["heif"], "partial", b_heifdec, "png", "--codec-threads N"))
    r.append(
        tool_dec("ffmpeg", "ffmpeg", FFMPEG_DECODE_FORMATS, "yes", b_ffmpeg_dec, "ppm", "-threads N -filter_threads N")
    )
    r.append(
        tool_dec(
            "magick",
            "magick",
            MAGICK_FORMATS,
            "partial",
            b_magick_dec,
            "ppm",
            "-limit thread N, MAGICK_THREAD_LIMIT, OMP_NUM_THREADS",
        )
    )
    r.append(tool_dec("oiiotool", "oiiotool", OIIO_FORMATS, "partial", b_oiio_dec, "ppm", "--threads N"))
    ljt = tool_dec(
        "djpeg (libjpeg-turbo 3)",
        str(LJT / "bin" / "djpeg"),
        ["jpeg-lossless"],
        "no",
        b_ljt_djpeg,
        "pnm",
        "no thread option; built by scripts/build_libjpeg_turbo.sh into tmp/tools/ljt (3.x decodes lossless JPEG)",
    )
    ljt.env = {"LD_LIBRARY_PATH": str(LJT / "lib")}
    ljt.version_cmd = ([str(LJT / "bin" / "djpeg"), "-version"], r"version ([\w.]+)")
    r.append(ljt)
    pillow = tool_dec(
        "pillow",
        sys.executable,
        ["dds", "psd"],
        "no",
        b_pillow,
        "ppm",
        "no thread option; includes the Python start and the PIL import (about 50 ms)",
    )
    pillow.probe = lambda: importlib.util.find_spec("PIL") is not None
    pillow.version_cmd = ([sys.executable, "-I", "-c", "import PIL;print(PIL.__version__)"], r"([\d.]+)")
    r.append(pillow)
    for tool_name, fmt, ext in [
        ("tgatoppm", "tga", "ppm"),
        ("bmptopnm", "bmp", "pnm"),
    ]:
        r.append(tool_dec(tool_name, tool_name, [fmt], "no", b_piped(tool_name), ext, "no thread option (Netpbm)"))
    for name, op, group, fmt, kind, mt in OURS_ENCODERS:
        r.append(
            Impl(
                "imagia",
                op,
                [fmt],
                kind,
                mt,
                group,
                rust_id="imagia",
                rust_fmt=name,
                threads_how="Image::encode_threaded(how, N)",
                note=f"Encode variant {name}",
            )
        )

    def crate(
        name: str, op: str, group: str, fmt: str, mt: str, how: str = "single-threaded crate", kind: str = "external"
    ) -> Impl:
        return Impl(name, op, [fmt], kind, mt, group, rust_id=name, threads_how=how)

    r += [
        crate("png", "encode", "png-default", "png", "no"),
        crate("tiff", "encode", "tiff-deflate", "tiff", "no"),
        crate("image-webp", "encode", "webp-lossless-fast", "webp", "no", kind="dependency"),
        crate("jxl-encoder", "encode", "jxl-lossless", "jxl", "yes", "LosslessConfig::with_threads(N), effort 3"),
        crate("jpeg-encoder", "encode-lossy", "jpeg-baseline", "jpeg", "no"),
        crate("mozjpeg-rs", "encode-lossy", "jpeg-baseline", "jpeg", "no"),
    ]

    def tool(name: str, tool: str, op: str, group: str, fmt: str, mt: str, build: BuildFn, how: str) -> Impl:
        return Impl(
            name,
            op,
            [real_format(fmt)],
            "external",
            mt,
            group,
            tool=tool,
            build=build,
            out_ext=ENC_EXT[fmt],
            threads_how=how,
        )

    r += [
        tool(
            "cjpeg",
            "cjpeg",
            "encode-lossy",
            "jpeg-baseline",
            "jpeg",
            "no",
            b_cjpeg(),
            "no thread option (libjpeg-turbo)",
        ),
        tool(
            "cjpeg -optimize",
            "cjpeg",
            "encode-lossy",
            "jpeg-optimized",
            "jpeg",
            "no",
            b_cjpeg("-optimize"),
            "no thread option",
        ),
        tool(
            "cjpeg -progressive",
            "cjpeg",
            "encode-lossy",
            "jpeg-progressive",
            "jpeg",
            "no",
            b_cjpeg("-progressive"),
            "no thread option",
        ),
        tool("cjpegli", "cjpegli", "encode-lossy", "jpeg-baseline", "jpeg", "yes", b_cjpegli, "--num_threads=N"),
        tool("cjxl -e 3", "cjxl", "encode", "jxl-lossless", "jxl", "yes", b_cjxl, "--num_threads=0 (none) or N"),
        tool(
            "cwebp -lossless", "cwebp", "encode", "webp-lossless", "webp", "partial", b_cwebp(False), "-mt or nothing"
        ),
        tool(
            "cwebp -q 75",
            "cwebp",
            "encode-lossy",
            "webp-lossy",
            "webp-lossy",
            "partial",
            b_cwebp(True),
            "-mt or nothing",
        ),
        tool("opj_compress", "opj_compress", "encode", "jpeg2000-lossless", "jpeg2000", "yes", b_opj_enc, "-threads N"),
        tool(
            "ojph_compress", "ojph_compress", "encode", "htj2k-lossless", "htj2k", "no", b_ojph_enc, "no thread option"
        ),
        tool("oxipng", "oxipng", "encode", "png-optimized", "png", "yes", b_oxipng, "--threads N"),
        tool("optipng -o2", "optipng", "encode", "png-optimized", "png", "no", b_optipng, "no thread option"),
        tool("pngcrush", "pngcrush", "encode", "png-optimized", "png", "no", b_pngcrush, "no thread option"),
    ]
    for tool_name, fmt in [
        ("ppmtobmp", "bmp"),
        ("ppmtotga", "tga"),
        ("pamtoqoi", "qoi"),
    ]:
        r.append(
            tool(
                tool_name,
                tool_name,
                "encode",
                fmt + "-default",
                fmt,
                "no",
                b_piped(tool_name),
                "no thread option (Netpbm)",
            )
        )
    for fmt, op, group in [
        ("jpeg", "encode-lossy", "jpeg-baseline"),
        ("png", "encode", "png-default"),
        ("tiff", "encode", "tiff-deflate"),
        ("webp", "encode", "webp-lossless"),
        ("webp-fast", "encode", "webp-lossless-fast"),
        ("webp-lossy", "encode-lossy", "webp-lossy"),
        ("jpeg2000", "encode", "jpeg2000-lossless"),
    ] + [(f, "encode", f + "-default") for f in SIMPLE_ENC]:
        r.append(
            tool(
                "magick",
                "magick",
                op,
                group,
                fmt,
                "partial",
                magick_enc(fmt),
                "-limit thread N, MAGICK_THREAD_LIMIT, OMP_NUM_THREADS",
            )
        )
    ff = {
        "png": ["-c", "png"],
        "tiff": ["-c", "tiff", "-compression_algo", "deflate"],
        "webp": ["-c", "libwebp", "-lossless", "1"],
        "webp-fast": ["-c", "libwebp", "-lossless", "1", "-compression_level", "0"],
        "webp-lossy": ["-c", "libwebp", "-quality", "75"],
        "jpeg2000": ["-c", "jpeg2000", "-pred", "1"],
        "qoi": [],
        "bmp": [],
        "tga": [],
        "pnm": ["-pix_fmt", "rgb24"],
        "jpeg-ls": ["-c", "jpegls", "-pix_fmt", "rgb24"],
    }
    for fmt, args in ff.items():
        op = "encode-lossy" if fmt == "webp-lossy" else "encode"
        group = {
            "png": "png-default",
            "tiff": "tiff-deflate",
            "webp": "webp-lossless",
            "webp-fast": "webp-lossless-fast",
            "webp-lossy": "webp-lossy",
            "jpeg2000": "jpeg2000-lossless",
            "jpeg-ls": "jpeg-ls-lossless",
        }.get(fmt, fmt + "-default")
        r.append(tool("ffmpeg", "ffmpeg", op, group, fmt, "yes", ffmpeg_enc(*args), "-threads N"))
    return r


REGISTRY = build_registry()

VERSION_CMDS = {
    "djxl": (["djxl", "--version"], r"djxl (v?[\d.]+)"),
    "cjxl": (["cjxl", "--version"], r"cjxl (v?[\d.]+)"),
    "djpeg": (["djpeg", "-version"], r"version ([\w.]+)"),
    "cjpeg": (["cjpeg", "-version"], r"version ([\w.]+)"),
    "dwebp": (["dwebp", "-version"], r"([\d.]+)"),
    "cwebp": (["cwebp", "-version"], r"([\d.]+)"),
    "avifdec": (["avifdec", "--version"], r"Version: ([\w.]+)"),
    "heif-dec": (["heif-dec", "--version"], r"libheif: ([\d.]+)"),
    "ffmpeg": (["ffmpeg", "-version"], r"ffmpeg version (\S+)"),
    "magick": (["magick", "-version"], r"ImageMagick ([\d.\-]+)"),
    "oiiotool": (["oiiotool", "--version"], r"([\d.]+)"),
    "oxipng": (["oxipng", "--version"], r"([\d.]+)"),
    "cjpegli": (["cjpegli", "--version"], r"([\d.]+)"),
}
VERSION_PACKAGES = {
    "opj_decompress": "libopenjp2-tools",
    "opj_compress": "libopenjp2-tools",
    "ojph_expand": "openjph-tools",
    "ojph_compress": "openjph-tools",
}
_versions = {}


def crate_versions() -> dict[str, str]:
    text = (ROOT / "Cargo.lock").read_text()
    return dict(re.findall(r'name = "([^"]+)"\nversion = "([^"]+)"', text))


def git_version() -> str:
    try:
        sha = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD:src"], cwd=ROOT, capture_output=True, text=True
        ).stdout.strip()
        dirty = subprocess.run(
            ["git", "status", "--porcelain", "--", "src", "bench", "vendor"], cwd=ROOT, capture_output=True, text=True
        ).stdout.strip()
    except OSError:
        return "0.1.0"
    return f"0.1.0+src.{sha}{'-dirty' if dirty else ''}"


def version_of(impl: Impl) -> str:
    key = impl.tool or impl.rust_id
    if key in _versions:
        return _versions[key]
    v = "?"
    if impl.version_cmd:
        try:
            p = subprocess.run(
                impl.version_cmd[0], capture_output=True, text=True, timeout=10, env={**os.environ, **impl.env}
            )
            m = re.search(impl.version_cmd[1], p.stdout + p.stderr)
            v = m.group(1) if m else "?"
        except (OSError, subprocess.TimeoutExpired):
            pass
    elif impl.tool:
        cmd, rx = VERSION_CMDS.get(impl.tool, ([impl.tool, "--version"], r"([\d.]+)"))
        if impl.tool in VERSION_PACKAGES and shutil.which(impl.tool):
            p = subprocess.run(
                ["dpkg-query", "-W", "-f=${Version}", VERSION_PACKAGES[impl.tool]], capture_output=True, text=True
            )
            v = p.stdout.strip() or "?"
        elif shutil.which(cmd[0]):
            try:
                p = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
                m = re.search(rx, p.stdout + p.stderr)
                v = m.group(1) if m else "?"
            except (OSError, subprocess.TimeoutExpired):
                pass
        else:
            v = "tool missing"
    elif impl.rust_id.startswith("imagia"):
        v = git_version()
    else:
        v = crate_versions().get(impl.rust_id.replace("-oxide", "-oxide").replace("zune-jpeg", "zune-jpeg"), "?")
    _versions[key] = v
    return v
