#!/usr/bin/env bash
# M6.3: local CI (the same as .github/workflows/ci.yml) in Docker.
#
#   bash ci.sh                 # cargo check + nextest max-brh (PR-fast lane)
#                              # + QA: qa_run (sp-full/…/soak-100/edge-cases) and golden
#                              # + SOAK: soak_headless 120 turns
#   bash ci.sh --smoke         # plus a real live-smoke (2 clients × N turns)
#   bash ci.sh --smoke3        # plus live-smoke-3 (3 clients × N turns)
#   bash ci.sh --smoke-mixed   # plus live-smoke-mixed (Rust×2 + C++ desync oracle)
#   bash ci.sh --smoke --turns 10
#
# Requirements: Docker with Linux containers; for --smoke — built client
# binaries (see max-brh-cicd/README.md). The dedicated server is suspended
# (owner decision 2026-12-05).
# Run it from any shell: bash/ Git Bash/ WSL/ Linux.
set -euo pipefail

# Git Bash (MSYS2/Cygwin) rewrites POSIX paths in arguments straight into
# Windows paths: `docker run -w /src/max-brh` turned into
# `-w C:/Program Files/Git/src/max-brh` and docker failed with "working directory is
# invalid". Paths inside the container must stay POSIX — we disable the conversion
# (on Linux/macOS these variables are ignored).
if [ -n "${MSYSTEM:-}" ] || command -v cygpath >/dev/null 2>&1; then
    export MSYS_NO_PATHCONV=1
    export MSYS2_ARG_CONV_EXCL='*'
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# Docker Desktop for Windows expects a path like D:/..., not /d/...
if command -v cygpath >/dev/null 2>&1; then
    ROOT="$(cygpath -m "$ROOT")"
fi

RUST_IMAGE="${RUST_IMAGE:-rust:1.94.0-bookworm}"
SMOKE=0
SMOKE3=0
SMOKE_MIXED=0
TURNS="${SMOKE_TURNS:-5}"

usage() {
    cat <<'EOF'
Использование: bash ci.sh [--smoke] [--smoke3] [--smoke-mixed] [--turns N]

  --smoke         после тестов запустить max-brh-cicd/scripts/live-smoke.sh (2 клиента)
  --smoke3        после тестов запустить max-brh-cicd/scripts/live-smoke-3.sh (3 клиента)
  --smoke-mixed   после тестов запустить max-brh-cicd/scripts/live-smoke-mixed.sh
                  (Rust×2 + C++ desync-оракул; при отсутствии C++ headless
                  client mode — PARTIAL PASS)
  --turns N       число ходов для smoke-скриптов (по умолчанию 5)
  -h, --help      эта справка

Переменные: RUST_IMAGE (rust:1.94.0-bookworm), SMOKE_TURNS.
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --smoke)
            SMOKE=1
            shift
            ;;
        --smoke3)
            SMOKE3=1
            shift
            ;;
        --smoke-mixed)
            SMOKE_MIXED=1
            shift
            ;;
        --turns)
            [ "$#" -ge 2 ] || {
                echo "ci.sh: --turns требует число" >&2
                exit 2
            }
            TURNS="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "ci.sh: неизвестный аргумент: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

command -v docker >/dev/null 2>&1 || {
    echo "ci.sh: docker не найден в PATH" >&2
    exit 1
}

mkdir -p "$ROOT/build/cargo-home"

step() {
    printf '\n===== %s =====\n' "$*"
}

started=$(date +%s)

# Phase 5.3/A: the max_net → max_core boundary lock. The dependency is allowed only as
# a read-only projection of the simulation into the wire (five functions + two data imports);
# any new max_core calls, apply_* or GameState mutations fail here.
# SDL/UI Stage A (A2): the render layer is read-only — the drawing modules must not hold
# `&mut App`/`&mut GameUniverse` and a drawing function must not move the simulation
# (`max-brh-docs/development/sdl-ui-integration.md` §3, A2).
step "0/4 locks: max_net boundary + English code comments + read-only render layer + UTF-8/BOM + test placement"
bash "$ROOT/max-brh-cicd/scripts/check_maxnet_boundary.sh"
PYTHON=""
if command -v python3 >/dev/null 2>&1; then
    PYTHON=python3
elif command -v python >/dev/null 2>&1; then
    PYTHON=python
fi
if [ -n "$PYTHON" ]; then
    "$PYTHON" "$ROOT/max-brh-cicd/scripts/check_comments_language.py"
    "$PYTHON" "$ROOT/max-brh-cicd/scripts/check_render_readonly.py"
    "$PYTHON" "$ROOT/max-brh-cicd/scripts/check_utf8_bom.py"
    "$PYTHON" "$ROOT/max-brh-cicd/scripts/check_test_placement.py"
