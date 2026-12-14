# Complex power/gold accounting and connector merge — save4.dta oracle

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: one owner defect on `save4.dta` ("connectivity bug", turn 41): the complex **is
connected** (the connector chain reaches the mines), yet gold does not enter the economy and the
mines do not start — "not enough energy" — although a power plant stands. This document fixes
the oracle rules for (1) power/gold accounting, (2) the mine start/shutdown conditions, (3) the
connector distribution, and lists the port locations and the exact `save4.dta` facts to check.

Terminology (per `object-classifier.md` / `glossary.md`): "complex" = the connected group of
stationary buildings/`CONNECTOR_UNIT`/`STANDALONE` that share one `Complex` pool
(`raw`/`fuel`/`gold`/`power`/`workers`); "connector"/"pipe" = `CNCT_4W`; `MININGST` = mine,
`POWERSTN` = power station, `POWGEN` = power generator, `COMMTWR` = comm tower (the only gold
consumer), `ANTIMSSL` = anti-missile turret.

## Summary

| Aspect | Oracle rule (Klei, file:line) | Port status | What to check |
|---|---|---|---|
| Power is a **balance** per complex, gold is a **stock+production** per complex | `complex.cpp:32-63`, `production_manager.cpp:84-160`, `access.cpp:912-934`, `cargo.cpp:70-138` | `power/totals.rs:242-261`, `alloc.rs` `update_resources_total` | faithful; the split complex therefore isolates gold and power — §1, §4 |
| Producer plan (`POWERSTN` +6 / `POWGEN` +1) and on/off | `production_manager.cpp:481-549`, `:164-197, :551-562` | `power/industry.rs:22-62`, `power/producers.rs:67-198` | correct (§3 of `energy-reallocation-oracle.md`) |
| Mine mines only when `ORDER_POWER_ON`/`ORDER_NEW_ALLOCATE`; it is the **last** consumer switched off on a deficit | `production_manager.cpp:105-126, :147-155, :729-774, :877-881` | `power/industry.rs:166-239`, `power/totals.rs:276-287` | correct per se; the "not enough energy" here is a **complex-isolation** symptom, not a producer bug — §2 |
| Connector merge: lowest-id neighbour complex wins, recursive `AttachComplex` | `units_manager.cpp:2051-2225`, `unitinfo.cpp:1938-2131` | `complex.rs:159-241, :547-697` | **suspect** — `attach_to_primary_complex` misses the C++ detach-first step — §3, §5.1 |
| `buildings` counter and complex lifecycle | `complex.cpp:205-215`, `unitinfo.cpp:1978-2052` | `complex.rs:124-147`, `game/spawn.rs:223-296`, `production/manager_production.rs:512-523` | **suspect** — `save4.dta` shows 35 vs 22 members and 4 "phantom" complexes — §5.2 |

---

## 1. Power and gold accounting — the complex pool

Power and workers are **balances**; raw/fuel/gold are **stocks + per-turn production**
(`power.rs:38-43`). The per-unit rates (`cargo.cpp:183-271`):

| Unit | power | fuel | workers (`life`) | gold |
|---|---|---|---|---|
| `POWERSTN` | −6 (produces 6) | +6 consumed | 0 | 0 |
| `POWGEN` | −1 (produces 1) | +2 consumed | 0 | 0 |
| `SHIPYARD`/`LANDPLT`/`AIRPLT`/`LIGHTPLT`/`TRAINHAL`/`GREENHSE`/`RESEARCH`/`COMMTWR`/`MININGST` | +1 consumed | 0 | — | — |
| `TRAINHAL`/`GREENHSE`/`RESEARCH` | — | — | +1 consumed | — |
| `HABITAT` | — | — | −3 (produces 3) | — |
| `COMMTWR` | +1 consumed | 0 | 0 | +5 consumed |

The `Complex` object stores six int16 fields — `material`, `fuel`, `gold`, `power`, `workers`,
`buildings` — plus `id` (`complex.cpp:32`, serialized in that order at `complex.cpp:55-63`). The
`buildings` field is the `Grow`/`Shrink` counter (`complex.cpp:205-215`), **not** a source for the
economy; the economy is computed from the members.

The complex balance is recomputed by `Access_UpdateResourcesTotal` (`access.cpp:912-934`): for
every stationary unit with `GetComplex() == complex`, it adds `Cargo_GetNetProduction(unit,
false) + Cargo_GetInventory(unit)`. `Cargo_GetNetProduction` (`cargo.cpp:70-138`) is the single
source of per-unit contribution:

