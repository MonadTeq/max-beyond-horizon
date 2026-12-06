#!/usr/bin/env python3
"""Lock: `PR-<area>-NNN` property ids stay in sync with the registry.

Ar6/Ar7 (`docs/qa/test-infrastructure-design.md` §8/D9, §9/D10): the canon trio
(`test-catalog.md`, `property-registry.md`, `telemetry-catalog.md`) carries the
property rows, and every test that claims a row references its id. This lock
keeps both directions honest:

  1. every `PR-<area>-NNN` that appears in the test code is a registry row;
  2. every registry row that is not `planned` is referenced from the test code
     (a `planned` row is specified but has no test yet — `test-catalog.md`
     §4.2);
  3. registry ids are unique and use a known area letter.

The id scheme (owner decision 2026-12-06, `test-infrastructure-design.md`
§8.3.1): `PR-C-` core/CRC, `PR-E-` economy, `PR-A-` AI, `PR-N-` network,
`PR-U-` units, `PR-I-` UI, `PR-T-` telemetry, `PR-G-` golden/CRC roster.

Usage:
    python check_property_ids.py [ROOT]
    python check_property_ids.py --self-test

Exit code: 0 = the ids are in sync, 1 = violations, 2 = usage error.
"""

import re
import sys
from pathlib import Path

REGISTRY = Path("docs/qa/property-registry.md")

AREA_NAMES = {
    "C": "core/CRC",
    "E": "economy",
    "A": "AI",
    "N": "network",
    "U": "units",
    "I": "UI",
    "T": "telemetry",
    "G": "golden/CRC roster",
}

ID = re.compile(r"\bPR-([A-Z])-(\d{3})\b")

# Test-code roots. `scenario_tests/` holds unit-test modules whose files are not
# named `*_tests.rs`; `tests/src/` of the integrator is support code, not a
# test, so it is skipped.
CRATE_TEST_GLOBS = (
    "game-client/crates/*/tests/**/*.rs",
    "game-client/crates/*/src/**/*_tests.rs",
    "game-client/crates/*/src/**/scenario_tests/**/*.rs",
    "tests/*/**/*.rs",
)

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", ".tmp"}
SKIP_PREFIXES = ("tests/src/", "tests/fixtures/")


def _posix(path, root):
    return path.relative_to(root).as_posix()


def parse_registry(text):
    """Map `PR-<area>-NNN` -> (line number, status) from registry table rows."""
    rows = {}
    duplicates = []
    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not stripped.startswith("|"):
            continue
        cells = [cell.strip() for cell in stripped.strip("|").split("|")]
        if not cells:
            continue
        match = ID.search(cells[0])
        if not match:
            continue
        identifier = match.group(0)
        status_cell = cells[-1].lower()
        # A row is `planned` only when the status cell starts with it: a
        # `covered ...; planned for the driver layer` row has a real test for
        # the covered part and must stay referenced.
        status = "planned" if status_cell.lstrip().startswith("planned") else "active"
        if identifier in rows:
            duplicates.append((identifier, rows[identifier][0], number))
        rows[identifier] = (number, status)
    return rows, duplicates


def collect_code_ids(root):
    """Map `PR-<area>-NNN` -> first `file:line` occurrence in test code."""
    found = {}
    for pattern in CRATE_TEST_GLOBS:
        for path in sorted(root.glob(pattern)):
            rel = _posix(path, root)
            if any(part in SKIP_DIRS for part in rel.split("/")):
                continue
            if any(rel.startswith(prefix) for prefix in SKIP_PREFIXES):
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            for number, line in enumerate(text.splitlines(), 1):
                for match in ID.finditer(line):
                    found.setdefault(match.group(0), f"{rel}:{number}")
    return found


def check(registry_text, code_ids):
    """The pure check: registry rows + a mapping of code ids -> location."""
    rows, duplicates = parse_registry(registry_text)
    violations = []

    for identifier, first, second in duplicates:
        violations.append(f"registry row {identifier} is duplicated (lines {first}, {second})")

    for identifier in sorted(rows):
        area = identifier.split("-")[1]
        if area not in AREA_NAMES:
            violations.append(
                f"registry row {identifier}: unknown area letter `{area}` "
                f"(expected one of {', '.join(sorted(AREA_NAMES))})"
            )
        number, status = rows[identifier]
        if status != "planned" and identifier not in code_ids:
            violations.append(
                f"registry row {identifier} (line {number}) is `{status}` but no test "
                "references it"
            )

    for identifier in sorted(code_ids):
        if identifier not in rows:
            violations.append(
                f"{code_ids[identifier]}: {identifier} is not a `docs/qa/"
                "property-registry.md` row"
            )

    return violations, rows


def self_test():
    """Prove the two directions and the planned exemption on synthetic input."""
    registry = "\n".join(
        [
            "| Property | Category | Where | Tool | Status |",
            "|---|---|---|---|---|",
            "| `PR-E-001` covered row | property | tests/economy | nextest | covered |",
            "| `PR-E-002` planned row | property | tests/economy | nextest | planned |",
            "| `PR-T-001` telemetry row | property | tests/telemetry | nextest | covered |",
            "",
        ]
    )
    cases = {
        "both_directions_ok": (
            registry,
            {"PR-E-001": "tests/economy/main.rs:1", "PR-T-001": "tests/telemetry/main.rs:1"},
            [],
        ),
        "planned_row_may_lack_a_test": (
            registry,
            {"PR-E-001": "tests/economy/main.rs:1", "PR-T-001": "tests/telemetry/main.rs:1"},
            [],
        ),
        "covered_row_missing_a_test": (
            registry,
            {"PR-E-001": "tests/economy/main.rs:1"},
            ["PR-T-001"],
        ),
        "code_id_without_a_row": (
            registry,
            {
                "PR-E-001": "tests/economy/main.rs:1",
                "PR-T-001": "tests/telemetry/main.rs:1",
                "PR-N-999": "tests/net/main.rs:7",
            },
            ["PR-N-999"],
        ),
        "duplicate_registry_row": (
            registry + "| `PR-E-001` again | property | tests/economy | nextest | covered |\n",
            {"PR-E-001": "tests/economy/main.rs:1", "PR-T-001": "tests/telemetry/main.rs:1"},
            ["duplicated"],
        ),
    }

    ok = True
    for name, (text, code, expected) in cases.items():
        violations, _ = check(text, code)
        if expected:
            hit = all(any(token in violation for violation in violations) for token in expected)
        else:
            hit = not violations
        if not hit:
            ok = False
            print(f"FAIL self-test {name}: expected {expected}, got {violations}")
        else:
            print(f"ok   self-test {name}")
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

    root = Path(argv[0]).resolve() if argv else Path(__file__).resolve().parents[2]
    registry_path = root / REGISTRY
    if not registry_path.is_file():
        print(f"check_property_ids: no registry at {registry_path}", file=sys.stderr)
        return 2

    registry_text = registry_path.read_text(encoding="utf-8", errors="replace")
    code_ids = collect_code_ids(root)
    violations, rows = check(registry_text, code_ids)

    if violations:
        print("Property-id lock violations (Ar6/Ar7, docs/qa/test-infrastructure-design.md §8/§9):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} problem(s); the registry has {len(rows)} row(s), "
            f"the test code references {len(code_ids)} id(s)."
        )
        return 1

    planned = sum(1 for _, status in rows.values() if status == "planned")
    print(
        f"OK: {len(rows)} property id(s) ({planned} planned, no test required), "
        f"{len(code_ids)} referenced from the test code."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
