# AI-vs-AI full-visibility observation — 100 turns (2026-12-17)

- **Role:** QA (DeepSeek v4 Flash).
- **HEAD:** `5f6e2014` — `fix(ai): complete the construction-site contract`.
- **Task:** run a headless AI-vs-AI match for 100 turns without fog of war, take
  per-team state snapshots, and report what the AI does badly.
- **Harness:** [`game-client/crates/max_drivers/tests/ai_vs_ai_observation.rs`](../../game-client/crates/max_drivers/tests/ai_vs_ai_observation.rs)
  — new QA scenario (the existing `soak-100.qa` has one human + builtin AI and
  cannot provide two AI slots under full observation).
- **Verdict:** the 100-turn gate **PASSES**, but the AI behaviour is **not healthy**:
  all four factories deadlock on blocked exit cells, production stops at turn 42,
  both armies stand still for the last 58 turns, and the combat branches spend
  291 of 332 `MoveToAttack` commands on enemy `SmallRubble` objects.
  Both mines are on resources and both complexes are connected; those two classes
  did **not** reproduce.

## 1. Setup

### 1.1 Slots, driver and visibility

| Item | Value |
|---|---|
| Match seed | `20261217` |
| Rounds | 100 (turn counter 1 → 101) |
| Play mode | Turn Based |
| Victory | Duration, limit 1000 (the run ends by the round budget) |
| Slots | RED `plugin.bt-tree.red`, GREEN `plugin.bt-tree.green` — **both Computer + External**, no human, no builtin AI |
| Driver | `plugin.bt-tree` training tree (`BtDriver::training()`, `StrategySettings::slot_settings(Opponent::Average)`) |
| Visibility | `Visibility::Full` for both drivers; `AiState::all_visible = true`; `update_visibility_status(false)` |
| Manifest | `training_manifest()` (`Fairness::Unfair`) — only the manifest is unfair, the tree is the shipped one |
| World | flat 112 × 112 land map, symmetric cycle-6 soak bases at RED (20,20) / GREEN (60,60), deep ore |
| Fast movement | on (both sides, fixture setting) |

The `--no-fow` flag is **presentation only** (`docs/analysis/ai-port-status.md`
§"Debugging: --no-fow"); it does not change what the AI observes. For an AI-side
full-visibility run the harness therefore uses the dev `Visibility::Full`
projection and turns the simulation's `all_visible` flag on, exactly as the
cycle-3 full-observation training grid does. The `dev-unfair-observer` feature is
already a dev-dependency of `max_drivers`; a release build refuses the manifest
(gate G5). The AI tree itself is the same `plugin.bt-tree` training tree the
Players screen installs.

### 1.2 Run and gate result

```sh
cd game-client
cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored --nocapture
```

| Result | Value |
|---|---|
| Rounds played | **100 / 100** |
| Turn counter at stop | 101 |
| Game over before 100 | no |
| Driver stats (RED / GREEN) | turns 100 / 100, accepted 191 / 348, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units | RED 20, GREEN 22 (includes 2 stored-in-factory units per side) |
| Decoded `08/P*` orders | 415 (RED 129, GREEN 286) |
| Determinism | a second run produced byte-identical artifacts (all 7 output files) |

The run takes about 1.3 s; the whole match is deterministic under the seed and
the two driver ids.

## 2. What each team built and produced

### 2.1 Turn 1: the fixture base

The starting base is part of the scenario fixture (the cycle-5/6 tournament
layout); it is not built by the AI. Both sides are identical:

| Role | RED | GREEN |
|---|---|---|
| Light vehicle plant | #4 @ (18,22) | #8207 @ (58,62) |
| Heavy vehicle plant | #5 @ (17,22) | #8208 @ (57,62) |
| Material storage | #6 @ (19,22) | #8209 @ (59,62) |
| Fuel storage | #7 @ (20,22) | #8210 @ (60,62) |
| Mining station | #8 @ (21,22) | #8211 @ (61,62) |
| Power station | #10 @ (16,24) | #8213 @ (56,64) |
| Power station | #9 @ (17,24) | #8212 @ (57,64) |
| Gold refinery | #11 @ (19,24) | #8214 @ (59,64) |
| Complex | id 2, 8 members | id 2, 8 members |

Mobile at turn 1: Constructor #1/#8204, Surveyor #2/#8205, Tank #3/#8206.
The base starts with `raw=105`, `fuel=94`, `gold=0`, `power=10`. The mine's
initial allocation is seeded by the fixture (`16 total: 5 raw / 6 fuel / 5 gold`).

### 2.2 AI construction and production over the 100 turns

**Buildings.** Each AI built exactly **one** new structure: a second
`MiningStation`, completed by turn 14 and joined to complex 2.

| Team | Building | Cell | First seen | Complex | Connectors |
|---|---|---|---|---|---|
| RED | MiningStation #33 | (20,20) | turn 14 | 2 | 0x30 |
| GREEN | MiningStation #8228 | (60,60) | turn 14 | 2 | 0x30 |

No connector, no second plant, no turret, no other building was raised in the
remaining 86 turns. Both constructors received `ORDER_BUILD` on turn 1. The new
mine was placed **inside the base block**, directly over the free exit cell of
the light plant (see Q-AI-01).

**Produced units.** First turn at which the unit is present in the state (the
release occurs on the previous turn boundary):

| Turn | RED | GREEN |
|---|---|---|
| 5 | Scout #29 (lost turn 18) | Scout #8222 (kept; at (25,16)) |
| 11 | MobileAntiAir #31 (lost turn 25) | MobileAntiAir #8224 (kept; ghost target) |
| 14 | **MiningStation #33** built; MissileCrawler #34; Scout #35 (lost turn 27) | **MiningStation #8228** built; MissileCrawler #8229; Scout #8230 |
| 18 | Tank #71 | — |
| 20 | MobileAntiAir #96 | MobileAntiAir #8290 |
| 22 | Tank #120 | — |
| 23 | Scout #142 | Scout #8335 |
| 26 | — | MissileCrawler #8360 |
| 29 | Engineer #187 | Engineer #8380 |
| 30 | Constructor #189 | — |
| 32 | Scout #190 | — |
| 34 | — | Constructor #8383 |
| 35 | — | Engineer #8384 |
| 38 | Engineer #193 — **stuck in LightVehiclePlant #4** | — |
| 41 | — | Engineer #8386 — **stuck in LightVehiclePlant #8207** |
| 42 | MissileCrawler #195 — **stuck in HeavyVehiclePlant #5** | Constructor #8388 — **stuck in HeavyVehiclePlant #8208** |

**Losses.** RED: Tank #3 (turn 16 @ 57,53), Scout #29 (turn 18 @ 55,60),
Surveyor #2 (turn 21 @ 62,61), MobileAntiAir #31 (turn 25 @ 51,54), Scout #35
(turn 27 @ 54,57). GREEN: Tank #8206 (turn 20 @ 24,23), Surveyor #8205 (turn 22
@ 30,26). No other unit or building was lost.

### 2.3 Requested-turn snapshots

Snapshots are taken at the start of the named turn (after the previous round
closes). `units` is all live real units, including units held inside a factory.

**RED**

| Turn | Structures | Complex | Factories: queue / exit | Mines | Mobile | Units |
|---|---|---|---|---|---|---|
| 1 | 8 | 1 × 8 members | both PowerOn, empty, no client | 1 (fuel) | Constructor, Surveyor, Tank | 11 |
| 10 | 8 | 1 × 8 | Heavy [MissileCrawler] exit (16,23); Light [MobileAntiAir] exit (17,21) | 1 | +Scout | 12 |
| 20 | 9 | 1 × 9 | Heavy [Tank] exit (16,23); Light [Scout] exit (18,21) | 2 | 7 | 16 |
| 40 | 9 | 1 × 9 | Heavy [MissileCrawler] **exit NONE**; Light `Build/UnitReady` Engineer #193, **exit NONE** | 2 | 10 | 19 |
| 60 | 9 | 1 × 9 | both `Build/UnitReady`, queue empty, **exit NONE** | 2 | 11 (2 stored) | 20 |
| 80 | 9 | 1 × 9 | same | 2 | 11 (2 stored) | 20 |
| 100 | 9 | 1 × 9 | same | 2 | 11 (2 stored) | 20 |

