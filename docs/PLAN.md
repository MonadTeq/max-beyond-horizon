# Unified project plan — M.A.X. : Beyond Rust Horizon

The single source of truth for the **goals**, **status** and **roadmap**.
Details — via the links to the specialized documents; this file is the overall
picture and the responsibility split by agent (see [`AGENTS.md`](AGENTS.md)).

> New tasks are recorded only in this document; detailed working plans — via
> the links in §6.

## 1. Project state

**Pre-alpha (version `0.1.28a`).** The modes and mechanics are implemented in
code and covered by tests (1217+ tests, the golden gate, bit-for-bit CRC
barriers with the oracles), but by manual testing the game is still rough and
far from alpha. Goals are closed only after the owner's explicit confirmation
(rule 4, `AGENTS.md`).

**Owner decision 2026-12-07:** 1:1 is no longer a strict rule; known original
bugs may be fixed with documented justification + owner approval.

## 2. Goals

1. **A playable Rust client** with the full deterministic 1:1 simulation
   (single-player, hot-seat, network).
2. **Network play**: the dedicated server (Horizon + the headless arbiter) —
   works; the original's host mode (P2P) — not implemented (**a separate
   task** after the GameUniverse facade: host migration by `sequence number`,
   quorum, split-brain).
3. **Absolute preservation of the original's visuals and mechanics** + fixing
   the original's known bugs (deliberate divergences — separately).

## 3. Roadmap (by priority)

### 1. The M.A.X. : Beyond Rust Horizon client

#### 1.1 Bringing game mechanics in line with the original and fixing bugs (engine)

- **Goal.** The `max_core` mechanics are 1:1 with the Interplay Oracle; the
  known Interplay bugs are fixed separately (goal 3.1); the Klei Oracle's
  "own inventions" are not ported.
- **Status.** In progress: the main mechanics are ported (production, economy,
  complexes/connectors, combat, research, mobilization, V70 saves), but manual
  testing surfaces defects.
- **Tasks.**
  - DSL distillation: orders/states/resources — done (added to `domain-map.md`);
    "Teams and clans" and "Miscellaneous" (`PlayMode`/`VictoryType`/
    `GameStateType`/`Surface`/`unit_flags`) — in progress.
  - RE verification of disputed spots (Interplay priority) — as found.
  - Fixing the defects from the manual run (see 1.2/1.3).
  - Goal 3.1: a separate list of known Interplay bugs and tasks for them.
- **Responsible.** Analyst (DSL/domain), Reverse Engineer (RE), Developer
  (code), QA (defects).

#### 1.2 Single-player human vs AI (1–3 AI)

- **Goal.** A full match against 1–3 AI from the menu to the victory/defeat
  screen without defects.
- **Status.** Implemented (the M-SP mode); debugging.
- **Tasks.**
  - Manual runs of matches (different planets, AI difficulties, victory
    conditions) — defect collection.
  - Fixing the found defects.
- **Criterion.** A match against the AI plays through completely without
  panics/hangs; the owner confirms.

##### 1.2.1 Debugging the game AI

- **Status.** The full AI port from C++ is done (phase A: weight tables →
  strategy → production → combat → research → reconnaissance/navy); debugging
  by manual runs.
- **Tasks.**
  - Check the AI tasks/strategies: construction, production, combat,
    reconnaissance, the sea navy, upgrades — ported; then — verification by
    manual matches.
  - AI determinism — "the same strategy, a different seed path" (owner
    decision); a bit-for-bit RNG path is not required.
  - Deliberate port deviations (TransporterMap, the full `EvaluateAssault`,
    `CopyTargets`/`SupportAttack`) — in `analysis/ai-port-status.md`; close
    them out if needed.
- **Responsible.** Developer, Reverse Engineer (disputed spots), QA.

#### 1.3 Hot Seat (human vs human)

- **Goal.** 2–4 humans taking turns on one PC without defects.
- **Status.** Implemented (the M-HS mode); debugging.
- **Tasks.**
  - Debugging the team switching, the transition window, the per-team turn
    timer.
  - Manual runs, defect collection.
- **Criterion.** A full hot-seat match plays through without defects; the
  owner confirms.

##### 1.3.1 Hot Seat + AI players

