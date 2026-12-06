#!/usr/bin/env python3
"""Lock: source files stay below 800 lines (HR-2.2, Ar8/D11).

Two rules, both at the 800-line limit:

  * **production code** — at most 800 non-test lines. `#[cfg(test)]` items and
    their side files (`*_tests.rs`) are masked, and test-only files are exempt
    from this rule (they are covered by the test rule below). The grandfather
    list of `hard-requirements.md` §8 (ticket HARD-DEBT-1, PLAN.md §8) was
    emptied by batch 3 on 2026-12-06: a file above the limit is a violation
    (HR-7.4).
  * **test files** — at most 800 **raw** lines (Ar8, docs/qa/
    test-infrastructure-design.md §10): the crate `tests/*.rs` +
    `tests/support/`, the crate `src/*_tests.rs`, the `scenario_tests/`
    modules, and the integrator's category files. A test file is test code end
    to end, so the mask would count near-zero lines and enforce nothing.

`TEST_GRANDFATHERED` lists every test file that was already above 800 when the
rule landed; it may only shrink (remove an entry when the file is split or
drops below the limit). `qa/tools/*` are separate Cargo projects and keep their
own rules.

Usage:
    python check_file_sizes.py [ROOT]
    python check_file_sizes.py --self-test
    python check_file_sizes.py --list-test-over

Exit code: 0 = no new offender, 1 = at least one new file above the limit,
2 = usage error.
"""

import re
import sys
import tempfile
from pathlib import Path

LIMIT = 800

# Skip directories that are not project Rust sources: oracles (read-only),
# vendored trees, submodules, generated output, scratch and build artifacts.
SKIP_DIRS = {
    ".git", ".tmp", "target", "node_modules", "__pycache__",
    "max-cpp-port", "max-cpp-port-docs", "max-original", "max-original-dasm",
    "vendor", "wiki", "game-assets",
    "bin", "build", "dist",
}

# Test-only directories (HR-2.2: exempt from the non-test limit; counted by the
# raw test-file limit instead, Ar8).
TEST_DIRS = {"tests", "scenario_tests"}

# Grandfathered production files above the limit: `hard-requirements.md` §8
# (2026-12-06), ticket HARD-DEBT-1 (`PLAN.md` §8). The list was emptied by
# batch 3 on 2026-12-06: no file is grandfathered and the list may not grow
# again (an explicit owner decision is required to add batch data; HR-2.2/HR-7.4).
GRANDFATHERED = frozenset()

# Grandfathered TEST files above 800 raw lines (Ar8/D11): measured on this
# checkout when the rule landed (`--list-test-over`); the set may only shrink.
# A new test file enters below 800; a split removes its entry in the same change.
TEST_GRANDFATHERED = frozenset({
    "game-client/crates/max_app/src/assets_tests.rs",
    "game-client/crates/max_app/src/hud_tests.rs",
    "game-client/crates/max_app/src/net/p2p_tests.rs",
    "game-client/crates/max_app/src/net_tests.rs",
    "game-client/crates/max_app/src/panels_tests.rs",
    "game-client/crates/max_app/src/preferences_tests.rs",
    "game-client/crates/max_app/src/settings_tests.rs",
    "game-client/crates/max_app/src/ui_tests.rs",
    "game-client/crates/max_app/src/unitmenu_tests.rs",
    "game-client/crates/max_app/tests/air_intercept_visual_halt.rs",
    "game-client/crates/max_app/tests/app.rs",
    "game-client/crates/max_app/tests/build_site.rs",
    "game-client/crates/max_app/tests/channel_equivalence.rs",
    "game-client/crates/max_app/tests/hd_presentation.rs",
    "game-client/crates/max_app/tests/hot_seat.rs",
    "game-client/crates/max_app/tests/local_sp.rs",
    "game-client/crates/max_app/tests/mouse_input_regressions.rs",
    "game-client/crates/max_app/tests/move_input.rs",
    "game-client/crates/max_app/tests/playtest_fixes.rs",
    "game-client/crates/max_app/tests/preferences.rs",
    "game-client/crates/max_app/tests/presentation_gate.rs",
    "game-client/crates/max_app/tests/qa_driver.rs",
    "game-client/crates/max_app/tests/save_load.rs",
    "game-client/crates/max_app/tests/unit_menu_actions.rs",
    "game-client/crates/max_core/src/access_tests.rs",
    "game-client/crates/max_core/src/classification_tests.rs",
    "game-client/crates/max_core/src/combat_tests.rs",
    "game-client/crates/max_core/src/game_tests.rs",
    "game-client/crates/max_core/src/setup_tests.rs",
    "game-client/crates/max_core/src/unit_order_tests.rs",
    "game-client/crates/max_core/src/universe/scenario_tests/gate3.rs",
    "game-client/crates/max_core/tests/end_turn_movement.rs",
    "game-client/crates/max_core/tests/phase4_save.rs",
    "game-client/crates/max_core/tests/production.rs",
    "game-client/crates/max_core/tests/turn_based_combat.rs",
    "game-client/crates/max_drivers/tests/ai_vs_ai.rs",
    "game-client/crates/max_drivers/tests/bt_training.rs",
    "game-client/crates/max_net/src/host_tests.rs",
    "game-client/crates/max_net/src/wire/wire_tests.rs",
    "game-client/crates/max_render/tests/hd_sprites.rs",
})

