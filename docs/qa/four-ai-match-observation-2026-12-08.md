# Four-AI match observation — 24 turns on The Cooler (2026-12-08)

- **Role:** QA (DeepSeek v4 Flash).
- **HEAD:** `9852bcca751381d83a4ddb8a9b953120363a6fe6` — `fix(ai): resume in-progress construction after a save load` (2026-12-08).
- **Scope:** a match between AI teams on The Cooler for state polishing:
  stuck units (`Build/UnitReady`, `Move/Init`), orphaned tapes/cones, turn-close
  hangs, overlaps, anomalies; per-turn V70 saves and three frames per turn;
  telemetry via Prometheus/Tempo.
- **Verdict:** the recipe **PASS** (24 turns, 11,944 frames, 24 saves, 72 PNG).
  Two state defects are reported: a permanently paused AI factory production
  (QA-4AI-01) and a surveyor that walks into the map corner (QA-4AI-02); the
  previously reported stuck-builder class did **not** reproduce.
  A four-computer match is **not reachable** through the QA UI driver: the local
  setup validation requires at least one human slot (§1.2).

## 1. The recipe

### 1.1 Setup

| Item | Value |
|---|---|
| Screen path | Main Menu → New Game → Options → Planet → Players → Mobilize → Landing |
| Play mode | **Turn Based** (`play_mode=TurnBased` in every save header) |
| Turn timers | No Limit (`timer=0`); AI turn window `endturn=45` |
| Planet | **The Cooler** — world 3, `SNOW_4` (planet slot 3) |
| Mission / category | mission 0, category 0 (Custom) |
| Difficulty | `opponent=2` (Average, the setup default) |
| Fog of war | **off for the frames** (`nofow on`, the debug `GameManager_AllVisible`; presentation only) |
| Length | 24 turns (turn counter 1 → 24) |

The four slots, exactly as in the V70 headers (`team_types=[1, 2, 2, 2, 0]`):

| Slot | Team | Type | Behaviour |
|---|---|---|---|
| 0 | RED | human (Player) | **passive**: only clicks End Turn, sends no orders |
| 1 | GREEN | builtin computer | builtin AI, strategy `combined_arms` |
| 2 | BLUE | builtin computer | builtin AI, strategy `missiles` |
| 3 | GRAY | builtin computer | builtin AI, strategy `tank_horde` |

The three AI strategies are not hard-coded in the recipe: they are the
`ai_strategy_switches_total` transitions the builtin AI picked in this match
(§3).

### 1.2 Why three computers plus one human, not four computers

The local setup validation rejects a match with zero human slots:
`LocalSetup::validate` returns "There must be at least one human player."
(`game-client/crates/max_app/src/local/setup.rs:281`). The QA UI driver cannot
start four computer slots, and the probe reproduces the refusal: the `setup
done` step fails with exit code 1 and the status "There must be at least one
human player." (the runner's step text itself is printed in Russian; the
untranslated probe log is `build/four-ai/probe-4ai-out/log.txt`).

The alternative routes are closed as well: external drivers (`plugin.bt-tree`)
are accepted on a **Computer** slot only (same validation), and a V70 load
re-assigns a human slot when the file has no player team
(`game-client/crates/max_app/src/local.rs:371-374`). The reachable maximum is
therefore **three active builtin AIs plus one human slot that only closes its
turn**. RED sends no orders, so the observation point is the AI-vs-AI state; a
four-AI launch would need a QA-only setup entry (the `soak_headless --ai N`
option has the same 1..3 limit and the same passive human RED).

### 1.3 The run

Build (repository root; the telemetry build links the exporter stack):

```sh
cd game-client
cargo build -p max_app --no-default-features --features telemetry --example qa_run
```

Run (repository root; the default data directory resolves to
`origins/max-original`, the default assets directory to `<repo>/assets` — absent
in this checkout, so the run uses `MAX.RES` only; the patch container is not
needed for the state observation):

