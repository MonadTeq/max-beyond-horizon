#!/usr/bin/env python3
"""Lock: no new integration tests inside `src/` (test-organization.md Ar6/Q2).

Policy (owner decision 9, 2026-12-05): integration tests live in `tests/*.rs`,
unit tests live in `src/` (the `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`
module or, per D2, an inline `#[cfg(test)] mod tests`). Integration tests are
migrated `src/ -> tests/` "on touch"; this grep gate keeps NEW ones out.

A test module in `src/` is treated as an integration test when it touches the
public cross-crate facade the rule names — `GameUniverse`, the network
dispatcher/session, or save/load. `*_tests.rs` files are the unit-test module
convention (Q2) and are not flagged; the known clusters of PLAN.md §8 are
grandfathered in BASELINE and the list narrows as the migration proceeds.

Usage:
    python check_test_placement.py [ROOT]

Exit code: 0 = no new integration tests in src/, 1 = violations.
"""

import re
import sys
from pathlib import Path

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
)

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__"}


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    root = Path(argv[0]).resolve() if argv else Path(__file__).resolve().parents[2]
    crates = root / "max-brh" / "crates"
    if not crates.is_dir():
        print(f"check_test_placement: no crates directory under {root}", file=sys.stderr)
        return 1

    violations = []
    for path in sorted(crates.glob("*/src/**/*.rs")):
        rel = path.relative_to(root / "max-brh")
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

    if violations:
        print("Integration-style tests found in src/ (move them to tests/):")
        for violation in violations:
            print("  " + violation)
        print(
            "Total: "
            f"{len(violations)} violation(s); see max-brh-docs/development/"
            "test-organization.md Ar6/Ar1 and PLAN.md §8."
        )
        return 1

    print("OK: no new integration tests in src/.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