CFG_TEST = re.compile(r"^\s*#\[cfg\(test\)\]")


def _item_end(lines, start):
    """End line index of the item that starts at `start` (attributes already skipped).

    The end is the matching closing brace of the first block, or the line with
    the terminating `;`/`,` at bracket depth 0. A struct field ends at its comma;
    a `mod tests;` ends at the semicolon; a function/`mod`/`impl` ends at the
    brace that closes its body.
    """
    paren = 0
    bracket = 0
    for index in range(start, len(lines)):
        line = lines[index]
        for char in line:
            if char == "(":
                paren += 1
            elif char == ")":
                paren = max(0, paren - 1)
            elif char == "[":
                bracket += 1
            elif char == "]":
                bracket = max(0, bracket - 1)
            elif paren == 0 and bracket == 0:
                if char == "{":
                    depth = 0
                    for cursor in range(index, len(lines)):
                        depth += lines[cursor].count("{") - lines[cursor].count("}")
                        if depth <= 0:
                            return cursor
                    return len(lines) - 1
                if char in ";,":
                    return index
    return len(lines) - 1


def non_test_lines(text):
    """Number of lines that are not part of a `#[cfg(test)]` item."""
    lines = text.splitlines()
    skipped = [False] * len(lines)
    index = 0
    while index < len(lines):
        if not CFG_TEST.match(lines[index]):
            index += 1
            continue
        # Skip the attribute block, then measure the item it decorates.
        item = index + 1
        while item < len(lines):
            stripped = lines[item].strip()
            if not stripped or stripped.startswith("#[") or stripped.startswith("//"):
                item += 1
                continue
            break
        if item >= len(lines):
            break
        end = _item_end(lines, item)
        for cursor in range(index, end + 1):
            skipped[cursor] = True
        index = end + 1
    return sum(1 for flag in skipped if not flag)


def is_test_only(rel):
    if rel.name.endswith("_tests.rs"):
        return True
    return any(part in TEST_DIRS for part in rel.parts)


def is_test_file(rel):
    """Whether the file is test code under the raw 800-line rule (Ar8 §10.2).

    The integrator's `tests/src/` is shared support code, not a test file
    (§10.2.2), so it stays under the production rule.
    """
    if rel.name.endswith("_tests.rs"):
        return True
    parts = rel.parts
    if parts and parts[0] == "tests" and len(parts) > 1 and parts[1] == "src":
        return False
    return any(part in TEST_DIRS for part in parts)


def raw_lines(text):
    """The raw line count of a test file (no `#[cfg(test)]` masking, §10.3)."""
    return len(text.splitlines())


def rust_files(root):
    for path in sorted(root.rglob("*.rs")):
        try:
            rel = path.relative_to(root)
        except ValueError:
            continue
        if any(part in SKIP_DIRS for part in rel.parts):
            continue
        yield path, rel.as_posix()


def list_test_over(root):
    """Print every test file above the raw limit (the grandfather-list source)."""
    rows = []
    for path, rel in rust_files(root):
        rel_path = Path(rel)
        if not is_test_file(rel_path):
            continue
        if rel.startswith("qa/tools/"):
            continue
        count = raw_lines(path.read_text(encoding="utf-8", errors="replace"))
        if count > LIMIT:
            rows.append((rel, count))
    for rel, count in rows:
        print(f"{rel}: {count}")
    print(f"Total: {len(rows)} test file(s) above {LIMIT} raw line(s).")
    return 0


SELF_TEST_CASES = {
    "plain_over_limit": (
        "\n".join(f"// line {index}" for index in range(900)) + "\n",
        900,
    ),
    "test_module_excluded": (
        "\n".join(f"// code {index}" for index in range(30))
        + "\n#[cfg(test)]\nmod tests {\n"
        + "\n".join(f"    fn test_{index}() {{}}" for index in range(900))
        + "\n}\n",
        30,
    ),
    "test_field_excluded": (
        "struct S {\n    value: u32,\n    #[cfg(test)]\n    flag: bool,\n}\n",
        3,
    ),
    "test_side_file_module_excluded": (
        "fn live() {}\n\n#[cfg(test)]\n#[path = \"live_tests.rs\"]\nmod tests;\n",
        2,
    ),
}