else
    echo "WARN: python not found — the Python locks (comments, render, UTF-8/BOM, test placement) skipped"
fi

step "1/4 max-brh: cargo check + nextest (PR-fast lane; sound/headless feature lanes)"
# Tests run through `cargo nextest` (max-brh-docs/development/test-organization.md,
# Ar3/Q4/D3): `cargo test` stays only for the doctest pass, which nextest does not
# run. Retries, the timing-sensitive P2P gate overrides and the PR-fast
# default-filter live in max-brh/.config/nextest.toml; the `ci` profile also writes
# a JUnit XML report (target/nextest/ci/junit.xml), copied to build/ci-artifacts/
# per configuration.
#
# The default configuration runs the full PR-fast lane. `sound` and headless only
# change the audio backend and the entry point, so instead of rerunning the whole
# suite under each feature (three full runs for one signal) they compile every
# target with the feature and run the binaries whose cfg branches differ
# (max-brh-qa/plans/test-optimization.md §4.5/§6.1). The heavy AI grids, the full
# `.qa`/HD scenario bank and the soak reproducers are the nightly lane's job
# (max-brh-cicd/scripts/nightly.sh).
# default max_app = ["sdl-from-source"]: SDL3 3.4.20 is built from source
# via CMake (vendored sdl3-src) — no system SDL3/vcpkg needed. On Linux
# CMake builds SDL3 with those drivers whose dev headers it can see, so we install
# the full set from max-brh-docs/development/release-checklist.md §2.3: X11
# (x11/xext/xrender/xcursor/xi/xrandr/xinerama/xss/xtst/xfixes), Wayland
# (wayland/xkbcommon/libdecor), EGL/GLES/GL, KMSDRM (drm/gbm), ALSA (SDL sound and
# the sound feature), dbus-1 and libudev. Without them SDL3 builds with dummy drivers —
# no window opens on Linux.
# after the build libSDL3.so.0 sits in target/debug (sdl3-sys copies it from the
# CMake directory) and is linked dynamically — test binaries need
# LD_LIBRARY_PATH pointing at target/debug (run.sh does that in the artifacts).
SDL_DEPS='gcc g++ cmake pkg-config libasound2-dev libx11-dev libxext-dev libxrender-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxss-dev libxtst-dev libxfixes-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev wayland-protocols libdecor-0-dev libegl-dev libgles-dev libgl-dev libgbm-dev libdrm-dev libdbus-1-dev libudev-dev'
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -w /src/max-brh \
    "$RUST_IMAGE" bash -c \
    "apt-get update -qq && apt-get install -y -qq $SDL_DEPS >/dev/null && \
     export LD_LIBRARY_PATH=/src/max-brh/target/debug\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH} && \
     bash /src/max-brh-cicd/scripts/install-nextest.sh && \
     cargo fmt --check && \
     mkdir -p /src/build/ci-artifacts && \
     cargo check && cargo nextest run --profile ci && \
     cp target/nextest/ci/junit.xml /src/build/ci-artifacts/junit-default.xml && \
     cargo test --doc && \
     cargo check --features sound --all-targets && \
     cargo nextest run --profile ci --features sound -E '(binary(max_app) & test(audio)) | binary(shot_sound_timing) | binary(unit_move_sounds) | binary(unit_sound_loop) | binary(unit_sounds)' && \
     cp target/nextest/ci/junit.xml /src/build/ci-artifacts/junit-sound.xml && \
     cargo test --doc --features sound && \
     cargo check --no-default-features --all-targets && \
     cargo nextest run --profile ci --no-default-features -E 'binary(max-brh) | binary(main_thread_stack)' && \
     cp target/nextest/ci/junit.xml /src/build/ci-artifacts/junit-headless.xml && \
     cargo test --doc --no-default-features"

# The dedicated server workspace (max-brh-server) is suspended by the owner
# (2026-12-05) — removed from the pipeline; its proto schemas live in max-brh/proto.

