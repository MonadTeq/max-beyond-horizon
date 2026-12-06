#!/usr/bin/env python3
"""Lock: the `qa/saves/` fixture bank is declared in the manifest and bound to tests.

The bank (`qa/saves/README.md`) is the committed set of V70 save fixtures. This
gate needs no build and no game data, so it runs in stage 0 of CI:

* `qa/saves/manifest.json` is schema v1: the required fields only, a known
  category, a category that agrees with the file extension, a
  `sha256:<64 lowercase hex>` digest, at least one bound test, unique file names;
* every non-script file in `qa/saves/` (outside `recipes/`) is declared, and
  every declared file exists;
* every `bound_tests` entry is `"<repo-relative .rs path>::<test fn>"`, the file
  exists, the function is a real `#[test]`/`#[tokio::test]`/`#[rstest]` and its
  body names the fixture;
* every test in the repository's test trees that names a fixture file is bound
  to that fixture (a test cannot silently use the bank).

Detection of "a test that names a fixture": the file-name literal appears in the
test function body. Names created at runtime (for example `save3.dta` written into
a temporary directory) are not fixtures and are ignored, because only the names
declared in the manifest are considered.

Usage:
    python cicd/scripts/check_saves_manifest.py [--root PATH]
    python cicd/scripts/check_saves_manifest.py --self-test
    python cicd/scripts/check_saves_manifest.py --compare-baseline OLD_MANIFEST

Exit code: 0 = the bank is consistent, 1 = violations (printed), 1 = self-test
failure. `--compare-baseline` is the comparison step of
`cicd/scripts/regenerate.sh`: the recomputed digests are diffed against the
committed baseline, a moved digest is a red check (HR-3.2).
"""

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

SAVES_DIR = "qa/saves"
RECIPES_DIR = "recipes"
MANIFEST_NAME = "manifest.json"
README_NAME = "README.md"
SCHEMA = 1

CATEGORY_EXTENSIONS = {
    "custom": "dta",
    "training": "tra",
    "campaign": "cam",
    "hot_seat": "hot",
    "multiplayer": "mlt",
    "demo": "dmo",
    "scenario": "sce",
    "multi_player_scenario": "mps",
}

REQUIRED_FIELDS = (
    "file",
    "category",
    "producer",
    "preconditions",
    "snapshot_digest",
    "bound_tests",
)

DIGEST_RE = re.compile(r"^sha256:[0-9a-f]{64}$")
BOUND_RE = re.compile(r"^(?P<path>[^:]+\.rs)::(?P<name>[A-Za-z_][A-Za-z0-9_]*)$")
FN_RE = re.compile(r"^fn\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*\(")
# A line that starts a new top-level item and therefore ends the previous fn.
NEW_ITEM_RE = re.compile(
    r"^(fn |#\[|pub |const |static |use |impl |mod |struct |enum |type |trait |macro_rules!|\})"
)
# Files inside `qa/saves/` that are not fixtures.
IGNORED_NAMES = {README_NAME, MANIFEST_NAME}
IGNORED_SUFFIXES = {".qa", ".sh", ".ps1", ".bat", ".py", ".cmd"}
# Test trees whose functions may load a fixture (repo-relative globs).
TEST_GLOBS = (
    "game-client/crates/*/tests/**/*.rs",
    "tests/**/*.rs",
    "game-client/crates/*/src/**/*_tests.rs",
)


def display(path, root):
    """A path relative to the repository root, POSIX style."""
    try:
        return path.relative_to(root).as_posix()
    except ValueError:
        return path.as_posix()


def fixture_files(root):
    """Fixture candidates in `qa/saves/` (scripts and recipes excluded)."""
    saves = root / SAVES_DIR
    if not saves.is_dir():
        return []
    files = []
    for path in sorted(saves.iterdir()):
        if path.is_dir():
            continue
        if path.name in IGNORED_NAMES:
            continue
        if path.suffix.lower() in IGNORED_SUFFIXES:
            continue
        files.append(path)
    return files


def parse_test_functions(text):
    """`{fn name: body}` for the test functions of one Rust file."""
    lines = text.splitlines()
    functions = {}
    pending = []
    index = 0
    while index < len(lines):
        line = lines[index]
        stripped = line.strip()
        if stripped.startswith("#["):
            pending.append(stripped)
            index += 1
            continue
        match = FN_RE.match(line)
        if match:
            name = match.group("name")
            is_test = any("test" in attribute for attribute in pending)
            body = [line]
            index += 1
            while index < len(lines) and not NEW_ITEM_RE.match(lines[index]):
                body.append(lines[index])
                index += 1
            if is_test:
                functions[name] = "\n".join(body)
            pending = []
            continue
        if stripped and not stripped.startswith("//"):
            pending = []
        index += 1
    return functions


