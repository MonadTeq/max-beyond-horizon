#!/usr/bin/env python3
"""Lock: every text file in the repository is UTF-8 without BOM.

Owner decision 2 (2026-12-05, variant 1): everything in the repository is
English, strictly UTF-8 without BOM — source, comments, docs, CI scripts,
configs. This gate rejects any text file that is not valid UTF-8 or that
starts with a byte-order mark (UTF-8 BOM, UTF-16/UTF-32 BOM).

Binary assets, the oracles, vendored third-party trees and submodules are not
scanned (they are not project text).

Usage:
    python check_utf8_bom.py [PATH ...]

Exit code: 0 = every scanned text file is UTF-8 without BOM, 1 = violations.
"""

import sys
from pathlib import Path

# Text files owned by the project. Everything else (images, resources,
# archives, binaries) is not scanned.
TEXT_EXTENSIONS = {
    ".rs", ".sh", ".ps1", ".bat", ".py", ".toml", ".yml", ".yaml", ".md",
    ".jsonc", ".json", ".ini", ".txt", ".qa", ".snap", ".cfg", ".cmake",
    ".c", ".h", ".cpp", ".hpp",
}

# Files without a suffix that are still project text.
TEXT_NAMES = {
    ".gitignore", ".gitattributes", ".gitmodules", "Dockerfile", "LICENSE",
    "Cargo.lock",
}

# Not project text: oracles (read-only), vendored trees, submodules,
# generated output, scratch and build artifacts.
SKIP_DIRS = {
    ".git", ".tmp", "target", "node_modules", "__pycache__",
    "max-cpp-port", "max-cpp-port-docs", "max-original", "max-original-dasm",
    "max-brh-vendor", "max-brh-wiki", "max-brh-assets",
    "bin", "build", "dist",
}

BOMS = (
    b"\xef\xbb\xbf",        # UTF-8
    b"\xff\xfe",            # UTF-16 LE
    b"\xfe\xff",            # UTF-16 BE
    b"\xff\xfe\x00\x00",    # UTF-32 LE
    b"\x00\x00\xfe\xff",    # UTF-32 BE
)


def is_text(path):
    if path.suffix.lower() in TEXT_EXTENSIONS:
        return True
    return path.name in TEXT_NAMES


def check_file(path):
    """Return a list of problem descriptions for one file."""
    raw = path.read_bytes()
    problems = []
    for bom in BOMS:
        if raw.startswith(bom):
            problems.append("BOM " + bom.hex(" "))
            break
    try:
        raw.decode("utf-8")
    except UnicodeDecodeError as error:
        problems.append(f"not UTF-8 (byte {error.start})")
    return problems


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    root = Path(__file__).resolve().parents[2]
    paths = [Path(p) for p in argv] if argv else [root]

    files = []
    for start in paths:
        if start.is_file():
            files.append(start)
            continue
        if not start.is_dir():
            continue
        for path in start.rglob("*"):
            if not path.is_file():
                continue
            try:
                rel = path.relative_to(root)
            except ValueError:
                rel = path
            if any(part in SKIP_DIRS for part in rel.parts):
                continue
            if not is_text(path):
                continue
            files.append(path)

    violations = []
    for path in sorted(set(files)):
        for problem in check_file(path):
            try:
                rel = path.relative_to(root)
            except ValueError:
                rel = path
            violations.append(f"{rel}: {problem}")

    if violations:
        print("Non-UTF-8 or BOM text files found:")
        for violation in violations:
            print("  " + violation)
        print(f"Total: {len(violations)} violation(s) in {len(files)} scanned file(s).")
        return 1

    print(f"OK: {len(files)} text file(s) are UTF-8 without BOM.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
