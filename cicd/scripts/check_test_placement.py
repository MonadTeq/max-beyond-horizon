#!/usr/bin/env python3
"""Lock: no new integration tests inside `src/`, and a declared tests/ category.

Policy (owner decision 9, 2026-12-05; docs/qa/test-infrastructure-design.md
§9.1/D10): integration tests live in `tests/*.rs`, unit tests live in `src/`
(the `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` module or, per D2, an
inline `#[cfg(test)] mod tests`). Integration tests are migrated
`src/ -> tests/` "on touch"; this grep gate keeps NEW ones out.

A test module in `src/` is treated as an integration test when it touches the
public cross-crate facade the rule names — `GameUniverse`, the network
dispatcher/session, save/load, or the telemetry stack. `*_tests.rs` files are
the unit-test module convention (Q2) and are not flagged; the known clusters of
PLAN.md §8 are grandfathered in BASELINE and the list narrows as the migration
proceeds.

The tests/ integrator (Ar1) additionally declares its category in the first
header line of every category file — `//! Category: core` — and the directory
must match the declaration; an unknown `tests/` subdirectory is a violation.

Usage:
    python check_test_placement.py [ROOT]
    python check_test_placement.py --self-test

Exit code: 0 = no violations, 1 = violations.
"""

import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# PLAN.md §8 "Audit of tests (integration in src/)": the known clusters that
# are migrated "on touch". They may only shrink.
BASELINE = (
    "crates/max_core/src/universe/scenario_tests/",
)

TEST_ATTR = re.compile(r"#\[(test|rstest|cmp)\b")
INTEGRATION = re.compile(
    r"\bGameUniverse\b"          # the simulation facade
    r"|\bNetworkDispatcher\b"    # the network dispatcher
    r"|\bmax_net::"              # the transport crate
    r"|\bPeerLink\b|\bSession\b"  # network session
    r"|\bsave_load\b|\bload_game\b|\bsave_game\b"  # save/load paths
    r"|\bopentelemetry\b|\btracing_subscriber\b|\bOTLP\b"  # the telemetry stack (Ar9)
)

# Ar1: the integrator categories (`docs/qa/test-infrastructure-design.md`
# §3.1/§3.4) and the non-category directories under `tests/`.
CATEGORIES = {"core", "economy", "ai", "net", "units", "ui", "telemetry"}
INTEGRATOR_SUPPORT = {"fixtures", "src"}
CATEGORY_HEADER = re.compile(r"^//! Category: (?P<cat>[a-z]+)\s*$")

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", ".tmp"}


def src_violations(root):
    """The `src/` lock: no integration-style test modules outside the baseline."""
    crates = root / "game-client" / "crates"
    if not crates.is_dir():
        print(f"check_test_placement: no crates directory under {root}", file=sys.stderr)
        return [f"missing: {crates}"]

    violations = []
    for path in sorted(crates.glob("*/src/**/*.rs")):
        rel = path.relative_to(root / "game-client")
        if any(part in SKIP_DIRS for part in rel.parts):
            continue
        if path.name.endswith("_tests.rs"):
            continue  # the unit-test module convention (Q2)
        posix = rel.as_posix()
        if any(posix.startswith(prefix) for prefix in BASELINE):
            continue  # known cluster, migrated on touch
        text = path.read_text(encoding="utf-8", errors="replace")
        if not TEST_ATTR.search(text):
            continue
        match = INTEGRATION.search(text)
        if match:
            violations.append(f"{posix}: test module touches `{match.group(0)}`")
    return violations


def declared_category(text):
    """The category declared in the first non-empty header line, if any."""
    for line in text.splitlines():
        if not line.strip():
            continue
        match = CATEGORY_HEADER.match(line)
        return match.group("cat") if match else None
    return None