**GREEN**

| Turn | Structures | Complex | Factories: queue / exit | Mines | Mobile | Units |
|---|---|---|---|---|---|---|
| 1 | 8 | 1 × 8 members | both PowerOn, empty, no client | 1 (fuel) | Constructor, Surveyor, Tank | 11 |
| 10 | 8 | 1 × 8 | Heavy [MissileCrawler] exit (56,63); Light [MobileAntiAir] exit (57,61) | 1 | +Scout | 12 |
| 20 | 9 | 1 × 9 | Heavy [MissileCrawler] exit (56,63); Light [Scout] exit (58,61) | 2 | 7 | 16 |
| 40 | 9 | 1 × 9 | Heavy [Constructor] **exit NONE**; Light [Engineer] **exit NONE** | 2 | 11 | 20 |
| 60 | 9 | 1 × 9 | both `Build/UnitReady`, queue empty, **exit NONE** | 2 | 13 (2 stored) | 22 |
| 80 | 9 | 1 × 9 | same | 2 | 13 (2 stored) | 22 |
| 100 | 9 | 1 × 9 | same | 2 | 13 (2 stored) | 22 |

The second mine is the only new structure after turn 1; the four factory rows
from turn 40 onward show the deadlock.

### 2.4 Complex connectivity and mine placement

- **Complex:** both teams keep one complex (id 2) for the whole match.
  `declared_buildings` equals the number of members (8 at turn 1, 9 from turn
  20), every structure has `complex=2`, and all structures have a non-zero
  `connectors` mask. The second mine joined complex 2 and is connected
  (`connectors=0x30`). **Connected — PASS.**
- **Mines:** both mines of both teams stand on a resource cell (live survey
  non-zero). **On resources — PASS.**

| Team | Mine | Cell | Live survey (raw/gold/fuel) | Allocation (total/raw/fuel/gold) | On resource |
|---|---|---|---|---|---|
| RED | #8 | (21,22) | 0 / 0 / 16 | 16 / 5 / 6 / 5 | yes |
| RED | #33 | (20,20) | 0 / 16 / 16 | 16 / 5 / 6 / 5 | yes |
| GREEN | #8211 | (61,62) | 0 / 0 / 16 | 16 / 5 / 6 / 5 | yes |
| GREEN | #8228 | (60,60) | 0 / 16 / 16 | 16 / 5 / 6 / 5 | yes |

The second mine's square has gold + fuel but no raw; the AI's own
`NewAllocate` (turn 13, both sides) still set 5 raw points. The base mine's
`5/6/5` split came from the fixture. See Q-AI-08.

### 2.5 Factory exits and production

| Team | Factory | Cell | Exit NONE from | Last released onto the exit | Stuck ready unit | Ready from |
|---|---|---|---|---|---|---|
| RED | LightVehiclePlant #4 | (18,22) | **turn 32** | Scout #190 @ (20,23) | Engineer #193 | turn 38 |
| RED | HeavyVehiclePlant #5 | (17,22) | **turn 30** | Constructor #189 @ (16,23) | MissileCrawler #195 | turn 42 |
| GREEN | LightVehiclePlant #8207 | (58,62) | **turn 35** | Engineer #8384 @ (60,63) | Engineer #8386 | turn 41 |
| GREEN | HeavyVehiclePlant #8208 | (57,62) | **turn 34** | Constructor #8383 @ (56,63) | Constructor #8388 | turn 42 |

At turns 40/60/80/100 the exit cell is `NONE` for all four factories. The
engine's own `factory_exit_cell` returns `None`; this is not a QA construct.

The exit ring is a rectangle one cell around the 2×2 plant. At turn 60 every
ring cell is occupied by an own building or a parked own unit:

- **RED Heavy #5 (17,22):** (16,23) Constructor #189, (16,22) Tank #120,
  (16,21) Tank #71, (17,21) MobileAntiAir #96, (18,21) Scout #142,
  (19,21) Engineer #187; the remaining ring cells are complex buildings.
- **RED Light #4 (18,22):** (17,21) MobileAntiAir #96, (18,21) Scout #142,
  (19,21) Engineer #187, (20,21) MiningStation #33, (20,23) Scout #190;
  the remaining ring cells are complex buildings.
- **GREEN Heavy #8208 (57,62):** (56,63) Constructor #8383,
  (56,62) MissileCrawler #8360, (56,61) MissileCrawler #8229,
  (57,61) MobileAntiAir #8290, (58,61) Scout #8335, (59,61) Engineer #8380;
  the remaining ring cells are complex buildings.
- **GREEN Light #8207 (58,62):** (57,61) MobileAntiAir #8290,
  (58,61) Scout #8335, (59,61) Engineer #8380, (60,61) MiningStation #8228,
  (60,63) Engineer #8384; the remaining ring cells are complex buildings.

The order of closure is the same on all four factories: a unit is released
onto the last free cell of the ring and never receives another order; the
already queued next unit is nevertheless built and ends as `Build/UnitReady`
with no way out. The production branch has no exit-clearance gate at all
(`factories_needing_units`, `game-client/crates/max_drivers/src/bt/tree.rs:208-225`,
checks the queue, the parent, and the complex resources only).

## 3. AI nonsense

### Q-AI-01 — All four factories deadlock on blocked exit cells (high)

The AI's own units block every exit cell of its factories. The AI itself placed
the second `MiningStation` inside the base block: RED #33 at (20,20) covers the
light plant's free ring cell (20,21); GREEN #8228 at (60,60) covers (60,61).
The remaining free cells were filled one by one by units the plants had just
released; the last free cell was taken by Constructor #189 / Scout #190 (RED)
and Constructor #8383 / Engineer #8384 (GREEN). None of those units ever moves
away.

