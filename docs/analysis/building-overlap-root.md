# Building overlap — root cause (save3.dta: GREEN EcoSphere over GoldRefinery)

Date: 2026-12-18. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game
data, `origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and
not modified.

Scope: the owner's `qa-uat/saves/save3.dta` — a GREEN `EcoSphere` (2×2) that overlaps a
GREEN `GoldRefinery` (2×2). The task is the **first cause** of why building-on-building
overlap is possible at all, not the cosmetic symptom.

Terminology (per `object-classifier.md` / `glossary.md`): "site" = the
`LRGTAPE`/`LRGCONES`/`LRGSLAB` decals of a mobile build; "tape" = `LRGTAPE`/`SMLTAPE`;
the "slab"/"foundation" = `LRGSLAB`/`SMLSLAB`; "complex" = a connected group of
stationary buildings sharing one `Complex` pool.

---

## 1. Dump — `qa-uat/saves/save3.dta`

Parsed with `max_core::save::SaveFile::parse` (the V70 reader), iterating
`SaveFile::units` / `SaveFile::header` / `SaveFile::message_logs`.

### 1.1 Header and team ownership

| field | value |
|---|---|
| file / header `save_name` | `qa-uat/saves/save3.dta` / `bxffddgdgd` |
| `turn_counter` | **115** |
| `player_team` | RED (team 0, `TeamKind::Player`) |
| `active_turn_team` | RED (team 0) |
| `team_type[1]` (GREEN) | **`Computer`** (the built-in AI) |
| `team_type[2]/[3]` | `None` |

**Who placed the two buildings: the AI.** GREEN is a `Computer` team, so both
structures were produced by the AI task system (`TaskManageBuildings` →
`TaskCreateBuilding`), not by a human player. **When:** the snapshot is at turn 115 of a
long-running match; the file name `save3.dta` does not equal the turn counter, so the
name is a slot/copy name, not a turn marker.

### 1.2 The two buildings and their footprints

`grid` is the north-west anchor of a 2×2 footprint (`UnitInfo::GetBounds`).

| unit | object | id | grid | footprint | hits | orders / state | complex |
|---|---|---|---|---|---|---|---|
| `EcoSphere` (`GREENHSE`) | 656 | 8445 | (65,13) | (65..67, 13..15) | 56 | Await / ExecutingOrder | `ComplexId(2)` |
| `GoldRefinery` (`COMMTWR`) | 657 | 8444 | (66,13) | (66..68, 13..15) | 56 | PowerOff / ExecutingOrder | `ComplexId(2)` |

Both are **complete** (full hits 56), unfolded, and members of the same complex. The two
2×2 footprints **intersect**: overlap cells are **(66,13) and (66,14)** — a two-cell
(one-column) overlap.

### 1.3 What stands on the footprint cells

Each building keeps its permanent `LRGSLAB` foundation (the tape and cones were removed
on completion, as normal):

| cell | occupants (unit / team / grid / size) |
|---|---|
| (66,13) | `LRGSLAB` 8437 (65,13, 2×2) + `LRGSLAB` 8423 (66,13, 2×2) + `EcoSphere` 8445 (65,13) + `GoldRefinery` 8444 (66,13) |
| (66,14) | `LRGSLAB` 8437 + `LRGSLAB` 8423 + `EcoSphere` 8445 + `GoldRefinery` 8444 |

The two **slabs themselves overlap** too (the two 2×2 foundations are offset by one cell).
Surface is `LAND` everywhere on both footprints.

### 1.4 Chronology (from the team object indices)

`UnitId = (team << 13) | object_index`, so the low 13 bits of the id give the team-local
creation order:

| object | id | object_index | meaning |
|---|---|---|---|
| `LRGSLAB` (66,13) | 8423 | 231 | **GoldRefinery site committed first** |
| `LRGSLAB` (65,13) | 8437 | 245 | EcoSphere site committed second |
| `GoldRefinery` | 8444 | 252 | GoldRefinery completed |
| `EcoSphere` | 8445 | 253 | **EcoSphere completed last** |

The GoldRefinery committed and completed **before** the EcoSphere, yet the EcoSphere's
site (65,13) overlaps the already-committed GoldRefinery site (66,13). The overlap was
therefore produced when the **second** plan (EcoSphere) was placed, not by the first.

---

## 2. Chain — how construction admits overlap

### 2.1 The three gates of a mobile build

A mobile building goes through three points in the port:

1. **Site selection** — `find_build_site_for_task`
   (`ai/tasks/create/create_building_site.rs:526-663`). Each candidate passes three
   independent full-footprint checks in the loop (`:619-626`):
   - `is_valid_building_site` (`:14-44`) — `Access_IsAccessible` for each of the 4 cells;
   - `site_is_free` → `site_is_free_except`
     (`production/site_geometry.rs:333-358`) — no non-allowed unit on any cell;
   - `is_safe_site` (`create_building_site.rs:183-300`) — every cell of the
     **construction map** is `<= AREA_FREE` (`:209-215`).
2. **Commit** — `create_building_begin` (`ai/tasks/create/create_building_work.rs:99-149`)
   re-runs `site_is_free_except` with `allowed = [builder + its own site utilities]`
   before issuing the build order.
3. **Placement** — `ProductionManager::spawn_new_unit`
   (`production/manager_production.rs:348-421`) resolves the tape cell and then:

   ```rust
   // manager_production.rs:422-429 (abridged)
   let Some(spawned) = self.state.spawn_unit(unit_type, team, cell, 0) else { ... };
   ```

   `spawn_unit` places the completed building at `cell` **with no footprint check at
   all**.

The invariant "a 2×2 footprint never intersects an existing building" is enforced only at
gates 1 and 2. Gate 3 — the single point where a building becomes permanent — performs
**no** check. This is hypothesis (b) of the brief: the building is placed on a cell that
already carries another building, and nothing refuses it.

### 2.2 Why the selection gate can miss an existing building

The selection gate is split across two **different representations of occupancy**:

- `site_is_free_except` reads the **live** `MapHash` (`state.units_at`), so it sees every
  placed unit, including a 2×2 building on all four of its cells.
- `is_safe_site` reads a **reconstructed construction map**
  (`build_area_map`, `site_marking.rs:162-224`), whose "existing buildings" come from
  `area_units` (`site_marking.rs:230-263`).

`area_units` deliberately **excludes** a building in
`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` (a completed building whose builder has not yet
left the site):

```rust
// site_marking.rs:249-256 (abridged)
if unit.orders == UnitOrder::Idle
    && matches!(unit.state, UnitOrderState::Store | UnitOrderState::BuildingReady)
{
    continue;   // ← not marked, invisible to is_safe_site
}
```

This is the concrete place where the invariant's "free from existing buildings" leg is
weakened (hypothesis (a) of the brief). The same `area_units` feeds `clear_building_areas`
(`site_marking.rs:461-480`), which is the port of the oracle's occupancy pass — see §3.

`site_is_free_except` compensates for most windows, but it is only as strong as the two
callers that use it (the selection loop and `create_building_begin`). A plan that reaches
gate 3 through a path that does **not** re-run it — a site pinned on load by
`resume_builder_construction` (`ai/tasks/build/lifecycle.rs:258-367`, which takes the
tape's grid as the site without re-searching, `:343-352`), or a plan created/committed
while the target was inside the `Idle/BuildingReady` window and then completed — is
committed on top of the other building by gate 3.

### 2.3 The plan-collision guard is present but not the last word

Two plans made in the same turn cannot normally pick the same cells: `manage_create_building`
(`ai/tasks/build/census.rs:188-199`) passes `planned_build_footprints`
(`create_building_plan.rs:20-41`, **all** `CreateBuilding` tasks) into the search, and
`site_is_free` rejects a footprint overlapping any of them
(`footprints_overlap`, `site_geometry.rs:257-260`). But that guard covers **plans**, and it
evaporates as soon as a plan finishes: once `create_building_finish`
(`create_building_work.rs:244-318`) removes the task, the building is protected only by
the two occupancy checks of §2.2 — and only `site_is_free_except` sees it during the
`Idle/BuildingReady` window. If the plan is instead re-pinned on load (§2.2), no
search runs at all. The plan-collision guard is therefore a symptom-level mitigation, not
the invariant.

---

## 3. Oracle — how the original guarantees non-overlap

The oracle has a **single** occupancy gate, and it is re-run at commit time.

### 3.1 `IsSafeSite` checks every cell of the footprint

```cpp
// taskmanagebuildings.cpp:753-759 (abridged)
for (site.x = site_bounds.ulx; site.x < site_bounds.lrx; ++site.x) {
    for (site.y = site_bounds.uly; site.y < site_bounds.lry; ++site.y) {
        if (construction_map[site.x][site.y] > AREA_FREE) {
            return false;                       // any occupied cell ⇒ refuse
        }
    }
}
```

The footprint is 2×2 for a `BUILDING` (`:743-746`). This is the invariant, verbatim: a
candidate is safe only if **all** footprint cells are `<= AREA_FREE`.

### 3.2 The construction map marks *every* existing building — unconditionally

`FindSite` (`taskmanagebuildings.cpp:892-924`) builds the map as
`MarkMiningAreas`/`MarkBuildingAreas` → `ClearBuildingAreas` → `ClearPlannedBuildings` →
`LimitBlockSize` → `EvaluateSite`.

`ClearBuildingAreas` marks the team's stationary units with **no order/state filter**:

```cpp
// taskmanagebuildings.cpp:308-317 (abridged)
for (auto it = UnitsManager_StationaryUnits.Begin(); ...; ++it) {
    if ((*it).team == m_team && (*it).GetUnitType() != CNCT_4W) {
        FillMap(construction_map, ..., AREA_BUILT_IN);   // ← includes ORDER_IDLE / BUILDING_READY
    }
}
```

`ClearPlannedBuildings` (`:352-484`) additionally marks every other committed plan
(`HasCommittedToSite()`, `:358-374`). `EvaluateSite` (`:839-890`) iterates only anchor
cells `marker < AREA_FREE` (`:850`) and calls `IsSafeSite` (`:853-854`).

The difference that matters: the oracle derives "occupied" from
`UnitsManager_StationaryUnits` (the whole stationary list), while the port derives it
from `area_units` (a filtered subset, §2.2). A completed-but-not-yet-exited building is
therefore an obstacle in the oracle and **not** an obstacle in the port's `is_safe_site`.

### 3.3 The site is re-validated whenever the builder has not committed

`TaskCreateBuilding::FindBuildSite` (`taskcreatebuilding.cpp:928-980`) re-runs the whole
`FindSite`/`EvaluateSite`/`IsSafeSite` chain via `manager->ChangeSite`. It is re-triggered
at the points that matter (`EndTurn` `SITE_BLOCKED`/`EVALUATING_SITE` `:639-654`, and —
the important one — after materials become available when the builder has **not** yet
committed):

```cpp
// taskcreatebuilding.cpp:822-827 (abridged)
case CREATE_BUILDING_STATE_GETTING_MATERIALS:
    if (CheckMaterials()) {
        if (manager && !HasCommittedToSite()) {
            FindBuildSite();                     // re-validate before committing
```

`HasCommittedToSite` (`:1458-1475`) is the commit marker: a plan is "committed" once it
reaches `MOVING_TO_SITE` (or carries subtasks/water platforms). Before that, the site is
re-derived from scratch against the full construction map. The commit itself
(`BeginBuilding`, `:192-284`) re-checks only the **anchor** cell
(`Access_IsAccessible(unit_type, m_team, site.x, site.y, …)`, `:202`), so in the original
the whole-footprint guarantee lives **entirely** in `IsSafeSite` + `ClearBuildingAreas` +
the re-run, never in the placement.

### 3.4 Placement anchors on the site decal, and assumes the invariant held

`UnitInfo::SpawnNewUnit` places the finished building on the site decal at the builder's
cell (`unitinfo.cpp:3529-3534`, `Access_GetConstructionUtility` →
`utility_unit->grid_x/grid_y`), with no footprint re-check — exactly like the port. The
original is correct only because §3.1–§3.3 make an overlapped site unreachable; the
four-cell accessibility helper `UnitsManager_IsAccessible` (`units_manager.cpp:4982-4990`)
is the same "all four cells passable" predicate, used by the **player** path
(`UnitsManager_IssueBuildOrder`).

---

## 4. Root cause (the invariant, not the symptom)

**The invariant "a 2×2 footprint never intersects an existing building" is enforced only
at the AI's site-selection and commit gates, and never at the placement gate
(`spawn_new_unit`, `production/manager_production.rs:422-429`). The oracle keeps that
invariant by re-running one full-footprint occupancy gate (`IsSafeSite`,
`taskmanagebuildings.cpp:753-759`) over a construction map that marks *every* stationary
building (`ClearBuildingAreas`, `:308-317`); the port splits the same gate into
`is_valid_building_site` + `site_is_free_except` + `is_safe_site`, and its `is_safe_site`
reads an occupancy map built from `area_units` (`site_marking.rs:230-263`), which excludes
`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` buildings that the oracle does not exclude.**

The consequence is structural, not a single bad line: a completed building that is still
awaiting its builder's exit is invisible to `is_safe_site`, the live-unit check
(`site_is_free_except`) is the only backstop, and a plan that reaches placement through a
path that skips that backstop — a load-time re-pin (`resume_builder_construction`,
`build/lifecycle.rs:343-352`) or a site that was valid at commit and then overlapped — is
committed by `spawn_new_unit` with nothing to refuse it. The `save3.dta` pair is the
accumulated residue of that gap over 115 turns (the same structural class as the
`save8.dta` flush-packed base in `ai-site-placement-root.md`, now surfacing as a literal
building-on-building overlap).

---

## 5. What to fix (by essence, not a hack)

1. **Enforce the invariant at placement.** In `spawn_new_unit`
   (`production/manager_production.rs:422`), before `spawn_unit`, verify the full 2×2
   footprint of `unit_type` contains no other stationary building (and no non-allowed
   unit). On violation, do not place silently: re-run `find_build_site_for_task` (or
   drop the stale order, mirroring the existing no-tape path at `:396-417`). This is the
   single safety net that makes every selection/commit gap non-fatal.

2. **Align `area_units` with `ClearBuildingAreas`.** Remove the
   `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` exclusion from `area_units`
   (`site_marking.rs:249-256`) for the `clear_building_areas` pass, so `is_safe_site`
   sees a freshly-completed building exactly as the oracle's
   `taskmanagebuildings.cpp:308-317` does. (If the exclusion was added to mirror
   "handover to the manager", keep it for the *spacing* half `mark_building_areas` only,
   never for the *occupancy* half `clear_building_areas` — the oracle already separates
   these two lists.)

3. **Stop pinning sites on load without re-validation.** In
   `resume_builder_construction` (`build/lifecycle.rs:343-352`), after re-deriving the
   site from the tape, run the same footprint-free check; an overlapped resumed site must
   be re-searched (or the plan aborted), not built on.

4. **Regression guards.** (a) a placement test: `spawn_new_unit` on a cell whose 2×2
   overlaps a complete building (including one in `Idle`/`BuildingReady`) must not place;
   (b) a selection test: a candidate overlapping an `Idle`/`BuildingReady` building is
   rejected by `is_safe_site`; (c) a load test: a builder whose saved tape overlaps an
   existing building is re-searched/aborted, not resumed on it. Re-run the
   `phase5_ai_determinism` pins and the `ai-build`/`production`/`ai-turn` suites; the
   change is site selection + placement + load repair, so pins move only if a scenario's
   build plan changes.

The principle: the original never trusts a site that `IsSafeSite` did not just confirm,
and re-confirms it until the builder commits. The port should make `spawn_new_unit` the
final arbiter — a building must not be placed unless its whole footprint is free of
existing buildings — instead of relying on a selection-time gate that a drifted, re-pinned
or concurrently-completed plan can slip past.

## References

- Oracle: `taskmanagebuildings.cpp:199-259,261-318,320-350,352-484,503-588,590-636,
  638-685,687-729,731-837,839-890,892-924`; `taskcreatebuilding.cpp:192-284,639-696,
  735-867,928-980,1458-1475`; `units_manager.cpp:4982-4990`; `unitinfo.cpp:3529-3534`.
- Port: `ai/tasks/create/create_building_site.rs:14-44,183-300,526-663`;
  `ai/tasks/create/site_marking.rs:162-224,230-263,461-480`;
  `ai/tasks/create/create_building_plan.rs:20-70`;
  `ai/tasks/create/create_building_work.rs:99-149`;
  `ai/tasks/build/census.rs:98-210`; `ai/tasks/build/lifecycle.rs:258-367`;
  `production/site_geometry.rs:257-260,333-358`;
  `production/manager_production.rs:348-429`.
- Prior analyses: `ai-site-placement-root.md` (save8, same structural class),
  `owner-bugs-2026-12-14b.md` (save4 double-deploy), `constructor-site-root-cause.md`
  (save5), `build-site-placement-oracle.md`.
