#!/usr/bin/env python3
"""Lock: every text file in the repository is UTF-8 without BOM and mojibake-free.

Owner decision 2 (2026-12-05, variant 1): everything in the repository is
English, strictly UTF-8 without BOM — source, comments, docs, CI scripts,
configs. This gate rejects any text file that is not valid UTF-8 or that
starts with a byte-order mark (UTF-8 BOM, UTF-16/UTF-32 BOM).

On top of the encoding check, Rust sources and Markdown documents are scanned
for the characteristic sequences of a wrong-codepage conversion (mojibake,
`docs/development/hard-requirements.md` HR-1.3/HR-7.2): UTF-8 bytes that were
read as Latin-1/Windows-1252 and saved again (an "A-tilde"/"A-circumflex"
prefix followed by a continuation character, the "a-circumflex" plus
typographic punctuation family, and the Cyrillic-lead variants). The patterns
are written as Unicode escapes so this script itself stays free of the very
bytes it rejects.

Binary assets, the oracles, vendored third-party trees and submodules are not
scanned (they are not project text).

Usage:
    python check_utf8_bom.py [PATH ...]

Exit code: 0 = every scanned text file is UTF-8 without BOM and mojibake-free,
1 = violations.
"""

import re
import sys
from pathlib import Path

# Text files owned by the project. Everything else (images, resources,
# archives, binaries) is not scanned.
TEXT_EXTENSIONS = {
    ".rs", ".sh", ".ps1", ".bat", ".py", ".toml", ".yml", ".yaml", ".md",
    ".jsonc", ".json", ".ini", ".txt", ".qa", ".snap", ".cfg", ".cmake",
    ".c", ".h", ".cpp", ".hpp",
}

# The mojibake scan applies to Rust sources and project documentation
# (HR-1.3): the two surfaces where prose and code comments live.
MOJIBAKE_EXTENSIONS = {".rs", ".md"}

# Characteristic sequences of a UTF-8 → Latin-1/Windows-1252 → UTF-8 round
# trip. They are escapes, not literal characters, so the script never carries
# the broken bytes. Ranges: U+0080-U+00BF are the Latin-1 view of a UTF-8
# continuation byte; U+2010-U+203A + U+20AC are the Windows-1252 view of a
# continuation byte in 0x80-0x9F.
MOJIBAKE_PATTERNS = (
    # UTF-8 read as Latin-1: "C3 xx" (for example an em dash or a Cyrillic letter).
    (re.compile("\u00c3[\u0080-\u00bf]"),
     "A-tilde + continuation (UTF-8 read as Latin-1)"),
    # UTF-8 read as Latin-1: "C2 xx" (punctuation and symbols such as the
    # multiplication sign or the non-breaking space).
    (re.compile("\u00c2[\u0080-\u00bf]"),
     "A-circumflex + continuation (UTF-8 read as Latin-1)"),
    # Cyrillic UTF-8 read as Latin-1: "D0/D1 xx" or the Windows-1252
    # typographic continuation of the same bytes.
    (re.compile("[\u00d0\u00d1][\u0080-\u00bf\u2010-\u203a\u20ac]"),
     "Cyrillic lead read as Latin-1"),
    # UTF-8 read as Windows-1252: "E2 xx" (quotes, dashes, the euro sign).
    (re.compile("\u00e2[\u0080-\u00bf\u2010-\u203a\u20ac]"),
     "a-circumflex + continuation (UTF-8 read as Windows-1252)"),
    # The UTF-8 BOM bytes read as Latin-1 text.
    (re.compile("\u00ef[\u00bb\u00bf]"),
     "BOM bytes read as text"),
)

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
    "vendor", "wiki", "game-assets",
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
        text = raw.decode("utf-8")
    except UnicodeDecodeError as error:
        problems.append(f"not UTF-8 (byte {error.start})")
        return problems
    if path.suffix.lower() in MOJIBAKE_EXTENSIONS:
        for number, line in enumerate(text.splitlines(), 1):
            for pattern, label in MOJIBAKE_PATTERNS:
                if pattern.search(line):
                    problems.append(f"mojibake at line {number}: {label}")
                    break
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
        print("Non-UTF-8, BOM or mojibake text files found:")
        for violation in violations:
            print("  " + violation)
        print(f"Total: {len(violations)} violation(s) in {len(files)} scanned file(s).")
        return 1

    print(
        f"OK: {len(files)} text file(s) are UTF-8 without BOM and without mojibake "
        "(Rust sources and Markdown scanned)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
