#!/usr/bin/env bash
# Regenerate the qa/saves/ fixture bank and check its digests.
#
# For every entry of qa/saves/manifest.json:
#   1. run its recipe (qa/saves/recipes/<stem>.qa) with qa_run;
#   2. the recipe ends with `save_v70 --recipe <file>`, which writes the file
#      into qa/saves/ and pins the recomputed snapshot_digest in the manifest;
#   3. compare the recomputed digest with the committed baseline (a copy of the
#      manifest taken before the run) — a moved digest is a red check (HR-3.2).
#
# Usage:
#   bash cicd/scripts/regenerate.sh [--data-dir DIR] [--assets-dir DIR] [--recipe FILE ...]
#
#   --data-dir DIR    game data with MAX.RES/COLOR.PAL/.WRL
#                     (default: <repo>/origins/max-original)
#   --assets-dir DIR  directory with PATCHES.RES (default: <repo>/assets, with
#                     the repository fallbacks)
#   --recipe FILE     regenerate one fixture only (repeatable; default: all)
#
# Requirements: Rust 1.94.0 (rust-toolchain.toml), the licensed data and a
# PATCHES.RES. A clean checkout with the data is the supported environment;
# without the data the recipes fail and the check exits 1.
#
# Exit code: 0 — every recipe converged and every digest matches;
#            1 — drifted digests, a missing recipe/file or a failed recipe.
set -uo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
SAVES="qa/saves"
MANIFEST="$SAVES/manifest.json"

DATA_DIR="${QA_DATA_DIR:-$ROOT/origins/max-original}"
ASSETS_DIR="${QA_ASSETS_DIR:-$ROOT/assets}"
DATA_DIR_SET=0
ASSETS_DIR_SET=0

# The driver already defaults to <repo>/origins/max-original and to the
# repository PATCHES.RES fallbacks; the flags are passed only when the caller
# overrides a location, so relative invocations keep working under every shell
# (a native `cargo` is expected there).
DATA_ARGS=()
ASSETS_ARGS=()

ONLY=()
while [ "$#" -gt 0 ]; do
    case "$1" in
        --data-dir)
            [ "$#" -ge 2 ] || { echo "regenerate.sh: --data-dir needs a directory" >&2; exit 2; }
            DATA_DIR="$2"
            DATA_DIR_SET=1
            shift 2
            ;;
        --assets-dir)
            [ "$#" -ge 2 ] || { echo "regenerate.sh: --assets-dir needs a directory" >&2; exit 2; }
            ASSETS_DIR="$2"
            ASSETS_DIR_SET=1
            shift 2
            ;;
        --recipe)
            [ "$#" -ge 2 ] || { echo "regenerate.sh: --recipe needs a fixture file name" >&2; exit 2; }
            ONLY+=("$2")
            shift 2
            ;;
        -h|--help)
            sed -n '2,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "regenerate.sh: unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

[ "$DATA_DIR_SET" -eq 1 ] && DATA_ARGS=(--data-dir "$DATA_DIR")
[ "$ASSETS_DIR_SET" -eq 1 ] && ASSETS_ARGS=(--assets-dir "$ASSETS_DIR")

# `cargo` is native on Linux/CI and in Git Bash; under WSL only `cargo.exe` is
# on PATH (Windows interop), so fall back to it.
CARGO="${CARGO:-cargo}"
if ! command -v "$CARGO" >/dev/null 2>&1 && command -v cargo.exe >/dev/null 2>&1; then
    CARGO=cargo.exe
fi
if ! command -v "$CARGO" >/dev/null 2>&1; then
    echo "regenerate.sh: cargo not found (Rust 1.94.0 per rust-toolchain.toml)" >&2
    exit 1
fi

PYTHON=""
if command -v python3 >/dev/null 2>&1; then
    PYTHON=python3
elif command -v python >/dev/null 2>&1; then
    PYTHON=python
fi
if [ -z "$PYTHON" ]; then
    echo "regenerate.sh: python3/python not found (needed for the manifest comparison)" >&2
    exit 1
fi
if [ ! -f "$ROOT/$MANIFEST" ]; then
    echo "regenerate.sh: $MANIFEST not found" >&2
    exit 1
fi
if [ ! -f "$DATA_DIR/MAX.RES" ]; then
    echo "regenerate.sh: $DATA_DIR/MAX.RES not found — the licensed data is required" >&2
    exit 1
fi

# The structural lock first: a broken manifest or a missing bound test is not a
# data problem and must fail before any recipe runs.
"$PYTHON" "$ROOT/cicd/scripts/check_saves_manifest.py" || exit 1

BASELINE="$(mktemp -d)/manifest.baseline.json"
cp "$ROOT/$MANIFEST" "$BASELINE"
echo "regenerate: baseline $BASELINE"

files=()
if [ "${#ONLY[@]}" -gt 0 ]; then
    files=("${ONLY[@]}")
else
    # Windows Python translates `\n` to CRLF even on a pipe; strip the CR so a
    # Git Bash run does not look for `sp-turn1.dta\r`.
    while IFS= read -r file; do
        [ -n "$file" ] && files+=("$file")
    done < <("$PYTHON" -c 'import json,sys
for entry in json.load(open(sys.argv[1], encoding="utf-8"))["saves"]:
    print(entry["file"])' "$ROOT/$MANIFEST" | tr -d '\r')
fi

if [ "${#files[@]}" -eq 0 ]; then
    echo "regenerate.sh: the manifest lists no fixtures" >&2
    exit 1
fi

failed=0
for file in "${files[@]}"; do
    stem="${file%.*}"
    recipe="$ROOT/$SAVES/recipes/$stem.qa"
    if [ ! -f "$recipe" ]; then
        echo "regenerate: $file: recipe $SAVES/recipes/$stem.qa is missing" >&2
        failed=1
        continue
    fi
    echo "regenerate: $file <- $SAVES/recipes/$stem.qa"
    if ! (cd "$ROOT/game-client" && \
        "$CARGO" run -q -p max_app --no-default-features --example qa_run -- \
            "../$SAVES/recipes/$stem.qa" "../qa/out/saves-$stem" \
            ${DATA_ARGS[@]+"${DATA_ARGS[@]}"} ${ASSETS_ARGS[@]+"${ASSETS_ARGS[@]}"}); then
        echo "regenerate: $file: the recipe failed" >&2
        failed=1
        continue
    fi
    if [ ! -f "$ROOT/$SAVES/$file" ]; then
        echo "regenerate: $file: the recipe did not write $SAVES/$file" >&2
        failed=1
    fi
done

echo "regenerate: comparing the recomputed digests with the committed manifest"
if ! "$PYTHON" "$ROOT/cicd/scripts/check_saves_manifest.py" --compare-baseline "$BASELINE"; then
    echo "regenerate: a digest moved — review the state change against the oracle and" >&2
    echo "regenerate: re-pin deliberately (commit the fixture and the manifest together)" >&2
    failed=1
fi

if [ "$failed" -ne 0 ]; then
    echo "regenerate: FAIL"
    exit 1
fi

echo "regenerate: OK (${#files[@]} fixture(s) converged)"
