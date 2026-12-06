#!/usr/bin/env python3
"""Render one self-contained HTML test report from JUnit XML files.

Ar5 (`docs/qa/test-infrastructure-design.md` §7.2/D8): `cargo nextest
--profile report` writes JUnit XML with the stdout of passing tests, and this
converter turns one or more XML files into a single `index.html` (inline CSS,
no JavaScript) for the CI `test-report` artifact.

The report shows, per suite: pass/fail/skip/flaky counts and wall time; then the
failure table (suite, test, message, tail of the captured output), the skipped
table with the `#[ignore]` reasons, and links to the raw XML files.

Standard library only (`check_*.py` style — no new dependencies).

Usage:
    python junit_to_html.py [--out DIR] INPUT [INPUT ...]

`INPUT` is a JUnit XML file or a directory (its `*.xml` files are read). When
the first positional argument is a directory it is the output directory and the
remaining arguments are the inputs; otherwise the report is written next to the
first input. With no inputs an empty report is written and the exit code is 0
(the CI `if-no-files-found: warn` behavior stays meaningful).

Exit code: 0 = report written, 2 = usage error.
"""

import glob
import hashlib
import html
import os
import re
import shutil
import sys
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path

# Characters of captured output kept per failure/skip row.
OUTPUT_TAIL_LINES = 30

FAILURE_TAGS = ("failure", "error")
FLAKY_TAGS = ("flakyFailure", "flakyError", "rerunFailure", "rerunError")

# `PR-<area>-NNN` ids of docs/qa/property-registry.md (decision 2026-12-06).
PROPERTY_ID = re.compile(r"\bPR-[A-Z]-\d{3}\b")

# Test sources scanned for a test function's property id. The paths are
# relative to the repository root (three levels above this script), so the
# report can say which registry row a test verifies without a second input.
PROPERTY_TEST_GLOBS = (
    "game-client/crates/*/tests/**/*.rs",
    "game-client/crates/*/src/**/*_tests.rs",
    "game-client/crates/*/src/**/scenario_tests/**/*.rs",
    "tests/*/**/*.rs",
)

# Captured files copied under the report directory and linked from it.
RAW_DIRECTORY = "raw"


def _tail(text, lines=OUTPUT_TAIL_LINES):
    """The last `lines` lines of the captured output, stripped."""
    if not text:
        return ""
    rows = text.strip().splitlines()
    return "\n".join(rows[-lines:])


def _float(value):
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0.0


def _walk_suites(element, inherited_name=""):
    """Yield `(suite_name, suite_element)` for every testsuite, depth first."""
    for child in element:
        if child.tag == "testsuite":
            name = child.get("name") or inherited_name
            yield name, child
            yield from _walk_suites(child, name)
        elif child.tag == "testsuites":
            yield from _walk_suites(child, inherited_name)


def _property_ids_near(lines, index):
    """The `PR-*` ids in the doc/attribute block directly above `fn` at `index`."""
    ids = set()
    cursor = index - 1

    while cursor >= 0:
        stripped = lines[cursor].strip()

        if stripped.startswith("///") or stripped.startswith("#["):
            ids.update(PROPERTY_ID.findall(stripped))
            cursor -= 1
            continue

        break

    ids.update(PROPERTY_ID.findall(lines[index]))
    return ids


def build_property_map(root):
    """Map a test function name to the `PR-*` ids its doc block declares.

    The JUnit XML has no property field (nextest does not carry one), so the
    report recovers the ids from the test source: a `/// PR-T-006` line above
    `#[test] fn commands_counter_grows_by_n` links the row to the test case.
    """
    found = {}

    for pattern in PROPERTY_TEST_GLOBS:
        for path in sorted(root.glob(pattern)):
            try:
                lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            except OSError:
                continue

            for index, line in enumerate(lines):
                match = re.search(r"\bfn\s+([A-Za-z0-9_]+)\s*\(", line)

                if not match:
                    continue

                ids = _property_ids_near(lines, index)

                if ids:
                    found.setdefault(match.group(1), set()).update(ids)

    return {name: sorted(ids) for name, ids in found.items()}