# QA layers 2–3 (max-brh-qa/plans/qa-plan.md): a scripted UI driver without SDL + golden frames.
# The output directory is recreated so that stale frames do not mask a regression.
# The examples are built with --no-default-features: the QA driver is in-process, it does not
# need a window, while the default GUI would pull in the CMake SDL3 build and X11 headers.
# Scenarios and references live in ../max-brh-qa/ (working directory — /src/max-brh).
step "3/4 QA: qa_run (sp-full, hs-2, visual-screens, victory, production, save-load, upgrade, research, edge-cases, cargo-full, move-input, research-help, unit-menu, allocate, preferences, xfer, ai-turn, sp-tb, combat-tb, missile-line, build-cancel, panels) + golden"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -w /src/max-brh \
    "$RUST_IMAGE" bash -c \
    'set -e
     apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null
     rm -rf ../max-brh-qa/out
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/sp-full.qa ../max-brh-qa/out/sp-full
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/hs-2.qa ../max-brh-qa/out/hs-2
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/visual-screens.qa ../max-brh-qa/out/visual-screens
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/victory.qa ../max-brh-qa/out/victory
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/production.qa ../max-brh-qa/out/production
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/save-load.qa ../max-brh-qa/out/save-load
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/upgrade.qa ../max-brh-qa/out/upgrade
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/research.qa ../max-brh-qa/out/research
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/edge-cases.qa ../max-brh-qa/out/edge-cases
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/cargo-full.qa ../max-brh-qa/out/cargo-full
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/move-input.qa ../max-brh-qa/out/move-input
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/research-help.qa ../max-brh-qa/out/research-help
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/unit-menu.qa ../max-brh-qa/out/unit-menu
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/allocate.qa ../max-brh-qa/out/allocate
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/preferences.qa ../max-brh-qa/out/preferences
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/xfer.qa ../max-brh-qa/out/xfer
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/ai-turn.qa ../max-brh-qa/out/ai-turn
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/sp-tb.qa ../max-brh-qa/out/sp-tb
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/combat-tb.qa ../max-brh-qa/out/combat-tb
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/missile-line.qa ../max-brh-qa/out/missile-line
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/build-cancel.qa ../max-brh-qa/out/build-cancel
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/panels.qa ../max-brh-qa/out/panels
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual-screens ../max-brh-qa/golden
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/production ../max-brh-qa/golden/production
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/upgrade ../max-brh-qa/golden/upgrade
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/research ../max-brh-qa/golden/research
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/cargo-full ../max-brh-qa/golden/cargo
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/move-input ../max-brh-qa/golden/move-input
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/unit-menu ../max-brh-qa/golden/unit-menu
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/allocate ../max-brh-qa/golden/allocate
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/preferences ../max-brh-qa/golden/preferences
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/xfer ../max-brh-qa/golden/xfer
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/ai-turn ../max-brh-qa/golden/ai-turn
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/sp-tb ../max-brh-qa/golden/sp-tb
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/combat-tb ../max-brh-qa/golden/combat-tb
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/missile-line ../max-brh-qa/golden/missile-line
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/build-cancel ../max-brh-qa/golden/build-cancel
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/panels ../max-brh-qa/golden/panels
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/research-help ../max-brh-qa/golden/research-help'

# P4: soak — a separate stage (not fast QA): 100 turns of a UI match with AI turns
# + 120 turns of headless AI×AI with the tick profile (MAX_TICK_PROFILE=1) and RSS.
# The ../max-brh-qa/out/ directory is already created by stage 3/4; soak logs are appended next to it.
step "4/4 SOAK: soak-100.qa (100 ходов, память+профиль) + soak_headless (120 ходов)"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -e "MAX_TICK_PROFILE=1" \
    -w /src/max-brh \
    "$RUST_IMAGE" bash -c \
    'set -e
     apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null
     mkdir -p ../max-brh-qa/out/soak-100 ../max-brh-qa/out/soak-headless
     cargo run -q -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/soak-100.qa ../max-brh-qa/out/soak-100
     cargo run -q -p max_app --no-default-features --example soak_headless -- --turns 120 --mode tb --out ../max-brh-qa/out/soak-headless'

if [ "$SMOKE" = "1" ]; then
    step "SMOKE: max-brh-cicd/scripts/live-smoke.sh ($TURNS ходов)"
    bash "$ROOT/max-brh-cicd/scripts/live-smoke.sh" "$TURNS"
fi

if [ "$SMOKE3" = "1" ]; then
    step "SMOKE3: max-brh-cicd/scripts/live-smoke-3.sh ($TURNS ходов, 3 клиента)"
    bash "$ROOT/max-brh-cicd/scripts/live-smoke-3.sh" "$TURNS"
fi

if [ "$SMOKE_MIXED" = "1" ]; then
    step "SMOKE-MIXED: max-brh-cicd/scripts/live-smoke-mixed.sh ($TURNS ходов)"
    bash "$ROOT/max-brh-cicd/scripts/live-smoke-mixed.sh" "$TURNS"
fi

step "CI OK за $(( $(date +%s) - started )) с"

# Garbage cleanup after the runs (stopped containers, dangling images,
# build cache). Disabled with: DOCKER_CLEAN=0 bash ci.sh
if [ "${DOCKER_CLEAN:-1}" = "1" ]; then
    step "DOCKER-CLEAN: max-brh-cicd/scripts/docker-clean.sh"
    bash "$ROOT/max-brh-cicd/scripts/docker-clean.sh"
fi