def collect_tests(root):
    """`{repo-relative path: {fn name: body}}` for the repository test trees."""
    tests = {}
    for pattern in TEST_GLOBS:
        for path in root.glob(pattern):
            if not path.is_file():
                continue
            rel = display(path, root)
            if rel in tests:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            tests[rel] = parse_test_functions(text)
    return tests


def load_manifest_file(path):
    """The manifest document of one file, or a list of errors."""
    path = Path(path)
    if not path.is_file():
        return None, [f"{path.as_posix()}: missing"]
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        return None, [f"{path.as_posix()}: not valid JSON/UTF-8: {error}"]
    return document, []


def load_manifest(root):
    """The manifest of a repository root, or a list of errors."""
    return load_manifest_file(Path(root) / SAVES_DIR / MANIFEST_NAME)


def check_manifest_document(document, errors):
    """Schema-level checks; returns the entries (empty on a fatal error)."""
    if not isinstance(document, dict):
        errors.append("manifest: the document is not a JSON object")
        return []
    if document.get("schema") != SCHEMA:
        errors.append(f"manifest: schema is {document.get('schema')!r}, expected {SCHEMA}")
    unknown = set(document) - {"schema", "saves"}
    if unknown:
        errors.append(f"manifest: unknown top-level keys: {sorted(unknown)}")
    saves = document.get("saves")
    if not isinstance(saves, list) or not saves:
        errors.append("manifest: `saves` must be a non-empty array")
        return []
    return saves


def check_entry(entry, errors):
    """One entry: fields, types, category/extension, digest, bound tests."""
    if not isinstance(entry, dict):
        errors.append(f"manifest: entry {entry!r} is not an object")
        return
    unknown = set(entry) - set(REQUIRED_FIELDS)
    if unknown:
        errors.append(f"manifest: unknown entry keys: {sorted(unknown)}")
    missing = [field for field in REQUIRED_FIELDS if field not in entry]
    if missing:
        errors.append(f"manifest: {entry.get('file', '<no file>')}: missing {missing}")
        return

    name = entry["file"]
    if not isinstance(name, str) or not name:
        errors.append(f"manifest: `file` must be a non-empty string, got {name!r}")
        return
    if "/" in name or "\\" in name or ".." in name or name != name.strip():
        errors.append(f"manifest: {name}: `file` must be a plain file name inside qa/saves/")

    category = entry["category"]
    if category not in CATEGORY_EXTENSIONS:
        errors.append(f"manifest: {name}: unknown category {category!r}")
    else:
        extension = name.rsplit(".", 1)[-1].lower() if "." in name else ""
        expected = CATEGORY_EXTENSIONS[category]
        if extension != expected:
            errors.append(
                f"manifest: {name}: category {category!r} expects .{expected}, "
                f"the file has .{extension or '<none>'}"
            )

    for field in ("producer", "preconditions"):
        value = entry[field]
        if not isinstance(value, str) or not value.strip():
            errors.append(f"manifest: {name}: `{field}` must be a non-empty string")

    digest = entry["snapshot_digest"]
    if not isinstance(digest, str) or not DIGEST_RE.match(digest):
        errors.append(f"manifest: {name}: `snapshot_digest` must be sha256:<64 lowercase hex>")

    bound = entry["bound_tests"]
    if not isinstance(bound, list) or not bound:
        errors.append(f"manifest: {name}: `bound_tests` must be a non-empty array")
        return
    for test in bound:
        if not isinstance(test, str) or not BOUND_RE.match(test):
            errors.append(
                f"manifest: {name}: bound test {test!r} must be "
                '`"<repo-relative .rs path>::<test fn>"`'
            )
            continue
        if ".." in test.split("::", 1)[0]:
            errors.append(f"manifest: {name}: bound test {test!r} contains `..`")


