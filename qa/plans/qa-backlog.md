# QA Backlog (by area)

The living defect journal of the manual run. Areas: the economy, the combat system,
the visuals, the network (host mode). Status: 🔴 open / ✅ fixed / 🟡 awaiting the owner's check.
**Priority: BLOCKER (the game does not run) / IMPORTANT (runs, but wrongly) / COSMETIC (a trifle).**

The defect record format: **the symptom (how it should be → what it is now)** + priority + area + commit.

---

## 1. The game economy

### Open
- 🔴 **Switched-off factories still spend material** (IMPORTANT) — the income/expense is computed wrongly:
  a switched-off factory spends RAW, and it should not.

### Fixed
- **The expense ignored the warehouse stock** — the port of `OptimizePowerProduction` (2 steps) → ✅ `bef1592`
- **Building through Path for engineers** — the port of `GameManager_PathBuild`+`BuildNext`+`Build` → ✅ `3ab9aec`
- **The mine Cargo 25, the complex Total 50** — `ComplexId` is unique only within a team, the UI summed up
  a foreign complex → ✅ `3ab9aec`
- **The resource timing (the end of a turn)** — the port of `RefreshOrders`+`start_team_turn` → ✅ `3ab9aec`
- **The surveyor resource auto-recon** — the surveyor did not survey resources
  (`TaskAutoSurvey` was created every tick, the algorithm never approached the deposit) → ✅ `a5979ab`
- **The mine capacity in the total raw stock** — the connected mines' capacity (25 raw) was not part
  of the complex's total stock → ✅ `509da10`
- **The complex-wide allocation** — the allocation ran per mine, not per complex → ✅ `509da10`
- **The fuel auto-allocation on a power shortage** — there was no raw/gold→fuel redistribution
  on a power shortage with switched-off generators → ✅ `509da10`
- **The new mine's allocation priority** — on connection a mine must be ON + raw→fuel→gold
  (`set_initial_mining` was not called on the spawn) → ✅ `534557d`

## 2. The game combat system