- **Goal.** A mix of humans and AI in one match (2–4 teams).
- **Status.** In progress.
- **Tasks.**
  - Human ↔ AI alternation, input blocking during an AI turn, team names.
  - Manual runs of mixed line-ups, defect collection.

#### 1.4 The rendering and UI subsystem (SDL)

- **Goal.** 1:1 visuals and a stable render on modern systems.
- **Status.** The main visuals are 1:1 (A1–A9, B1–B5, D1/D3, E1); the rest —
  below.
- **Responsible.** Developer (render/UI), Analyst (cross-check with the
  original), QA (golden/manual run).

##### 1.4.1 Bringing UI/UIX in line with the original (SDL)

- **Status.** In progress (the rest).
- **Tasks.**
  - ~~C1/C2 — the mine/factory animations per the DOS footage.~~ **closed per
    the oracle (2026-11-24)**: there are no frames (§44).
  - ~~C3/C4 — MVE audio/subtitles, the `0x06`/`0x10` formats.~~ **done
    (2026-11-24)**: the audio track + `INTROSUB`, 0x06/0x10 (§45).
  - ~~D2 — music.~~ **done (2026-11-24)**: the event-driven music layer,
    `disable_music`/`music_level` take effect (§45).
  - B6 — the debug Preferences section (**done**, §43).
- **Criterion.** The golden set covers every screen; drift 0 (threshold 1 %).

##### 1.4.2 Debugging rendering on modern systems

- **Status.** In progress (the gates passed 2026-11-24, the live check —
  partially; details and the configuration matrix —
  `analysis/render-modern-systems.md`).
- **Tasks.**
  - ~~Window scaling, DPI/Retina, fullscreen.~~ **done**: `ScreenGeometry`
    (points/pixels/frame), `SDL_WINDOW_HIGH_PIXEL_DENSITY`, correct mouse
    recalculation at non-100 % DPI, `Alt+Enter`/`--fullscreen` (borderless
    desktop-fullscreen, returning to the previous window size), geometry-only
    recalculation. Launching without flags — pixel-perfect 1:1 (`S=1`,
    `640×480`, owner decision 2026-12-10: HD is opt-in); HD — explicit
    (`--hd`/`--hd-scale`, a standard target), the byte-for-byte 1:1 stays the
    golden reference.
  - ~~Alt-tab, multi-monitor~~ **done for focus/DPI changes**:
    `PresentationState` — drawing only, state/pause are not reset;
    `DisplayChanged`/`PixelSizeChanged` recalculate the geometry. Left: a
    manual check for artifacts on different GPUs/drivers (this machine's iGPU
    does not drive the output; 150 % DPI and 4K — "not checked, a risk").
  - ~~60 Hz stability~~ **done**: `FixedStepClock` (60 steps/s at any frame
    rate), `FramePacer`, `--fps` (the 16.67 ms budget), the snapshot_bytes gate
    at 60/144 Hz and 100/150 % DPI.

### 2. The M.A.X. : Beyond Rust Horizon server (Dedicated Server)

- **Status.** **Suspended** (owner decision 2026-12-05: focus on the client).
  The code is removed from the working tree (the history — in git), the gRPC
  schemas — `game-client/proto/`, the docs — `architecture/server/` (historical).
  Return — via git history.

## 4. Agent responsibilities (summary)

| Agent | Roadmap responsibility zone |
|---|---|
| **Coordinator** | maintain the plan, distribute by competence, escalate to the owner |
| **Architect** | layers/boundaries (the refactoring is finished); structure consultations |
| **Analyst** | DSL/domain (1.1), UI cross-check with the original (1.4.1) |
| **Reverse Engineer** | RE verification of disputed spots against the Interplay Oracle (1.1, 1.2.1) |
| **Developer** | engine (1.1), AI (1.2.1), modes (1.2/1.3), render/UI (1.4) |
| **QA** | the pre-alpha → alpha manual run, golden, defects, release gates |

## 5. Escalation order

1. An agent cannot solve a task within its competence → **the coordinator**.
2. The coordinator determines which role/competence is needed to resolve the
   question and **delegates to the agent of that role**.
