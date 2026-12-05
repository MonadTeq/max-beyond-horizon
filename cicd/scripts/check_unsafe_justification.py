#!/usr/bin/env python3
"""Lock: every `unsafe` block and `unsafe fn` carries a justification (HR-3.5).

`docs/development/hard-requirements.md` §3.5: every `unsafe` block carries an
explicit safety invariant in a comment; `unsafe` without a justification is
forbidden (HR-7.10). A site is justified when the block itself, the same line,
or the comment block immediately above it contains the word `SAFETY` or `safe`
(case-insensitive; the plain word, not the substring inside `unsafe`). The
conventional `// SAFETY: ...` comment and a `/// # Safety` doc comment on an
`unsafe fn`/`unsafe impl` both count.

Governed sites: `unsafe { ... }` blocks, `unsafe fn` definitions, `unsafe
impl`, `unsafe trait`, and `unsafe extern` declaration blocks. A function
pointer *type* written as `Option<unsafe extern "C" fn(...)>` is a type, not
an unsafe operation, and is not governed.

Grandfathered: the sites that already lacked a justification on 2026-12-06 are
listed below with their count (ticket `HARD-DEBT-1`, `docs/PLAN.md` §8); they
are justified "on touch". The list may only shrink — justify a site and lower
its count, never add a new entry for new code.

Usage:
    python check_unsafe_justification.py [ROOT]
    python check_unsafe_justification.py --self-test

Exit code: 0 = every governed site is justified or grandfathered, 1 = a new
unjustified site, 2 = usage error.
"""

import re
import sys
import tempfile
from pathlib import Path

UNSAFE = re.compile(r"\bunsafe\b")
# The word `SAFETY` or `safe`, but not the `safe` inside `unsafe`.
SAFE_WORD = re.compile(r"\b(?:safety|safe)\b", re.IGNORECASE)

SKIP_DIRS = {
    ".git", ".tmp", "target", "node_modules", "__pycache__",
    "max-cpp-port", "max-cpp-port-docs", "max-original", "max-original-dasm",
    "vendor", "wiki", "game-assets",
    "bin", "build", "dist",
}

# Existing sites without a justification (2026-12-06), keyed by
# (path, site key) with the allowed count. Justify a site and lower the count;
# do not add an entry for new code.
GRANDFATHERED = {
    # qa/tools/r0-measure/src/alloc.rs — the `Tracking` allocator forwards to
    # `System`. The `// SAFETY` comment on the `unsafe impl` does not reach the
    # methods or the inner calls (the gate requires a per-site comment).
    ("qa/tools/r0-measure/src/alloc.rs", "fn alloc"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "fn alloc_zeroed"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "fn dealloc"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "fn realloc"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "block: System.alloc(layout)"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "block: System.alloc_zeroed(layout)"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "block: System.dealloc(pointer, layout)"): 1,
    ("qa/tools/r0-measure/src/alloc.rs", "block: System.realloc(pointer, layout, new_size)"): 1,
    # game-client/crates/max_net/src/enet.rs — the extern declaration block;
    # the module doc explains the wrapper, the calls carry their own comments.
    ("game-client/crates/max_net/src/enet.rs", "extern block"): 1,
    # game-client/crates/max_assets/examples/bench_assets.rs — the benchmark
    # allocator, same shape as the R0 tool above.
    ("game-client/crates/max_assets/examples/bench_assets.rs",
     "impl GlobalAlloc for TrackingAllocator"): 1,
    ("game-client/crates/max_assets/examples/bench_assets.rs", "fn alloc"): 1,
    ("game-client/crates/max_assets/examples/bench_assets.rs", "fn alloc_zeroed"): 1,
    ("game-client/crates/max_assets/examples/bench_assets.rs", "fn dealloc"): 1,
    ("game-client/crates/max_assets/examples/bench_assets.rs", "fn realloc"): 1,
}

COMMENT_LINE = re.compile(r"^\s*(?://|/\*|\*|#\[)")


def _blank(out, start, end):
    for index in range(start, end):
        if out[index] != "\n":
            out[index] = " "


def strip_code(text):
    """Blank comments and string/char literals, keeping newlines and offsets."""
    out = list(text)
    i = 0
    n = len(text)
    while i < n:
        char = text[i]
        nxt = text[i + 1] if i + 1 < n else ""

        if char == "/" and nxt == "/":
            end = text.find("\n", i)
            end = n if end == -1 else end
            _blank(out, i, end)
            i = end
            continue

        if char == "/" and nxt == "*":
            depth = 1
            j = i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            _blank(out, i, j)
            i = j
            continue

        if char == "r" and nxt in '#"':
            match = re.match(r'b?r(#*)"', text[i:i + 24])
            if match and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                close = '"' + match.group(1)
                quote = text.index('"', i)
                end = text.find(close, quote + 1)
                end = n if end == -1 else end + len(close)
                _blank(out, i, end)
                i = end
                continue

        if char == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            _blank(out, i, j)
            i = j
            continue

        if char == "'":
            j = i + 1
            if j < n and text[j] == "\\":
                k = j + 1
                while k < n and text[k] != "'":
                    k += 1
                _blank(out, i, k + 1)
                i = k + 1
                continue
            if j + 1 < n and text[j + 1] == "'":
                _blank(out, i, j + 2)
                i = j + 2
                continue

        i += 1

    return "".join(out)