```sh
game-client/target/debug/examples/qa_run qa/scripts/four-ai.qa \
    qa/out/four-ai --debug-trace --metrics-endpoint 7070
```

| Result | Value |
|---|---|
| Scenario | [`qa/scripts/four-ai.qa`](../../qa/scripts/four-ai.qa) — 357 steps |
| Exit code | 0 (PASS) |
| Frames simulated | 11,944 |
| PNG frames | 72 (3 per turn) |
| V70 saves | 24 (`t01.dta` … `t24.dta`, 7,062,599 B total, 294,275 B average) |
| Wall time | 54.3 s (14:58:55 → 14:59:49 local, UTC+3) |
| Process memory | start 98,972 KiB, end 118,368 KiB, peak 182,084 KiB (`log.txt`) |

Per turn (after the first turn opens):

```text
end_turn                     # the AI turns of the round close by the game loop
assert turn=N / assert team=RED
tick 5
save_v70 tNN.dta             # a real V70 save at the start of the human turn
select type Surveyor         # camera to RED's own base (presentation only)
key ESC                      # clears the selection, no game order
shot tNN-red                 # RED's base, untouched by the passive human
click enemy Constructor      # camera to the AI constructor
hover center
shot tNN-ctor
click enemy Mining Station   # camera to the AI base
hover center
shot tNN-base
```

`select type Surveyor` + `ESC` is presentation only: `ESC` with a selected unit
calls `clear_interaction` (it never falls through to the exit dialog), and the
subsequent `click enemy` stays an observation instead of becoming an attack
order. The neutrality is measured, not assumed: **run 1 (without the camera
steps) and run 3 (with them) produced 24 of 24 byte-identical V70 saves**
(SHA-256 list in `build/four-ai/sha-run1.txt` and `sha-run3.txt`), so the
frames differ while the simulation does not. Run 2 repeated the state of run 1
as well.

### 1.4 Artifacts (not tracked by git)

| Path | Content |
|---|---|
| `qa/out/four-ai/log.txt` | every step, the turn-close frame counts, the process memory |
| `qa/out/four-ai/t01..t24.dta` | the 24 V70 saves |
| `qa/out/four-ai/tNN-{red,ctor,base}.png` | the 72 match frames |
| `qa/out/four-ai-focus/` | the focused frames: the stuck GRAY factory and the working GREEN control |
| `build/four-ai/audit.txt` | the full save audit (`build/four-ai/audit_saves.py`) |
| `build/four-ai/metrics.txt` | the Prometheus query results (`build/four-ai/metrics.py`) |
| `build/four-ai/probe-4ai-out/log.txt` | the four-computer rejection probe |

## 2. Telemetry

The observability stack was already up (`game-observability/telemetry/`):

```text
max-game-otlp        running  0.0.0.0:7070->4318/tcp
max-game-prometheus  running  0.0.0.0:9090->9090/tcp
max-game-tempo       running  0.0.0.0:3200->3200/tcp, 4317-4318
max-game-grafana     running  0.0.0.0:3000->3000/tcp
```

The `qa_run` run used `--debug-trace --metrics-endpoint 7070`; the collector
received `/v1/metrics` and `/v1/traces` and forwarded them to Prometheus and
Tempo. Values below are the instant queries at the end of the run
(`job="max-brh/maxgame"`, Prometheus `http://127.0.0.1:9090`); the full dump is
`build/four-ai/metrics.txt`.

### 2.1 The four catalog metrics

| Metric | Labels | Value |
|---|---|---|
| `units_active` | `team=red` / `green` / `blue` / `gray` / `alien` | **7 / 23 / 21 / 25 / 0** (76 units across all unit lists, including the slab/decor entries; it matches the save unit count; max over the window is the same) |
| `commands_processed_total` | `type=finished_turn`, `accepted=true` | **92** = 23 human turn closes + 3 AI × 23 AI turn closes |
| `ai_strategy_switches_total` | `team` | `green random→combined_arms` **1**, `blue random→missiles` **1**, `gray random→tank_horde` **1** |
| `game_tick_duration_seconds` | `phase=begin` | count **11,944**, sum **9.51298 s**, mean **0.797 ms**, p50 **0.293 ms**, p95 **2.094 ms**, p99 **21.79 ms** |