def parse_xml(path):
    """Read one JUnit XML file into `(suites, root_time)`."""
    root = ET.parse(path).getroot()
    root_time = _float(root.get("time"))
    if root.tag == "testsuite":
        roots = [(root.get("name") or Path(path).name, root)]
    elif root.tag == "testsuites":
        roots = list(_walk_suites(root))
    else:
        roots = [("(unknown)", root)]

    suites = []
    for name, element in roots:
        cases = [child for child in element if child.tag == "testcase"]
        suite = {
            "name": name,
            "source": Path(path).name,
            "tests": 0,
            "passed": 0,
            "failed": 0,
            "skipped": 0,
            "flaky": 0,
            "time": _float(element.get("time")),
            "cases": [],
        }
        for case in cases:
            suite["tests"] += 1
            case_name = case.get("name") or "(unnamed)"
            class_name = case.get("classname") or ""
            full_name = f"{class_name}::{case_name}" if class_name else case_name
            kind = "passed"
            message = ""
            output = ""

            for tag in FAILURE_TAGS:
                node = case.find(tag)
                if node is not None:
                    kind = tag
                    message = node.get("message") or (node.text or "").strip()
                    output = _tail(node.text or "")
                    break

            if kind == "passed":
                for tag in FLAKY_TAGS:
                    node = case.find(tag)
                    if node is not None:
                        kind = "flaky"
                        message = node.get("message") or (node.text or "").strip()
                        output = _tail(node.text or "")
                        break

            skipped = case.find("skipped")
            if kind == "passed" and skipped is not None:
                kind = "skipped"
                message = skipped.get("message") or (skipped.text or "").strip()

            if kind == "passed":
                suite["passed"] += 1
            elif kind == "skipped":
                suite["skipped"] += 1
            elif kind == "flaky":
                suite["flaky"] += 1
            else:
                suite["failed"] += 1

            suite["cases"].append(
                {
                    "name": full_name,
                    "kind": kind,
                    "message": message,
                    "output": output,
                    "time": _float(case.get("time")),
                }
            )
        # nextest puts the time on `<testsuites>`/`<testcase>`, not on
        # `<testsuite>`, so the suite row falls back to the sum of its cases.
        if suite["time"] == 0.0:
            suite["time"] = sum(case["time"] for case in suite["cases"])
        suites.append(suite)
    return suites, root_time


def collect_inputs(arguments):
    """Expand files/directories into a de-duplicated list of XML paths."""
    paths = []
    for argument in arguments:
        candidate = Path(argument)
        if candidate.is_dir():
            paths.extend(sorted(glob.glob(os.path.join(str(candidate), "*.xml"))))
        elif candidate.is_file():
            paths.append(str(candidate))

    unique = []
    seen = set()
    for path in paths:
        try:
            digest = hashlib.sha256(Path(path).read_bytes()).hexdigest()
        except OSError:
            continue
        if digest in seen:
            continue
        seen.add(digest)
        unique.append(path)
    return unique


def _cell(value, css=""):
    return f'<td class="{css}">{html.escape(str(value))}</td>' if css else f"<td>{html.escape(str(value))}</td>"


def _case_property(property_map, case):
    """The `PR-*` rows of one case, from the source map or the message/output."""
    function_name = case["name"].split("::")[-1]
    ids = set(property_map.get(function_name, []))
    ids.update(PROPERTY_ID.findall(case["message"]))
    ids.update(PROPERTY_ID.findall(case["output"]))
    return ", ".join(sorted(ids)) if ids else "—"


