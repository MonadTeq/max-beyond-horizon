#!/usr/bin/env python3
"""Lock: `insta` snapshots only under the Ar5 policy.

Ar5 (`max-brh-docs/development/test-organization.md`): `insta` is optional and
only for snapshots that have no golden infrastructure, marked "why not
golden"; D5: only with the Architect's approval. The resulting policy is
recorded in `max-brh-docs/conventions.md` §3.4; this script is its CI side
("CI is the only judge", conventions.md §0.3).

Checks:
  1. review artifacts — no `*.snap.new` / `*.snap.pending` in the tree: they
     are gitignored review files and must be deleted after the review, never
     committed;
  2. allowlist — `insta` is declared only in the workspace manifest
     (`max-brh/Cargo.toml`) and in the approved consumer crate;
  3. placement — every committed `*.snap` lives in
     `max-brh/crates/<crate>/tests/snapshots/`, and the crate is on the
     snapshot allowlist;
  4. the mark — every test file that pins a snapshot states "why not golden"
     in its header (Ar5).

Usage:
    python check_insta_policy.py [ROOT]

Exit code: 0 = the policy holds, 1 = violations.
"""

import re
import sys
from pathlib import Path

# Approved insta consumers (`conventions.md` §3.4). A new entry needs the
# Architect's approval (Ar5/D5), not just a green build.
DECLARATION_ALLOWLIST = {
    "max-brh/Cargo.toml",  # [workspace.dependencies], dev-only
    "max-brh/crates/max_assets/Cargo.toml",  # the approved consumer
}

# Crates allowed to keep committed snapshots, and where they live.
SNAPSHOT_CRATES = {"max_assets"}
SNAPSHOT_DIR = re.compile(r"^max-brh/crates/(?P<crate>[^/]+)/tests/snapshots/.+\.snap$")

REVIEW_ARTIFACT_SUFFIXES = (".snap.new", ".snap.pending")

# `insta = ...` / `insta.workspace = true` / `[dependencies.insta]`.
DECLARATION = re.compile(r"^\s*(?:insta\s*[.=]|\[(?:dev-)?dependencies\.insta\])")

# `assert_snapshot!`, `assert_debug_snapshot!`, `assert_json_snapshot!`, ...
ASSERT_SNAPSHOT = re.compile(r"assert_[a-z_]*snapshot!\s*\(")
WHY_NOT_GOLDEN = "why not golden"

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", ".tmp"}


def walk(root, pattern):
    for path in sorted(root.glob(pattern)):
        rel = path.relative_to(root)
        if any(part in SKIP_DIRS for part in rel.parts):
            continue
        if path.is_file():
            yield path, rel.as_posix()


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    root = Path(argv[0]).resolve() if argv else Path(__file__).resolve().parents[2]

    violations = []

    # 1. Review artifacts must not exist: they are the review loop, not sources.
    for _, rel in walk(root, "**/*.snap.new"):
        violations.append(f"{rel}: insta review artifact; delete it (gitignored)")
    for _, rel in walk(root, "**/*.snap.pending"):
        violations.append(f"{rel}: insta pending snapshot; delete it (gitignored)")

    # 2. Declarations are limited to the workspace manifest and approved crates.
    for path, rel in walk(root, "**/Cargo.toml"):
        text = path.read_text(encoding="utf-8", errors="replace")
        for number, line in enumerate(text.splitlines(), 1):
            if DECLARATION.match(line) and rel not in DECLARATION_ALLOWLIST:
                violations.append(
                    f"{rel}:{number}: insta declared outside the Ar5 allowlist "
                    "(Architect approval + conventions.md §3.4 update needed)"
                )

    # 3. Committed snapshots: approved crate + the tests/snapshots/ convention.
    snapshots = 0
    for _, rel in walk(root, "**/*.snap"):
        snapshots += 1
        match = SNAPSHOT_DIR.match(rel)
        if not match:
            violations.append(
                f"{rel}: snapshot must live in "
                "max-brh/crates/<crate>/tests/snapshots/"
            )
        elif match.group("crate") not in SNAPSHOT_CRATES:
            violations.append(
                f"{rel}: crate '{match.group('crate')}' is not on the "
                "snapshot allowlist (conventions.md §3.4)"
            )

    # 4. Ar5: a snapshot test marks why the golden infrastructure does not fit.
    snapshot_tests = 0
    for path, rel in walk(root, "max-brh/crates/*/**/*.rs"):
        text = path.read_text(encoding="utf-8", errors="replace")
        if not ASSERT_SNAPSHOT.search(text):
            continue
        snapshot_tests += 1
        if WHY_NOT_GOLDEN not in text.lower():
            violations.append(
                f"{rel}: pins an insta snapshot without the Ar5 "
                'mark "why not golden" in the module header'
            )

    if violations:
        print("insta policy violations (Ar5, conventions.md §3.4):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} violation(s); see "
            "max-brh-docs/conventions.md §3.4 and "
            "max-brh-docs/development/test-organization.md Ar5/D5."
        )
        return 1

    print(
        "OK: insta policy holds "
        f"({snapshots} snapshot(s), {snapshot_tests} snapshot test file(s), "
        "0 review artifacts)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
