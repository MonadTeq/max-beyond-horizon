#!/usr/bin/env python3
"""Lock: no source file exceeds the 800 non-test-line limit (HR-2.2).

`docs/development/hard-requirements.md` §2 fixes the limit: the non-test code
of a Rust source file must not exceed 800 lines. Test code does not count —
`#[cfg(test)]` items and their side files (`*_tests.rs`) are skipped, and
test-only files (`tests/`, `scenario_tests/`) are exempt.

The files that already exceeded the limit on 2026-12-06 are grandfathered in
§8 of the same document (ticket `HARD-DEBT-1`, `docs/PLAN.md` §8); they are
split "on touch", behavior-neutral. A file that is not on that list and has
more than 800 non-test lines is a violation (HR-7.4): a new file enters below
the limit.

Counting: the script masks every `#[cfg(test)]` item (its attribute lines and
the item body), then counts the remaining lines. Test-side modules included by
`#[cfg(test)] #[path = "..."] mod tests;` are skipped with the module.

Note: the §8 table lists 92 files; the same 2026-12-06 measurement finds
`max_core/src/ai/build_orders.rs` (826 lines) as well, which the table misses.
HR-2.2 grandfathers every existing file above the limit, so it is listed here
under the same ticket.

Usage:
    python check_file_sizes.py [ROOT]
    python check_file_sizes.py --self-test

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

# Test-only directories (HR-2.2: exempt from the limit).
TEST_DIRS = {"tests", "scenario_tests"}

# Grandfathered above the limit: `hard-requirements.md` §8 (2026-12-06),
# ticket HARD-DEBT-1 (`PLAN.md` §8). The list may only shrink: remove a path
# when the file is split below the limit. Do not add a path for a new file.
GRANDFATHERED = frozenset({
    # 8.1 max_app (32 files)
    "game-client/crates/max_app/src/ui.rs",
    "game-client/crates/max_app/src/lib.rs",
    "game-client/crates/max_app/src/qa/runner.rs",
    "game-client/crates/max_app/src/main.rs",
    "game-client/crates/max_app/src/panels.rs",
    "game-client/crates/max_app/src/preferences.rs",
    "game-client/crates/max_app/src/render.rs",
    "game-client/crates/max_app/src/mobilize.rs",
    "game-client/crates/max_app/src/net.rs",
    "game-client/crates/max_app/src/local.rs",
    "game-client/crates/max_app/src/qa/script.rs",
    "game-client/crates/max_app/src/hud.rs",
    "game-client/crates/max_app/src/setup.rs",
    "game-client/crates/max_app/src/saveload.rs",
    "game-client/crates/max_app/src/net/p2p.rs",
    "game-client/crates/max_app/src/settings.rs",
    "game-client/crates/max_app/src/buildmenu.rs",
    "game-client/crates/max_app/src/reports.rs",
    "game-client/crates/max_app/src/unitmenu.rs",
    "game-client/crates/max_app/src/menu.rs",
    "game-client/crates/max_app/src/cursor.rs",
    "game-client/crates/max_app/src/assets.rs",
    "game-client/crates/max_app/src/overlays.rs",
    "game-client/crates/max_app/src/host.rs",
    "game-client/crates/max_app/src/upgrademenu.rs",
    "game-client/crates/max_app/src/allocmenu.rs",
    "game-client/crates/max_app/src/story.rs",
    "game-client/crates/max_app/src/audio.rs",
    "game-client/crates/max_app/src/qa/png.rs",
    "game-client/crates/max_app/src/transfermenu.rs",
    "game-client/crates/max_app/src/helpmenu.rs",
    "game-client/crates/max_app/src/researchmenu.rs",
    # 8.2 max_core (28 files + build_orders.rs, see the module docstring)
    "game-client/crates/max_core/src/game.rs",
    "game-client/crates/max_core/src/unit_order.rs",
    "game-client/crates/max_core/src/ai/tasks/combat.rs",
    "game-client/crates/max_core/src/ai/strategy.rs",
    "game-client/crates/max_core/src/universe.rs",
    "game-client/crates/max_core/src/access.rs",
    "game-client/crates/max_core/src/ai/tasks/create.rs",
    "game-client/crates/max_core/src/save.rs",
    "game-client/crates/max_core/src/production.rs",
    "game-client/crates/max_core/src/ai/tasks/mod.rs",
    "game-client/crates/max_core/src/ai/tasks/build.rs",
    "game-client/crates/max_core/src/ai/tasks/move_tasks.rs",
    "game-client/crates/max_core/src/victory.rs",
    "game-client/crates/max_core/src/ai/task_manager.rs",
    "game-client/crates/max_core/src/setup.rs",
    "game-client/crates/max_core/src/observer/events.rs",
    "game-client/crates/max_core/src/events.rs",
    "game-client/crates/max_core/src/combat.rs",
    "game-client/crates/max_core/src/ai/tasks/search.rs",
    "game-client/crates/max_core/src/ai/threat.rs",
    "game-client/crates/max_core/src/ai/tasks/misc.rs",
    "game-client/crates/max_core/src/ai/attack.rs",
    "game-client/crates/max_core/src/pathfinding.rs",
    "game-client/crates/max_core/src/power.rs",
    "game-client/crates/max_core/src/ai/task.rs",
    "game-client/crates/max_core/src/ai/mod.rs",
    "game-client/crates/max_core/src/save_write.rs",
    "game-client/crates/max_core/src/classification.rs",
    "game-client/crates/max_core/src/ai/build_orders.rs",
    # 8.3 max_render (7 files)
    "game-client/crates/max_render/src/sdl_window.rs",
    "game-client/crates/max_render/src/gpu_present.rs",
    "game-client/crates/max_render/src/hd_sprites.rs",
    "game-client/crates/max_render/examples/gpu_aa.rs",
    "game-client/crates/max_render/src/hd_chrome.rs",
    "game-client/crates/max_render/src/ui.rs",
    "game-client/crates/max_render/src/palette.rs",
    # 8.4 max_assets (4 files)
    "game-client/crates/max_assets/src/mve.rs",
    "game-client/crates/max_assets/src/flic.rs",
    "game-client/crates/max_assets/src/inventory.rs",
    "game-client/crates/max_assets/src/sprite.rs",
    # 8.5 max_net (3 files)
    "game-client/crates/max_net/src/host.rs",
    "game-client/crates/max_net/src/session.rs",
    "game-client/crates/max_net/src/wire/command.rs",
    # 8.6 max_drivers (3 files)
    "game-client/crates/max_drivers/src/bt/tree.rs",
    "game-client/crates/max_drivers/src/bt/profile.rs",
    "game-client/crates/max_drivers/src/bt/heuristics.rs",
    # 8.7 max_ai_llm (4 files)
    "game-client/crates/max_ai_llm/src/prompt.rs",
    "game-client/crates/max_ai_llm/src/driver.rs",
    "game-client/crates/max_ai_llm/src/client.rs",
    "game-client/crates/max_ai_llm/src/reply.rs",
    # 8.8 max_types (1 file)
    "game-client/crates/max_types/src/enums.rs",
    # 8.9 qa/tools (10 files)
    "qa/tools/art-bank/src/main.rs",
    "qa/tools/max-resources-exporter/src/export.rs",
    "qa/tools/art-bank/src/check.rs",
    "qa/tools/max-resources-exporter/src/png.rs",
    "qa/tools/max-resources-viewer/src/png.rs",
    "qa/tools/art-bank/src/tile_scale.rs",
    "qa/tools/max-resources-viewer/src/model.rs",
    "qa/tools/max-resources-viewer/src/ui.rs",
    "qa/tools/art-bank/src/extract.rs",
    "qa/tools/art-bank/src/scale.rs",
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


def rust_files(root):
    for path in sorted(root.rglob("*.rs")):
        try:
            rel = path.relative_to(root)
        except ValueError:
            continue
        if any(part in SKIP_DIRS for part in rel.parts):
            continue
        if is_test_only(rel):
            continue
        yield path, rel.as_posix()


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
    if not root.is_dir():
        print(f"check_file_sizes: not a directory: {root}", file=sys.stderr)
        return 2
    # The grandfather-list hygiene checks make sense only for the whole repo;
    # an explicit ROOT is a targeted scan.
    strict = not argv

    violations = []
    grandfathered = 0
    stale = []
    scanned = 0
    scanned_rels = set()

    for path, rel in rust_files(root):
        scanned += 1
        scanned_rels.add(rel)
        count = non_test_lines(path.read_text(encoding="utf-8", errors="replace"))
        if count > LIMIT:
            if rel in GRANDFATHERED:
                grandfathered += 1
            else:
                violations.append(f"{rel}: {count} non-test lines (limit {LIMIT})")
        elif rel in GRANDFATHERED:
            stale.append(f"{rel}: {count} non-test lines")

    missing = sorted(GRANDFATHERED - scanned_rels) if strict else []
    for entry in missing:
        violations.append(f"{entry}: grandfathered entry matched no Rust file; remove it")

    if violations:
        print("File-size lock violations (HR-2.2/HR-7.4):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} problem(s) in {scanned} file(s); "
            "split the file or keep it below the limit."
        )
        return 1

    print(
        f"OK: {scanned} Rust file(s) checked; {grandfathered} grandfathered "
        f"above {LIMIT} non-test lines, 0 new offender(s)."
    )
    for note in stale:
        print(f"  note: grandfathered file is now below the limit ({note}); remove it from GRANDFATHERED.")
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
    """Prove the counter excludes test items and still counts live code."""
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
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
