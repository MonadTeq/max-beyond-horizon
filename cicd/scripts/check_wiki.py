#!/usr/bin/env python3
"""Wiki gate for the wiki submodule.

Implements the mechanical checks of `docs/development/wiki-design-migration.md`
section 7.2 for the root Markdown pages of `wiki/`:

1. Canon block: every live page carries `## Canon` (or the `**Canon:**` block
   directly under the H1) with at least one canon link; every canon URL of the
   form `https://github.com/MonadTeq/max-beyond-horizon/blob/master/<path>`
   resolves to a tracked file (local `git ls-files`, no network); a tombstone
   (H1 ending in "(moved)") carries no Canon block.
2. Sidebar: `_Sidebar.md` equals the generated output, lists every live page
   and no tombstone, and fits the 45-line cap.
3. Encoding: UTF-8 without BOM, no mojibake (reuses `check_utf8_bom.py`).
4. Drifting facts: version-shaped strings and ISO dates outside a Snapshot
   block; `N tests` outside the four Snapshot pages.
5. Snapshot scope: the block appears only on the four Snapshot pages.
6. Wiki links: every `[[Page]]` target exists.
7. Structure: root-only flat ASCII `Section-Topic` names; a live page is
   60–200 non-empty lines (WD-1.12, blank lines excluded); nested pages are
   reported.
8. Submodule: `git submodule status` is clean (warning only).

Usage:
    cd wiki
    python ../cicd/scripts/check_wiki.py
    python ../cicd/scripts/check_wiki.py --self-test
    python ../cicd/scripts/check_wiki.py --write-sidebar
    python ../cicd/scripts/check_wiki.py --json build/wiki-check.json

Exit code: 0 = no failure, 1 = failures, 2 = usage or IO error.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[1]

try:
    sys.path.insert(0, str(SCRIPT_DIR))
    from check_utf8_bom import check_file as _check_encoding_file
except ImportError:  # pragma: no cover - only when the script is copied alone
    _check_encoding_file = None

# Page catalogue constants (wiki-design.md sections 4.1 and 5.1).
HOME_PAGE = "Home"
NON_PAGE_STEMS = {"_Sidebar", "_Footer"}
SECTIONS = (
    ("Start-", "Start"),
    ("Player-", "Player"),
    ("Dev-", "Developer"),
    ("Oracle-", "Oracles"),
    ("Ref-", "Reference"),
)
SNAPSHOT_PAGES = {"Home", "Dev-QA-and-CI", "Dev-Release", "Ref-Changelog"}
SIDEBAR_MAX_LINES = 45
PAGE_NAME_MAX = 40
SIDEBAR_NAME = "_Sidebar.md"
# WD-1.12 page size: a live page is 60–200 non-empty lines. Blank lines do not
# count, so padding cannot lift a thin page or hide an oversized one; tombstones
# and the non-page files (_Sidebar, _Footer) are out of scope.
PAGE_MIN_LINES = 60
PAGE_MAX_LINES = 200

# Encoding fallback constants; the real check lives in check_utf8_bom.py.
BOMS = (
    b"\xef\xbb\xbf",
    b"\xff\xfe",
    b"\xfe\xff",
    b"\xff\xfe\x00\x00",
    b"\x00\x00\xfe\xff",
)

CANON_INLINE_RE = re.compile(r"^\s*\*\*Canon:\*\*", re.IGNORECASE)
CANON_HEADING_RE = re.compile(r"^##\s+Canon\s*$", re.IGNORECASE)
CANON_URL_RE = re.compile(
    r"https://github\.com/MonadTeq/max-beyond-horizon/blob/master/([^\s<>()\[\]\"']+)",
    re.IGNORECASE,
)
CANON_URL_TRAILING = ".,;:!?`'\""
MD_LINK_RE = re.compile(r"\[[^\]]+\]\([^)]+\)")
WIKI_LINK_RE = re.compile(r"\[\[([^\]]+)\]\]")
MD_INLINE_LINK_RE = re.compile(r"\[[^\]]*\]\([^)]*\)")
URL_RE = re.compile(r"https?://\S+")
VERSION_RE = re.compile(
    r"(?<![\w.-])v?\d+\.\d+\.\d+(?:[a-z][0-9a-z]*)?(?![\w.-])"
)
DATE_RE = re.compile(
    r"(?<![\w.-])(?:19|20)\d{2}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01])(?![\w.-])"
)
TEST_COUNT_RE = re.compile(r"(?<![\w.-])\d[\d,]*\s+tests?\b", re.IGNORECASE)
STATUS_RE = re.compile(
    r"\b(?:pre-alpha|suspended|deprecated|release candidate|in progress)\b",
    re.IGNORECASE,
)
NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9-]*$")
SNAPSHOT_QUOTE_RE = re.compile(r"^\s*>\s*\*\*Snapshot\b", re.IGNORECASE)
SNAPSHOT_HTML_START = "<!-- snapshot:start -->"
SNAPSHOT_HTML_END = "<!-- snapshot:end -->"


@dataclass
class Page:
    path: Path
    name: str
    text: str
    lines: list[str]
    h1: str | None
    h1_count: int
    tombstone: bool
    encoding_problems: list[str]

    @property
    def stem(self) -> str:
        return self.path.stem


@dataclass
class Finding:
    check: int
    severity: str
    page: str
    line: int | None
    message: str

    def as_dict(self) -> dict:
        return {
            "check": self.check,
            "severity": self.severity,
            "page": self.page,
            "line": self.line,
            "message": self.message,
        }


def _fallback_encoding(path: Path) -> list[str]:
    """Minimal BOM/UTF-8 check used when check_utf8_bom.py is unavailable."""
    raw = path.read_bytes()
    problems = []
    for bom in BOMS:
        if raw.startswith(bom):
            problems.append("BOM " + bom.hex(" "))
            break
    try:
        raw.decode("utf-8")
    except UnicodeDecodeError as error:
        problems.append(f"not UTF-8 (byte {error.start})")
    return problems


def check_encoding(path: Path) -> list[str]:
    if _check_encoding_file is not None:
        return _check_encoding_file(path)
    return _fallback_encoding(path)


def load_page(path: Path) -> Page:
    problems = check_encoding(path)
    raw = path.read_bytes()
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        text = raw.decode("utf-8", errors="replace")
    text = text.lstrip("\ufeff")
    lines = text.splitlines()
    h1 = None
    h1_count = 0
    fence: str | None = None
    for line in lines:
        stripped = line.lstrip()
        if fence is None and (stripped.startswith("```") or stripped.startswith("~~~")):
            fence = stripped[:3]
            continue
        if fence is not None:
            if stripped.startswith(fence):
                fence = None
            continue
        if line.startswith("# "):
            h1_count += 1
            if h1 is None:
                h1 = line[2:].strip()
    tombstone = bool(h1 and re.search(r"\(\s*moved\s*\)\s*$", h1, re.IGNORECASE))
    return Page(
        path=path,
        name=path.name,
        text=text,
        lines=lines,
        h1=h1,
        h1_count=h1_count,
        tombstone=tombstone,
        encoding_problems=problems,
    )


def non_empty_line_count(page: Page) -> int:
    """The WD-1.12 page size: the lines that carry content, blank lines excluded."""
    return sum(1 for line in page.lines if line.strip())


def collect_pages(wiki_root: Path) -> tuple[list[Page], list[Page]]:
    """Return root pages and nested Markdown files (not page set members)."""
    root_paths = sorted(
        (path for path in wiki_root.glob("*.md") if path.is_file()),
        key=lambda path: path.name.lower(),
    )
    pages = [load_page(path) for path in root_paths]

    nested: list[Page] = []
    for path in sorted(wiki_root.rglob("*.md"), key=lambda item: str(item).lower()):
        if path.parent == wiki_root:
            continue
        rel = path.relative_to(wiki_root)
        if any(part in {".git", "assets"} for part in rel.parts):
            continue
        nested.append(load_page(path))
    return pages, nested


def add_finding(
    findings: list[Finding],
    check: int,
    severity: str,
    page: str,
    line: int | None,
    message: str,
) -> None:
    findings.append(Finding(check, severity, page, line, message))


def canon_block_lines(page: Page) -> tuple[bool, list[tuple[int, str]], int | None]:
    """Return (present, [(zero-based line index, text)], heading line number)."""
    lines = page.lines
    h1_index = next((i for i, line in enumerate(lines) if line.startswith("# ")), None)
    if h1_index is None:
        return False, [], None

    # Inline form: **Canon:** directly under the H1, before the first section.
    first_h2 = next(
        (i for i in range(h1_index + 1, len(lines)) if lines[i].startswith("## ")),
        len(lines),
    )
    for index in range(h1_index + 1, first_h2):
        if CANON_INLINE_RE.match(lines[index]):
            block = [(index, lines[index])]
            cursor = index + 1
            while (
                cursor < len(lines)
                and lines[cursor].strip()
                and not lines[cursor].startswith("## ")
            ):
                block.append((cursor, lines[cursor]))
                cursor += 1
            return True, block, index + 1

    # Section form: ## Canon anywhere after the H1.
    for index in range(h1_index + 1, len(lines)):
        if CANON_HEADING_RE.match(lines[index]):
            block = []
            cursor = index + 1
            while cursor < len(lines) and not lines[cursor].startswith("## "):
                block.append((cursor, lines[cursor]))
                cursor += 1
            return True, block, index + 1
    return False, [], None


def canon_block(page: Page) -> tuple[bool, int, int | None]:
    """Return (present, link_count, line_number) for the Canon block."""
    present, block, line = canon_block_lines(page)
    if not present:
        return False, 0, None
    text = "\n".join(line_text for _index, line_text in block)
    return True, len(MD_LINK_RE.findall(text)), line


def generate_sidebar(live_pages: list[Page]) -> tuple[str, set[str]]:
    """Generate _Sidebar.md from the live page names and the fixed prefixes."""
    lines: list[str] = []
    covered: set[str] = set()
    has_home = any(page.stem == HOME_PAGE for page in live_pages)
    if has_home:
        lines.append(f"* [[{HOME_PAGE}|{HOME_PAGE}]]")
        covered.add(HOME_PAGE)

    for prefix, title in SECTIONS:
        group = sorted(
            (page for page in live_pages if page.stem.startswith(prefix)),
            key=lambda page: page.stem.lower(),
        )
        if not group:
            continue
        if lines:
            lines.append("")
        lines.append(f"**{title}**")
        for page in group:
            label = page.h1 or page.stem.replace("-", " ")
            label = label.replace("[", "(").replace("]", ")").replace("|", "/")
            label = " ".join(label.split())
            lines.append(f"* [[{label}|{page.stem}]]")
            covered.add(page.stem)

    if not lines:
        return "", covered
    return "\n".join(lines) + "\n", covered


def snapshot_line_numbers(lines: list[str]) -> set[int]:
    """Zero-based line indexes that belong to a Snapshot block."""
    allowed: set[int] = set()
    in_html = False
    for index, line in enumerate(lines):
        if SNAPSHOT_HTML_START in line:
            in_html = True
        if in_html:
            allowed.add(index)
        if SNAPSHOT_HTML_END in line:
            in_html = False

    index = 0
    while index < len(lines):
        if SNAPSHOT_QUOTE_RE.match(lines[index]):
            cursor = index
            while cursor < len(lines) and lines[cursor].lstrip().startswith(">"):
                allowed.add(cursor)
                cursor += 1
            index = cursor
        else:
            index += 1
    return allowed


def prose_lines(lines: list[str]):
    """Yield (zero-based index, line) outside fenced code and HTML comments."""
    fence: str | None = None
    in_comment = False
    for index, line in enumerate(lines):
        stripped = line.lstrip()
        if fence is None and (stripped.startswith("```") or stripped.startswith("~~~")):
            fence = stripped[:3]
            continue
        if fence is not None:
            if stripped.startswith(fence):
                fence = None
            continue

        if in_comment:
            if "-->" in line:
                in_comment = False
            continue

        comment_start = line.find("<!--")
        if comment_start >= 0:
            if "-->" not in line[comment_start:]:
                in_comment = True
            line = line[:comment_start]
        yield index, line


def check_canon(page: Page, findings: list[Finding]) -> None:
    if page.encoding_problems or page.stem in NON_PAGE_STEMS:
        return
    present, links, line = canon_block(page)
    if page.tombstone:
        if present:
            add_finding(
                findings,
                1,
                "failure",
                page.name,
                line,
                "tombstone carries a Canon block",
            )
        return
    if not present:
        add_finding(
            findings,
            1,
            "failure",
            page.name,
            None,
            'missing Canon block ("## Canon" or "**Canon:**" under the H1)',
        )
    elif links == 0:
        add_finding(
            findings,
            1,
            "failure",
            page.name,
            line,
            "Canon block contains no canon link",
        )


def canon_url_paths(block: list[tuple[int, str]]):
    """Yield (line index, repository path) for the canon URLs of a block."""
    for index, text in block:
        for match in CANON_URL_RE.finditer(text):
            target = match.group(1).split("#", 1)[0].split("?", 1)[0]
            target = target.rstrip(CANON_URL_TRAILING)
            yield index, unquote(target).lstrip("/")


def check_canon_urls(
    page: Page, tracked_files: set[str], findings: list[Finding]
) -> None:
    """Fail when a Canon-block URL does not resolve at master (local check)."""
    if page.encoding_problems or page.stem in NON_PAGE_STEMS or page.tombstone:
        return
    present, block, _line = canon_block_lines(page)
    if not present:
        return
    for index, path in canon_url_paths(block):
        if not path:
            add_finding(
                findings,
                1,
                "failure",
                page.name,
                index + 1,
                "canon URL has an empty repository path",
            )
        elif path not in tracked_files:
            add_finding(
                findings,
                1,
                "failure",
                page.name,
                index + 1,
                f"canon URL path is not a tracked file at master: {path}",
            )


def check_encoding_page(page: Page, findings: list[Finding]) -> None:
    for problem in page.encoding_problems:
        add_finding(findings, 3, "failure", page.name, None, problem)


def check_drift(page: Page, findings: list[Finding]) -> None:
    if page.encoding_problems:
        return
    snapshot = snapshot_line_numbers(page.lines)
    is_snapshot_page = page.stem in SNAPSHOT_PAGES
    for index, line in prose_lines(page.lines):
        if index in snapshot:
            continue
        cleaned = URL_RE.sub(" ", line)
        cleaned = MD_INLINE_LINK_RE.sub(" ", cleaned)
        labels = []
        if VERSION_RE.search(cleaned):
            labels.append("version-shaped string")
        if DATE_RE.search(cleaned):
            labels.append("date-shaped string")
        if STATUS_RE.search(cleaned):
            labels.append("status word")
        if not is_snapshot_page and TEST_COUNT_RE.search(cleaned):
            labels.append("test count")
        if labels:
            add_finding(
                findings,
                4,
                "failure",
                page.name,
                index + 1,
                ", ".join(labels) + " outside a Snapshot block",
            )


def check_snapshot_scope(page: Page, findings: list[Finding]) -> None:
    if page.encoding_problems or page.stem in NON_PAGE_STEMS:
        return
    snapshot = snapshot_line_numbers(page.lines)
    if snapshot and page.stem not in SNAPSHOT_PAGES:
        add_finding(
            findings,
            5,
            "failure",
            page.name,
            min(snapshot) + 1,
            "Snapshot block on a page outside the four Snapshot pages",
        )
    if not snapshot and page.stem in SNAPSHOT_PAGES:
        add_finding(
            findings,
            5,
            "warning",
            page.name,
            None,
            "Snapshot page has no Snapshot block (expected at the release gate)",
        )


def check_sidebar(wiki_root: Path, pages: list[Page], findings: list[Finding]) -> None:
    live = [page for page in pages if not page.tombstone and page.stem not in NON_PAGE_STEMS]
    generated, covered = generate_sidebar(live)
    generated_lines = generated.rstrip("\n").splitlines()

    if len(generated_lines) > SIDEBAR_MAX_LINES:
        add_finding(
            findings,
            2,
            "failure",
            SIDEBAR_NAME,
            None,
            f"generated sidebar has {len(generated_lines)} lines "
            f"(limit {SIDEBAR_MAX_LINES})",
        )

    for page in live:
        if page.stem not in covered:
            add_finding(
                findings,
                2,
                "failure",
                page.name,
                None,
                "live page is not covered by the generated sidebar "
                "(no known Start-/Player-/Dev-/Oracle-/Ref- prefix)",
            )

    sidebar_path = wiki_root / SIDEBAR_NAME
    if not sidebar_path.is_file():
        add_finding(findings, 2, "failure", SIDEBAR_NAME, None, "missing _Sidebar.md")
        return

    actual = sidebar_path.read_bytes().decode("utf-8", errors="replace")
    actual_normalized = actual.replace("\r\n", "\n").rstrip("\n")
    generated_normalized = generated.rstrip("\n")
    if actual_normalized != generated_normalized:
        add_finding(
            findings,
            2,
            "failure",
            SIDEBAR_NAME,
            None,
            "does not equal the generated output (run --write-sidebar)",
        )

    sidebar_targets: set[str] = set()
    for match in WIKI_LINK_RE.finditer(actual):
        raw = match.group(1).strip()
        target = raw.rsplit("|", 1)[-1].strip()
        target = target.split("#", 1)[0].strip()
        if target.lower().endswith(".md"):
            target = target[:-3]
        sidebar_targets.add(target)

    for page in pages:
        if page.tombstone and page.stem in sidebar_targets:
            add_finding(
                findings,
                2,
                "failure",
                page.name,
                None,
                "tombstone is listed in the sidebar",
            )


def check_links(pages: list[Page], findings: list[Finding]) -> None:
    stems = {page.stem for page in pages}
    for page in pages:
        if page.encoding_problems:
            continue
        for index, line in prose_lines(page.lines):
            for match in WIKI_LINK_RE.finditer(line):
                raw = match.group(1).strip()
                if "|" in raw:
                    target = raw.rsplit("|", 1)[1].strip()
                else:
                    target = raw
                target = target.split("#", 1)[0].strip()
                if target.lower().endswith(".md"):
                    target = target[:-3]
                if not target:
                    add_finding(
                        findings,
                        6,
                        "failure",
                        page.name,
                        index + 1,
                        "empty wiki link target",
                    )
                elif target not in stems:
                    add_finding(
                        findings,
                        6,
                        "failure",
                        page.name,
                        index + 1,
                        f"wiki link target does not exist: [[{raw}]]",
                    )


def check_page_size(page: Page, findings: list[Finding]) -> None:
    """WD-1.12: a live page is 60–200 non-empty lines; outside the range is red."""
    if page.encoding_problems or page.tombstone or page.stem in NON_PAGE_STEMS:
        return
    size = non_empty_line_count(page)
    if size < PAGE_MIN_LINES or size > PAGE_MAX_LINES:
        add_finding(
            findings,
            7,
            "failure",
            page.name,
            None,
            f"page has {size} non-empty lines, outside the "
            f"{PAGE_MIN_LINES}–{PAGE_MAX_LINES} range (WD-1.12)",
        )


def check_structure(
    wiki_root: Path, pages: list[Page], nested: list[Page], findings: list[Finding]
) -> None:
    stems = {page.stem for page in pages}
    if HOME_PAGE not in stems:
        add_finding(findings, 7, "failure", "Home.md", None, "missing Home.md")

    for page in pages:
        stem = page.stem
        if stem in NON_PAGE_STEMS:
            continue
        if not NAME_RE.match(stem):
            add_finding(
                findings,
                7,
                "failure",
                page.name,
                None,
                "name is not flat ASCII Section-Topic (letters, digits, hyphens)",
            )
        if len(stem) > PAGE_NAME_MAX:
            add_finding(
                findings,
                7,
                "failure",
                page.name,
                None,
                f"name is longer than {PAGE_NAME_MAX} characters",
            )
        if page.h1_count == 0:
            add_finding(findings, 7, "failure", page.name, None, "missing H1")
        elif page.h1_count > 1:
            add_finding(
                findings,
                7,
                "failure",
                page.name,
                None,
                f"multiple H1 headings ({page.h1_count})",
            )
        if page.tombstone:
            continue
        if stem == HOME_PAGE:
            continue
        if not any(stem.startswith(prefix) for prefix, _title in SECTIONS):
            add_finding(
                findings,
                7,
                "failure",
                page.name,
                None,
                "live page name has no known section prefix",
            )

    for page in nested:
        rel = page.path.relative_to(wiki_root)
        add_finding(
            findings,
            7,
            "failure",
            str(rel).replace("\\", "/"),
            None,
            "page outside the flat root namespace",
        )


def check_submodule(repo_root: Path, wiki_root: Path, findings: list[Finding]) -> None:
    try:
        rel = wiki_root.resolve().relative_to(repo_root.resolve())
    except ValueError:
        add_finding(
            findings,
            8,
            "warning",
            "<submodule>",
            None,
            "wiki directory is outside the repository root; submodule check skipped",
        )
        return

    rel_arg = str(rel).replace("\\", "/")
    try:
        status = subprocess.run(
            ["git", "-C", str(repo_root), "submodule", "status", "--", rel_arg],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.SubprocessError) as error:
        add_finding(
            findings,
            8,
            "warning",
            "<submodule>",
            None,
            f"cannot read git submodule status: {error}",
        )
        return

    if status.returncode != 0:
        add_finding(
            findings,
            8,
            "warning",
            "<submodule>",
            None,
            "cannot read git submodule status: " + status.stderr.strip(),
        )
    else:
        for line in status.stdout.splitlines():
            if not line.strip():
                continue
            if line[0] != " ":
                add_finding(
                    findings,
                    8,
                    "warning",
                    "<submodule>",
                    None,
                    f"wiki submodule is not clean: {line.strip()}",
                )

    try:
        dirty = subprocess.run(
            ["git", "-C", str(wiki_root), "status", "--porcelain"],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return
    if dirty.returncode == 0 and dirty.stdout.strip():
        count = len(dirty.stdout.splitlines())
        add_finding(
            findings,
            8,
            "warning",
            "<submodule>",
            None,
            f"wiki working tree has {count} uncommitted change(s)",
        )


def git_tracked_files(repo_root: Path) -> set[str] | None:
    """Return the tracked paths of the repository index, or None on error."""
    try:
        result = subprocess.run(
            ["git", "-C", str(repo_root), "ls-files", "-z"],
            capture_output=True,
            timeout=60,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if result.returncode != 0:
        return None
    tracked: set[str] = set()
    for entry in result.stdout.split(b"\0"):
        if entry:
            tracked.add(entry.decode("utf-8", "surrogateescape").replace("\\", "/"))
    return tracked


def run_checks(
    wiki_root: Path,
    repo_root: Path | None,
    include_submodule: bool = True,
    tracked_files: set[str] | None = None,
) -> tuple[list[Finding], int, int]:
    pages, nested = collect_pages(wiki_root)
    findings: list[Finding] = []

    if tracked_files is None and repo_root is not None:
        tracked_files = git_tracked_files(repo_root)
        if tracked_files is None:
            add_finding(
                findings,
                1,
                "warning",
                "<canon-url>",
                None,
                "cannot list the tracked files; canon URL resolution skipped",
            )

    for page in pages + nested:
        check_encoding_page(page, findings)
    for page in pages:
        check_canon(page, findings)
        if tracked_files is not None:
            check_canon_urls(page, tracked_files, findings)
        check_drift(page, findings)
        check_snapshot_scope(page, findings)
        check_page_size(page, findings)
    check_sidebar(wiki_root, pages, findings)
    check_links(pages, findings)
    check_structure(wiki_root, pages, nested, findings)
    if include_submodule and repo_root is not None:
        check_submodule(repo_root, wiki_root, findings)

    findings.sort(
        key=lambda item: (item.check, item.page.lower(), item.line or 0, item.message)
    )
    return findings, len(pages), len(nested)


def default_wiki_root() -> Path:
    cwd = Path.cwd()
    if (cwd / "_Sidebar.md").is_file() or cwd.name == "wiki":
        return cwd
    candidate = REPO_ROOT / "wiki"
    if candidate.is_dir():
        return candidate
    return cwd


def write_sidebar(wiki_root: Path) -> int:
    pages, _nested = collect_pages(wiki_root)
    live = [page for page in pages if not page.tombstone and page.stem not in NON_PAGE_STEMS]
    generated, covered = generate_sidebar(live)
    sidebar_path = wiki_root / SIDEBAR_NAME
    sidebar_path.write_text(generated, encoding="utf-8", newline="\n")
    lines = len(generated.rstrip("\n").splitlines())
    print(f"wrote {sidebar_path} ({lines} line(s), {len(covered)} live page(s))")
    for page in live:
        if page.stem not in covered:
            print(
                f"  warning: {page.name} is live but has no known prefix; "
                "it is not in the generated sidebar",
                file=sys.stderr,
            )
    return 0


def write_json(
    path: Path,
    wiki_root: Path,
    findings: list[Finding],
    page_count: int,
    nested_count: int,
) -> None:
    failures = [item.as_dict() for item in findings if item.severity == "failure"]
    warnings = [item.as_dict() for item in findings if item.severity == "warning"]
    report = {
        "wiki": str(wiki_root),
        "pages": page_count,
        "nested_markdown": nested_count,
        "failures": failures,
        "warnings": warnings,
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")


def report(findings: list[Finding], page_count: int, nested_count: int) -> None:
    failures = [item for item in findings if item.severity == "failure"]
    warnings = [item for item in findings if item.severity == "warning"]
    print(
        f"Wiki gate: {len(failures)} failure(s), {len(warnings)} warning(s) "
        f"in {page_count} root page(s), {nested_count} nested file(s)"
    )
    for check in range(1, 9):
        items = [item for item in findings if item.check == check]
        if not items:
            continue
        print(f"\n[{check}]")
        for item in items:
            location = item.page
            if item.line is not None:
                location += f":{item.line}"
            label = "FAIL" if item.severity == "failure" else "WARN"
            print(f"  {label} {location}: {item.message}")
    by_check = ", ".join(
        f"{check}: {sum(1 for item in failures if item.check == check)}"
        for check in range(1, 9)
    )
    print(f"\nFailures by check: {by_check}")
    if warnings:
        by_warning = ", ".join(
            f"{check}: {sum(1 for item in warnings if item.check == check)}"
            for check in range(1, 9)
            if any(item.check == check for item in warnings)
        )
        print(f"Warnings by check: {by_warning}")
    print("Wiki gate FAILED." if failures else "Wiki gate OK.")


def _write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def _fake_page(root: Path, stem: str, title: str) -> Page:
    return Page(
        path=root / f"{stem}.md",
        name=f"{stem}.md",
        text="",
        lines=[],
        h1=title,
        h1_count=1,
        tombstone=False,
        encoding_problems=[],
    )


def _has(findings: list[Finding], check: int, page: str, substring: str) -> bool:
    return any(
        item.check == check
        and item.page == page
        and substring in item.message
        for item in findings
    )


def self_test() -> int:
    errors: list[str] = []

    def expect(condition: bool, label: str) -> None:
        if not condition:
            errors.append(label)

    canon = "**Canon:** [PLAN](../docs/PLAN.md) - the plan.\n"

    def filler(count: int) -> str:
        """Non-empty reference lines used to reach a page size in the fixtures."""
        return "\n".join(
            f"- Reference point {number} defers to the canon." for number in range(1, count + 1)
        )

    def fit(text: str, size: int = PAGE_MIN_LINES) -> str:
        """Pad a fixture page with reference lines up to `size` non-empty lines."""
        have = sum(1 for line in text.splitlines() if line.strip())
        if have >= size:
            return text
        return text + filler(size - have) + "\n"

    def page(title: str, body: str = "", canon_block: str = canon) -> str:
        return fit(
            f"# {title}\n\nPurpose sentence.\n\n{canon_block}\n## 1. Section\n\n{body}\n"
        )

    def sized_page(title: str, size: int) -> str:
        """A page with exactly `size` non-empty lines (the size-boundary fixtures)."""
        head = f"# {title}\n\nPurpose sentence.\n\n{canon}\n## 1. Section\n"
        return fit(head, size)

    snapshot = (
        "> **Snapshot as of 0.1.28a** (2026-12-06): pre-alpha.\n"
        "> Canon: [PLAN](../docs/PLAN.md).\n"
    )

    def with_snapshot(title: str, body: str = "") -> str:
        return fit(
            f"# {title}\n\nPurpose sentence.\n\n{canon}\n{snapshot}\n"
            f"## 1. Section\n\n{body}\n"
        )

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "wiki"
        root.mkdir()
        _write(root / "Home.md", with_snapshot("Home"))
        _write(root / "Start-Quick-Start.md", page("Quick start"))
        _write(root / "Player-Hub.md", page("Player hub"))
        _write(
            root / "Player-Combat.md",
            fit(
                "# Combat\n\nPurpose.\n\n## Canon\n\n"
                "- [PLAN](../docs/PLAN.md) - the plan.\n\n"
                "## 1. Section\n\nSee [[Player-Controls]].\n"
            ),
        )
        _write(root / "Player-Controls.md", page("Controls"))
        _write(root / "Dev-Hub.md", page("Developer hub"))
        _write(root / "Dev-QA-and-CI.md", with_snapshot("QA and CI", "264 tests.\n"))
        _write(root / "Dev-Release.md", with_snapshot("Release"))
        _write(root / "Oracle-Hub.md", page("Oracles hub"))
        _write(root / "Ref-Changelog.md", with_snapshot("Changelog"))
        _write(root / "_Footer.md", "The facts live in the canon.\n")
        _write(
            root / "Hotkeys.md",
            "# Hotkeys (moved)\n\nThis page moved to [[Controls|Player-Controls]].\n",
        )

        pages, _nested = collect_pages(root)
        live = [item for item in pages if not item.tombstone and item.stem not in NON_PAGE_STEMS]
        generated, covered = generate_sidebar(live)
        _write(root / "_Sidebar.md", generated)
        expect("_Sidebar.md" not in covered, "generator must not list _Sidebar")
        expect("Hotkeys" not in covered, "generator must not list a tombstone")

        findings, page_count, nested_count = run_checks(root, None, include_submodule=False)
        clean_failures = [item for item in findings if item.severity == "failure"]
        clean_warnings = [item for item in findings if item.severity == "warning"]
        expect(not clean_failures, "clean fixture has failures: " + str(clean_failures))
        expect(not clean_warnings, "clean fixture has warnings: " + str(clean_warnings))
        expect(page_count == 13, f"clean fixture page count is {page_count}, expected 13")
        expect(nested_count == 0, f"clean fixture nested count is {nested_count}, expected 0")

        # The generator must fit 34 links, five headings and Home into 45 lines.
        many = [_fake_page(root, "Home", "Home")]
        for prefix, count in (
            ("Start-", 3),
            ("Player-", 9),
            ("Dev-", 15),
            ("Oracle-", 4),
            ("Ref-", 2),
        ):
            for number in range(count):
                stem = f"{prefix}Page-{number}"
                many.append(_fake_page(root, stem, f"{prefix} page {number}"))
        sidebar_text, many_covered = generate_sidebar(many)
        sidebar_line_count = len(sidebar_text.rstrip("\n").splitlines())
        expect(
            sidebar_line_count <= SIDEBAR_MAX_LINES,
            f"34-page sidebar has {sidebar_line_count} lines, limit {SIDEBAR_MAX_LINES}",
        )
        expect(len(many_covered) == 34, f"generator covered {len(many_covered)}, expected 34")
        expect(sidebar_text.startswith("* [[Home|Home]]"), "Home must be the first sidebar entry")
        order = [
            sidebar_text.index(f"**{title}**")
            for title in ("Start", "Player", "Developer", "Oracles", "Reference")
        ]
        expect(order == sorted(order), "sidebar sections are not in audience order")

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "badwiki"
        root.mkdir()
        _write(root / "Home.md", with_snapshot("Home"))
        _write(root / "_Footer.md", "The facts live in the canon.\n")
        _write(root / "Dev-NoCanon.md", "# No canon\n\nPurpose.\n")
        _write(
            root / "Dev-EmptyCanon.md",
            "# Empty canon\n\n## Canon\n\nNo links here.\n",
        )
        _write(
            root / "Player-BadLink.md",
            page("Bad link", "See [[Missing-Page]].\n"),
        )
        _write(
            root / "Dev-Version.md",
            page("Version", "Version 0.1.28 shipped on 2026-12-06; 5 tests.\n"),
        )
        _write(
            root / "Oracle-Snapshot.md",
            with_snapshot("Snapshot"),
        )
        (root / "Start-Bom.md").write_bytes(
            b"\xef\xbb\xbf# Bom\n\n**Canon:** [PLAN](../docs/PLAN.md).\n"
        )
        _write(root / "Legacy-Name.md", page("Legacy"))
        _write(
            root / "Old-Canon.md",
            "# Old (moved)\n\n**Canon:** [PLAN](../docs/PLAN.md).\n",
        )
        _write(
            root / "Dev-BrokenCanonUrl.md",
            page(
                "Broken canon URL",
                canon_block="**Canon:** [PLAN]("
                "https://github.com/MonadTeq/max-beyond-horizon/blob/master/"
                "docs/missing.md) - a broken path.\n",
            ),
        )
        _write(
            root / "Dev-GoodCanonUrl.md",
            page(
                "Good canon URL",
                canon_block="**Canon:** [PLAN]("
                "https://github.com/MonadTeq/max-beyond-horizon/blob/master/"
                "docs/PLAN.md#L1) - a live path.\n",
            ),
        )
        _write(root / "docs" / "Placeholder.md", "# Placeholder\n")
        # WD-1.12 size bounds: 59 and 201 are red, 60 and 200 are the boundaries,
        # and blank padding must not lift a thin page or flag a long one.
        _write(root / "Ref-Short.md", sized_page("Short", PAGE_MIN_LINES - 1))
        _write(root / "Ref-Floor.md", sized_page("Floor", PAGE_MIN_LINES))
        _write(root / "Ref-Ceiling.md", sized_page("Ceiling", PAGE_MAX_LINES))
        _write(root / "Ref-Over.md", sized_page("Over", PAGE_MAX_LINES + 1))
        _write(
            root / "Ref-Padded.md",
            sized_page("Padded", PAGE_MAX_LINES - 50).replace("\n", "\n\n"),
        )
        _write(root / "_Sidebar.md", "* [[Home|Home]]\n")

        findings, _page_count, _nested_count = run_checks(
            root, None, include_submodule=False, tracked_files={"docs/PLAN.md"}
        )
        expect(_has(findings, 1, "Dev-NoCanon.md", "missing Canon"), "check 1 misses no Canon")
        expect(
            _has(findings, 1, "Dev-EmptyCanon.md", "no canon link"),
            "check 1 misses an empty Canon block",
        )
        expect(
            _has(findings, 1, "Old-Canon.md", "tombstone carries"),
            "check 1 misses a tombstone with Canon",
        )
        expect(
            _has(findings, 1, "Dev-BrokenCanonUrl.md", "not a tracked file"),
            "check 1 misses a broken canon URL",
        )
        expect(
            not _has(findings, 1, "Dev-GoodCanonUrl.md", "canon URL"),
            "check 1 flags a live canon URL",
        )
        expect(
            _has(findings, 2, "_Sidebar.md", "does not equal"),
            "check 2 misses sidebar drift",
        )
        expect(
            _has(findings, 2, "Legacy-Name.md", "not covered"),
            "check 2 misses an uncovered live page",
        )
        expect(
            _has(findings, 3, "Start-Bom.md", "BOM"),
            "check 3 misses a BOM",
        )
        expect(
            _has(findings, 4, "Dev-Version.md", "version-shaped"),
            "check 4 misses a version",
        )
        expect(
            _has(findings, 4, "Dev-Version.md", "date-shaped"),
            "check 4 misses a date",
        )
        expect(
            _has(findings, 4, "Dev-Version.md", "test count"),
            "check 4 misses a test count",
        )
        expect(
            _has(findings, 5, "Oracle-Snapshot.md", "outside the four"),
            "check 5 misses a disallowed Snapshot",
        )
        expect(
            _has(findings, 6, "Player-BadLink.md", "does not exist"),
            "check 6 misses a dead wiki link",
        )
        expect(
            _has(findings, 7, "Legacy-Name.md", "no known section prefix"),
            "check 7 misses a legacy name",
        )
        expect(
            _has(findings, 7, "docs/Placeholder.md", "outside the flat root"),
            "check 7 misses a nested page",
        )
        expect(
            _has(findings, 7, "Ref-Short.md", "non-empty lines"),
            "check 7 misses a page below the 60-line floor (59)",
        )
        expect(
            not _has(findings, 7, "Ref-Floor.md", "non-empty lines"),
            "check 7 flags a page at the 60-line floor",
        )
        expect(
            not _has(findings, 7, "Ref-Ceiling.md", "non-empty lines"),
            "check 7 flags a page at the 200-line ceiling",
        )
        expect(
            _has(findings, 7, "Ref-Over.md", "non-empty lines"),
            "check 7 misses a page above the 200-line ceiling (201)",
        )
        expect(
            not _has(findings, 7, "Ref-Padded.md", "non-empty lines"),
            "check 7 counts blank lines instead of non-empty ones",
        )

    if errors:
        print("SELF-TEST FAILED:")
        for error in errors:
            print("  - " + error)
        return 1
    print(
        "SELF-TEST OK: clean fixture, 19 negative cases, "
        "sidebar generator (34 pages), page size bounds (59/60/200/201)."
    )
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Wiki gate: checks the root Markdown pages of the wiki submodule."
    )
    parser.add_argument(
        "--wiki",
        type=Path,
        default=None,
        help="wiki repository root (default: the current directory when it is the wiki, "
        "else <repo>/wiki)",
    )
    parser.add_argument(
        "--write-sidebar",
        action="store_true",
        help="regenerate _Sidebar.md from the page names and exit",
    )
    parser.add_argument(
        "--json",
        type=Path,
        default=None,
        help="write the report as JSON to this path",
    )
    parser.add_argument(
        "--no-submodule",
        action="store_true",
        help="skip the optional submodule reconciliation warning",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="run the built-in fixtures and exit",
    )
    args = parser.parse_args(argv)

    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

    if args.self_test:
        return self_test()

    wiki_root = (args.wiki or default_wiki_root()).resolve()
    if not wiki_root.is_dir():
        print(f"error: wiki directory not found: {wiki_root}", file=sys.stderr)
        return 2

    if args.write_sidebar:
        return write_sidebar(wiki_root)

    findings, page_count, nested_count = run_checks(
        wiki_root, REPO_ROOT, include_submodule=not args.no_submodule
    )
    report(findings, page_count, nested_count)
    if args.json is not None:
        write_json(args.json, wiki_root, findings, page_count, nested_count)
    failures = [item for item in findings if item.severity == "failure"]
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