Tick histogram: **11,817** ticks ≤ 20 ms, **127** in 20–50 ms, **0** above
50 ms. `phase="orders"` is not emitted: the catalog lists it as planned for the
client, because `max_app` ticks through `GameState::tick` and never calls
`GameUniverse::process_orders`.

### 2.2 Resource metrics (Ar10)

| Metric | Labels | Value |
|---|---|---|
| `process_cpu_seconds_total` | `mode=user` / `system` / `self` | 53.9531 / 0.4375 / **54.3906 s** (≈ 1.0 core over 54.3 s wall) |
| `process_resident_memory_bytes` | — | **128,585,728 B = 122.63 MiB** (the process log's own `mem end` is 118,368 KiB = 115.59 MiB; the sampler is 1 Hz) |
| `process_virtual_memory_bytes` | — | 116,617,216 B = 111.21 MiB |
| `system_memory_total_bytes` | — | 137,298,673,664 B = 127.87 GiB |
| `resource_sample_duration_seconds` | — | 54 samples, p50 **45 µs**, p95 **94.4 µs** (budget < 1 ms) |
| `net_bytes_total` / `net_packets_total` | `direction=tx`/`rx` | 0 / 0 (single-player match: no ENet traffic) |

`gpu_vram_used_bytes` and `gpu_frame_duration_seconds` have **no series**:
`qa_run` is headless by design (no window, no GPU device); the windowed source
of those families is the `maxgame --ui` lane of the SRE live check.

### 2.3 Traces

Tempo holds **11,944** root spans `maxgame/game.tick` for the run window — one
per simulated frame, matching the histogram count. The collector and Tempo
reported no errors during the run.

## 3. State defects

The audit resolves the V70 object graph of every save (parent references,
footprint, order/state, `build_time`, complex membership) and diffs the units
turn to turn. Tools: `build/four-ai/audit_saves.py`, `build/four-ai/audit.txt`.

### 3.1 Defect table

| ID | Class | Team / unit | Cell | Turns | Evidence | Severity | Owner |
|---|---|---|---|---|---|---|---|
| **QA-4AI-01** | permanently paused factory production (`ORDER_BUILD` never advances) | GRAY `LightVehiclePlant` id 24807 | (73,65) 2×2 | **14 → 24** (11 saves) | `Build/ExecutingOrder`, `build_list=[61]` (Engineer), `build_time=6` unchanged; the factory's own complex holds `material=0`; no unit produced | medium (AI economy; a whole production building is lost for the match) | Developer (AI task/layout) + Analyst (oracle parity) |
| **QA-4AI-02** | survey destination biased to the map corner (`TaskSurvey` ring walk) | BLUE `Surveyor` id 16415 | (0,0) | **15 → 24** (10 saves) | path (23,5) → (2,0) → (0,0); `TaskSurvey` point (57,40); `Await/ExecutingOrder`; every move target is in-map | low (ten turns of survey time lost on the border; no state corruption) | Developer (AI search) + Analyst (oracle parity) |
| O-1 | transient queue without an order (self-healed) | GREEN `Engineer` id 16414 | (62,43) | 2 (one save) | `build_list=[5]` while `orders != Build`; at t03 the same builder starts `build_list=[7]` normally | observation only | — |

### 3.2 QA-4AI-01 — the GRAY factory that never produces

**Observed state.** GRAY's `LightVehiclePlant` id 24807 is completed at turn 14
on the site at (73,65) (the tape and cones are cleaned up correctly at t14).
Immediately at t14 it carries an Engineer order, and that order stays
byte-identical through turn 24:

```text
t14: T3 id=24807 LightVehiclePlant @73,65 orders=Build/ExecutingOrder
     build_list=[61] btime=6 complex_ref=382
t24: T3 id=24807 LightVehiclePlant @73,65 orders=Build/ExecutingOrder
     build_list=[61] btime=6 complex_ref=382
```

`btime=6` never decreases, `build_list` is never emptied, and no Engineer is
spawned: GRAY's unit count is constant **25 from t14 through t24**, its Engineer
count stays **1 for the whole match** (it started with one), and the tank count
does not grow either. The production order is a no-op that keeps the factory
busy for 11 turns.

**Complex facts.** The save's team section lists **two complexes for GRAY**: the
base complex with 2 members and `material=37`, and a **1-member complex with
`material=0`** — the factory. Geometrically the factory at (73,65) is 2 cells
from the nearest base member (the Power Generator at (77,67)) and 5 cells from
the Mining Station at (78,66), with no connector or adjacent building between
them, so it is a separate complex: no shared raw material and no generator.

**Code path (hypothesis, not fixed).** The AI task starts the order after a
**team-level** material check (`TaskCreateUnit::WaitForMaterials`,
`create_unit.rs:111`, then `turns_to_build` at `:136`), not a
factory-complex check. The production manager then pauses the unit because its
complex cannot pay (`manager_production.rs:150-169`: a missing complex, a power
pause, or `spend_complex_raw_materials` returning false keeps `ORDER_BUILD` and
`build_time`), and no task re-plans or cancels the order. The visual side is
normal: the factory renders like GREEN's working plant (control frame
`t24-green-factory.png`), so the defect is state-only.