- `MININGST` contributes `gold/raw/fuel` **only** when `orders == ORDER_POWER_ON ||
  ORDER_NEW_ALLOCATE` (`cargo.cpp:105-126`), scaled by the difficulty factor
  (`(mining × 4)/4 = mining` for a human), and consumes 1 power via
  `Cargo_ApplyUnitConsumption` (`cargo.cpp:132-138`);
- `COMMTWR`/`POWERSTN`/`POWGEN`/`HABITAT`/`RESEARCH`/`GREENHSE` contribute (consumption) **only**
  when `orders == ORDER_POWER_ON` (`cargo.cpp:93-103`);
- a factory under construction (`ORDER_BUILD`, not `UNIT_READY`) draws raw+power+life
  (`cargo.cpp:82-91`).

The `ProductionManager` constructor (`production_manager.cpp:84-160`) builds `total` the same way
and, for mines, adds `production_capacity.raw/fuel/gold += min(mining_max, 16)` and
`combined_production_capacity = min(raw_max + fuel_max + gold_max, 16)` for every
`MININGST` in `ORDER_POWER_ON`/`ORDER_NEW_ALLOCATE` (`:147-155`).

**Net rule:** gold produced by a mine and the 5-gold consumption of a `COMMTWR` only meet if both
are in the **same** complex. A mine in a complex that has no `COMMTWR` (or vice versa) neither
delivers gold to the economy nor suffers the tower's consumption — the exact `save4.dta`
symptom.

---

## 2. Mine start/shutdown — the "not enough energy" condition

A mine is *mining* when its order is `ORDER_POWER_ON` (0x7) or `ORDER_NEW_ALLOCATE` (0x6)
(`cargo.cpp:105-106`, `production_manager.cpp:147-149`). A mine deployed mid-game receives its
default split via `UnitsManager_SetInitialMining` (`units_manager.cpp:1484`, ported by
`deploy::set_initial_mining`, `game/spawn.rs:269-271`) so it is not 0/0/0.

The optimizer `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`) runs per
complex, per turn (`game_manager.cpp:2058-2076` → `TeamUnits::OptimizeComplexes`,
`teamunits.cpp:170-175`). Its deficit loop (`:847-848`) iterates while any balance is negative. On
a power deficit the forced shutdown order is (`:877-881`):

```text
ValidateIndustry(selected, true)        // selected/proposed factory construction first
→ OptimizeAuxilaryIndustry(RESEARCH, true)
→ OptimizeAuxilaryIndustry(GREENHSE, true)
→ OptimizeAuxilaryIndustry(COMMTWR, true)
→ OptimizeIndustry(true)                // other factory constructions
→ OptimizeMiningIndustry()              // the mine, last
```

`OptimizeMiningIndustry` (`production_manager.cpp:729-774`) picks an enabled mine, subtracts its
`raw/fuel/gold_mining` from `net_production`, sets `ORDER_POWER_OFF`/`INIT` and emits
`ComposeIndustryMessage(mine, _(2ff7), _(b8fe), _(5f24))` — rendered as
**"More power needed, Mining Station turned off."** (material `power`; the template table is in
`energy-reallocation-oracle.md` §7). `CheckPowerNeed` (`:642-664`) first tries to cover the extra
power by re-planning producers and reallocating fuel mining before anything is switched off.

**Net rule:** a mine does **not** start (stays or returns to `ORDER_POWER_OFF`) when its own
complex has no producer and the optimizer cannot cover its 1-power demand. In `save4.dta` the
mines sit in a complex that has **no** `POWERSTN`/`POWGEN` of its own, so every `PowerOn` is
undone by this rule — even though a power station exists one connector hop away, in another
complex.

---

## 3. Connector distribution — how buildings join one complex

A complex is the connected component of the connector graph. The wiring is
`UnitsManager_UpdateConnectors` (`units_manager.cpp:2051-2225`): for a `BUILDING` the 2×2
footprint yields eight direction pairs, for a 1×1 (`CONNECTOR_UNIT`/`STANDALONE`) four "left/top"
directions (`:2056`, `:2109`, `:2183`). Each neighbour is found by `Access_GetTeamBuilding`
(`access.cpp:2157-2170`): first team unit on the cell with `order != ORDER_IDLE` and
`IsComplexMember()` (`unitinfo.hpp:255-257` — `flags & (CONNECTOR_UNIT|BUILDING|STANDALONE)`,
not `GROUND_COVER`, real id). The bit is set **on both ends** (`:2073-2219`), then
`AttachToPrimaryComplex()` (`:2221`) and `Access_UpdateResourcesTotal` (`:2223`).