def check_bound_tests(entries, tests, errors):
    """Every bound test exists, is a test function and names its fixture."""
    for entry in entries:
        if not isinstance(entry, dict) or not isinstance(entry.get("file"), str):
            continue
        bound = entry.get("bound_tests")
        if not isinstance(bound, list):
            continue
        for test in bound:
            if not isinstance(test, str):
                continue
            match = BOUND_RE.match(test)
            if not match:
                continue
            path, name = match.group("path"), match.group("name")
            functions = tests.get(path)
            if functions is None:
                errors.append(
                    f"manifest: {entry['file']}: bound test file {path} does not exist "
                    "under the test trees (game-client/crates/*/tests, tests/, "
                    "game-client/crates/*/src/**/*_tests.rs)"
                )
                continue
            body = functions.get(name)
            if body is None:
                errors.append(
                    f"manifest: {entry['file']}: {path} has no test function `{name}`"
                )
                continue
            if entry["file"] not in body:
                errors.append(
                    f"manifest: {entry['file']}: {path}::{name} does not mention the fixture"
                )


def check_test_bindings(entries, tests, errors):
    """Every test that names a fixture must be bound to it."""
    bound = set()
    for entry in entries:
        if not isinstance(entry, dict) or not isinstance(entry.get("file"), str):
            continue
        for test in entry.get("bound_tests", []):
            if isinstance(test, str):
                bound.add(test)
    fixtures = [entry["file"] for entry in entries if isinstance(entry, dict) and isinstance(entry.get("file"), str)]
    for path, functions in sorted(tests.items()):
        for name, body in sorted(functions.items()):
            for fixture in fixtures:
                if fixture in body and f"{path}::{name}" not in bound:
                    errors.append(
                        f"{path}::{name} names the fixture {fixture} "
                        "but is not in its `bound_tests`"
                    )


def check(root):
    """All structural checks; returns the list of violation strings."""
    root = Path(root).resolve()
    errors = []

    document, load_errors = load_manifest(root)
    errors.extend(load_errors)
    entries = check_manifest_document(document, errors) if document is not None else []

    for entry in entries:
        check_entry(entry, errors)

    names = [entry.get("file") for entry in entries if isinstance(entry, dict)]
    seen = set()
    for name in names:
        if not isinstance(name, str):
            continue
        if name in seen:
            errors.append(f"manifest: duplicate file {name}")
        seen.add(name)

    files = fixture_files(root)
    declared = {name for name in names if isinstance(name, str)}
    for path in files:
        if path.name not in declared:
            errors.append(f"{SAVES_DIR}/{path.name}: not declared in {MANIFEST_NAME}")
    for name in sorted(declared):
        if not (root / SAVES_DIR / name).is_file():
            errors.append(f"{SAVES_DIR}/{name}: declared in the manifest but missing")

    tests = collect_tests(root)
    check_bound_tests(entries, tests, errors)
    check_test_bindings(entries, tests, errors)

    return errors


def compare_baseline(root, baseline_path):
    """Digest comparison of the current manifest against a committed baseline."""
    errors = []
    baseline_document, baseline_errors = load_manifest_file(baseline_path)
    errors.extend(baseline_errors)
    current_document, current_errors = load_manifest(root)
    errors.extend(current_errors)
    if errors:
        return errors

    def digests(document):
        result = {}
        for entry in document.get("saves", []):
            if isinstance(entry, dict) and isinstance(entry.get("file"), str):
                result[entry["file"]] = entry.get("snapshot_digest")
        return result

    baseline = digests(baseline_document)
    current = digests(current_document)
    for name in sorted(set(baseline) | set(current)):
        if name not in current:
            errors.append(f"manifest: {name}: dropped from the manifest")
        elif name not in baseline:
            errors.append(f"manifest: {name}: new entry (no baseline digest)")
        elif baseline[name] != current[name]:
            errors.append(
                f"manifest: {name}: digest moved\n"
                f"    pinned:  {baseline[name]}\n"
                f"    rebuilt: {current[name]}"
            )
    return errors


def write_json(path, document):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")


