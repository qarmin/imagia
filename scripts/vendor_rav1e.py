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
    # JavaScript bindings of v_frame, the only use of the crate wasm-bindgen
    s = s.replace('all(target_arch = "wasm32", target_os = "unknown")', "any()")
    s = s.replace("cfg(test)", "cfg(any())").replace("cfg_attr(test,", "cfg_attr(any(),")
    # derives that need proc macro crates
    s = re.sub(r"^\s*#\[arg_enum\([^\]]*\)\]\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"\buse (arg_enum_proc_macro::ArgEnum|num_derive::FromPrimitive|num_derive::\*);\n", "", s)
    s = re.sub(r"#\[derive\(([^)]*)\)\]", strip_derive, s)
    s = re.sub(r"^\s*#\[(profiling::function|wasm_bindgen)\]\n", "", s, flags=re.MULTILINE)
    s = re.sub(r"^\s*profiling::scope!\([^;]*;\n", "", s, flags=re.MULTILINE)
    # the examples in the documentation name the crate rav1e
    s = re.sub(r"^(\s*/// ```)\n(\s*/// use )", r"\1ignore\n\2", s, flags=re.MULTILINE)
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

# ---- the one-dimensional inverse transforms become a macro, so that they exist for i32 and for vectors of i32 (as upstream does with the forward ones) ----
p = dst / "transform" / "inverse.rs"
s = p.read_text()
start = s.index("/// # Panics\n///\n/// - If `input` or `output` have fewer than 4 items.\npub fn av1_iwht4")
end = s.index("type InvTxfmFn")
body = s[start:end]
tables = re.findall(
    r"^(?:static COSPI_INV|static SINPI_INV|const INV_COS_BIT).*?;\n(?!\d)(?=\n)", body, flags=re.MULTILINE | re.DOTALL
)
if len(tables) != 3:
    die("the constant tables of the inverse transforms are not where they were")
for table in tables:
    body = body.replace(table, "")
body = body.replace("#[inline(always)]\n", "#[inline]\n")
body = body.replace("[i32]", "[$v]")
body = re.sub(r": \[i32; (\d+)\] = \[0; \d+\]", r": [$v; \1] = [<$v>::default(); \1]", body)
body = re.sub(r"^((?:pub )?fn )", r"$(#[$m])?\n\1", body, flags=re.MULTILINE)
(dst / "transform" / "inverse_1d.rs").write_text(
    "// The one-dimensional inverse transforms of rav1e, moved here from inverse.rs by scripts/vendor_rav1e.py.\n\n"
    "macro_rules! impl_inverse_1d {\n  ($v:ty $(, $m:meta)?) => {\n" + re.sub(r"\n{3,}", "\n\n", body) + "  };\n}\n"
)
tables = "\n".join("pub(super) " + table for table in tables)
p.write_text(s[:start] + tables + "\nimpl_inverse_1d!(i32);\n\n" + s[end:])