def _match_brace(text, start):
    """Index of the `}` that closes the `{` at `start`."""
    depth = 0
    index = start
    while index < len(text):
        if text[index] == "{":
            depth += 1
        elif text[index] == "}":
            depth -= 1
            if depth == 0:
                return index
        index += 1
    return len(text) - 1


def _first_top_level(text, start, chars):
    """First occurrence of one of `chars` outside `()` and `[]`."""
    paren = 0
    bracket = 0
    for index in range(start, len(text)):
        char = text[index]
        if char == "(":
            paren += 1
        elif char == ")":
            paren = max(0, paren - 1)
        elif char == "[":
            bracket += 1
        elif char == "]":
            bracket = max(0, bracket - 1)
        elif paren == 0 and bracket == 0 and char in chars:
            return index
    return -1


def _normalize(text):
    return " ".join(text.split())


def _fn_name(text, start):
    match = re.match(r"\s*fn\s+([A-Za-z_][A-Za-z0-9_]*)", text[start:])
    return match.group(1) if match else "<anonymous>"


def _impl_target(text, start):
    end = _first_top_level(text, start, "{;")
    if end == -1:
        end = len(text)
    target = _normalize(text[start:end])
    return target[len("impl"):].strip() if target.startswith("impl") else target


def classify(masked, source, pos):
    """Classify the construct after the `unsafe` keyword at `pos`.

    `masked` has comments and strings blanked; `source` is the same text with
    the literals intact (needed to read the `extern "C"` ABI string). Returns
    (key, construct_start, construct_end), or None when the token is not a
    governed unsafe operation (a function-pointer type).
    """
    match = re.match(r"\s+", masked[pos:])
    after = pos + len(match.group(0)) if match else pos
    rest = masked[after:]

    if rest.startswith("{"):
        end = _match_brace(masked, after)
        return "block: " + _normalize(masked[after + 1:end])[:80], after, end

    token = re.match(r"([A-Za-z_][A-Za-z0-9_]*)", rest)
    if not token:
        return None
    word = token.group(1)

    if word == "fn":
        name = _fn_name(masked, after)
        body = _first_top_level(masked, after, "{;")
        if body == -1 or masked[body] == ";":
            end = body if body != -1 else after
        else:
            end = _match_brace(masked, body)
        return "fn " + name, after, end

    if word == "impl":
        body = _first_top_level(masked, after, "{;")
        if body == -1 or masked[body] == ";":
            end = body if body != -1 else after
        else:
            end = _match_brace(masked, body)
        return "impl " + _impl_target(masked, after), after, end

    if word == "trait":
        name = re.match(r"\s*trait\s+([A-Za-z_][A-Za-z0-9_]*)", masked[after:])
        body = _first_top_level(masked, after, "{;")
        end = _match_brace(masked, body) if body != -1 and masked[body] == "{" else after
        return "trait " + (name.group(1) if name else "<anonymous>"), after, end

    if word == "extern":
        # Skip the ABI string, then decide between a declaration block and a
        # function-pointer type (`... fn(...)` without a body).
        tail = re.match(r'\s*"([^"\\]|\\.)*"\s*', source[after + len("extern"):])
        if not tail:
            return None
        cursor = after + len("extern") + len(tail.group(0))
        first = _first_top_level(masked, cursor, "{};,")
        if first == -1 or masked[first] != "{":
            return None  # function-pointer type, not an unsafe operation
        end = _match_brace(masked, first)
        if re.match(r"\s*fn\b", masked[cursor:]):
            return "fn " + _fn_name(masked, cursor), cursor, end
        return "extern block", cursor, end

    return None


def comments_in(text, start, end):
    """Concatenated comment text in text[start:end]."""
    segment = text[start:end]
    found = []
    index = 0
    while index < len(segment):
        if segment.startswith("//", index):
            line_end = segment.find("\n", index)
            line_end = len(segment) if line_end == -1 else line_end
            found.append(segment[index:line_end])
            index = line_end
        elif segment.startswith("/*", index):
            close = segment.find("*/", index + 2)
            close = len(segment) if close == -1 else close + 2
            found.append(segment[index:close])
            index = close
        else:
            index += 1
    return "\n".join(found)