The raw evidence (turn 60, RED Light #4):

```text
id=4 LightVehiclePlant @(18,22) orders=Build/UnitReady btime=0 queue=[] source=[ready 193 Engineer] exit=NONE exit_free=no
  exit_candidates: (17,21):X(MobileAntiAir#96) (18,21):X(Scout#142) (19,21):X(Engineer#187)
                   (20,21):X(MiningStation#33,LargeSlab#25) (20,23):X(Scout#190) ... all other cells X(building)
```

The engine correctly refuses the release when no cell is accessible
(`game-client/crates/max_core/src/unit_order/orders_build.rs`, `issue_factory_exit`);
the AI never clears the ring, moves a blocker, or waits. The tree's
`release_finished_work` gives up when `exit_cell` returns `None`
(`game-client/crates/max_drivers/src/bt/tree/construction.rs:79-151`), and the
production branch has no exit-clearance check
(`game-client/crates/max_drivers/src/bt/tree.rs:208-225`). This is an AI
planning defect, not an engine order defect.

### Q-AI-02 — No production for the last 58 turns (high)

The last unit first observed in the state is on turn 42. From turn 43 through
turn 100 no new unit appears. At turn 100 all four factories are
`Build/UnitReady` with an empty queue and a ready unit inside; both complexes
still hold `raw=105`, `fuel=50`, and the factories report `paused=false` and
`power=+4`. The stop is the exit deadlock, **not** a resource or power shortage.

Stuck units and the last queue entries:

| Factory | Stuck unit | Unit state | First seen |
|---|---|---|---|
| RED Light #4 | Engineer #193 | `Idle/Store` @ (18,22) | turn 38 |
| RED Heavy #5 | MissileCrawler #195 | `Idle/Store` @ (17,22) | turn 42 |
| GREEN Light #8207 | Engineer #8386 | `Idle/Store` @ (58,62) | turn 41 |
| GREEN Heavy #8208 | Constructor #8388 | `Idle/Store` @ (57,62) | turn 42 |

### Q-AI-03 — Both armies stand still from turn 42; no offensive after turn 27 (high)

No unit changes its cell between turns 43 and 100 (58 turns). The last position
change is GREEN Scout #8222 from (22,19) to (25,16) on turn 42; RED's last
plain `Move` order is on turn 23, GREEN's on turn 41. The only orders the
drivers keep producing are the ghost `MoveToAttack` commands of Q-AI-04.

Final on-map armies (turn 100, two units per side are stored in factories):

- RED: Tanks #71 (16,21) and #120 (16,22), MobileAntiAir #96 (17,21),
  Scouts #142 (18,21) and #190 (20,23), MissileCrawler #34 (24,30); plus
  Constructors #1/#189 and Engineers #187/#193 (the last stored).
- GREEN: MobileAntiAirs #8224 (55,59) and #8290 (57,61),
  MissileCrawlers #8229 (56,61) and #8360 (56,62), Scouts #8222 (25,16),
  #8230 (57,56), #8335 (58,61); plus Constructors #8204/#8383 and Engineers
  #8380/#8384/#8386 (the last stored).

Both sides have seven armed mobile units at the end (RED's seven include the
stored MissileCrawler #195). No structure is lost after the opening exchange and
the score stays 0/0 at all snapshots. Most of the army sits at home while the
enemy base is visible and undamaged.

### Q-AI-04 — Combat branches target `SmallRubble`: 291 futile `MoveToAttack` commands (high)

The attack branches treat non-unit effect objects as enemies and lock the
whole combat branch on them:

- RED Scout #29 is destroyed at (55,60) on turn 18; the game leaves
  `SmallRubble #72` (team RED, `hits=0`) at that cell through turn 100. From
  turn 20 onward the cell holds only that object. GREEN issues **239**
  `MoveToAttack` orders at (55,60), **232** of them from turn 20 onward:
  MobileAntiAir #8224 (79), MobileAntiAir #8290 (79),
  MissileCrawler #8360 (75), MissileCrawler #8229 (6).
- GREEN Surveyor #8205 is destroyed at (30,26) on turn 22; `SmallRubble #8333`
  (team GREEN, `hits=0`) remains there. From turn 42 through turn 100 RED
  MissileCrawler #34 issues **59** `MoveToAttack` orders at that cell.
- In total **291 of the 332** `MoveToAttack` commands in the match are aimed at
  a cell that then contains only an enemy `SmallRubble`.

State evidence: at turns 18–23 GREEN MobileAntiAir #8224 is
`MoveToAttack/NewOrder` with `enemy=72`; `objects.txt` shows
`id=72 type=SmallRubble @(55,60) hits=0 flags=0x201`. At turn 60/80/100 the
cell still contains #72, and the unit has long since returned to
`Await/ExecutingOrder` while the tree reissues the order.

The view carries non-unit objects too: `PlayerView::observe` puts every visible
unit in `visible_units` (no `is_unit()` filter,
`game-client/crates/max_core/src/observer.rs:548-581`). The tree's
`pick_engagement` / `attack` branches consume `visible_enemies()` without an
object-kind or valid-target-type check
(`game-client/crates/max_drivers/src/bt/tree/combat.rs:63-135`,
`game-client/crates/max_drivers/src/bt/tree/actions.rs:204-253`). The engine
does not progress a `MoveToAttack` on a zero-hit effect, so the unit stays put
and the tree repeats the same command next turn. Because the engagement branch
has priority over `finish_off` and `advance`, one unit "engaged" with rubble
suppresses the offensive of the entire team.

### Q-AI-05 — MobileAntiAir ordered at a ground Scout, 22 futile commands (medium)

From turn 19 through turn 41 RED MobileAntiAir #96 is ordered
`MoveToAttack` at (22,19) every turn (22 orders). The cell holds GREEN Scout
#8222 until turn 41, but a `MobileAntiAir` can attack only air targets
(`max_core::access::valid_attack_target_types(MobileAntiAir) == MOBILE_AIR_UNIT`).
The Scout keeps `hits=16`; the order never fires and the unit stays at (17,21).
The tree does not check the target type before issuing the order. After the
Scout leaves at turn 42 the MAA stops ordering and remains idle through turn 100.

### Q-AI-06 — Builders and engineers are produced but never used; no construction after turn 14 (medium)

Each side ends with 2–3 Constructors and 2–3 Engineers (RED: 2 + 2; GREEN: 3 + 3),
but no constructor or engineer receives a `Build` order after the turn-1 mine
order. No connector, no expansion mine, and no other structure is raised in the
remaining 86 turns despite a visible, unexploited resource field at RED
(30,26)/(31,26)/(30,27) and GREEN (70,66)/(71,66)/(70,67) and plenty of
materials. The last Build orders are the ones that produced the stuck units:
RED Light (Engineer, turn 31), RED Heavy (MissileCrawler, turn 29),
GREEN Light (Engineer, turn 34), GREEN Heavy (Constructor, turn 33). The AI
keeps paying for builders it never gives a site to.

### Q-AI-07 — One-way surveyor trips and single-unit suicides (low/medium)

Under full visibility both surveyors still make long blind trips across the
map and die at the enemy base: RED Surveyor #2 walks from (22,20) to (62,61)
over turns 2–19 and is destroyed on turn 21 at GREEN's base; GREEN Surveyor
#8205 walks from (62,60) to (31,27) over turns 2–21 and is destroyed on turn 22
at RED's expansion field. Both had already surveyed their local fields.

The opening is likewise a series of single-unit pushes: initial Tank #3 and
Surveyor #2 (RED), Tank #8206 and Surveyor #8205 (GREEN) move across the map
alone and die. RED's newly produced Scout #29, MobileAntiAir #31 and Scout #35
are sent forward piecemeal and die (five RED losses, two GREEN losses in total);
the surviving seven-armed-unit armies never follow up (Q-AI-03). This is a waste
of the opening force, not a source of progress.

### Q-AI-08 — The AI's own `NewAllocate` ignores the local deposit (low)

Both second mines are built on a square with gold + fuel and no raw, yet the
AI's `NewAllocate` order on turn 13 sets `16 total: 5 raw / 6 fuel / 5 gold`.
Five raw points are allocated to a square with `live_raw=0`. The base mine's
split was seeded by the fixture (5/6/5) and the tree never re-issues it because
`allocation_differs` only checks `total_mining == 0`, missing fuel, and missing
gold (`game-client/crates/max_drivers/src/bt/tree/economy.rs:264-270`) — the
raw share is not checked against the survey. Minor economy loss; mines are on
resources.

## 4. Checks passed

| Check | Result |
|---|---|
| 100-turn gate | **PASS** — rounds 100/100, turn 101, no early game over |
| Crashes/hangs/watchdog | none — 0 timeouts, 0 fallbacks, 0 failures, 0 rejected commands |
| Complex connectivity | **PASS** — one complex per side, declared = members, all structures connected |
| Mines on resources | **PASS** — all four mines have a non-zero live survey |
| Power shortage | none — complex power +4 at turn 100, facilities not paused |
| Resource starvation | none — `raw=105`, `fuel=50` at turn 100; factories blocked, not paused |
| Determinism | **PASS** — a second run reproduced every artifact byte-for-byte |

Not reproduced: off-resource mines, orphan complexes, disconnected buildings,
resource-starved factories, or a stuck turn-close in this scenario.

## 5. Likely causes and handoff

1. **Rubble targeting (driver, high priority).** Filter the enemy list by real
   unit (`ObjectKind::Unit` / `UnitTypeClassify::is_unit`) or by
   `is_valid_attack_target_type` before `pick_engagement` and `attack`; add a
   regression fixture with a visible `SmallRubble` near the army. The missing
   valid-target-type check explains the MobileAntiAir-vs-Scout case.
2. **Exit deadlock (driver, high priority).** The production/release branches
   need an exit-clearance rule: do not queue a unit while the exit ring is
   blocked, and move a parked own unit off the ring instead of giving up on the
   release. The tree's `exit_cell` correctly sees the occupied ring and returns
   `None`; it simply has no fallback that moves a blocker.
3. **Army concentration (driver).** The combat branch priority lets a
   non-progressing engagement suppress `finish_off` and `advance`; invalid or
   non-unit targets must be rejected before the branch consumes the turn.
4. **Test fixture limitation.** The match is the dense cycle-5/6 tournament
   base, not a generated planet; the exit deadlock is easiest to reproduce
   there. Re-run the scenario on a generated planet before treating the
   frequency as campaign-wide. The rubble-targeting root cause is
   observation-independent and should be checked under normal fog as well.

## 6. Artifacts and reproduction

Run from `game-client/`:

```sh
cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored --nocapture
```

The harness writes to `qa/out/ai-vs-ai-observation-2026-12-17/` (ignored by
git):

| File | Content |
|---|---|
| `state-dump.txt` | every round, every live unit of both teams (position, order/state, complex/connectors, build queue/time, mining, target, enemy) |
| `snapshots.txt` | turns 1/10/20/40/60/80/100: complex members, structures, factory queues/exits and exit candidates, mine surveys, mobile units |
| `factories.txt` | per-turn factory state: queue, ready unit, exit cell, free/blocked |
| `events.txt` | spawns, losses, long turns, fallbacks, strategy log |
| `orders.txt` | every decoded `08/P*` order (round is 0-based; report turn = round + 1) |
| `objects.txt` | non-unit objects (effects, rubble, slabs, tapes) at the snapshots |
| `summary.txt` | seed, rounds, final counts, driver stats |

The observed scenario is the cycle-6-style symmetric fixture at seed
`20261217`; the full run is deterministic and the report quotes the artifacts
listed above.

## 7. Follow-up — builders and engineers idle after the first mine (owner task #6)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** after the first mine the tree must keep planning the base — connectors
  for a detached building and the next buildings of `PlanNextBuildJob` — and give
  its builders/engineers `Build` orders.
- **Run:** the same harness, the same seed `20261217`, 100 rounds, after the fix.

### 7.1 Root cause

The training tree exposed only the mine arm (`MinesBelow`, target `profile.mines`
= 2 for `CombinedArms`) and the strategy plant arms (`plant_expansion_below` with
`factory_count / 3`). After the second mine `MinesBelow` is false, and at two
factories `2 / 3 = 0` makes the plant expansion arm false too. The oracle's
continuation of `PlanNextBuildJob` (`taskmanagebuildings.cpp:1032-1051` support
block `AIRPLT`/`HABITAT`/`GREENHSE`/`RESEARCH`, `:1145-1163` repair shops) had no
branches in the tree. A detached building was never reconnected either
(`TaskConnectionAssistant`/`ReconnectBuildings` missing).

### 7.2 Fix

- `factory_branches` now carries the oracle support block after the bootstrap pair:
  `AirUnitsPlant`, `Habitat`, `EcoSphere`, `ResearchCentre` (guarded by both
  bootstrap plants), and the land repair shops `Depot` (heavy plant), `Hangar` (air
  plant), `Barracks` (training hall).
- A new `ConnectorNeeded` → `ReconnectBuilding` branch finds a detached own
  building, ranks the free cells touching the primary complex by their Chebyshev
  distance to it, and gives an Engineer the connector `Build` (walk-then-build, one
  `CNCT_4W` per turn).
- `building_count_below` counts a building whose site is already running (the
  builder's `build_list`); a builder committed to a walk keeps ownership of that
  type, so another builder cannot start a duplicate while the committed branch
  resumes.
- The site searches precompute the blocking footprints, connectivity cells and
  factory exits once per search: a late-game full-visibility search crossed the
  250 ms driver watchdog (54 fallbacks in the first fix attempt).

### 7.3 New tests

| Test | Pins |
|---|---|
| `a_builder_continues_the_base_plan_after_the_mine` | with the starting mine allocated and both bootstrap plants standing, the Constructor walks to and orders `AirUnitsPlant` — a `Build` for expansion after the mine |
| `a_detached_building_gets_a_connector_from_the_engineer` | a detached building receives a `Connector` `Build` from the Engineer on a cell touching the connected complex |

### 7.4 Re-run result

| Item | Result |
|---|---|
| Rounds played | 100 / 100, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted 142 / 2131, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | 9 / 30 |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (RED) | 8 / 8 / 9 / 9 / 8 / 7 / 6 |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (GREEN) | 8 / 8 / 9 / 10 / 10 / 11 / 11 |

Structures raised after turn 14 (`events.txt`):

| Team | Building | Cell | First seen |
|---|---|---|---|
| RED | `AirUnitsPlant` #235 | (18,19) | turn 35 |
| RED | `Habitat` #323 | (16,17) | turn 47 |
| GREEN | `AirUnitsPlant` #8428 | (58,59) | turn 35 |
| GREEN | `EcoSphere` #8576 | (61,64) | turn 69 |

Builder/engineer `Build` orders after round 13 (`orders.txt`): `AirUnitsPlant`
(both teams, round 13), `Habitat` (GREEN round 32, RED round 35), `EcoSphere`
(GREEN rounds 35 and 57), and the RED `MiningStation` rebuilds (rounds 50 and 62).
At turn 100 GREEN Constructor #8423 was still `Build/BuildInProgress` on a
`Habitat` (paused until power returns); RED Constructor #1 was idle after losing
its base (three complexes remained).

No connector was placed in this particular fixture: every new building site
joined complex 2, so the reconnect branch never had a detached building. The
branch is covered by the focused test above.

### 7.5 Side observations (outside task #6)

GREEN's new `AirUnitsPlant` produced Fighters and attacked; RED lost the
`FuelStorage` (turn 21), `MiningStation` (turn 45), `GoldRefinery` (turn 59),
`LightVehiclePlant` (turn 70) and a `PowerStation` (turn 82), which is why its
final structure count is below the starting eight. GREEN's order count (2131) is
dominated by alternating `Move`/`MoveToAttack` combat commands — the same
long-turn symptom the earlier report recorded under Q-AI-03/Q-AI-04. Both are
combat-driver topics, not construction planning, and remain for their own task.

The rebuilt artifacts are in `qa/out/ai-vs-ai-observation-2026-12-17/`; the
connector and support-block unit tests are in
`game-client/crates/max_drivers/tests/bt_training.rs`.

## 8. Follow-up — attack targets by type, coordinated raids and footprint allocation (owner tasks #5, #7, #8)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** close Q-AI-05 (anti-air battery ordered at a ground Scout), Q-AI-07
  (lone surveyor/tank raids into the enemy base) and Q-AI-08 (a mine allocated
  raw on a square whose footprint has none).
- **Run:** the same harness, the same seed `20261217`, 100 rounds, after the fixes.

### 8.1 Root causes

- **Q-AI-05.** The target filters used `reaches_surface` (the movement surface)
  only. `MobileAntiAir` is a land hull with the air-only target mask of
  `Access_GetValidAttackTargetTypes` (`access.cpp:1841-1888`), so a ground
  `Scout` passed the filter and the battery kept repeating an order it can never
  fire. The oracle's authority is `Access_IsValidAttackTarget`
  (`access.cpp:1968-1993`).
- **Q-AI-07.** `pick_advance` marched the armed units to a visible or remembered
  enemy with no support gate — only the fog-search branch used `gather`. The
  survey branch chose the nearest unmined deposit on the whole map, including the
  enemy's expansion field, with no damage check; the oracle's `TaskSurvey`
  searches a local box and tests the damage-potential map (`tasksurvey.cpp:68-83`).
- **Q-AI-08.** `mine_allocations` tested `ore_of_kind` over the built-in AI's 4×4
  **planning** window. `SetInitialMining` / `mining_survey` read the mine's own
  2×2 footprint (`Survey_GetResourcesInArea(grid, 1)`,
  `units_manager.cpp:1484-1513`). The fog fallback also invented a raw share when
  raw and gold were not visible even though the footprint showed fuel.

### 8.2 Fixes

- `heuristics::can_attack_target` applies
  `is_valid_attack_target_type` and keeps the surface rule for non-anti-air
  weapons (the anti-air family is a land, sea or stationary hull with an air-only
  target set). It is used by `pick_engagement`, `pick_advance`, the finish-off
  target choice and the reference tree's nearest-enemy pick.
- `pick_advance` requires `gather` units that can actually attack the target
  type for visible and remembered targets, as the search branch already did. The
  survey and scout resource targets pass a recon safety filter (no visible enemy
  within four cells and no enemy weapon reach), the survey branch serves deposits
  within twelve cells of the surveyor, and the exploration fallback skips unsafe
  cells.
- `MiningSplit` carries `deposit_known` and the per-kind footprint availability;
  `mine_allocations` reads `footprint_ore_of_kind`; `allocation_differs`
  re-issues a split that still allocates a kind the footprint lacks. The raw
  fallback for a partially known footprint is removed; the all-unknown fog
  default split stays.

### 8.3 New tests

| Test | Pins |
|---|---|
| `a_mobile_anti_air_does_not_target_a_ground_scout` | a ground Scout draws no `MoveToAttack` and no march from the anti-air battery |
| `a_mobile_anti_air_targets_an_aircraft` | an aircraft is still a valid target for the battery |
| `a_raid_waits_for_support_and_then_marches_together` | a lone tank waits; the gathered group marches on the firing ring |
| `a_surveyor_avoids_a_deposit_under_enemy_guard` | the surveyor takes the safe deposit, not the one next to an enemy |
| `a_surveyor_does_not_cross_the_map_to_a_far_deposit` | no one-way survey trip to a far deposit |
| `a_mine_allocates_only_the_deposit_in_its_footprint` | raw/gold outside the 2×2 footprint are not allocated; raw inside it is |
| `a_mine_drops_a_share_its_footprint_lacks` | a stale seeded share for a kind absent from the footprint is corrected |
| `the_reference_tree_does_not_attack_a_ground_tank_with_an_anti_air_battery` | the reference tree's nearest-enemy pick also filters by target type |

All are in `game-client/crates/max_drivers/tests/bt_training.rs` except the
reference-tree test, which is in `bt_driver.rs`.

### 8.4 Re-run result

| Item | Result |
|---|---|
| Rounds played | **100 / 100**, turn counter 101, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted 41 / 62, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | 11 / 14 |
| `MobileAntiAir` `MoveToAttack` orders | **0** (Q-AI-05 recorded 22 from RED #96); the 4 battery orders are plain `Move` repositionings |
| Mines (allocation total/raw/fuel/gold) | base #8 / #8211: **6 / 0 / 6 / 0** (footprint live 0 / 0 / 16); second #33 / #8228: **11 / 0 / 6 / 5** (footprint live 0 / 16 / 16) |
| Surveyors | RED #2 served the local expansion field, then explored; no survey order names the enemy field. It was destroyed at (30,27) on turn 51. GREEN #8205 was not sent to the RED field and survived the run |

The full-observation run had no aircraft, so the air half of Q-AI-05 is pinned by
the focused tests above; the ground half is confirmed by the 0 `MoveToAttack`
orders and the test. The first march of RED Tank #3 and Scout #29 (round 3) is
the `FinishOff` concentration of the whole two-unit army (value 17 against the
visible enemy tank's 8, the 2× endgame threshold), not a lone advance: both
units move to the standoff ring of the enemy complex together.

The rebuilt artifacts are in `qa/out/ai-vs-ai-observation-2026-12-17/`.

## 9. Follow-up — economy placement rules (owner task 2026-12-18)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** implement rules 1-5 of
  [`docs/analysis/economy-placement-rules.md`](../analysis/economy-placement-rules.md)
  in the reference tree and the built-in AI, then repeat the same 100-turn
  observation with the same seed and harness.
- **Run:** `cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored
  --nocapture` from `game-client/`, seed `20261217`, 100 rounds.

### 9.1 Changes

| Rule | Reference tree (`max_drivers`) | Built-in AI (`max_core`) |
|---|---|---|
| 1. Flush mines | Mine value is the own 2×2 footprint (`kept_footprint_ore`), floor 10, `mine_covers` is the footprint; no adjacency/clearance penalty | already oracle parity |
| 2. Factory clearance | Factory ring reserved (`blocks_factory_clearance`); other structures may stand flush | already oracle parity |
| 3. Advance connectors | `advance_connection_branch` targets a planned/under-construction site | already oracle parity |
| 4. Storage threshold | `storage_branches` at **80%** (owner decision) | `(capacity * 4) / 5` (owner decision, oracle 75%) |
| 5. Builder floor | `builder_pool_branches`: 2 constructors + 3 engineers, preempting a busy compatible factory at the floor | `plan_builder_pool`: the same floor before the weight-table roll |

The owner's 80% storage threshold and 2+3 builder floor are deliberate deviations
from the oracle; they are recorded in the analysis document and the phase-5
re-pin comment. Oracles untouched. CRC: only `phase5_ai_determinism`'s `factory`
row was re-pinned (`0x47C1/0x5C3E` → `0x1919/0x6CD2`); the other five rows, `p7`
and the goldens are unchanged.

### 9.2 Re-run result

| Item | Result |
|---|---|
| Rounds played | **100 / 100**, turn counter 101, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted **259 / 142**, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | **18 / 17** |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (RED) | 8 / 8 / 12 / 12 / 13 / 13 / 13 |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (GREEN) | 8 / 8 / 13 / 13 / 13 / 13 / 13 |
| Second mine | RED `MiningStation` #58 at **(30,26)**, GREEN #8253 at **(70,66)**, both spawned turn 18 on the expansion deposit |
| Advance connectors at turn 100 | RED 3 (`(23,21)`, `(23,22)`, `(24,20)`), GREEN 4 (`(63,61)`, `(63,62)`, `(64,60)`, `(64,61)`) |
| Storage added | none in this run |
| Builders at turn 100 (RED / GREEN) | constructors 2 / 1, engineers 1 / 1 |

### 9.3 What the run shows

- **Mines are no longer placed inside the base.** The second mine moved from the
  base block at (20,20)/(60,60) to the expansion fields (30,26)/(70,66). The
  base's own 2×2 footprint is what pays; the old 4×4 planning-window rule that
  allowed a mine over the light plant's ring no longer applies.
- **Engineers start connectors before the building finishes.** Connector spawns
  begin at turn 13 while the expansion mines were started on round 4 and finished
  on turn 18; the chain walks out from the connected complex. Both expansion
  mines are still in their own complex at turn 100: the chain has not reached
  them (the site is far from the base and the factories spend many turns paused).
- **The builder floor is ordered but not yet held at turn 100.** The driver
  queues `Constructor` on round 0 (turn 1), and on round 6 it preempts the light
  plant to queue a second `Engineer`; at turn 100 both sides' light plants are
  `Build/ExecutingOrder paused=true` with `queue=[Engineer]`. The Engineer lane
  is owned by the driver, but the paused factory cannot advance it, so the final
  counts stay at RED 2+1 and GREEN 1+1. The focused tests pin both the driver and
  built-in pool reproduction; the observed shortfall is the factory pause, not a
  missing pool request.
- **Storage did not trigger in this match.** No base complex reached 80% of its
  cargo capacity while that cargo kind was being mined: raw mining started in the
  detached expansion mine, and the initial fuel's fill was already below 80% when
  the first engineer existed. The 80% trigger is pinned by the focused
  `storage_is_ordered_at_eighty_percent_load_per_cargo_kind` and
  `the_storage_threshold_is_eighty_percent` tests.
- **Side observation (outside these five rules):** factory queues still receive
  production from the built-in task layer in this external-driver harness; a
  temporary trace showed `TaskCreateUnit` orders for `Scout` and `AssaultGun`
  alongside the driver's orders. The driver's builder-pool branch now preempts a
  busy factory at the floor, which is why the second Engineer is queued at all.
  This interaction should be resolved with the harness owner (the External slot
  is documented as running no built-in AI, yet its task layer still plans).

## 10. Follow-up — construction acceleration (owner task 2026-12-19)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** implement the owner's construction acceleration
  (`docs/analysis/construction-acceleration.md`): the AI builds faster when the
  complex material profit is high or the raw stock is large, the builder takes
  the raw and builds accelerated; then repeat the same 100-turn observation.
- **Run:** `cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored
  --nocapture` from `game-client/`, seed `20261217`, 100 rounds, Average,
  full-visibility reference tree. The control is the same harness on the
  preceding HEAD (no acceleration change).

### 10.1 Changes

- **Built-in AI (`max_core`).** `complex_raw_profit` sums the complex stationary
  members' net raw production (`victory/production.rs`). The
  `TaskCreateBuilding` and `TaskCreateUnit` rate decisions use the shared
  `production::construction_acceleration_rate` ladder (stock 2× `> 100` — the
  oracle factory anchor; stock 4× `> 200`; profit 2× `≥ 10`, 4× `≥ 20` raw
  per turn) with the oracle 2× triggers and the opponent/reserve guards; the
  mobile builder's fetch and `TaskGetMaterials` demand are computed at the
  chosen rate.
- **Reference tree (`max_drivers`).** `bt::tree::acceleration` implements the
  same ladder from the observation (complex raw stock + builder cargo; powered
  mines' `raw_mining × difficulty / 4`), including the reserve guard. The
  mobile builder fetch/top-up and every factory build order (`economy`,
  `defense`, `builder_pool`) use the chosen rate. The match difficulty reaches
  the tree through the blackboard `opponent` field written by `BtDriver::tick`.
- **Tests.** `production_tests` — stock acceleration, profit acceleration,
  deficit at 1×, factory ladder; `bt_training` —
  `a_builder_accelerates_on_a_large_complex_stock` (4×),
  `a_builder_keeps_the_normal_rate_without_surplus` (1×). The construction test
  helper provisions a full cargo (the previous 1× provision no longer covers
  the accelerated fetch).

### 10.2 Re-run result (accelerated) against the control

| Item | Control (HEAD) | Accelerated |
|---|---|---|
| Rounds played | 100 / 100, turn 101, no early game over | 100 / 100, turn 101, no early game over |
| Driver order stats RED / GREEN | accepted 135 / 127, rejected 0 / 0 | accepted 122 / 122, rejected 0 / 0 |
| Timeouts / fallbacks / failures | 0 / 0 / 0 (both) | 0 / 0 / 0 (both) |
| Final units RED / GREEN | 17 / 16 | 15 / 15 |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (RED) | 8 / 8 / 10 / 12 / 12 / 12 / 12 | 8 / 8 / 10 / 10 / 10 / 10 / 10 |
| Structures at turns 1 / 10 / 20 / 40 / 60 / 80 / 100 (GREEN) | 8 / 8 / 10 / 10 / 11 / 11 / 11 | 8 / 8 / 10 / 10 / 10 / 10 / 10 |

Build spawns (`events.txt`):

| Team | Building | Control turn | Accelerated turn |
|---|---|---|---|
| RED | Expansion `MiningStation` at (30,26) | 18 | **12** |
| GREEN | Expansion `MiningStation` at (70,66) | 18 | **12** |
| RED | `Depot` at (21,24) | 20 | 20 |
| GREEN | `Depot` at (57,66) | 18 | 18 |
| RED | `Habitat` at (28,25) | 29 | — |
| RED | `EcoSphere` at (26,24) | 40 | — |
| GREEN | `AirUnitsPlant` at (55,59) | 44 | — |

### 10.3 What the run shows

- **The builder accelerates.** Both expansion mines finish on turn 12 instead
  of turn 18: the constructor starts the 12-turn mine at 2× (the oracle
  mining-station trigger and the stock step both select it; the base complex
  holds 100 raw and the Constructor carries 60, so the basis is 160 > 100; the
  net raw profit of the single mine is 5 per turn, below the 10 profit anchor).
  The construction spends 6 turns × 8 raw = 48 raw instead of 12 × 2 = 24.
- **The 4× step is not reached in this fixture.** The stock basis is below 200
  and the profit below 20. The 4× and profit branches are pinned by the focused
  tests above.
- **The superlinear cost starves the later plans.** With the mine consuming 48
  raw instead of 24, the base has no raw left for the later Habitat /
  EcoSphere / AirUnitsPlant plans once the two factories have consumed the
  stock; the accelerated run ends with 15 / 15 units and 10 structures per side
  instead of 17 / 16 and 12 / 11. The oracle reserve heuristic
  (`TaskManager_NeedToReserveRawMaterials`) does not hold raw back while the
  stock is above its threshold and the factories are merely planned. This is
  the expected trade-off of the owner's "spend raw to build faster" rule and a
  policy threshold question for the owner, not an order or engine defect.
- **Determinism and stability.** No rejected orders, no timeouts, no fallbacks,
  no failures; the harness gate passes on all 100 rounds. The observation
  artifacts are the rebuilt `qa/out/ai-vs-ai-observation-2026-12-17/` set.

## 11. Follow-up — raised acceleration thresholds and critical-threat countermeasures (2026-12-19)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** raise the construction-acceleration thresholds so acceleration needs
  a real surplus, restrict acceleration to surplus or a critical threat, and
  accelerate the conjuncture countermeasures under an active threat
  (`docs/analysis/construction-acceleration.md` §5).
- **Run:** `cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored
  --nocapture` from `game-client/`, seed `20261217`, 100 rounds, Average,
  full-visibility reference tree.

### 11.1 Changes

- **Thresholds.** The shared ladder is now 2× at net raw profit `≥ 20` or stock
  `> 200`, and 4× at `≥ 40` or `> 300` (was `≥ 10`/`> 100` and `≥ 20`/`> 200`).
  The oracle's unconditional 2× triggers (a mining station, a near-full cargo,
  a factory complex above 100 raw) are removed; acceleration is selected only
  on surplus or a critical threat.
- **Critical threat (reference tree).** A type is critical when the conjuncture
  `dominant_threat()` reaches the per-type alarm weight
  (`ALARM_TYPE_WEIGHT = 8`) or the current-turn `AlarmSignal` names it. Its
  countermeasure is built at least at 2× even without a surplus: `GunTurret` for
  Ground/Naval, `AntiAir` for Air, and `TrainingHall`/`Infantry`/`Infiltrator`
  for Infiltration. The fetch follows the chosen rate.

### 11.2 Re-run result

| Item | Result |
|---|---|
| Rounds played | **100 / 100**, turn counter 101, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted 135 / 127, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | **17 / 16** |
| Structures at turns 1 / 20 / 40 / 60 / 80 / 100 (RED) | 8 / 10 / 12 / 12 / 12 / 12 |
| Structures at turns 1 / 20 / 40 / 60 / 80 / 100 (GREEN) | 8 / 10 / 10 / 11 / 11 / 11 |

Build spawns (`events.txt`): both expansion mines finish on **turn 18**
(`MiningStation` at (30,26) / (70,66)); GREEN finishes the `Depot` on turn 18 and
RED on turn 20; **RED** raises the **Habitat** on **turn 29** and the
**EcoSphere** on **turn 40**; GREEN starts the support block with the
`AirUnitsPlant` on turn 44 but does not reach the Habitat/EcoSphere inside the
100-turn window.

### 11.3 What the run shows

- **The late plans are realized again on the red side.** The §10 accelerated
  run ended with 15 / 15 units and 10 / 10 structures after the 2× mine consumed
  48 raw and starved the base's later plans. At 1× the expansion mine consumes 24
  raw and RED keeps enough for the Habitat/EcoSphere/Depot support block; final
  counts are 17 / 16 units and 12 / 11 structures, above the §10 accelerated
  15 / 15 and 10 / 10 and matching the pre-acceleration control's red late
  plans. GREEN reaches the `AirUnitsPlant` only in this window (the same
  support-block ceiling as the control, which had no green Habitat/EcoSphere).
- **Acceleration is reserved for a surplus or a threat.** The base complex's
  100 raw plus the Constructor's 60 cargo (basis 160) and its 5 raw/turn profit
  are below the raised 2× thresholds, so the expansion mine starts at 1×
  (12 turns). No idle 2×/4× mine or factory acceleration occurs in this fixture;
  the 4× and critical-threat branches are pinned by the focused tests.
- **The critical threshold keeps routine defense out of the emergency rule.**
  The conjuncture's low-weight dominant threats (a spotted enemy, defense
  weight 1–6) do not accelerate countermeasures; only a dominant type at the
  alarm's per-type weight (`ALARM_TYPE_WEIGHT = 8`) or a current alarm does. No
  countermeasure spawns in this fixture, so the 100-turn frame set stays
  golden-stable.
- **Determinism and stability.** No rejected orders, no timeouts, no fallbacks,
  no failures; the harness gate passes all 100 rounds. The observation artifacts
  are the rebuilt `qa/out/ai-vs-ai-observation-2026-12-17/` set.

## 12. Follow-up — empty construction frames and permanent builder occupation (2026-12-19)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** remove the empty construction frame at `(75,65)` in the owner's
  autosave and keep every idle engineer/constructor on a priority construction
  order while the complex has materials. Every turn the AI also checks complex
  integrity (pipelines to turrets/buildings), the economy balance, idle builders
  and the need-driven order reassignment.
- **Autosave triage.** The owner's `saves/save10.dta` (turn 89) has no live
  tape/cone at `(74,64)`/`(75,65)`; the frame is produced during play when the
  reference tree re-tasks a builder. The idle engineer `8281` in the same save
  is `Await`/`ExecutingOrder` with a **stale route** (`path_end (68,66)`, 7
  steps), so `can_be_ordered` treated it as moving and never gave it a new
  order.

### 12.1 Changes

- **Orphan site cleanup (`max_core`).** `clear_orphaned_construction_sites` now
  treats a missing, dead or other-team tape parent as an orphan and judges a
  live site by the builder's construction order (`ORDER_BUILD`,
  `HALT_BUILDING*`, `AWAIT_TAPE_POSITIONING`, a parented finished builder) or a
  building on the footprint. A stale `build_list` on an idle or moving builder
  no longer keeps the tape. The cleanup runs at every team's turn close
  (`refresh_orders`) for every driver, not only on load or the built-in AI
  init. The code moved to `production/construction_orphan.rs` (HR-2.2).
- **Idle-builder dispatch (reference tree).** A new leaf
  `DispatchIdleBuilders` runs after the need-driven construction/defense
  branches and before reconnaissance. It resumes committed walks first, then
  offers the next target from the fill ladder (turrets, power, storage, ports,
  factories, support) with the head rotated by the task arbiter's current need.
  It checks for raw stock and builder compatibility before the site search and
  performs at most one site search per tick (the sequence rotates the candidates
  over the following ticks).
- **Stale-route idle units.** `heuristics::can_be_ordered` accepts an
  `Await`/`Sentry` unit with a leftover route; a new order replaces that route.
  This is what lets the reference tree recover the owner's idle engineer.
- **Tests.** `build_orphan_tests` (parentless/dead-builder tape, stale queue,
  active `AWAIT_TAPE_POSITIONING`, turn-close removal);
  `bt_training::an_idle_builder_with_a_stale_route_gets_a_construction_order_each_tick`.
  The observation support now logs `BUILDERS` (per round), and the harness logs
  `TURN_CLOSE` (idle builders + complex raw at the driver's last poll).

### 12.2 Re-run result

| Item | Result |
|---|---|
| Rounds played | **100 / 100**, turn counter 101, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted **216 / 129**, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | **18 / 15** |
| Driver turn closes with an idle builder while the complex held raw | **0 / 200** (`TURN_CLOSE` evidence) |
| Complex raw at the turn 10/20/40/60/80/100 snapshots | 0 / 0 for both teams |

Build spawns and structure counts changed against §11: the RED side now raises
additional fill structures from the surplus (the accepted orders rise from 135
to 216); GREEN's accepted count is 129 (127 in §11), and its complex raw reaches
zero early. Late-turn idle builders are expected when the complexes hold no raw;
the `TURN_CLOSE` log shows none while raw is available.

### 12.3 Gates

- **nextest ci:** 4176 passed (2 known flaky retries), 29 skipped; all six
  `phase5_ai_determinism` scenarios pass (no CRC re-pin).
- **Golden:** all 20 CI `qa_golden_check` sets pass; the 26 stage-3 QA scenarios
  pass.
- **fmt/clippy:** `cargo fmt --check` green; the workspace clippy gate green with
  the existing allowlist.
- **Locks:** `check_file_sizes`, `check_test_placement`, `check_property_ids`,
  `check_unsafe_justification`, `check_saves_manifest` (+ self-test) green for
  the source tree; the remaining local-run violations come from ignored
  `build/cargo-home` and `qa/out` artifacts, not from this change.
- **Oracles:** untouched (`origins/` has no diff).

## 13. Follow-up — logistics: cheapest delivery mode for attackers (2026-12-19)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** implement the owner's logistics work item
  (`docs/analysis/logistics-transports.md`): the built-in AI must plan the
  delivery of attacking land units across water (drive + bridge, air transport
  or sea transport), pick the cheapest mode by turns + raw materials, use the
  transports and build the shipyards / air plants / bridges it needs.
- **Run:** `cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored
  --nocapture` from `game-client/`, seed `20261217`, 100 rounds, Average,
  full-visibility reference tree.

### 13.1 Changes

- **Delivery plan (`max_core`, `ai/tasks/move_tasks/delivery.rs`).** The water
  crossing is costed for three modes — drive + bridge, air transport, sea
  transport — with `score = production turns × raw consumption rate + travel
  turns` (`production::total_cost` of the producing builder; an owned transport
  or factory amortizes its build cost to zero). Bridge cost is the per-cell
  `BRIDGE` raw cost plus the engineer's travel; air cost is `AIRPLT`/`AIRTRANS`
  plus the ferry; sea cost is `SHIPYARD`/`SEATRANS` (or the light plant/APC for
  infantry) plus the ferry. The chosen mode replaces the raw `block_count`
  threshold of the oracle and carries the missing factory, if any.
- **Bridges.** The bridge mode issues one `TaskCreateBuilding(Bridge)` per
  crossing cell (deduplicated, attached to the team's construction manager when
  one exists). `TaskCreateBuilding` keeps a bridge's exact site like a
  connector, so the gap is not relocated.
- **Air transport and factories.** `is_transporter_type`/`choose_transporter`
  admit `AIRTRANS` (owned aircraft or a standing air plant; the APC is also
  considered when the team owns a light plant). The delivery plan requests the
  missing `Shipyard`/`AirUnitsPlant` through the construction manager
  (`request_delivery_factory` → `TaskManageBuildings::CreateBuilding`).
- **Proactive pool.** `TaskAssistMove::BeginTurn` ports the oracle formulas:
  an `AIRTRANS` while `count < (land_units + 10) / 20`, an `APC` while
  `count < (infantry + commandos + 8) / 10`.
- **Tests.** `delivery_tests` (narrow bridge vs wide sea vs owned air; bridge
  orders deduplicated); `tests/ai_logistics.rs` (a sea delivery plans the
  shipyard, the assist-move pool orders an `AIRTRANS`, an attack move issues
  bridge construction, a move without an engineer requests a sea transport).

### 13.2 Re-run result

| Item | Result |
|---|---|
| Rounds played | **100 / 100**, turn counter 101, game over early: no |
| Driver stats RED / GREEN | 100 / 100 turns, accepted **216 / 129**, rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0 |
| Final units RED / GREEN | **18 / 15** |

The observation is unchanged from §12. The harness drives the reference tree
(`plugin.bt-tree`) on both slots; this task changes the built-in AI in
`max_core` only, so the reference-tree observation is a no-regression gate
(100 rounds, no driver failures). The new built-in AI behavior is covered by
the focused unit and integration tests above.

### 13.3 Gates

- **nextest ci:** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` (the
  Windows stack size the HD fallback test needs): 4186 passed (1 flaky —
  `max_app::net::p2p::tests::gate_g_split_brain_pauses_both_sides_and_resumes_after_merge`,
  passed on the profile's retry), 29 skipped.
- **CRC:** the six `phase5_ai_determinism` scenarios pass **without a re-pin**
  (`strategy`, `production`, `factory`, `combat`, `research`, `recon` digests
  unchanged); `p7` unchanged. The `max_app` SAVE1.CAM five-tick pin moved only
  the AI-state digest and the snapshot length (`state_digest` `0x5670` → `0x9B4D`,
  snapshot 790035 → 790089 bytes; packet-45 checksum `0x408A` and replay digest
  `0x317D` stay): the computer's first `BeginTurn` now keeps the proactive
  transport pool. A/B triage — disabling only the `AssistMove::BeginTurn`
  handler restores the old digest and length, so the pool is the sole cause.
  The triage is recorded at the pin in `max_app/tests/app.rs`.
- **Golden:** all 26 stage-3 QA scenarios and all 20 CI `qa_golden_check` sets
  pass with **0 drift frames**; no golden PNG was re-pinned (the built-in AI
  scenarios `ai-turn`, `sp-tb`, `combat-tb` and the `production`/`research-help`
  sets stay frame-identical). The triage is in `qa/plans/golden-triage.md`
  2026-12-19.
- **fmt/clippy:** `cargo fmt --check` green; the workspace clippy gate green with
  the existing allowlist.
- **Locks:** `check_file_sizes`, `check_test_placement`, `check_property_ids`,
  `check_unsafe_justification`, `check_saves_manifest` green for the source
  tree; the remaining local-run violations come from the ignored
  `build/cargo-home` and `qa/out` artifacts.
- **Oracles:** untouched (`origins/` has no diff).

## 14. Follow-up — defense order pipeline: defense sites, builder assignment and building under a connector (2026-12-19)

- **Role:** Developer (DeepSeek v4 Flash).
- **Task:** fix the three defects of `docs/analysis/defense-order-pipeline.md`
  (§1 defense placement, §2 one-shot builder search, §3 building under a connector).
- **Harness:** the same `ai_vs_ai_observation` harness as §1 (`plugin.bt-tree` on
  both slots, full visibility, seed `20261217`, 100 rounds).
- **Run:** 100 / 100 rounds, turn counter 101, game over before the window: no;
  final units RED 22 / GREEN 15; driver stats RED accepted **1685** / GREEN **131**,
  rejected 0 / 0, timeouts 0 / 0, fallbacks 0 / 0, failures 0 / 0. A second run
  produced byte-identical artifacts (all output files; SHA-256 compared).

### 14.1 What changed

The BT defense search is now the port of `TaskManageBuildings::FindDefenseSite`
(`MarkDefenseSites` / `ClearDefenseSites`): consecutive turrets take the free
building-ring cell with the highest fire-coverage mark instead of the generic
`E_build` score. Under the active Ground threat the first countermeasure structure
appears — RED `GunTurret` id 46 at `(24,25)` on turn 16 — and the follow-up turrets
spread on the ring; the old run had no countermeasure spawns.

The reference run at HEAD (`§13`) produced RED 18 / GREEN 15 with accepted
**216 / 129**. A/B triage: reverting only the BT defense-site changes restores the
§13 roster and order counts, so the difference is the intended defense placement,
not the built-in `max_core` changes (which this external-driver harness does not
drive).

### 14.2 Side observation (follow-up, not part of the three fixes)

The RED accepted-order count is dominated by a material-transfer loop: `Engineer`
29 (building a `Connector` at `(27,25)`) and `Constructor` 32 issue `Transfer` to
each other's cells `(27,25)` / `(20,23)` on every poll of a turn. This is the BT
tree's existing material-supply path (`supply_builder` / `supply_active_builders`),
exposed by the new Connector/turret construction; the observation still meets its
gate (no rejected orders, timeouts, fallbacks or failures). Flagged for a
dedicated follow-up; no part of this task changes it.

### 14.3 Gates

- **nextest ci:** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 4195
  passed, 29 skipped.
- **CRC:** the six `phase5_ai_determinism` scenarios were re-pinned with triage in
  the test constants: packet-45 `state_checksum` is unchanged in all six;
  `replay_digest_crc` moved only in `strategy` and `production` (the corrected
  builder assignment moves a construction order in the simulation); the AI
  `state_digest` moved in all six (the task list and obtain requests differ). The
  `max_app` SAVE1.CAM five-tick pin moved only the AI-state digest and snapshot
  length (`0x9B4D` → `0x0719`, 790089 → 790039 bytes; packet 45 `0x408A` and
  replay `0x317D` stay) — the one-shot builder search/committed slot changes the
  task bookkeeping after the load. The triage is recorded at the pins. A/B: the
  packet-45 checksum and replay digest are identical with the connector change
  reverted, so the connector gate is not the CRC cause.
- **Golden:** all 26 stage-3 QA scenarios pass; all 20 CI `qa_golden_check` sets
  pass with **0 drift frames** after re-pinning the ten frames the BT defense
  placement affects (`production` 7, `research-help` 3), with the QA-only
  `production.qa` Habitat move off the AI scout cell and the `save-load.qa`
  built-in roster count 29 → 32. A/B: reverting only the BT defense-site changes
  restores the old goldens; see `qa/plans/golden-triage.md` 2026-12-19.
- **fmt/clippy:** `cargo fmt --check` green; the workspace clippy gate green with
  the existing allowlist.
- **Locks:** `check_comments_language`, `check_file_sizes`,
  `check_test_placement`, `check_insta_policy`, `check_render_readonly`,
  `check_render_boundary` (+ self-test), `check_unsafe_justification` and
  `check_saves_manifest` (+ self-test) green for the source tree; the remaining
  `check_utf8_bom` violations come from the ignored `qa/out` artifacts, not from
  this change.
- **Oracles:** untouched (`origins/` has no diff).