`AttachToPrimaryComplex` (`unitinfo.cpp:2054-2131`) is the merge decision:

```cpp
if (complex) { complex->Shrink(*this); complex = nullptr; }   // (1) detach FIRST
// for each set connector bit: pick the neighbour complex with the LOWEST id (:2062-2124)
if (!unit_complex) { unit_complex = CreateComplex(team); }    // (2) no neighbour → new
AttachComplex(&*unit_complex);                                 // (3) recurse-merge
```

`AttachComplex` (`unitinfo.cpp:1978-2052`) moves the unit into `complex` (`Grow`/`Shrink`) and
**recurses** through every set connector bit into the neighbour, so the whole connected subgraph
collapses into the chosen (lowest-id) complex. The guard `if (this->complex != complex)` stops at
an already-attached building — but note that step (1) has already set `this->complex = nullptr`,
so from `AttachToPrimaryComplex` the recursion always runs.

`DetachComplex` (`unitinfo.cpp:2275-2313`) is the reverse: the building leaves, the remaining
graph is walked with `TestConnections`/`GetFirstUntestedConnection` (`:2133-2273`) and each
remaining connected group gets a new complex. It is called by `UnitsManager_RemoveConnections`
(`units_manager.cpp:1556-1709`) before a building is destroyed/moved.

**Net rule:** whenever a new/moved complex member is wired, the **entire connected component** is
merged into the single lowest-id complex. Two buildings that carry a bidirectional connector bit
pair must always end in one complex; any save where they do not is a merge bug, not a data
quirk.

---

## 4. `save4.dta` repro — what the save actually holds

`save4.dta` (`saves/save4.dta`, name "connectivity bug", V70, turn 41, world 3, human team 0 +
computer team 1). Team 0 has **six** complexes:

| complex id | `material` | `fuel` | `gold` | `power` | `workers` | `buildings` | real members |
|---|---|---|---|---|---|---|---|
| 1 | 137 | 18 | **0** | 0 | 0 | **35** | 22 |
| 2 | 0 | 0 | 0 | 0 | 0 | 2 | **0** |
| 3 | 0 | 0 | 0 | 0 | 0 | 1 | **0** |
| 4 | 0 | 0 | 0 | 0 | 0 | 2 | **0** |
| 5 | 0 | 0 | 0 | 0 | 0 | 1 | **0** |
| 6 | 28 | 4 | **9** | **−1** | 0 | 9 | 9 |

Complex 1 (the base) holds the producers and the gold consumers:

- `POWERSTN 182` (86,23) — `orders = 8 = ORDER_POWER_OFF`;
- `POWGEN 59` (83,24) — `orders = 7 = ORDER_POWER_ON`;
- `COMMTWR 206` (84,16), `COMMTWR 210` (86,16) — `orders = 8 = ORDER_POWER_OFF`;
- `MININGST 57` (84,23) — `orders = 7 = ORDER_POWER_ON`, `gold_mining 0/1`;
- storages `ADUMP`/`FDUMP`, `RADAR`×2, connectors, and the turret `ANTIMSSL 207` (85,29).

Complex 6 (the southern group) holds two mines and seven connectors:

- `MININGST 192` (89,29) — `orders = 8 = ORDER_POWER_OFF`, `gold_mining 0/1`;
- `MININGST 257` (90,35) — `orders = 8 = ORDER_POWER_OFF`, **`gold_mining 9/15`**;
- `CNCT_4W 156/160/164` (row 29) and `CNCT_4W 200/203/205/209` (column 90).

**The bridge is a turret.** `ANTIMSSL 207` (85,29, complex 1) carries
`connectors = 0x0015 = NORTH_LEFT|EAST_TOP|SOUTH_LEFT`; its `EAST_TOP` (0x04) points at
`CNCT_4W 164` (86,29, complex 6), and `CNCT_4W 164` carries
`connectors = 0x0044 = EAST_TOP|WEST_TOP` whose `WEST_TOP` (0x40) points back at `ANTIMSSL 207`.
The bit pair is set on **both** ends — yet the two are in different complexes, so the whole
connected component (base → column 85 → `ANTIMSSL 207` → row 29 → `MININGST 192` → column 90 →
`MININGST 257`) is split into complex 1 and complex 6.