def self_test():
    """Prove the counter excludes test items and the raw test count is raw."""
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        for name, (source, expected) in SELF_TEST_CASES.items():
            path = Path(tmp) / f"{name}.rs"
            path.write_text(source, encoding="utf-8")
            actual = non_test_lines(path.read_text(encoding="utf-8"))
            if actual != expected:
                ok = False
                print(f"FAIL self-test {name}: expected {expected}, counted {actual}")
            else:
                print(f"ok   self-test {name}: {actual} non-test line(s)")

        # The raw test count does not mask a `#[cfg(test)]` item.
        raw_source = "\n".join(f"fn f{index}() {{}}" for index in range(810)) + "\n"
        raw = raw_lines(raw_source)
        if raw != 810:
            ok = False
            print(f"FAIL self-test raw_count: expected 810, counted {raw}")
        else:
            print(f"ok   self-test raw_count: {raw} raw test line(s)")

        # The path classifier: a category file is a test file, support is not.
        for rel, expected in {
            "tests/core/main.rs": True,
            "tests/src/lib.rs": False,
            "game-client/crates/max_core/tests/phase1_deploy.rs": True,
            "game-client/crates/max_core/src/universe/scenario_tests/gate3.rs": True,
            "game-client/crates/max_core/src/universe.rs": False,
            "game-client/crates/max_app/src/hud_tests.rs": True,
        }.items():
            actual = is_test_file(Path(rel))
            if actual != expected:
                ok = False
                print(f"FAIL self-test classifier {rel}: expected {expected}, got {actual}")
        if ok:
            print("ok   self-test classifier")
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
    if argv and argv[0] == "--list-test-over":
        list_root = (
            Path(argv[1]).resolve() if len(argv) > 1 else Path(__file__).resolve().parents[2]
        )
        return list_test_over(list_root)

    root = Path(argv[0]).resolve() if argv else Path(__file__).resolve().parents[2]
    if not root.is_dir():
        print(f"check_file_sizes: not a directory: {root}", file=sys.stderr)
        return 2

    # The grandfather-list hygiene checks make sense only for the whole repo;
    # an explicit ROOT is a targeted scan.
    strict = not argv

    violations = []
    grandfathered = 0
    test_grandfathered = 0
    stale = []
    scanned = 0
    scanned_test = 0
    scanned_rels = set()
    scanned_test_rels = set()

    for path, rel_string in rust_files(root):
        rel = Path(rel_string)
        text = path.read_text(encoding="utf-8", errors="replace")
        test_code = is_test_file(rel)

        if test_code and rel_string.startswith("qa/tools/"):
            continue  # separate Cargo projects keep their own rules (§10.2.4)

        scanned_rels.add(rel_string)
        if test_code:
            scanned_test += 1
            scanned_test_rels.add(rel_string)
            count = raw_lines(text)
            if count > LIMIT:
                if rel_string in TEST_GRANDFATHERED:
                    test_grandfathered += 1
                else:
                    violations.append(
                        f"{rel_string}: {count} raw test lines (limit {LIMIT}, Ar8)"
                    )
            elif rel_string in TEST_GRANDFATHERED:
                stale.append(f"{rel_string}: {count} raw test lines (test grandfather)")
            continue

        scanned += 1
        count = non_test_lines(text)
        if count > LIMIT:
            if rel_string in GRANDFATHERED:
                grandfathered += 1
            else:
                violations.append(f"{rel_string}: {count} non-test lines (limit {LIMIT})")
        elif rel_string in GRANDFATHERED:
            stale.append(f"{rel_string}: {count} non-test lines")

    if strict:
        for entry in sorted(GRANDFATHERED - scanned_rels):
            violations.append(f"{entry}: grandfathered entry matched no Rust file; remove it")
        for entry in sorted(TEST_GRANDFATHERED - scanned_test_rels):
            violations.append(
                f"{entry}: test grandfather entry matched no test file; remove it"
            )

    if violations:
        print("File-size lock violations (HR-2.2/HR-7.4, Ar8):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} problem(s) in {scanned} production and "
            f"{scanned_test} test file(s); split the file or keep it below the limit."
        )
        return 1

    print(
        f"OK: {scanned} production Rust file(s) checked ({grandfathered} grandfathered "
        f"above {LIMIT} non-test lines); {scanned_test} test file(s) checked "
        f"({test_grandfathered} grandfathered above {LIMIT} raw lines); "
        "0 new offender(s)."
    )
    for note in stale:
        print(f"  note: grandfathered file is now below the limit ({note}); remove it from the list.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