def render(suites, raw_links, property_map, wall_time=None):
    """The self-contained HTML document."""
    tests = sum(suite["tests"] for suite in suites)
    passed = sum(suite["passed"] for suite in suites)
    failed = sum(suite["failed"] for suite in suites)
    skipped = sum(suite["skipped"] for suite in suites)
    flaky = sum(suite["flaky"] for suite in suites)
    # The root `<testsuites time>` is the real wall clock; when the input has
    # no root time (a hand-written fixture), the case times are the fallback.
    elapsed = wall_time if wall_time and wall_time > 0 else sum(
        suite["time"] for suite in suites
    )

    for suite in suites:
        for case in suite["cases"]:
            case["property"] = _case_property(property_map, case)

    status = "ci-pass" if failed == 0 else "ci-fail"
    summary_rows = [
        ("Suites", len(suites)),
        ("Tests", tests),
        ("Passed", passed),
        ("Failed", failed),
        ("Skipped", skipped),
        ("Flaky (retried pass)", flaky),
        ("Wall time", f"{elapsed:.2f} s"),
    ]

    parts = [
        "<!DOCTYPE html>",
        '<html lang="en"><head><meta charset="utf-8">',
        "<title>M.A.X. BRH — test report</title>",
        "<style>",
        "body{font-family:system-ui,-apple-system,Segoe UI,sans-serif;margin:2rem;color:#1d2026}",
        "h1{font-size:1.5rem;margin-bottom:.25rem}h2{font-size:1.15rem;margin-top:2rem}",
        "table{border-collapse:collapse;width:100%;margin:.75rem 0}",
        "th,td{border:1px solid #d6d9e0;padding:.35rem .5rem;text-align:left;vertical-align:top}",
        "th{background:#eef1f6}",
        ".ci-pass{color:#1a7f37;font-weight:600}.ci-fail{color:#b42318;font-weight:600}",
        ".num{text-align:right;font-variant-numeric:tabular-nums}",
        ".mono{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.85rem;white-space:pre-wrap}",
        ".muted{color:#5b6472;font-size:.9rem}",
        "</style></head><body>",
        "<h1>M.A.X. : Beyond Rust Horizon — test report</h1>",
        f'<p class="muted">Generated {html.escape(datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%SZ"))} '
        f'from {len(raw_links)} JUnit XML file(s).</p>',
        f'<p>Result: <span class="{status}">'
        f'{"PASS" if failed == 0 else "FAIL"}</span></p>',
        "<h2>Summary</h2><table><tbody>",
    ]

    for label, value in summary_rows:
        parts.append(f"<tr><th>{html.escape(label)}</th>{_cell(value, 'num')}</tr>")
    parts.append("</tbody></table>")

    if not suites:
        parts.append(
            '<p class="muted">No JUnit XML was provided, so there are no results to show.</p>'
        )

    parts.append("<h2>Suites</h2>")
    if suites:
        parts.append(
            "<table><thead><tr><th>Suite</th><th>Tests</th><th>Passed</th>"
            "<th>Failed</th><th>Skipped</th><th>Flaky</th><th>Time (s)</th>"
            "<th>Property (PR-id)</th><th>Source</th></tr></thead><tbody>"
        )
        for suite in sorted(suites, key=lambda item: item["name"]):
            properties = sorted(
                {
                    identifier
                    for case in suite["cases"]
                    for identifier in case["property"].split(", ")
                    if identifier != "—"
                }
            )
            parts.append(
                "<tr>"
                + _cell(suite["name"])
                + _cell(suite["tests"], "num")
                + _cell(suite["passed"], "num")
                + _cell(suite["failed"], "num")
                + _cell(suite["skipped"], "num")
                + _cell(suite["flaky"], "num")
                + _cell(f'{suite["time"]:.2f}', "num")
                + _cell(", ".join(properties) if properties else "—")
                + _cell(suite["source"])
                + "</tr>"
            )
        parts.append("</tbody></table>")

    failures = [
        (suite["name"], case)
        for suite in suites
        for case in suite["cases"]
        if case["kind"] not in ("passed", "skipped", "flaky")
    ]
    parts.append("<h2>Failures</h2>")
    if failures:
        parts.append(
            "<table><thead><tr><th>Suite</th><th>Test</th><th>Property (PR-id)</th>"
            "<th>Kind</th><th>Message</th><th>Output (tail)</th></tr></thead><tbody>"
        )
        for suite_name, case in failures:
            parts.append(
                "<tr>"
                + _cell(suite_name)
                + _cell(case["name"])
                + _cell(case["property"])
                + _cell(case["kind"])
                + _cell(case["message"])
                + f'<td class="mono">{html.escape(case["output"])}</td>'
                + "</tr>"
            )
        parts.append("</tbody></table>")
    else:
        parts.append('<p class="muted">No failures.</p>')

    skipped_cases = [
        (suite["name"], case)
        for suite in suites
        for case in suite["cases"]
        if case["kind"] == "skipped"
    ]
    parts.append("<h2>Skipped</h2>")
    if skipped_cases:
        parts.append(
            "<table><thead><tr><th>Suite</th><th>Test</th><th>Property (PR-id)</th>"
            "<th>Reason</th></tr></thead><tbody>"
        )
        for suite_name, case in skipped_cases:
            parts.append(
                "<tr>"
                + _cell(suite_name)
                + _cell(case["name"])
                + _cell(case["property"])
                + _cell(case["message"])
                + "</tr>"
            )
        parts.append("</tbody></table>")
    else:
        parts.append('<p class="muted">No skipped tests.</p>')

    parts.append("<h2>Raw JUnit XML</h2><ul>")
    for link in raw_links:
        name = Path(link).name
        parts.append(
            f'<li><a href="{html.escape(link)}">{html.escape(name)}</a></li>'
        )
    parts.append("</ul>")
    parts.append("</body></html>")
    return "\n".join(parts) + "\n"