**Consequences, all consistent with the report:**

- complex 6 has no producer, so its two mines are `ORDER_POWER_OFF` — "not enough energy"
  (`OptimizeMiningIndustry`, §2) — although `POWERSTN`/`POWGEN` stand in complex 1;
- complex 6's cached `power = −1` (the 1-power demand of an enabled mine with no producer, left
  by the last `Access_UpdateResourcesTotal`);
- complex 1's `gold = 0`: the only gold producer (`MININGST 257`, `gold_mining 9`) is in complex
  6, while both `COMMTWR` (the 5-gold consumers) are in complex 1 — "gold not in the economy";
- complexes 2–5 exist with `buildings = 2/1/2/1` but **zero** members, and complex 1 reports
  `buildings = 35` for 22 members — the `Grow`/`Shrink` counter is desynced (§5.2).

---

## 5. Port root causes to check

### 5.1 The merge does not re-run on an already-attached unit

`attach_to_primary_complex` (`complex.rs:200-241`) picks the lowest-id neighbour complex and calls
`attach_complex(state, id, target)`, but **does not detach the unit first**. C++ detaches
(`unitinfo.cpp:2057-2060`), which guarantees `AttachComplex` always recurses into the neighbours.
The port's `attach_complex` (`complex.rs:159-192`) opens with

```rust
if unit.complex == Some(complex) { return; }   // complex.rs:164-166
```

so a unit that is **already** in the target complex returns immediately **without recursing**. A
`update_connectors` on a unit that is already in the primary complex but has gained a neighbour
in a different complex therefore never merges that neighbour. The C++ sequence (detach → re-attach
→ recurse) always does. This is the top suspect for why `ANTIMSSL 207` (complex 1) and
`CNCT_4W 164` (complex 6) stayed separate despite the bidirectional bits.

What to check in the save: the pair `ANTIMSSL 207 ↔ CNCT_4W 164` (§4); the merge should have run
when the later of the two was wired, and the recursion should have pulled complex 6 into complex 1
(lowest id). Reproduce by loading the save and asserting `update_connectors` on that junction
collapses the two complexes.

### 5.2 Connector spawn double-wires and leaks the `buildings` counter

`spawn_unit` gives every complex member a fresh complex and already runs `update_connectors`
(`game/spawn.rs:223-224, :292-296`). Then the connector branch of `spawn_new_unit`
(`production/manager_production.rs:512-523`) sets `unit.complex = None` **without shrinking** the
complex it just joined (`:517`) and calls `update_connectors` a **second** time (`:523`). Net
effect per connector: `Grow` on the target complex twice, `Shrink` on the freshly created complex
never, and no `Shrink` for the `complex = None` detach. This explains the `buildings` overcount
(35 for 22 members) and the phantom complexes 2–5 (each left with `buildings = 1..2` and zero
members) — and, because `Complex::Shrink` only removes a complex at `buildings == 0`
(`complex.cpp:207-215`), it also means dead complexes never get cleaned up.

What to check: run a connector build (or load `save4.dta`) and assert that each connector spawn
calls `update_connectors` exactly once, and that the target complex's `buildings` grows by exactly
one.

### 5.3 The loader trusts the serialized membership and never re-merges

`read_unit_body` restores `info.complex = Some(ComplexId(complex.id))` directly from the
serialized object reference (`save/reader_units.rs:166-186`) and does not re-run the connector
merge after load. C++ `UnitInfo::FileLoad` does the same, so a save that was already split is
reproduced split. If the owner loaded an (older, already-buggy) save and hit the symptom, the
fix must be in live play (§5.1/§5.2), not in the loader; but the loader is where a one-off repair
could be asserted for QA.

### 5.4 The bridge is a `STANDALONE` turret

The split junction is a turret (`ANTIMSSL`), which is `Footprint::Single` and a complex member via
the `STANDALONE` flag, not `BUILDING`. Check `team_building_at` (`complex.rs:83-89`),
`connected_building` (`:95-117`) and the `is_quad()` vs C++ `flags & BUILDING` split
(`complex.rs:615`, `units_manager.cpp:2109/2183`) — a turret must set/read only the four
"left/top" bits and must be traversable as a member. The save already shows correct bits on
`ANTIMSSL 207` (0x0015), so the classification is most likely fine; verify it does not silently
exclude the turret from `connected_building` during the merge.

---

## 6. Checklist for `save4.dta`