**Systemic note.** All three AI teams placed their `LightVehiclePlant` away from
the base building cluster (GREEN at (59,62) vs its mine at (59,66), BLUE at
(61,41) vs (61,45), GRAY at (73,65) vs (78,66)); in GRAY's case this is the
`material=0` 1-member complex. GREEN and BLUE left the plant idle, so only GRAY
exposed the stall. The site-placement side (extend the complex / build a
connector) and the production side (do not start an order the complex cannot
sustain) are separate questions for the Analyst/Developer.

**Reproduce.**

```sh
game-client/target/debug/examples/qa_run qa/scripts/four-ai.qa qa/out/qa-4ai-01 --data-dir origins/max-original
python build/four-ai/audit_saves.py qa/out/qa-4ai-01
```

Expected: `PASS`, and in `audit.txt` the block `FROZEN PRODUCTION` with
`T3 id=24807 … frozen t14..t24`.

### 3.3 QA-4AI-02 — the BLUE surveyor in the map corner

**Observed state.** BLUE's `Surveyor` id 16415 leaves the landing area at turn 2
and follows a straight diagonal to the top edge: (62,44) → (58,40) → … →
(23,5) at t13, then (20,2) at t14, (18,0) at t15, (2,0) at t23 and (0,0) at
t24. It is in `Await/ExecutingOrder`, owned by `TaskSurvey` with
`point=(57,40)` (the BLUE landing site), and the ring scan picks the top-left
cell of the nearest ring, so every move is biased to `(−1,−1)`. The move
targets themselves are inside the map: the port's candidate filter
(`is_search_candidate`) and the `SearchTrySite` extension both check the map
bounds. The defect is the **start side** of the ring, not an out-of-map cell.

**Oracle.** `TaskSearchDestination::Init` (`tasksearchdestination.cpp:64-84`)
sets `spiral_target = search_task->GetPoint()`; `SearchNextCircle` (`:123-169`)
walks the ring from that side; `Search` checks `Access_IsInsideBounds` before
evaluating a cell (`:171-248`) and `SearchTrySite` extends the site away from the
task point, also inside the map (`:250-325`). The C++ `TaskSurvey` additionally
scans a `grid ± 5` square for known deposits before `FindDestination(unit, 1)`
(`tasksurvey.cpp:68-114`); the port has no such pass, so the surveyor roams.

**Reproduce.** The path is visible in the per-turn saves; the unit is at (0,0)
in `qa/out/four-ai/t24.dta`. Expected with the pre-fix build: the border walk
above. The fix keeps the surveyor around the `TaskSurvey` point instead.