### Open
- 🔴 **A unit does not move along its route at the end of a turn** (IMPORTANT) — the path is now NOT reset
  (`e0cdfdec`), but the unit still does NOT walk it at the end of the turn (the owner's check 2026-12-02).
  Expected: at the end of the turn a unit with a route and remaining movement walks the path by the common rules.
  The owner's exact repro is needed: the unit type, where clicked, at what moment End Turn, whether Shift was held.
- 🔴 **Shift+click (laying a route without moving) does not work** (IMPORTANT) — reported by the owner
  as "not fixed" (2026-12-02); the exact symptom to be clarified (the route is not drawn / the unit
  moves anyway / the cursor does not change).
- 🔴 **QA-SOAK-CLOSE-HANG (AI end-turn)** (IMPORTANT) — the built-in AI turns hit the emergency
  12 000 ticks: `end_turn_retry_counter` grows ~8/1000 ticks and is reset by `tasks_pending`
  (`AiPlayer::check_end_turn`/`Ai_SetTasksPendingFlag`), turn 1 without combat; a defect separate from the turn-close
  drain; the soak stays in quarantine until it is closed (the criteria — in test-optimization.md).
- 🔴 **Soak early end (turn 8/15)** (IMPORTANT) — `soak-100.qa`/`soak_headless` end the match early
  (turn 8 / 15) — pre-existing, reproduced byte-identical on the baseline (`git stash` on HEAD,
  2026-12-12); the owner acknowledged it as a separate task. Cause to triage (likely the survival
  status `Lost` on a passive loadout / a victory-limit interaction).

### Fixed
- **Loading into an air transport** — the port of `Paths_FinishMove`+`LoadUnit` → ✅ `b174d12`
- **The AI opponent broken** — building registration + `TaskGetMaterials` + the build-site occupancy,
  `--no-fow` → ✅ `d62a8a7`
- **Radar/scan + stopping** — the sight on the sprite's arrival + the `EnemySpotted` notice → ✅ `d62a8a7`
- **Planes do not spend speed** — air units flew infinitely per turn
  (`AirPath::Execute` did not deduct speed) → ✅ `a5979ab`

## 3. The visuals

### Open
- 🔴 **No survey-recon circles** (IMPORTANT) — in the survey mode the original had circles on
  the cells (even without a resource you could see the surveyor had explored it); currently skipped.
- 🔴 **Shaders / AA / bloom — backlog, review separately** (IMPORTANT) — owner decision
  2026-12-10: the post-processing layer (SMAA/FXAA, bloom) is **disabled by default**:
  the shipped `settings.jsonc` has `display.aa: "off"` and `display.bloom: "off"`, the
  built-in defaults are `AaMode::Off` / `DEFAULT_BLOOM_ENABLED = false`, and the default
  render scale is 1:1 (which forces both off anyway). The implementation is not removed:
  it stays reachable explicitly (`--aa fxaa|smaa`, `--bloom on`, the `Setup` rows). The
  separate task must review the AA/bloom visual acceptance, their measured GPU cost and
  whether either effect returns to the default presentation at all.

### Fixed
- **The "living" fog of war** — the memory is gone, only the current scan → ✅ `b174d12`
- **The plane flight animation** — the port of `ShakeAir` (sprite+shadow) → ✅ `b174d12`
- **USAGE as the actual RAW** — the RAW-rate line with a switched-on factory → ✅ `b174d12`
- **The mine: TOTAL with the worker icons** — the Raw family + the outline ones for the empty → ✅ `d62a8a7`
- **The "hollow" fonts** — the outline over the fill → the fill last (`Text_Blit`) → ✅ `bef1592`
- **The unit stat icons** — `StatIcons` + the port of `DrawInfoDisplayRowIcons` → ✅ `bef1592`
- **The shutdown-reason message** — `Shortage::Fuel` + "other buildings need workers" → ✅ `bef1592`
- **The notification style** — the INFO/NOTICE/WARNING tables → ✅ `bef1592`
- **The building "grow" animation** — 168 ms (4×42 ms) instead of 1 s → ✅ `3ab9aec`
- **The blinking green label on a building** — the port of `DrawMap_RenderNamesDisplay` → ✅ `3ab9aec`
- **The turn-start announcements** — the port of `ReportNewUnitsMessage` → ✅ `3ab9aec`
- **Planes "crawl" on the ground** — the shadow did not move (hovering), the sign was inverted → ✅ `a5979ab`
- **The grid (GRID) is cut off** — the border cells were covered by the UI, the grid did not cover
  the whole area (an unaligned camera, the clip) → ✅ `509da10` + `534557d`
- **The build queue: the cost in gold** — the Cost was shown in gold (I_GOLD),
  it must be in raw (I_RAW/I_RAWE) → ✅ `2947d0e`

## 4. The functional gaps (not ported)

- 🔴 **The campaign + single missions (scenarios)** — in the original the single mode had
  a campaign and separate missions; in the port there is none at all. The plan: `campaign-missions.md` (4 stages).
- 🔴 **Save and load (UI)** — the V70 backend exists (`load_save_bytes`/`start_local_game_from_save`),
  but the in-game save/load UI and the writing of a full V70 save are not ported.

## 5. The test debt

- 🟠 **QA-FLAKE-REPLAY — the `max_ai_llm` scripted-replay test is timing-dependent**
  (IMPORTANT, CI) —
  `max_ai_llm::replay_without_llm::the_scripted_llm_is_reproducible_run_to_run`
  failed once in the 2026-12-06 CI JUnit with `left: 76, right: 77` ticks and
  passed on the next attempt. The test drives a real `TcpHttpTransport`, a
  local mock server and a driver thread, so the number of ticks depends on
  when the replies arrive.
  - **Now:** a targeted `retries = 3` override in
    `game-client/.config/nextest.toml`
    (`test(the_scripted_llm_is_reproducible_run_to_run)`), recorded in
    `qa/plans/test-optimization.md` §5.4.
  - **The closing criteria:** a deterministic driver loop (a virtual clock or
    a reply barrier) and the override removed; the test still passes at
    `--retries 0` under load.

- 🔴 **QA-SOAK-CLOSE-HANG — the builtin-AI turn does not close in the soak scenario** (BLOCKER,
  soak/CI) — `max_app::soak::short_headless_soak_completes_and_is_deterministic`:
  6 turns, 2 AIs, `world=0`, `seed=0`, `TurnBased`; more than 49 minutes of wall time
  with the 300 000-frame fuse (≈50 min at the observed rate). The same
  debug binary `soak_headless --turns 120` finishes in 21.8 s
  (`release-checklist.md` §2.9) — the issue is not the volume, but a looped builtin-AI turn
  (`qa/plans/test-optimization.md` §4.4).
  - **Now:** both `max_app/tests/soak.rs` tests — `#[ignore]` with the
    `BLOCKER QA-SOAK-CLOSE-HANG` reason; the nightly channel does not run them; the release soak gate —
    the `ci.sh` 4/4 stage (100 + 120 turns).
  - **The closing criteria:** 6 turns < 5 s, frames per turn < 5 000, both runs give
    one digest; add `max_wall` to `SoakOptions` and the check into the test; lift
    `#[ignore]` and return the tests to the nightly channel.
  - **Reproduction:** lift `#[ignore]` and run
    `cargo test -p max_app --test soak short_headless_soak_completes_and_is_deterministic`
    (the `origins/max-original/` data is needed).

- 🟡 **QA-SOAK-TIMER-FUSE — the soak scenario ran with `No Limit` and had no
  scenario-level frame cap** (IMPORTANT, soak/CI) — `qa/scripts/soak-100.qa`
  selected `Turn Timers: No Limit` (`click 240 110`), so the match itself had no
  finite turn deadline; a stuck turn was bounded only by the per-command
  40 000-frame `wait`/`end_turn` limit, which a long scenario could pay on every
  turn.
  - **Now:** the scenario selects the minimal finite limit — `60 seconds`
    (`click 240 127`). The original `GameConfigMenu` rows are
    `No Limit/60/120/180/240/300/360`, so there is no 20 s row; 60 s is the
    smallest finite value. The applied setting is recorded in the V70 save:
    `turn_timer_time=60` (header offset 171) and `IniOptions.turn_timer=60`
    (offset 180). `shot soak-setup` shows the selected row.
  - **Headless caveat:** one QA frame is `local_update(0.0)`, so the wall-clock
    turn timer does not tick and is **not** a hang guard in `qa_run`. The runner
    now has a whole-scenario frame budget: `--max-frames` (default 250 000,
    `0` disables), which aborts with `frame budget exceeded: N > M frames
    (--max-frames)` and exit code 1. The per-`end_turn` `--frame-limit`
    (40 000) stays.
  - **Verification:** `soak-100.qa` **PASS** — 100 turns, 17 968 frames (same
    count as before the change), 8 PNG; `soak-start.png` shows the header timer
    `01:00`, so the 60 s limit is live in the match; the fuse checked with
    `tick 5000 --max-frames 100` → **FAIL** at 101 frames in under a second;
    regression test `qa_driver::frame_budget_aborts_a_runaway_scenario`.
  - **Status:** 🟡 the owner's re-check is pending.

## 6. The network (host mode)

### Fixed

- 🟡 **QA-CRC45-HOST-1 — the `CRC 45` desync on the first turn of a `--host`/`--connect`
  match** (BLOCKER, host mode/determinism) — **fixed, awaiting the owner's check.**
  The peers built **different starting worlds**, so the packet-45 barrier reported a
  desync before any player order; the 23/24/49 audit fired and the match ended after
  turn 1 even with `--turns 10`. Follow-up of the SRE observation in
  `docs/qa/telemetry-live-check-2026-12-06.md` §5.4.
  - **Cause (confirmed):** `build_world_into` typed every team except the local one as
    `TeamKind::Computer` (`game-client/crates/max_app/src/boot.rs:130` before the fix:
    `start.team == config.player_team`) and ignored `NewGameConfig::human_teams`, so
    each peer ran `Ai_SetupStrategy` and the AI-rolled loadout for the **other** human
    teams. The starting units — and therefore the packet-45 checksum — were a function
    of the local slot. The host lobby additionally advertised
    `ini_victory_limit = 0`; with `VICTORY_TYPE_DURATION` the check
    `limit <= turn_counter` (`menu.cpp:582`) ended the match on turn 1, which the smoke
    gate read as `turns=1/10` even after the worlds converged.
  - **Oracle:** `Remote_SetupPlayers` (`remote.cpp:544-591`) writes the lobby team
    types into `menu_team_player_setting` (own `TEAM_TYPE_PLAYER`, peers
    `TEAM_TYPE_REMOTE`, unoccupied `TEAM_TYPE_NONE`); `GameManager_InitGame`
    (`game_manager.cpp:3067-3071`) reads them from that **common** setting, and only
    `TEAM_TYPE_COMPUTER` slots run `Ai_SetupStrategy` (`:3088-3104`) or an AI loadout.
    A network match has no computer slot, so all peers generate one world.
  - **Fix:** `is_human_team` now takes the type from `human_teams` (an empty set keeps
    the legacy `player_team` fallback), and `build_world_into` types the human slots —
    and computes the AI complement — from that common set. `HostSessionSettings`
    carries `victory_type`/`victory_limit` (default `Duration`/50,
    `settings.cpp:122`) and packet 30 advertises them.
  - **Verification (2026-12-06):** new gate `tests/net`
    `host_world_does_not_depend_on_the_local_slot` (`PR-N-006`): the same lobby
    settings with `player_team` RED and BLUE give one `state_checksum`.
    `host-smoke.ps1 -Clients 2 -Turns 10`: **PASS**, `desyncs=0`,
    `barrier_timeouts=0`, common `crc45=0x02DA`, `snapshot=747276B`;
    `host-smoke.ps1 -Clients 3 -Turns 10`: **PASS**, `desyncs=0`,
    common `crc45=0x6A9A`, `snapshot=748263B`. `cargo check --workspace` and the
    `ci` nextest lane are green; the phase4/5/p7 CRC pins and the golden frames are
    unchanged (single-player is not affected).
  - **Commit:** `3e0d8412` — the fix, the PR-N-006 gate and the registry rows.
  - **Status:** 🟡 the Developer does not close the ticket; the owner's re-check is
    pending.

  <details>
  <summary>Before the fix — evidence (historical)</summary>

  - **Expected:** at the end of turn 1 every peer's `crc16` is equal (`crc_matches`),
    no desync audit, no `desync-turn1.txt`, and the match reaches the `--turns` limit
    (`PLAN-host-mode.md` §5 H3 gate (a), `cicd/scripts/host-smoke.ps1`).
  - **Before the fix (reproduced):** each peer computed its own checksum — 2 players
    on the default scenario: host `0xE135` vs guest `0x7035`; the host's audit
    reported **10 mismatched units of 16**; both processes logged the match ending
    after one turn.
  - **Reproducibility:** **16/16** two-peer runs (6 with `--debug-trace`, 10 without,
    including 2 on a build without the `telemetry` feature) and **1/1** three-peer run
    (all three peers differ). Deterministic: the values repeat run to run.
  - **Repro** (repository root, the SRE flags from the telemetry live check §6, run 4):
    ```powershell
    cargo build -p max_app --no-default-features --features sdl-from-source,telemetry --bin maxgame   # cwd game-client
    # host (one shell), guest (another); MAXBRH_LOG_FILE keeps the logs apart:
    $env:MAXBRH_LOG_FILE="qa\out\crc45\host.log"
    .\game-client\target\debug\maxgame.exe --host --listen 127.0.0.1 --host-port 31554 `
        --min-players 2 --turns 1 --debug-trace
    $env:MAXBRH_LOG_FILE="qa\out\crc45\guest.log"
    .\game-client\target\debug\maxgame.exe --connect 127.0.0.1:31554 --turns 1 --debug-trace
    ```
    A self-contained runner for the whole matrix (logs, audit report harvesting) is
    `qa/out/crc45-host-1/`-producing (see the artifacts below); the default
    `logs/maxgame.log` is **shared** by both processes, which is why the original SRE
    log interleaves the two peers — without `MAXBRH_LOG_FILE` the evidence cannot be
    attributed to a process.
  - **Evidence** (the line numbers are stable across the batch: `without-trace`
    is identical in runs 1–3; `with-trace` is identical in runs 1–5 except `run3`,
    where one extra lobby line puts the guest's CRC 45 at `guest.log:21`):
    | Run | Peer | Log line | Message |
    |---|---|---|---|
    | `qa/out/crc45-host-1/with-trace/run1` | host | `host.log:20` | `local_team=0 … team_types=[Player, Remote, None, None]` |
    | | host | `host.log:24` | `CRC 45: свой 0xE135, у пиров [1:0x7035] — десинк` |
    | | guest | `guest.log:15` | `local_team=1 … team_types=[Remote, Player, None, None]` |
    | | guest | `guest.log:20` | `CRC 45: свой 0x7035, у пиров [0:0xE135] — десинк` |
    | | guest | `guest.log:21-30` | audit: `8203/8201/8202 отсутствует в локальном мире`; `8209–8215` differ in `unit_type`, `unit_id`, `grid_x/y`, `hits`, `speed`, `shots`, `ammo` |
    | | host | `host.log:28` | `партия завершена (check_end_game_conditions)` |
    | `qa/out/crc45-host-1/without-trace/run1` | host | `host.log:23` | the same `0xE135` vs `0x7035`, lines 4 lower (no OTLP init line) |
    | `qa/out/crc45-host-1/v1-two-guests` | host | `host.log` | `свой 0x280E, у пиров [1:0x644C, 2:0x34D5]` — **three** different worlds |
  - **Localization (logs + oracle `remote.cpp`/`crc_barrier_for`):** the packet-45
    checksum is `max_core::crc::state_checksum` (`game_manager.cpp:2327/2356`, the
    units of every `team_type != NONE` team); `max_net::session::projection::crc_barrier_for`
    (`projection.rs:14-24`) only wraps it, and `NetworkDispatcher::crc_matches`
    (`dispatcher.rs:256-259`) compares the local value with the stored peer values, so
    the wire path and the comparison are symmetric — the divergence is already in the
    **starting units**. The checksum is a function of the peer's own slot, not of the
    data flow: moving the host to slot 1 and the guest to slot 0 **swaps the values
    exactly** (`v6-swapped-teams`: host `0x7035`, guest `0xE135`; audit `units=12
    mismatches=6`).
    | Scenario | Peers | Slot 0 | Slot 1 | Slot 2 |
    |---|---|---|---|---|
    | SNOW_1, seed 0 | 2 | `0xE135` | `0x7035` | — |
    | SNOW_1, seed 4242 | 2 | `0x2136` | `0x7035` | — |
    | GREEN_1, seed 4242 | 2 | `0x2B5F` | `0xCB34` | — |
    | GREEN_1, seed 0 | 2 | `0x4052` | `0xCB34` | — |
    | SNOW_1, seed 0 | 3 | `0x280E` | `0x644C` | `0x34D5` |
    The slot-1 value is the same for both SNOW_1 seeds, while slot 0 changes with the
    seed. The AI loadout roll draws from the match RNG (`Randomizer::new(config.seed)`,
    `boot.rs:200`), so the exact per-slot split — which team is rolled and which keeps
    the fixed loadout — was an open detail; after the fix the local slot is no longer
    an input, so the split is the same on every peer.
  - **Cause (confirmed by the fix):** the world builder types
    every team except the local one as `TeamKind::Computer` —
    `game-client/crates/max_app/src/boot.rs:126-136`
    (`team_kinds[index] = if start.team == config.player_team { Player } else { Computer }`)
    — and then runs `Ai_SetupStrategy` for every `Computer` slot (`boot.rs:245-257`) and
    an AI-rolled loadout for it (`max_core/src/deploy.rs:724-758`, the non-interactive
    branch `boot.rs:330-338`). `NewGameConfig::human_teams`, filled by
    `App::initialize_game` (`game-client/crates/max_app/src/net/game.rs:69-76`), is not
    consulted there; the `is_human_team` helper (`boot.rs:13-15`) is used only in the
    `interactive` branch (`boot.rs:218`, `boot.rs:275`). Each peer therefore runs the AI
    setup for exactly the teams that are *not its own*, and the local slot is the only
    input that differs between the peers: the packet-30 settings are otherwise identical
    (`lobby-identity` lines of both logs). The **host-side** world is the one that
    changed against the documented baseline (see the impact below), so the bisect
    should start at the world-build call path, not at the barrier/driver.
  - **Impact before the fix:** `PLAN-host-mode.md` §5 H3 gate (a) "CRC 45 converges" and
    the H5 `host-smoke` gate (`desyncs=0`, no `desync-turn*.txt`) were red; a 2- or
    3-player host-mode match could not play past turn 1. **The last documented PASS** —
    10 turns, `desyncs=0`, one common `crc45=0xCB34`
    (`docs/analysis/render-modern-systems.md:157`,
    `docs/analysis/visual-1to1-status.md:6549`, 2026-11-29) — no longer held: on the
    same invocation (`--world 12 --seed 4242` + `-Clients 2`) the guest gave
    `0xCB34` while the host gave `0x2B5F`.
  - **Telemetry is not a factor:** 6/6 runs with `--debug-trace` and 10/10 without
    (2 of them on `--no-default-features`, no `telemetry` feature, no SDL) give the
    same values, so neither the flag, the OTLP pipeline, the resource sampler nor the
    instrumented build influences the defect. The SRE conclusion "the telemetry path is
    CRC-neutral" holds; this is a host-mode determinism defect.
  - **Artifacts:** `qa/out/crc45-host-1/` — `pilot-with-trace/run1`,
    `with-trace/run1..5`, `without-trace/run1..3` (`host.log`, `guest.log`, `*.out`,
    `desync-turn1.txt`), plus the scenario variants `v1-two-guests` … `v8-restored-telemetry`;
    the runners are the untracked scripts `.tmp/crc45/repro.ps1` and
    `.tmp/crc45/variant.ps1`.
  - **Closing criteria (met on 2026-12-06):** two and three headless peers agree at
    CRC 45 for 10 turns with `desyncs=0` and no audit report;
    `host-smoke.ps1 -Clients 2 -Turns 10` and `-Clients 3 -Turns 10` are green
    (`0x02DA` / `0x6A9A`); the regression test `PR-N-006`
    (`tests/net/main.rs::host_world_does_not_depend_on_the_local_slot`) builds the
    world for two different `player_team` values from the same lobby settings and
    requires one `state_checksum` (the per-peer `player_team` field itself is a
    legitimate snapshot difference, not a CRC-45 difference). Oracles untouched.
  </details>

---

## The procedure

1. The owner plays → reports a defect (the symptom, what they expected vs what they saw).
2. The Coordinator classifies it into an area + **the priority (blocker/important/cosmetic)** →
   delegates to the Developer.
3. The Developer fixes it (the oracle cross-check, a regression test) → the Coordinator commits.
4. The owner re-checks → the status 🟡→✅.

## The priority triage

- **BLOCKER** — the game does not run (a panic/hang/desync/the impossibility of a turn) → fix immediately.
- **IMPORTANT** — the game runs, but wrongly (mechanics/economy/combat differ from the oracle) → fix in the block.
- **COSMETIC** — a trifle (a pixel/text/icon, no effect on the turn) → backlog.

## The run closing criterion

The run is closed when: (a) the SP games (1–3 AIs), hot-seat, a human+AI mix are played;
(b) **there are no open BLOCKERs**; (c) the IMPORTANT ones — recorded and either fixed or
accepted by the owner into the backlog; (d) the COSMETIC ones — in the backlog.

## The block order

- The campaign/missions — **a separate block after the run is closed** (stages 1–3).
  Stage 0 (the mission registry, the data) — can run in parallel if it does not block the run.
- The revisit condition: the run closed fast → the campaign starts right away;
  the run dragged on → the campaign deliberately waits.
