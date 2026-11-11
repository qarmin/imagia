"""Prints the licence of every crate in the dependency tree of the published crates (markdown tables for LICENSE).

Usage: python3 -I scripts/dependency_licenses.py
Normal dependencies are listed with every feature enabled (the superset a user can pull in), dev dependencies only
matter for building the tests.
"""
import subprocess

CRATES = ["imgalifier-heif", "imgalifier-avif"]


def tree(crate: str, kind: str) -> list[tuple[str, str]]:
    out = subprocess.run(
        ["cargo", "tree", "-p", crate, "-e", kind, "--all-features", "--prefix", "none", "--format", "{p}|{l}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    rows = set()
    for line in out.splitlines():
        package, _, licence = line.partition("|")
        package = package.removesuffix(" (*)").strip()
        if not package or "/imgalifier" in package:
            continue
        name, version = package.split(" ")[:2]
        rows.add((f"{name} {version.lstrip('v')}" + (" (proc macro)" if "(proc-macro)" in package else ""), licence.removesuffix(" (*)").strip()))
    return sorted(rows)


def main() -> None:
    for kind, title in (("normal", "Dependencies"), ("dev", "Dev dependencies (tests and examples only)")):
        for crate in CRATES:
            rows = tree(crate, kind)
            if not rows:
                continue
            print(f"#### {crate}: {title.lower()}\n")
            print("| crate | licence |")
            print("|---|---|")
            for name, licence in rows:
                print(f"| {name} | {licence} |")
            print()


if __name__ == "__main__":
    main()
