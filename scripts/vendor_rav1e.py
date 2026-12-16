"""Rewrites the copied rav1e sources so they build as `crate::rav1e` of imagia (called by vendor_rav1e.sh)."""
import pathlib
import shutil
import re
import sys

dst = pathlib.Path(sys.argv[1])


def die(message):
    sys.exit(f"vendor_rav1e.py: {message}")


def sub(path, old, new, count=1):
    p = dst / path
    s = p.read_text()
    if old not in s:
        die(f"pattern not found in {path}: {old[:60]!r}")
    p.write_text(s.replace(old, new) if count == 0 else s.replace(old, new, count))


def sub_re(path, pattern, new, flags=re.M):
    p = dst / path
    s = p.read_text()
    s, n = re.subn(pattern, new, s, flags=flags)
    if n == 0:
        die(f"regex not found in {path}: {pattern[:60]!r}")
    p.write_text(s)


def remove_blocks(text, header_regex):
    out, pos = [], 0
    for m in re.finditer(header_regex, text, flags=re.M):
        if m.start() < pos:
            continue
        i = text.index("{", m.end() - 1)
        depth = 0
        for j in range(i, len(text)):
            depth += (text[j] == "{") - (text[j] == "}")
            if depth == 0:
                break
        out.append(text[pos:m.start()])
        pos = j + 1
    out.append(text[pos:])
    return "".join(out)


DROPPED_DERIVES = {"ArgEnum", "FromPrimitive", "Serialize", "Deserialize"}


def strip_derive(match):
    names = [n.strip() for n in match.group(1).split(",") if n.strip()]
    kept = [n for n in names if n not in DROPPED_DERIVES]
    return f"#[derive({', '.join(kept)})]" if kept else ""


files = sorted(dst.rglob("*.rs"))
shim_names = {"bitstream_io", "par"}

for p in files:
    s = p.read_text()
    in_vframe = "v_frame" in p.relative_to(dst).parts
    prefix = "crate::rav1e::v_frame::" if in_vframe else "crate::rav1e::"
    s = re.sub(r"(^|[^$A-Za-z0-9_:])crate::", lambda m: m.group(1) + prefix, s, flags=re.M)
    s = s.replace("$crate::", "$crate::rav1e::")
    s = re.sub(r"\buse v_frame::", "use crate::rav1e::v_frame::", s)
    s = re.sub(r"\buse bitstream_io::", "use crate::rav1e::bitstream_io::", s)
    s = re.sub(r"(?<![\w:])v_frame::", "crate::rav1e::v_frame::", s) if not in_vframe else s
    # features and assembly cfgs are all off; tests (need dev dependencies) are not part of the vendored tree
    s = re.sub(r'feature\s*=\s*"[A-Za-z0-9_-]+"', "any()", s)
    s = re.sub(r"\b(nasm_x86_64|asm_neon)\b", "any()", s)
    s = s.replace("cfg(test)", "cfg(any())").replace("cfg_attr(test,", "cfg_attr(any(),")
    # derives that need proc macro crates
    s = re.sub(r"^\s*#\[arg_enum\([^\]]*\)\]\n", "", s, flags=re.M)
    s = re.sub(r"\buse (arg_enum_proc_macro::ArgEnum|num_derive::FromPrimitive|num_derive::\*);\n", "", s)
    s = re.sub(r"#\[derive\(([^)]*)\)\]", strip_derive, s)
    s = re.sub(r"^\s*#\[(profiling::function|wasm_bindgen)\]\n", "", s, flags=re.M)
    s = re.sub(r"^\s*profiling::scope!\([^;]*;\n", "", s, flags=re.M)
    p.write_text(s)

# ---- patches that need more than a textual rewrite ----
shutil.rmtree(dst / "api" / "channel")

for p in files:
    if not p.exists():
        continue
    s = p.read_text()
    s = re.sub(r"^use crate::rav1e::(serialize|wasm_bindgen)::[^;]*;\n", "", s, flags=re.M)
    s = re.sub(r"^\s*use simd_helpers::cold_for_target_arch;\n", "", s, flags=re.M)
    s = re.sub(r"^\s*#\[cold_for_target_arch\([^\]]*\)\]\n", "", s, flags=re.M)
    s = s.replace("use itertools::izip;", "use crate::rav1e::izip::izip;")
    s = s.replace("use rayon::iter::*;\n", "")
    s = s.replace("pub use av1_grain::*;", "pub use crate::rav1e::grain::*;")
    p.write_text(s)

sub("api/config/encoder.rs", "use itertools::*;\n", "")
sub("api/config/encoder.rs", 'pairs.iter().map(|pair| format!("{}={}", pair.0, pair.1)).join(" ")',
    'pairs.iter().map(|pair| format!("{}={}", pair.0, pair.1)).collect::<Vec<_>>().join(" ")')