def resolve_output(arguments):
    """The output directory and whether it is also an input, per the CLI contract."""
    first = Path(arguments[0]) if arguments else None
    if first is not None and (
        first.is_dir() or (len(arguments) > 1 and not first.is_file())
    ):
        return first, arguments[1:], True
    if first is not None:
        return first.parent, arguments, False
    fallback = Path(__file__).resolve().parents[2] / "qa" / "out" / "report"
    return fallback, [], True


def main(argv):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    arguments = list(argv)
    if arguments and arguments[0] in ("-h", "--help"):
        print(__doc__)
        return 0

    out_dir = None
    if "--out" in arguments:
        index = arguments.index("--out")
        if index + 1 >= len(arguments):
            print("junit_to_html: --out needs a directory", file=sys.stderr)
            return 2
        out_dir = Path(arguments[index + 1])
        del arguments[index:index + 2]

    if out_dir is None:
        out_dir, inputs, scan_out_dir = resolve_output(arguments)
    else:
        inputs = arguments
        scan_out_dir = out_dir.is_dir()

    # A directory input contributes its XML files; the output directory itself
    # is scanned too, so `--profile report` output is included without a
    # duplicate copy argument.
    if scan_out_dir and out_dir.is_dir():
        inputs = [str(out_dir)] + inputs

    sources = collect_inputs(inputs)
    suites = []
    wall_time = 0.0
    for source in sources:
        try:
            parsed, root_time = parse_xml(source)
            suites.extend(parsed)
            wall_time += root_time
        except (ET.ParseError, OSError) as error:
            print(f"junit_to_html: skip {source}: {error}", file=sys.stderr)

    try:
        out_dir.mkdir(parents=True, exist_ok=True)
    except OSError as error:
        print(f"junit_to_html: cannot write {out_dir}: {error}", file=sys.stderr)
        return 2

    # Copy the raw XML next to the report and link the copies: the CI artifact
    # and the release artifact are the report directory, so a link to
    # `../junit-default.xml` would dangle after the download.
    raw_dir = out_dir / RAW_DIRECTORY
    raw_links = []
    try:
        raw_dir.mkdir(parents=True, exist_ok=True)
        used = set()
        for source in sources:
            origin = Path(source).resolve()
            name = origin.name
            if name in used:
                name = f"{hashlib.sha256(origin.read_bytes()).hexdigest()[:8]}-{name}"
            used.add(name)
            target = raw_dir / name
            if target.resolve() != origin:
                shutil.copyfile(origin, target)
            raw_links.append(f"{RAW_DIRECTORY}/{name}")
    except OSError as error:
        print(f"junit_to_html: cannot copy the raw XML: {error}", file=sys.stderr)

    property_map = build_property_map(Path(__file__).resolve().parents[2])

    try:
        target = out_dir / "index.html"
        target.write_text(
            render(suites, raw_links, property_map, wall_time), encoding="utf-8"
        )
    except OSError as error:
        print(f"junit_to_html: cannot write {out_dir}: {error}", file=sys.stderr)
        return 2

    print(
        f"test report: {target} "
        f"({len(suites)} suite(s), {sum(suite['tests'] for suite in suites)} test(s), "
        f"{sum(suite['failed'] for suite in suites)} failure(s))"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