def scan(text):
    """Return (site line, justified, key) for every governed unsafe site."""
    masked = strip_code(text)
    lines = text.splitlines()
    sites = []
    for match in UNSAFE.finditer(masked):
        classified = classify(masked, text, match.end())
        if classified is None:
            continue
        key, construct_start, construct_end = classified
        line_index = text.count("\n", 0, match.start())
        # The comment block immediately above the construct (attributes and
        # comment lines are skipped; a blank line ends the block).
        pre = line_index
        while pre > 0:
            previous = pre - 1
            if previous < len(lines) and COMMENT_LINE.match(lines[previous]):
                pre = previous
            else:
                break
        start_offset = 0
        for _ in range(pre):
            start_offset = text.find("\n", start_offset) + 1
        comment = comments_in(text, start_offset, construct_end + 1)
        sites.append((line_index + 1, bool(SAFE_WORD.search(comment)), key))
    return sites


def rust_files(root):
    for path in sorted(root.rglob("*.rs")):
        try:
            rel = path.relative_to(root)
        except ValueError:
            continue
        if any(part in SKIP_DIRS for part in rel.parts):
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
        print(f"check_unsafe_justification: not a directory: {root}", file=sys.stderr)
        return 2
    # The allowance hygiene check makes sense only for the whole repo; an
    # explicit ROOT is a targeted scan.
    strict = not argv

    total = 0
    justified = 0
    grandfathered = 0
    violations = []
    seen = {}

    for path, rel in rust_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        if "unsafe" not in text:
            continue
        for line, ok, key in scan(text):
            total += 1
            if ok:
                justified += 1
                continue
            allowed = GRANDFATHERED.get((rel, key), 0)
            used = seen.get((rel, key), 0)
            if used < allowed:
                seen[(rel, key)] = used + 1
                grandfathered += 1
            else:
                violations.append(
                    f"{rel}:{line}: `unsafe` site `{key}` has no SAFETY/safe comment"
                )

    # A grandfathered allowance that is no longer used must be removed: an
    # unused entry would let a future unjustified site reuse it.
    if strict:
        for (rel, key), allowed in sorted(GRANDFATHERED.items()):
            used = seen.get((rel, key), 0)
            if used < allowed:
                violations.append(
                    f"{rel}: grandfathered allowance for `{key}` is unused "
                    f"({used} of {allowed}); lower or remove it"
                )

    if violations:
        print("Unsafe-justification lock violations (HR-3.5/HR-7.10):")
        for violation in violations:
            print("  " + violation)
        print(
            f"Total: {len(violations)} problem(s) in {total} governed site(s); "
            "add a `// SAFETY: ...` comment or fix the grandfather list."
        )
        return 1

    print(
        f"OK: {total} `unsafe` site(s): {justified} justified, "
        f"{grandfathered} grandfathered, 0 new unjustified."
    )
    return 0


def _scan_source(source):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "sample.rs"
        path.write_text(source, encoding="utf-8")
        return scan(path.read_text(encoding="utf-8"))


SELF_TEST_CASES = {
    "unjustified_block": (
        "fn f(ptr: *const u8) {\n    let _ = unsafe { *ptr };\n}\n",
        True,
    ),
    "justified_above": (
        "fn f(ptr: *const u8) {\n    // SAFETY: the caller guarantees `ptr` is valid.\n"
        "    let _ = unsafe { *ptr };\n}\n",
        False,
    ),
    "justified_inside": (
        "fn f(ptr: *const u8) {\n    unsafe {\n        // SAFETY: valid for one read.\n"
        "        let _ = *ptr;\n    }\n}\n",
        False,
    ),
    "unsafe_fn_with_safety_doc": (
        "/// # Safety\n/// `ptr` must be valid.\nunsafe fn read(ptr: *const u8) -> u8 { *ptr }\n",
        False,
    ),
    "fn_pointer_type_is_not_governed": (
        "struct S {\n    cb: Option<unsafe extern \"C\" fn(*mut u8)>,\n}\n",
        None,
    ),
    "unsafe_in_comment_and_string_ignored": (
        "// the word unsafe in a comment does not count.\n"
        "fn f() { let _ = \"unsafe\"; }\n",
        None,
    ),
}


def self_test():
    """Prove the detector fires on unjustified sites and stays quiet otherwise."""
    ok = True
    for name, (source, expected) in SELF_TEST_CASES.items():
        sites = _scan_source(source)
        unjustified = [site for site in sites if not site[1]]
        if expected is None:
            good = not sites
        else:
            good = bool(unjustified) == expected
        if not good:
            ok = False
            print(
                f"FAIL self-test {name}: expected "
                f"{'no governed site' if expected is None else ('an unjustified site' if expected else 'no violation')}, "
                f"got {len(sites)} site(s), {len(unjustified)} unjustified"
            )
        else:
            print(
                f"ok   self-test {name}: {len(sites)} site(s), "
                f"{len(unjustified)} unjustified"
            )
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