def category_violations(root):
    """The Ar1 lock: every integrator file declares a known, matching category."""
    tests = root / "tests"
    if not tests.is_dir():
        return []

    violations = []
    for path in sorted(tests.rglob("*.rs")):
        rel = path.relative_to(root).as_posix()
        parts = path.relative_to(tests).parts
        if any(part in SKIP_DIRS for part in parts):
            continue
        if parts[0] in INTEGRATOR_SUPPORT:
            continue
        if parts[0] not in CATEGORIES:
            violations.append(
                f"{rel}: unknown tests/ category `{parts[0]}` "
                f"(known: {', '.join(sorted(CATEGORIES))})"
            )
            continue
        declared = declared_category(path.read_text(encoding="utf-8", errors="replace"))
        if declared is None:
            violations.append(
                f"{rel}: missing the `//! Category: {parts[0]}` header declaration"
            )
        elif declared != parts[0]:
            violations.append(
                f"{rel}: declares category `{declared}` but lives in `{parts[0]}/`"
            )
    return violations


SELF_TEST_FILES = {
    # A correct category file.
    "tests/core/main.rs": "//! Category: core\n\n#[test]\nfn ok() {}\n",
    # A support submodule in a category directory.
    "tests/ai/helper.rs": "//! Category: ai\n\npub fn helper() {}\n",
    # A declaration mismatch.
    "tests/units/main.rs": "//! Category: core\n\n#[test]\nfn wrong() {}\n",
    # An unknown category directory.
    "tests/weird/main.rs": "//! Category: weird\n\n#[test]\nfn unknown() {}\n",
    # A missing declaration.
    "tests/net/main.rs": "use max_net::Packet;\n",
    # The integrator support library is not a category file.
    "tests/src/lib.rs": "pub fn support() {}\n",
}

SELF_TEST_SRC = {
    # A new integration-style test in src/ — caught by the existing lock.
    "game-client/crates/max_core/src/rogue.rs": (
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { let _ = GameUniverse::default(); }\n}\n"
    ),
    # The telemetry terms are integration signals too (Ar9).
    "game-client/crates/max_core/src/rogue_telemetry.rs": (
        "#[test]\nfn t() { let _ = opentelemetry::global::meter(\"x\"); }\n"
    ),
    # A unit-test side file is not flagged.
    "game-client/crates/max_core/src/ok_tests.rs": "#[test]\nfn t() {}\n",
}


def self_test():
    """Prove the category lock and the extended src/ terms on synthetic trees."""
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for rel, text in {**SELF_TEST_FILES, **SELF_TEST_SRC}.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")

        category = category_violations(root)
        expected_category = ("tests/units/main.rs", "tests/weird/main.rs", "tests/net/main.rs")
        for token in expected_category:
            if not any(token in violation for violation in category):
                ok = False
                print(f"FAIL self-test category: expected a violation for {token}, got {category}")
        if len(category) != len(expected_category):
            ok = False
            print(f"FAIL self-test category: expected {len(expected_category)} violations, got {len(category)}")
        if ok:
            print(f"ok   self-test category lock: {len(category)} violation(s) on the synthetic tree")

        src = src_violations(root)
        expected_src = ("rogue.rs", "rogue_telemetry.rs")
        for token in expected_src:
            if not any(token in violation for violation in src):
                ok = False
                print(f"FAIL self-test src: expected a violation for {token}, got {src}")
        if any("ok_tests.rs" in violation for violation in src):
            ok = False
            print("FAIL self-test src: a *_tests.rs unit file must not be flagged")
        if len(src) != len(expected_src):
            ok = False
            print(f"FAIL self-test src: expected {len(expected_src)} violations, got {len(src)}")
        if ok:
            print(f"ok   self-test src lock: {len(src)} violation(s) on the synthetic tree")
    return 0 if ok else 1


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    if argv and argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0
    if argv and argv[0] == "--self-test":
        return self_test()

    root = Path(argv[0]).resolve() if argv else ROOT
    violations = src_violations(root) + category_violations(root)

    if violations:
        print("Test-placement violations (docs/development/test-organization.md Ar6/Ar1,")
        print("docs/qa/test-infrastructure-design.md §9):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} violation(s); move integration tests to tests/<category>/ "
            "or fix the `//! Category:` declaration."
        )
        return 1

    print("OK: no new integration tests in src/; every integrator file declares its category.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
