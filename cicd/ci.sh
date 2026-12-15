#!/usr/bin/env bash
# M6.3: local CI (the same as .github/workflows/ci.yml) in Docker.
#
#   bash cicd/ci.sh            # cargo check + nextest game-client (PR-fast lane)
#                              # + QA: qa_run (sp-full/…/soak-100/edge-cases) and golden
#                              # + SOAK: soak_headless 120 turns
#                              # + SDF: sdfgen check/reproduce/golden
#
# The live-smoke modes (`--smoke`, `--smoke3`, `--smoke-mixed`) and their
# scripts were removed with the suspended server (owner decision 2026-12-05).
#
# Requirements: Docker with Linux containers.
# Run it from any shell: bash/ Git Bash/ WSL/ Linux.
set -euo pipefail

# Git Bash (MSYS2/Cygwin) rewrites POSIX paths in arguments straight into
# Windows paths: `docker run -w /src/game-client` turned into
# `-w C:/Program Files/Git/src/game-client` and docker failed with "working directory is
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

usage() {
    cat <<'EOF'
Использование: bash cicd/ci.sh

  -h, --help      эта справка

Переменные: RUST_IMAGE (rust:1.94.0-bookworm).
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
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
# (`docs/development/sdl-ui-integration.md` §3, A2).
# The `insta` policy lock (Ar5, `docs/conventions.md` §3.4): snapshots only in the
# approved crate and under tests/snapshots/, the "why not golden" mark required, review
# artifacts (*.snap.new/*.snap.pending) rejected.
# The hard-requirement locks (`docs/development/hard-requirements.md`): HR-2.2/HR-7.4 —
# no new Rust file over 800 non-test lines (the §8 list is grandfathered, HARD-DEBT-1);
# HR-3.5/HR-7.10 — every `unsafe` block/fn carries a SAFETY comment (existing sites
# are grandfathered, HARD-DEBT-1).
# The QA save-fixture lock (`qa/saves/README.md`): the committed V70 bank is
# declared in the schema-v1 manifest and every bound test exists; the self-test
# guards the lock itself.
step "0/5 locks: max_net boundary + English code comments + read-only render layer + presentation boundary + UTF-8/BOM/mojibake + test placement + insta policy + file sizes + unsafe justification + saves manifest"
bash "$ROOT/cicd/scripts/check_maxnet_boundary.sh"
PYTHON=""
if command -v python3 >/dev/null 2>&1; then
    PYTHON=python3
elif command -v python >/dev/null 2>&1; then
    PYTHON=python
fi
if [ -n "$PYTHON" ]; then
    "$PYTHON" "$ROOT/cicd/scripts/check_comments_language.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_render_readonly.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_render_boundary.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_render_boundary.py" --self-test
    "$PYTHON" "$ROOT/cicd/scripts/check_utf8_bom.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_test_placement.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_insta_policy.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_file_sizes.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_unsafe_justification.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_saves_manifest.py"
    "$PYTHON" "$ROOT/cicd/scripts/check_saves_manifest.py" --self-test
else
    echo "WARN: python not found — the Python locks (comments, render, presentation boundary, UTF-8/BOM/mojibake, test placement, insta policy, file sizes, unsafe justification, saves manifest) skipped"
fi

step "1/5 game-client: cargo check + nextest (PR-fast lane; sound/headless feature lanes)"
# Tests run through `cargo nextest` (docs/development/test-organization.md,
# Ar3/Q4/D3): `cargo test` stays only for the doctest pass, which nextest does not
# run. Retries, the timing-sensitive P2P gate overrides and the PR-fast
# default-filter live in game-client/.config/nextest.toml; the `ci` profile also writes
# a JUnit XML report (target/nextest/ci/junit.xml), copied to build/ci-artifacts/
# per configuration.
#
# The default configuration runs the full PR-fast lane. `sound` and headless only
# change the audio backend and the entry point, so instead of rerunning the whole
# suite under each feature (three full runs for one signal) they compile every
# target with the feature and run the binaries whose cfg branches differ
# (qa/plans/test-optimization.md §4.5/§6.1). The heavy AI grids, the full
# `.qa`/HD scenario bank and the soak reproducers are the nightly lane's job
# (cicd/scripts/nightly.sh).
# default max_app = ["sdl-from-source", "sound"]: SDL 3.5.0 is built from source
# via CMake (the vendored `vendor/SDL` fork; the `sdl3-src` crate version 3.4.20 is for
# `sdl3-sys` compatibility) — no system SDL3/vcpkg needed. On Linux
# CMake builds SDL3 with those drivers whose dev headers it can see, so we install
# the full set from docs/development/release-checklist.md §2.3: X11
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
    -w /src/game-client \
    "$RUST_IMAGE" bash -c \
    "apt-get update -qq && apt-get install -y -qq $SDL_DEPS >/dev/null && \
     export LD_LIBRARY_PATH=/src/game-client/target/debug\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH} && \
     bash /src/cicd/scripts/install-nextest.sh && \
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
     cargo nextest run --profile ci --no-default-features -E 'binary(maxgame) | binary(main_thread_stack)' && \
     cp target/nextest/ci/junit.xml /src/build/ci-artifacts/junit-headless.xml && \
     cargo test --doc --no-default-features"

# Ar5/D8: the JUnit XML of stage 1 becomes the self-contained HTML report. The
# report directory is the artifact (index.html + the copied raw XML), so a local
# run and the CI `test-report` artifact have the same layout.
step "2/5 report: JUnit XML -> HTML test report (build/ci-artifacts/report)"
if [ -n "$PYTHON" ]; then
    bash "$ROOT/cicd/scripts/test-report.sh" \
        "$ROOT/build/ci-artifacts/report" \
        "$ROOT"/build/ci-artifacts/junit-*.xml
else
    echo "WARN: python not found — the HTML test report skipped"
fi

# The dedicated server workspace (max-brh-server) is suspended by the owner
# (2026-12-05) — removed from the pipeline; its proto schemas live in game-client/proto.

# QA layers 2–3 (qa/plans/qa-plan.md): a scripted UI driver without SDL + golden frames.
# The output directory is recreated so that stale frames do not mask a regression.
# The examples are built with --no-default-features: the QA driver is in-process, it does not
# need a window, while the default GUI would pull in the CMake SDL3 build and X11 headers.
# Scenarios and references live in ../qa/ (working directory — /src/game-client).
step "3/5 QA: qa_run (sp-full, hs-2, visual-screens, screens-inventory, victory, production, save-load, upgrade, research, edge-cases, cargo-full, move-input, research-help, unit-menu, allocate, preferences, xfer, ai-turn, sp-tb, combat-tb, missile-line, build-cancel, panels, network-menu, pipeline, load-scenarios) + golden"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -w /src/game-client \
    "$RUST_IMAGE" bash -c \
    'set -e
     apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null
     rm -rf ../qa/out
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp-full
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/hs-2.qa ../qa/out/hs-2
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/visual-screens.qa ../qa/out/visual-screens
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/screens-inventory.qa ../qa/out/screens-inventory
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/victory.qa ../qa/out/victory
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/production.qa ../qa/out/production
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/save-load.qa ../qa/out/save-load
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/upgrade.qa ../qa/out/upgrade
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/research.qa ../qa/out/research
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/edge-cases.qa ../qa/out/edge-cases
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/cargo-full.qa ../qa/out/cargo-full
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/move-input.qa ../qa/out/move-input
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/research-help.qa ../qa/out/research-help
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/unit-menu.qa ../qa/out/unit-menu
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/allocate.qa ../qa/out/allocate
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/preferences.qa ../qa/out/preferences
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/xfer.qa ../qa/out/xfer
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/ai-turn.qa ../qa/out/ai-turn
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-tb.qa ../qa/out/sp-tb
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/combat-tb.qa ../qa/out/combat-tb
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/missile-line.qa ../qa/out/missile-line
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/build-cancel.qa ../qa/out/build-cancel
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/panels.qa ../qa/out/panels
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/network-menu.qa ../qa/out/network-menu
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/pipeline.qa ../qa/out/pipeline
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/load-scenarios.qa ../qa/out/load-scenarios
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/network-menu ../qa/golden/network-menu
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/pipeline ../qa/golden/pipeline
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/load-scenarios ../qa/golden/load-scenarios
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/production ../qa/golden/production
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/upgrade ../qa/golden/upgrade
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/research ../qa/golden/research
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/cargo-full ../qa/golden/cargo
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/move-input ../qa/golden/move-input
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/unit-menu ../qa/golden/unit-menu
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/allocate ../qa/golden/allocate
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/preferences ../qa/golden/preferences
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/xfer ../qa/golden/xfer
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/ai-turn ../qa/golden/ai-turn
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/sp-tb ../qa/golden/sp-tb
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/combat-tb ../qa/golden/combat-tb
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/missile-line ../qa/golden/missile-line
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/build-cancel ../qa/golden/build-cancel
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/panels ../qa/golden/panels
     cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/research-help ../qa/golden/research-help'

# P4: soak — a separate stage (not fast QA): 100 turns of a UI match with AI turns
# + 120 turns of headless AI×AI with the tick profile (MAX_TICK_PROFILE=1) and RSS.
# The ../qa/out/ directory is already created by stage 3/5; soak logs are appended next to it.
step "4/5 SOAK: soak-100.qa (100 ходов, память+профиль) + soak_headless (120 ходов)"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -e "MAX_TICK_PROFILE=1" \
    -w /src/game-client \
    "$RUST_IMAGE" bash -c \
    'set -e
     apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null
     mkdir -p ../qa/out/soak-100 ../qa/out/soak-headless
     cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/soak-100.qa ../qa/out/soak-100
     cargo run -q -p max_app --no-default-features --example soak_headless -- --turns 120 --mode tb --out ../qa/out/soak-headless'

# SDF field bank: deterministic re-derive + freeze verification + golden
# coverage contract. The coverage PNGs are committed, so this stage needs no
# licensed MAX.RES (docs/graphics/sdf-pipeline-design.md §1.5/§4.2).
step "5/5 SDF field bank: sdfgen check + reproduce + golden"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -w /src/qa/tools/sdfgen \
    "$RUST_IMAGE" bash -c \
    'cargo run -q --release -- check && cargo run -q --release -- reproduce && cargo run -q --release -- golden'

step "CI OK за $(( $(date +%s) - started )) с"

# Garbage cleanup after the runs (stopped containers, dangling images,
# build cache). Disabled with: DOCKER_CLEAN=0 bash cicd/ci.sh
if [ "${DOCKER_CLEAN:-1}" = "1" ]; then
    step "DOCKER-CLEAN: cicd/scripts/docker-clean.sh"
    bash "$ROOT/cicd/scripts/docker-clean.sh"
fi