def self_test():
    """Synthetic trees: every rule must fire, a good tree must stay green."""
    failures = []
    digest = "sha256:" + "0" * 64
    test_path = "game-client/crates/max_app/tests/qa_saves.rs"

    def make_root(tmp):
        root = Path(tmp)
        (root / SAVES_DIR / RECIPES_DIR).mkdir(parents=True)
        (root / Path(test_path).parent).mkdir(parents=True)
        (root / "qa/saves/README.md").write_text("# bank\n", encoding="utf-8")
        (root / "qa/saves/recipes/fixture.qa").write_text("save_v70 --recipe fixture.dta\n", encoding="utf-8")
        (root / "qa/saves/fixture.dta").write_bytes(b"DTA\x00")
        write_json(
            root / SAVES_DIR / MANIFEST_NAME,
            {
                "schema": SCHEMA,
                "saves": [
                    {
                        "file": "fixture.dta",
                        "category": "custom",
                        "producer": "qa_run save_v70 --recipe fixture.dta",
                        "preconditions": "turn 1",
                        "snapshot_digest": digest,
                        "bound_tests": [f"{test_path}::fixture_demo"],
                    }
                ],
            },
        )
        (root / test_path).write_text(
            "fn helper() {}\n\n#[test]\nfn fixture_demo() {\n    check_fixture(\"fixture.dta\");\n}\n",
            encoding="utf-8",
        )
        return root

    def expect(root, needle, message):
        problems = check(root)
        if needle is None:
            if problems:
                failures.append(f"{message}: expected no violations, got {problems}")
            return
        if not any(needle in problem for problem in problems):
            failures.append(f"{message}: expected a violation with {needle!r}, got {problems}")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        expect(root, None, "a consistent bank")

        (root / "qa/saves/extra.dta").write_bytes(b"DTA\x00")
        expect(root, "not declared", "an undeclared file")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["saves"][0]["category"] = "campaign"
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "expects .cam", "a category/extension mismatch")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["saves"][0]["snapshot_digest"] = "sha256:ABC"
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "snapshot_digest", "a malformed digest")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["saves"][0]["bound_tests"] = [f"{test_path}::fixture_other"]
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "has no test function", "a bound test that does not exist")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        (root / test_path).write_text(
            "#[test]\nfn fixture_demo() {\n    check_fixture(\"fixture.dta\");\n}\n\n"
            "#[test]\nfn unbound() {\n    check_fixture(\"fixture.dta\");\n}\n",
            encoding="utf-8",
        )
        expect(root, "is not in its `bound_tests`", "an unbound test that names the fixture")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["saves"].append(dict(document["saves"][0]))
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "duplicate file", "a duplicate entry")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["saves"][0]["unexpected"] = 1
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "unknown entry keys", "an unknown entry key")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        document = json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8"))
        document["schema"] = 2
        write_json(root / SAVES_DIR / MANIFEST_NAME, document)
        expect(root, "expected 1", "an unknown schema version")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        (root / "qa/saves/fixture.dta").unlink()
        expect(root, "declared in the manifest but missing", "a missing fixture file")

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        baseline = root / "baseline" / SAVES_DIR / MANIFEST_NAME
        write_json(baseline, json.loads((root / SAVES_DIR / MANIFEST_NAME).read_text(encoding="utf-8")))
        problems = compare_baseline(root, baseline)
        if problems:
            failures.append(f"a matching baseline: expected no violations, got {problems}")
        document = json.loads(baseline.read_text(encoding="utf-8"))
        document["saves"][0]["snapshot_digest"] = "sha256:" + "f" * 64
        write_json(baseline, document)
        problems = compare_baseline(root, baseline)
        if not any("digest moved" in problem for problem in problems):
            failures.append(f"a moved digest: expected `digest moved`, got {problems}")

    if failures:
        print("SAVES-MANIFEST SELF-TEST FAILED")
        for failure in failures:
            print("  " + failure)
        return 1

    print("OK: saves-manifest self-test (12 scenarios).")
    return 0


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=None, help="repository root (default: two levels above this script)")
    parser.add_argument("--self-test", action="store_true", help="run the built-in scenarios and exit")
    parser.add_argument("--compare-baseline", default=None, metavar="MANIFEST", help="compare the digests with a committed manifest")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    root = Path(args.root).resolve() if args.root else Path(__file__).resolve().parents[2]
    if args.compare_baseline:
        errors = compare_baseline(root, Path(args.compare_baseline).resolve())
        if errors:
            print("SAVES-MANIFEST: digest mismatch against the baseline")
            for error in errors:
                print("  " + error)
            return 1
        print("OK: every recomputed snapshot_digest matches the manifest.")
        return 0

    errors = check(root)
    if errors:
        print("SAVES-MANIFEST: the qa/saves/ bank is inconsistent")
        for error in errors:
            print("  " + error)
        return 1

    document, _ = load_manifest(root)
    print(
        f"OK: {len(document.get('saves', []))} fixture(s) declared, "
        "every file in qa/saves/ is covered and every bound test exists."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
