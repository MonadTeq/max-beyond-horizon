# QA Backlog (by area)

The living defect journal of the manual run. Areas: the economy, the combat system,
the visuals. Status: 🔴 open / ✅ fixed / 🟡 awaiting the owner's check.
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