1. Confirm the connector graph is one connected component while team 0 holds six complexes
   (dump `unit.complex_ref` + `unit.connectors` per stationary unit).
2. Pin the split junction: `ANTIMSSL 207` (85,29, cx1, `0x0015`) ↔ `CNCT_4W 164` (86,29, cx6,
   `0x0044`).
3. Assert the consequence: `MININGST 192/257` are `ORDER_POWER_OFF` (8), `POWERSTN 182` is
   `ORDER_POWER_OFF`, `POWGEN 59` is `ORDER_POWER_ON`, `COMMTWR 206/210` are `ORDER_POWER_OFF`,
   complex 6 `power = −1`, complex 1 `gold = 0`.
4. Check the `buildings` desync: complex 1 `35` vs 22 members; complexes 2–5 `2/1/2/1` vs 0.
5. Re-run the merge on the junction and confirm the whole component collapses into complex 1
   (lowest id), after which complex 6 has a producer, the mines turn on, and the `COMMTWR` sees
   the `MININGST 257` gold.

---

## Appendix A. Rates and constants (for the repro assertions)

`POWERSTN` power −6 / fuel +6; `POWGEN` power −1 / fuel +2; `MININGST` power +1, mined
`gold/raw/fuel` only under `POWER_ON|NEW_ALLOCATE` (`cargo.cpp:183-233`, `:105-126`). `COMMTWR`
power +1, gold +5 (`cargo.cpp:257-271`). `buildings` is `wrapping` ±1 (`max_types/team.rs:185-194`,
`complex.cpp:205-215`).

## Appendix B. Cross-checked first-hand

`production_manager.cpp` (full), `complex.cpp` (full), `cargo.cpp:70-138, 183-271`,
`access.cpp:912-934, 2157-2170`, `units_manager.cpp:2051-2225, 1556-1709`, `unitinfo.cpp:1938-2313`,
`unitinfo.hpp:255-257`. Port: `power.rs`, `power/{totals,industry,producers}.rs`, `complex.rs`,
`game/spawn.rs`, `production/manager_production.rs`, `save/reader_units.rs`, `team.rs`,
`max_types/team.rs`. Save: `saves/save4.dta` (dumped with `game-client/tools/v70_explore.py`).
The oracles were not modified.

---

## Resolution

Developer, 2026-12-14. No oracle was modified.

- **§5.1 — bridge re-attachment.** In `game-client/crates/max_core/src/complex.rs`,
  `attach_to_primary_complex` now performs the C++ detach when the unit already belongs to the
  lowest-id neighbor target, then re-attaches and recurses. Without it, `attach_complex` returned
  at its membership guard and left the linked neighbor complex split. The detach is limited to
  that case: when the unit moves to a foreign primary, the existing attachment move already walks
  the connected subgraph.
- **§5.2 — connector completion.** In
  `game-client/crates/max_core/src/production/manager_production.rs`, `spawn_new_unit` no longer
  clears the completed connector's constructor complex or calls `update_connectors` a second
  time. `spawn_unit` already runs one `UnitsManager_UpdateConnectors`; the old reset leaked a
  phantom complex and overcounted `buildings`. The saved legacy counters in `save4.dta` are still
  reproduced as loaded (§5.3); the economy uses member units, and the leak no longer grows live.
- **Tests.** Unit:
  `complex::tests::reattaching_a_bridge_distributes_power_and_gold_across_the_complex`
  reproduces the save split, runs `update_connectors` on the bridge, and asserts the merged
  complex's power, fuel and gold. Integration:
  `connector_is_finished_without_an_exit_task` asserts the completed connector owns exactly one
  complex whose `buildings` counter grew by one.
- **`save4.dta` reproduction (local, gitignored).** Before the fix, `ANTIMSSL 207` was in complex
  1 and `CNCT_4W 164` in complex 6. After `update_connectors` on unit 207, the station 182, both
  mines (192, 257), both gold refineries (206, 210), the bridge 207 and the connector 164 share
  complex 1. With station 182, mines 192/257 and refinery 206 powered on, the recomputed cache is
  power **3**, gold **4**; the optimizer keeps both mines on.
- **Gates.** `cargo nextest run --profile ci`: 3793 passed, 28 skipped; `phase4_crc`,
  `phase5_ai_determinism` and `p7` CRC pins are unchanged. `cargo fmt --check` and the workspace
  clippy gate pass; all repository locks pass; all 26 QA scripts and all 20 golden checks pass.
