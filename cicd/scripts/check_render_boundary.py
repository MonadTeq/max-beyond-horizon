#!/usr/bin/env python3
"""Guardrail: the simulation layer names no presentation type (phase 7 lock).

The unification plan (`docs/analysis/sp-mp-render-audit.md` section 5, phase 7)
keeps the boundary structural, not editorial:

R1  `game-client/crates/max_core/Cargo.toml` declares no dependency on the
    presentation/application crates (`max_render`, `max_app`, `max_assets`,
    `max_net`, `max_drivers`, `max_ai_llm`). The simulation crate cannot link the
    renderer, so an identifier cannot leak in through a dependency either;
R2  no `max_core` source line outside a comment or a string literal names one of
    those crates or a presentation type (`RgbaBuffer`, `SdlWindow`,
    `WindowPresentation`, `SessionFrame`, `ScreenView`, `HdPresenter`,
    `FrameSink`).

`crates/max_app/tests/render_boundary.rs` proves the same facts inside the test
suite (it also coerces `App::render_frame`/`render_frame_hd` to `fn(&App, ..)`,
so a frame producer that gained `&mut self` stops compiling); this script is the
non-test CI copy for the lock step of `cicd/ci.sh`.

Usage:
    python check_render_boundary.py [FILE ...]   # default: the max_core crate
    python check_render_boundary.py --self-test  # prove the detector still fires

Exit code: 0 = clean, 1 = violations found, 2 = usage error / missing file.
"""

import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MAX_CORE = ROOT / "game-client/crates/max_core"

# R1: crates the simulation must not depend on.
FORBIDDEN_DEPS = [
    "max_render",
    "max_app",
    "max_assets",
    "max_net",
    "max_drivers",
    "max_ai_llm",
]

# R2: presentation identifiers that must not appear in the code of `max_core`.
PRESENTATION_NAMES = FORBIDDEN_DEPS + [
    "RgbaBuffer",
    "SdlWindow",
    "WindowPresentation",
    "SessionFrame",
    "ScreenView",
    "HdPresenter",
    "FrameSink",
]

LINE_COMMENT = re.compile(r"//.*")
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)
STRING_LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"')
CHAR_LITERAL = re.compile(r"'(?:[^'\\]|\\.)'")
RAW_STRING = re.compile(r'r#*"(?:.|\n)*?"#*')


def strip_code(text: str) -> str:
    """Code only: comments and string/char literals are removed, line count kept."""
    text = RAW_STRING.sub("", text)
    text = STRING_LITERAL.sub('""', text)
    text = CHAR_LITERAL.sub("''", text)
    text = BLOCK_COMMENT.sub(lambda match: "\n" * match.group(0).count("\n"), text)
    text = LINE_COMMENT.sub("", text)
    return text


def strip_hash_comments(text: str) -> str:
    """TOML comment lines only (`# ...`)."""
    return "\n".join(line.split("#", 1)[0] for line in text.splitlines())


def check_manifest(path: Path) -> list[str]:
    text = strip_hash_comments(path.read_text(encoding="utf-8"))

    return [
        f"{path}: depends on the presentation/application crate `{name}`"
        for name in FORBIDDEN_DEPS
        if re.search(rf"\b{re.escape(name)}\b", text)
    ]


def check_source(path: Path) -> list[str]:
    code = strip_code(path.read_text(encoding="utf-8"))
    problems = []

    for number, line in enumerate(code.splitlines(), start=1):
        for name in PRESENTATION_NAMES:
            if re.search(rf"\b{re.escape(name)}\b", line):
                problems.append(f"{path}:{number}: `{name}` in `{line.strip()}`")

    return problems


def check_tree(root: Path) -> list[str]:
    manifest = root / "Cargo.toml"

    if not manifest.is_file():
        return [f"{manifest}: missing manifest"]

    problems = check_manifest(manifest)
    src = root / "src"

    for path in sorted(src.rglob("*.rs")):
        problems.extend(check_source(path))

    return problems


def self_test() -> int:
    """The detector must still fire on a planted violation."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text(
            '[dependencies]\nmax_render = { path = "../max_render" }\n', encoding="utf-8"
        )
        (root / "src" / "lib.rs").write_text(
            "// a comment may name max_render\n"
            "pub fn ok() -> &'static str { \"max_app in a string is fine\" }\n"
            "fn leak() { let _ = max_render::buffer::RgbaBuffer::new(1, 1); }\n",
            encoding="utf-8",
        )

        problems = check_tree(root)
        joined = "\n".join(problems)

        if "max_render" not in joined or "RgbaBuffer" not in joined:
            print(f"check_render_boundary: self-test FAILED: {joined}", file=sys.stderr)
            return 1

        # The comment and the string literal must stay clean.
        if "a comment may name" in joined or "in a string is fine" in joined:
            print("check_render_boundary: self-test FAILED: comment/string leaked", file=sys.stderr)
            return 1

    print("check_render_boundary: self-test PASS (manifest + source violation detected)")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()

    targets = [Path(argument) for argument in argv if not argument.startswith("-")]

    if not targets:
        targets = [MAX_CORE]

    problems = []
    for target in targets:
        if target.name == "Cargo.toml":
            problems.extend(check_manifest(target))
        elif target.suffix == ".rs":
            problems.extend(check_source(target))
        else:
            problems.extend(check_tree(target))

    if problems:
        print("check_render_boundary: FAIL", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        return 1

    print(
        "check_render_boundary: PASS "
        f"({len(PRESENTATION_NAMES)} names, {len(FORBIDDEN_DEPS)} forbidden deps)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
