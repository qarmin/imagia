"""Rewrites the copied rav1e sources so they build as `crate::rav1e` of imagia (called by vendor_rav1e.sh)."""

import pathlib
import re
import shutil
import sys

dst = pathlib.Path(sys.argv[1])


def die(message: str) -> None:
    sys.exit(f"vendor_rav1e.py: {message}")


def sub(path: str, old: str, new: str, count: int = 1) -> None:
    p = dst / path
    s = p.read_text()
    if old not in s:
        die(f"pattern not found in {path}: {old[:60]!r}")
    p.write_text(s.replace(old, new) if count == 0 else s.replace(old, new, count))


def sub_re(path: str, pattern: str, new: str, flags: int = re.MULTILINE) -> None:
    p = dst / path
    s = p.read_text()
    s, n = re.subn(pattern, new, s, flags=flags)
    if n == 0:
        die(f"regex not found in {path}: {pattern[:60]!r}")
    p.write_text(s)


def remove_blocks(text: str, header_regex: str) -> str:
    out, pos = [], 0
    for m in re.finditer(header_regex, text, flags=re.MULTILINE):
        if m.start() < pos:
            continue
        i = text.index("{", m.end() - 1)
        depth = 0
        for j in range(i, len(text)):
            depth += (text[j] == "{") - (text[j] == "}")
            if depth == 0:
                break
        out.append(text[pos : m.start()])
        pos = j + 1
    out.append(text[pos:])
    return "".join(out)


DROPPED_DERIVES = {"ArgEnum", "FromPrimitive", "Serialize", "Deserialize"}


def strip_derive(match: re.Match[str]) -> str:
    names = [n.strip() for n in match.group(1).split(",") if n.strip()]
    kept = [n for n in names if n not in DROPPED_DERIVES]
    return f"#[derive({', '.join(kept)})]" if kept else ""


files = sorted(dst.rglob("*.rs"))
shim_names = {"bitstream_io", "par"}

for p in files:
    s = p.read_text()
    in_vframe = "v_frame" in p.relative_to(dst).parts
    prefix = "crate::rav1e::v_frame::" if in_vframe else "crate::rav1e::"
    s = re.sub(r"(^|[^$A-Za-z0-9_:])crate::", lambda m, prefix=prefix: m.group(1) + prefix, s, flags=re.MULTILINE)
    s = s.replace("$crate::", "$crate::rav1e::")
    s = re.sub(r"\buse v_frame::", "use crate::rav1e::v_frame::", s)
    s = re.sub(r"\buse bitstream_io::", "use crate::rav1e::bitstream_io::", s)
    s = re.sub(r"(?<![\w:])v_frame::", "crate::rav1e::v_frame::", s) if not in_vframe else s
    # features and assembly cfgs are all off; tests (need dev dependencies) are not part of the vendored tree
    s = re.sub(r'feature\s*=\s*"[A-Za-z0-9_-]+"', "any()", s)
    s = re.sub(r"\b(nasm_x86_64|asm_neon)\b", "any()", s)
    s = s.replace("cfg(test)", "cfg(any())").replace("cfg_attr(test,", "cfg_attr(any(),")
    # derives that need proc macro crates
    s = re.sub(r"^\s*#\[arg_enum\([^\]]*\)\]\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"\buse (arg_enum_proc_macro::ArgEnum|num_derive::FromPrimitive|num_derive::\*);\n", "", s)
    s = re.sub(r"#\[derive\(([^)]*)\)\]", strip_derive, s)
    s = re.sub(r"^\s*#\[(profiling::function|wasm_bindgen)\]\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"^\s*profiling::scope!\([^;]*;\n", "", s, flags=re.MULTILINE)
    p.write_text(s)

# ---- remaining textual rewrites ----
shutil.rmtree(dst / "api" / "channel")

for p in files:
    if not p.exists():
        continue
    s = p.read_text()
    s = re.sub(r"^use crate::rav1e::(serialize|wasm_bindgen)::[^;]*;\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"^\s*use simd_helpers::cold_for_target_arch;\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"^\s*#\[cold_for_target_arch\([^\]]*\)\]\n", "", s, flags=re.MULTILINE)
    s = s.replace("use itertools::izip;", "use crate::rav1e::izip::izip;")
    s = s.replace("use rayon::iter::*;\n", "")
    s = s.replace("pub use av1_grain::*;", "pub use crate::rav1e::grain::*;")
    p.write_text(s)

sub_re("stats.rs", r"^\s*#\[serde\([^\]]*\)\]\n", "")
