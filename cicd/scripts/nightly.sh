#!/usr/bin/env bash
# Nightly depth lane: everything the PR-fast CI lane deliberately leaves out
# (qa/plans/test-optimization.md §5.2, §6.2).
#
#   bash cicd/scripts/nightly.sh
#
# Runs, in order:
#   1. game-client: every test, including the `#[ignore = "nightly lane only..."]`
#      heavy AI grids (`--profile nightly --run-ignored all`). The soak
#      reproducers stay excluded until BLOCKER QA-SOAK-CLOSE-HANG is fixed;
#   2. game-client doctests (nextest does not run them);
#   3. max-brh-server (workspace);
#   4. the QA art-bank, remaster-encode and sdfgen test workspaces.
#
# Requirements: Rust 1.94+, cargo-nextest, and the licensed `origins/max-original/`
# data plus the `origins/max-cpp-port` submodule for the data gates. Without them those
# tests skip with a visible reason (the run stays green, the depth is lower).
# The GitHub workflow .github/workflows/nightly.yml restores the data from the
# Actions cache and fails the preflight when the cache is empty.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"

step() { printf '\n===== %s =====\n' "$*"; }

if [ ! -f "$ROOT/origins/max-original/MAX.RES" ]; then
    echo "WARN: origins/max-original/MAX.RES is missing - the data gates will skip; seed the licensed data."
fi

step "1/4 game-client: nextest --profile nightly --run-ignored all (heavy AI grids)"
(cd "$ROOT/game-client" && cargo nextest run --profile nightly --run-ignored all -E 'not binary(soak)')

step "2/4 game-client: doctests (nextest does not run them)"
(cd "$ROOT/game-client" && cargo test --doc)

# The dedicated server workspace (max-brh-server) is suspended by the owner
# (2026-12-05); its stage is removed from the nightly lane.

step "3/4 QA tools: art-bank + remaster-encode + sdfgen (release)"
(cd "$ROOT/qa/tools/art-bank" && cargo test --release)
(cd "$ROOT/qa/tools/remaster-encode" && cargo test --release)
(cd "$ROOT/qa/tools/sdfgen" && cargo test --release)

# The soak defect is tracked as QA-SOAK-CLOSE-HANG (qa/plans/qa-backlog.md).
# Until it is fixed the release soak gate is `bash cicd/ci.sh` stage 4/5
# (soak-100.qa + soak_headless --turns 120), not this lane.
step "NIGHTLY OK"