3. If the role cannot be determined, or the delegate failed and no more
   competent agents remain → **a question to the owner (the human)**; the
   decision is awaited, not guessed.

## 6. Document map

| Area | Document |
|---|---|
| Agents and rules | [`AGENTS.md`](AGENTS.md), [`development/hard-requirements.md`](development/hard-requirements.md), [`development/rust-programming-rules.md`](development/rust-programming-rules.md), [`development/architect-rules.md`](development/architect-rules.md), [`development/analyst-rules.md`](development/analyst-rules.md), [`development/agent-programmer.md`](development/agent-programmer.md) |
| Terms/style/oracles | [`glossary.md`](glossary.md) (§7 — the oracles), [`style-guide.md`](style-guide.md) |
| Domain/classification | [`domain-map.md`](domain-map.md), [`object-classifier.md`](object-classifier.md), [`unit-properties.md`](unit-properties.md), [`unit-name-review.md`](unit-name-review.md) |
| Client (goals/modes) | [`architecture/client/README.md`](architecture/client/README.md), [`architecture/client/plan-modes.md`](architecture/client/plan-modes.md) |
| Network/protocol | [`architecture/client/protocol.md`](architecture/client/protocol.md), [`architecture/client/barrier-flow.md`](architecture/client/barrier-flow.md), [`architecture/server/`](architecture/server/) |
| 1:1 visuals | [`analysis/visual-1to1-status.md`](analysis/visual-1to1-status.md), [`analysis/visual-1to1-plan.md`](analysis/visual-1to1-plan.md) |
| RE of the original | [`analysis/reverse-engineering.md`](analysis/reverse-engineering.md), `origins/max-original-dasm/` |
| Build/CI/release | [`development/build.md`](development/build.md), [`development/release-checklist.md`](development/release-checklist.md), `cicd/` |

## 7. Already done (milestones)

- The `max_core` simulation (the P0–P7 porting stages) — deterministic 1:1, V70
  byte-for-byte, CRC16.
- The M-SP / M-HS / M-NET (via Horizon) modes are implemented.
- The dedicated server (Horizon + headless) — 0 desyncs.
- 1:1 gameplay (production/economy/complexes/combat/research/saves).
- 1:1 visuals (A1–A9, B1–B5, D1/D3, E1).
- The F0–F5.3 refactoring (enum classification, `max_types`, layers,
  `UnitPresentation`).
- CI/QA/release (native MSVC + Linux, golden, soak).
- Building names cross-checked with Interplay (incl. `SHIELDGN` = Monopole
  Mine — a leftover).
- The oracles are named ("Klei Oracle" / "Interplay Oracle"), the trust
  priority is fixed (Interplay → Klei → human).
- Comments in code/scripts — in English (+ the `check_comments_language.py`
  CI lock).
- Third-party vendoring: SDL3 from the `vendor/SDL` submodule
  (`MonadTeq/mtq-sdl`, 3.5.0) via `sdl3-src-fork`; the `sdl-from-source` build
  is verified.
- The GitHub Workflow builds only the client (`game-client`), with the SDL
  submodule checkout.
- The clans/teams/modes/research DSL is added to `domain-map.md`
  (Interplay+Klei); the names are canonized (Sacred Eight, Ayers Hand, Axis
  Inc.).
- The full AI port from C++ (weight tables → strategy → production → combat →
  research → reconnaissance/navy) — `analysis/ai-port-status.md`.
- The turn machine moved into `max_core` (`TurnEvent` + `begin_round`/
  `next_team`/`end_round` + barriers) — the layer violation removed.
- Full automatic engine coverage (phases 1–5, ~460 new tests, 790+ total in
  `max_core`): core/units/combat/economy/save/determinism/AI — every module
  proven U+I+D. `qa/plans/engine-coverage-plan.md`.
- The `GameUniverse` core facade — **stages A/B/C done** (2026-11-23/24): the
  facade over `GameState` → full encapsulation (`GameState` = `pub(crate)`) →
  network integration (`App<D: Dispatcher>`, `NetworkDispatcher` in the
  network path). The specs: `development/game-universe-stage-{a,b,c}.md`.
  **Horizon-smoke (Docker) — the owner's release gate** (qa-plan.md layer 4),
  the launch condition — before every release, no less often than before a
  merge into main.

