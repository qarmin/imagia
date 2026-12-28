// Runs `examples/corpus_digest.rs` built for WebAssembly over files and prints its lines:
//   node scripts/check_wasm.mjs <corpus_digest.wasm> <file>...
// A `wasm32-wasip1` module gets the current directory, a `wasm32-unknown-unknown` one the bytes of every file.
import { readFileSync } from "node:fs";
import { WASI } from "node:wasi";
import { argv, exit, stderr, stdout } from "node:process";

const [wasm, ...files] = argv.slice(2);
if (!wasm || files.length === 0) {
  stderr.write("usage: check_wasm.mjs <corpus_digest.wasm> <file>...\n");
  exit(2);
}
const module = new WebAssembly.Module(readFileSync(wasm));

if (WebAssembly.Module.imports(module).some((i) => i.module.startsWith("wasi_"))) {
  const wasi = new WASI({ version: "preview1", args: ["corpus_digest", ...files], preopens: { ".": "." } });
  const instance = new WebAssembly.Instance(module, wasi.getImportObject());
  exit(wasi.start(instance));
}

let exports = new WebAssembly.Instance(module, {}).exports;
for (const file of files) {
  const bytes = readFileSync(file);
  let text;
  try {
    const ptr = exports.digest_alloc(bytes.length) >>> 0;
    new Uint8Array(exports.memory.buffer).set(bytes, ptr);
    const packed = BigInt.asUintN(64, exports.digest_file(ptr, bytes.length));
    const lines = new Uint8Array(exports.memory.buffer, Number(packed & 0xffffffffn), Number(packed >> 32n));
    text = new TextDecoder().decode(lines);
  } catch (e) {
    text = `\ttrap\t${e.message}\n`;
    exports = new WebAssembly.Instance(module, {}).exports;
  }
  stdout.write(text.replace(/^(?=\t)/gm, () => file));
}