sub("deblock.rs", "tile.planes[..planes].par_iter_mut().enumerate()", "tile.planes[..planes].iter_mut().enumerate()")
sub("encoder.rs", """  let (raw_tiles, stats): (Vec<_>, Vec<_>) = ti
    .tile_iter_mut(fs, &mut blocks)
    .zip(cdfs.iter_mut())
    .collect::<Vec<_>>()
    .into_par_iter()
    .map(|(mut ctx, cdf)| {
      encode_tile(fi, &mut ctx.ts, cdf, &mut ctx.tb, inter_cfg)
    })
    .unzip();""", """  let tiles = ti.tile_iter_mut(fs, &mut blocks).zip(cdfs.iter_mut()).collect::<Vec<_>>();
  let (raw_tiles, stats): (Vec<_>, Vec<_>) =
    crate::rav1e::par::map_jobs(tiles, fi.config.threads, |(mut ctx, cdf)| {
      encode_tile(fi, &mut ctx.ts, cdf, &mut ctx.tb, inter_cfg)
    })
    .into_iter()
    .unzip();""")
sub("api/lookahead.rs", """  fi.sequence
    .tiling
    .tile_iter_mut(fs, &mut blocks)
    .collect::<Vec<_>>()
    .into_par_iter()
    .for_each(|mut ctx| {
      let ts = &mut ctx.ts;
      estimate_tile_motion(fi, ts, inter_cfg);
    });""", """  let tiles = fi.sequence.tiling.tile_iter_mut(fs, &mut blocks).collect::<Vec<_>>();
  crate::rav1e::par::map_jobs(tiles, fi.config.threads, |mut ctx| {
    let ts = &mut ctx.ts;
    estimate_tile_motion(fi, ts, inter_cfg);
  });""")

sub("api/context.rs", "  pub(crate) pool: Option<Arc<rayon::ThreadPool>>,\n", "")
sub("api/context.rs", """    match &self.pool {
      Some(pool) => pool.install(run),
      None => run(),
    }""", "    run()", 0)
sub("api/config/mod.rs", "use rayon::{ThreadPool, ThreadPoolBuilder};\n", "")
sub("api/config/mod.rs", "  /// Shared thread pool\n  pub(crate) pool: Option<Arc<ThreadPool>>,\n", "")
sub_re("api/config/mod.rs", r"  /// Create a new threadpool with this configuration.*?\n  }\n\n(?=  /// Creates a \[`Context`\])", "", re.S)
sub("api/config/mod.rs", "    let pool = self.new_thread_pool();\n", "")
sub("api/config/mod.rs", "Context { is_flushing: false, inner, pool, config }", "Context { is_flushing: false, inner, config }")
sub("api/config/mod.rs", "    let mut config = self.enc.clone();\n", "    let mut config = self.enc.clone();\n    config.threads = self.threads;\n")
sub("api/config/encoder.rs", "  pub film_grain_params: Option<Vec<GrainTableSegment>>,\n", "  pub film_grain_params: Option<Vec<GrainTableSegment>>,\n  /// Threads that encode tiles side by side (0 and 1: the calling thread only)\n  pub threads: usize,\n")
sub("api/config/encoder.rs", "      film_grain_params: None,\n", "      film_grain_params: None,\n      threads: 0,\n")

sub_re("stats.rs", r"^\s*#\[serde\([^\]]*\)\]\n", "")
sub("api/internal.rs", "use av_scenechange::SceneChangeDetector;", "use crate::rav1e::scenechange::SceneChangeDetector;")
sub_re("api/internal.rs", r"let mut keyframe_detector = SceneChangeDetector::new\(.*?keyframe_detector\.enable_cache\(\);", "let keyframe_detector = SceneChangeDetector::new();", re.S)
sub_re("api/internal.rs", r"skip_while\((move )?\|\(&output_frameno, _\)\|", lambda m: f"skip_while({m.group(1) or ''}|&(&output_frameno, _)|")
sub("encoder.rs", "pub enum Tune {\n  Psnr,\n  #[default]\n  Psychovisual,\n}\n", """pub enum Tune {
  Psnr,
  #[default]
  Psychovisual,
}

impl std::fmt::Display for Tune {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(match self {
      Tune::Psnr => "Psnr",
      Tune::Psychovisual => "Psychovisual",
    })
  }
}
""")
sub("header.rs", """    let mut data = Vec::new();
    let mut bwle = BitWriter::endian(&mut data, LittleEndian);
    bwle.write_var(bytes * 8, value)?;
    self.write_bytes(&data)""", """    let data = &value.to_le_bytes()[..bytes as usize];
    self.write_bytes(data)""")
sub("header.rs", "use crate::rav1e::bitstream_io::{BigEndian, BitWrite, BitWriter, LittleEndian};", "use crate::rav1e::bitstream_io::{BigEndian, BitWrite, BitWriter};")