## 8. Backlog (non-blockers, with a review condition)

- **B2 items 3–7 (technical debt):** Alloc per-click, parent_unit,
  Auto_survey, Build_time, enemy_halt — pre-existing gaps without a carrier in
  08/11/54; they create no desync risk. **The review condition:** when the
  mechanics are touched (alloc/research, unit parenting, survey, build timing,
  enemy halt). Do not fix as a batch; resolve one by one tied to a mechanic.
  Owner decision "defer" (2026-11-24).
- **Flaky P2P gates:** gate_g_split_brain…, gate_v_killed_host… — timing-
  sensitive under the full suite load (they pass in isolation).
  Stabilization — a separate item.
- **P2P/host UI** (Host/Join Network Game) — **done (2026-12-08)**: the host
  screen creates a live `HostLobby` + packet-28 beacon, the join list is the live
  discovery round and both READY → `Start` enters the ordinary lockstep loop;
  `docs/analysis/network-screens-oracle.md` §5.1.
- **1.4.1 leftovers:** B6 debug-Preferences — done (§43); C1/C2 — closed per
  the oracle, C3/C4/D2 — done (§44/§45 `analysis/visual-1to1-status.md`);
  polishing — per the plan.

- **Release candidate 1.1.0-rc1** (2026-11-24): the SDL/UI facade finished
  (A→B→C1/C2→D→C3), packet 09 compatible, the enet fix, **Horizon-smoke green**
  (2 clients × 10 turns, 0 desyncs, CRC 45 converges), golden 132/132, ~1848
  tests. Backlog — §8.
- **Synthetic animations (the C1/C2 extension):** an optional extension after
  bringing things in line with the original — synthetic_animations: bool
  (default false); it is not a replacement of the oracle-true behavior. Owner
  decision (A) 2026-11-24.

- **Release candidate 1.1.0-rc2** (2026-11-24): 1.4.1 closed (B6
  debug-Preferences, C1/C2 oracle-true, C3/C4 MVE + D2 music, the fallback
  visible, not in CRC). Horizon-smoke green, packet 09 compatible, the enet
  fix, golden 132/132, ~1654 tests.
- **Test audit (integration tests in src/):** the rule is fixed (AGENTS.md
  item 7 + test-organization.md). The clusters to move to tests/ (on touch of
  the modules), one "on touch" ticket each:
  - `TEST-AUDIT-1` — max_core/src/universe/scenario_tests/ (the facade,
    documented private-state access; 2781 lines, 41 tests).
  - `TEST-AUDIT-2` — max_app/src/net.rs + net/{p2p,dispatcher,audit}.rs
    (network, GameUniverse+Dispatcher; 3130 lines, 63 tests).
  - `TEST-AUDIT-3` — max_net/src/{host,session,wire}.rs (transport; 2963
    lines, 81 tests).
  - `TEST-AUDIT-4` — max_app/src/lib.rs (app-level; 256 lines, 7 tests).
  - `TEST-AUDIT-5` — UI menus (allocmenu/buildmenu/panels/… —
    GameUniverse::default() for rendering, borderline; 7385 lines, 216
    tests).
  - `TEST-AUDIT-6` — classification of the unlisted network-marker modules
    (host_tests/menu_tests/ui_tests) and the max_app/src/qa modules, plus the
    `*_tests.rs` skip in the placement lock; Ar2 rules before any move.
  The measured totals are in `test-organization.md` §"Integration tests in
  `src/`".

- **The remaster (a future track):** the target resource format — **KTX2 +
  Basis Universal** (the Khronos standard; UASTC for heroes/UI, ETC1S for
  backgrounds). The pipeline: the artists' sources (lossless) -> basisu ->
  .ktx2 (build-time) -> the run-time transcoder (the basisu crate, pure Rust)
  -> the GPU format (BC7/ASTC/ETC2). The MAX.RES/PATCHES.RES oracle is
  UNTOUCHED — the remaster substitutes texture paths in its own manifest.
  Details and the storage/loading phases — development/asset-storage.md.
  **The start condition:** after the current one stabilizes (a clean manual
  campaign run). Status: confirmed as a goal, deferred (2026-11-25).

