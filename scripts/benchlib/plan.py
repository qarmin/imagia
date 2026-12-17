"""The list of items of a run: files of the corpus times implementations times thread variants."""

import re
from pathlib import Path

from . import known
from .impls import REGISTRY, ROOT, Impl

TMP = ROOT / "tmp"
DEFAULT_CORPUS = [TMP / "bench_corpus", TMP / "perf_corpus"]
EXT_FORMAT = {"jxl": "jxl", "j2k": "jpeg2000", "jpg": "jpeg"}
ENCODE_SOURCE_GLOBS = ["bench_corpus/png/*-explicit-rgb8.png", "bench_corpus/png/*-gray.png", "perf_corpus/src.png"]


class Item:
    def __init__(self, impl: Impl, fmt: str, file: str, threads: int) -> None:
        self.impl = impl
        self.format = fmt
        self.file = file
        self.threads = threads

    @property
    def op(self) -> str:
        return self.impl.op

    def label(self) -> str:
        name = self.impl.name if self.op == "decode" else f"{self.impl.name} [{self.impl.group}]"
        return f"{self.format} {self.file} {self.op} {name} {self.threads}t"


def corpus_files(roots: list[Path]) -> list[tuple[str, str]]:
    """(format, relative path) of every decodable corpus file, sorted."""
    found = []
    for root in roots:
        if not root.is_dir():
            continue
        for path in sorted(root.rglob("*")):
            if not path.is_file() or path.name == "bench.tsv":
                continue
            fmt = path.parent.name if path.parent != root else EXT_FORMAT.get(path.suffix[1:])
            if fmt:
                found.append((fmt, str(path.relative_to(TMP))))
    return found


def encode_sources() -> list[str]:
    return [str(p.relative_to(TMP)) for g in ENCODE_SOURCE_GLOBS for p in sorted(TMP.glob(g))]


def size_of(rel: str) -> str:
    m = re.search(r"(\d+)x(\d+)", rel)
    return f"{m.group(1)}x{m.group(2)}" if m else ""


def build_plan(
    mode: str,
    mt_threads: int,
    formats: list[str] | None = None,
    file_sub: list[str] | None = None,
    impl_sub: list[str] | None = None,
    op: str | None = None,
    smoke: bool = False,
    roots: list[Path] | None = None,
    largest: bool = False,
) -> list:
    multi = mode != "ultrafast"
    plan = []

    def variants(impl: Impl, fmt: str, file: str) -> list[Item]:
        out = [Item(impl, fmt, file, 1)]
        if multi and impl.mt != "no" and impl.available():
            out.append(Item(impl, fmt, file, mt_threads))
        return out

    def impl_ok(impl: Impl) -> bool:
        return not impl_sub or any(s in impl.name for s in impl_sub)

    def format_ok(fmt: str) -> bool:
        return not formats or fmt in formats

    def file_ok(rel: str) -> bool:
        return not file_sub or any(s in rel for s in file_sub)

    if op in (None, "decode"):
        files = [(f, p) for f, p in corpus_files(roots or DEFAULT_CORPUS) if format_ok(f) and file_ok(p)]
        if largest:
            top = {}
            for f, p in files:
                if f not in top or (TMP / p).stat().st_size > (TMP / top[f]).stat().st_size:
                    top[f] = p
            files = [(f, p) for f, p in files if top[f] == p]
        if smoke:
            seen = {}
            files = [(f, p) for f, p in files if seen.setdefault(f, []).append(p) or len(seen[f]) <= 2]
        for fmt, rel in files:
            for impl in REGISTRY:
                if (
                    impl.op == "decode"
                    and fmt in impl.formats
                    and impl_ok(impl)
                    and not known.skipped(impl.name, "decode", fmt, rel)
                ):
                    plan += variants(impl, fmt, rel)
    if op in (None, "encode"):
        sources = [s for s in encode_sources() if file_ok(s)]
        if smoke:
            sources = sources[:2]
        for rel in sources:
            for impl in REGISTRY:
                if impl.op != "decode" and impl_ok(impl) and format_ok(impl.formats[0]):
                    plan += variants(impl, impl.formats[0], rel)
    # one row per missing tool is enough: the file does not matter
    seen_missing, final = set(), []
    for it in plan:
        if not it.impl.available():
            k = (it.format, it.op, it.impl.name, it.impl.group)
            if k in seen_missing:
                continue
            seen_missing.add(k)
            it = Item(it.impl, it.format, "*", 1)
        final.append(it)
    return final
