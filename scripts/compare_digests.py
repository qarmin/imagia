"""Compares the output of examples/corpus_digest.rs of two builds: compare_digests.py <native> <other>.

Lossy JPEG XL goes through the `powf` and `cbrt` of the platform, so its pictures may differ by rounding: there the means of the cells have to agree. Everything else has to be identical.
"""

import pathlib
import re
import sys

TOLERANCE = 0.5
MEANS = re.compile(r"\[([\d. ]+)\]")
SHOWN = 20


def means(line: str) -> list[float]:
    return [float(value) for value in " ".join(MEANS.findall(line)).split()]


def only_rounding(name: str, operation: str, a: str, b: str) -> bool:
    if operation != "jxl-lossy" and not name.endswith(".jxl"):
        return False
    x, y = means(a), means(b)
    return len(x) == len(y) > 0 and all(abs(p - q) <= TOLERANCE for p, q in zip(x, y, strict=True))


def main() -> None:
    native, other = (pathlib.Path(p).read_text(encoding="utf-8").splitlines() for p in sys.argv[1:3])
    if len(native) != len(other) or not native:
        sys.exit(f"FAIL: {len(native)} lines against {len(other)}")
    rounded, wrong = 0, []
    for a, b in zip(native, other, strict=True):
        if a == b:
            continue
        name, operation, _ = a.split("\t", 2)
        if b.startswith(f"{name}\t{operation}\t") and only_rounding(name, operation, a, b):
            rounded += 1
        else:
            wrong.append(f"native {a}\nother  {b}")
    print(f"{len(native)} results, {rounded} differ by rounding (lossy JPEG XL), {len(wrong)} wrong")
    if wrong:
        sys.exit("\n".join(["FAIL", *wrong[:SHOWN]]))


if __name__ == "__main__":
    main()