- **The turn model (auto-movement):** in the original, orders are executed at
  the END of the turn (GameStateType::TurnActive gates ProcessOrders), the
  unit itself follows the path at the end of the turn if not moved. In the
  port, orders are executed immediately at planning — a turn-model
  divergence. Requires a separate task (the core; the CRC will legally
  change).
- **The golden sp-tb-turn1 drift 1.03 %** — pre-existing, possibly a
  consequence of the turn model; re-check after the turn-model fix.

- **`CLIPPY-DEBT-1` — pay down the clippy allowlist (opened 2026-12-06,
  when clippy became a blocking CI gate).** The gate
  `cargo clippy --workspace --all-targets -- -D warnings -A <allowlist>`
  is green at 138 allowlisted sites in 7 lints (`ci.yml` step comment has
  the full reasons). Debt entries to remove incrementally, **on touch of
  the module** (never as a batch — the same review condition as B2):
  1. `field_reassign_with_default` (57) — test/fixture setup assigns a
     `Default` value field by field; rewrite to struct-update syntax.
  2. `needless_range_loop` (24) — index loops mirror the C++ access order;
     switch to iterators only where the oracle order stays obvious.
  3. `drop_non_drop` (27) — explicit `drop(..)` only ends a borrow; replace
     with a scope or a restructured borrow where it is mechanical.
  The design entries (`too_many_arguments`, `type_complexity`,
  `neg_cmp_op_on_partial_ord`, `large_enum_variant`) stay unless the
  corresponding design changes; each removal must keep the gate green and
  the CRC/golden at zero diff.
- **`HARD-DEBT-1` — the grandfathered files over the 800-line limit
  (opened 2026-12-06, when the hard requirements were canonized; CLOSED
  2026-12-06).**
  `development/hard-requirements.md` HR-2.2: the non-test code of a source
  file must not exceed 800 lines. The files above the limit were
  **grandfathered**. **The review condition:** when a grandfathered file was
  touched (its non-test code changed), it had to be split below the limit in
  the same change, behaviour-neutral (CRC/golden zero diff); batch splitting
  was forbidden (the same policy as the B2 and CLIPPY debt items) except by
  an explicit owner decision.
  - **Batch 1 — `max_core` (done, 2026-12-06, owner decision).** All 29
    grandfathered files of `crates/max_core` are split below the limit,
    behaviour-neutral (CRC/golden zero diff): `game`, `unit_order`,
    `universe`, `save`, `setup`, `access`, `production`, `victory`,
    `combat`, `ai/strategy`, `ai/task_manager`, `ai/threat`, `ai/tasks/*` —
    see `crates/max_core/FILES.md` for the module map.
  - **Batch 2 — `max_app` (done, 2026-12-06, owner decision).** All 32
    grandfathered files of `crates/max_app` are split below the limit,
    behaviour-neutral (CRC/golden zero diff): the UI screens and the
    session input, the launcher and the app loop, the network/local
    session, the QA runner and script parser, and the window menus —
    see `crates/max_app/FILES.md` for the module map.
  - **Batch 3 — the remaining crates (done, 2026-12-06, owner decision).**
    All 32 remaining grandfathered files are split below the limit,
    behaviour-neutral (CRC/golden zero diff): `max_render` (7: the SDL
    window, the GPU presenter, HD sprites and chrome, the UI theme, the
    palette and the `gpu_aa` example), `max_assets` (4: MVE, FLIC, the data
    inventory and sprites), `max_net` (3: host, session and the command
    codec), `max_drivers` (3: the behavior-tree engine, its profiles and
    heuristics), `max_ai_llm` (4: prompt, driver, client and reply),
    `max_types` (1: enums) and `qa/tools` (10: art-bank, the resource
    exporter and viewer) — see each crate's `FILES.md` for the module map.
  - **Debt closed:** no repository file exceeds 800 non-test lines;
    `hard-requirements.md` §8 is empty, `cicd/scripts/check_file_sizes.py`
    carries an empty grandfather list and CI enforces the lock on every
    push. Test-only files (`tests/`, `*_tests.rs`, `scenario_tests/`) are
    exempt from the limit; the `src/` integration-test clusters stay on
    their own track (§8 "Test audit").