### 3.4 Classes checked and **not** found

| Class | Result | Evidence |
|---|---|---|
| Stuck builder `Build/UnitReady` with a tape (the 2026-12-07 report) | **not reproduced** in 24 turns | no tape survives its builder; the six sites complete and clear (`SITE HISTORY`); the Power Generator site (59,65) clears at t08. HEAD contains `67ebbc36 fix(power): keep a finished site out of the complex economy until it unfolds` and `e1f22ae0 fix(build): clear the construction site when the constructor dies mid-build` |
| `Build/SelectSite`, `AwaitTapePositioning` frozen | none | `FROZEN CONSTRUCTION: none` |
| `Move/Init`, `InTransition` frozen | none | `FROZEN MOVEMENT: none` |
| Orphaned tapes (parent reference unresolved) | none | `ORPHAN TAPES: none`; every tape parent resolves to its builder |
| Stale cones/slabs without a tape | none | `STALE DECOR: none` |
| Same-team or cross-team overlap | none | `OVERLAPS: none`; the cross-team building-footprint scan is clean |
| Turn-close hang | none | 23 `end_turn` steps: 388–1,247 frames, average 514; the frame budget is 40,000 |
| Unknown order/state, `hits=0` unit (non-rubble) | none | `ANOMALY SCAN` reports only O-1 |

The six construction sites and their delivered buildings:

| Team | Site | Tape turns | Building after completion |
|---|---|---|---|
| GREEN | (57,66) | 2–3 | Fuel Storage |
| GREEN | (59,62) | 3–12 | Light Vehicle Plant (idle) |
| GREEN | (59,65) | 4–7 | Power Generator (PowerOn) |
| BLUE | (61,41) | 3–12 | Light Vehicle Plant (idle) |
| BLUE | (62,43) | 3–4 | Fuel Storage |
| GRAY | (73,65) | 4–13 | Light Vehicle Plant, **stuck order** |

## 4. Limitations and follow-ups

1. **Four active AI is blocked by the product invariant** (one human slot
   required). Removing the passive RED would need a QA-only setup entry or an
   owner decision on the validation. The recipe reaches the maximum available
   through the UI driver: three active builtins + one closing human.
2. **No GPU/VRAM series** in this report: `qa_run` is headless; the windowed
   `maxgame --ui` lane covers those families (see
   [`telemetry-live-check-2026-12-06.md`](telemetry-live-check-2026-12-06.md)).
3. **Both defects are fixed by the Developer (2026-12-08), after this
   observation.** QA-4AI-01: `TaskCreateUnit::WaitForMaterials` now reads the
   builder's own complex (`TaskCreateUnit::WaitForMaterials`,
   `taskcreateunit.cpp:212-340`), so a detached factory no longer starts an
   order its complex cannot pay; the order starts (and the unit is produced)
   when the complex holds at least 10 raw. QA-4AI-02: the `TaskSurvey` ring
   walk now takes the ring cell closest to the task point, the side where the
   C++ spiral starts (`tasksearchdestination.cpp:64-84`). The state above is
   the pre-fix observation; the audit of the fixed build has no
   `FROZEN PRODUCTION` and the surveyor stays around (57,40).
4. The previous stuck-site defect did not reproduce here; this does not prove
   it is gone in every layout — the 24-turn three-AI run is one scenario.

## 5. Reproduction summary

```sh
# build (telemetry lane)
cd game-client
cargo build -p max_app --no-default-features --features telemetry --example qa_run

# run from the repository root
game-client/target/debug/examples/qa_run qa/scripts/four-ai.qa \
    qa/out/four-ai --debug-trace --metrics-endpoint 7070

# audit the saves and read the metrics
python build/four-ai/audit_saves.py qa/out/four-ai
python build/four-ai/metrics.py 2026-12-08T14:58:55+03:00 2026-12-08T14:59:49+03:00
```
