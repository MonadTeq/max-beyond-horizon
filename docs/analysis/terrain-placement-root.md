# Terrain placement & base connectivity — root cause (Q-AI-GUI-02)

Date: 2026-12-18. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth: **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"; read
only), the Interplay Oracle for cross-checks. The oracles were not modified.

Scope: two owner defects observed on the real in-game AI match documented in
`docs/qa/ai-vs-ai-gui-2026-12-18.md` (the `plugin.bt-tree` reference driver, "The
Cooler" / `SNOW_4`, turn 1→101):

1. A **Light Vehicle Plant** (a ground `BUILDING`, `land_type = LAND`) stands **on a
   water cell**.
2. The **base is disconnected**: GREEN's two connector sites (`SmallCones`/`SmallTape`
   at `(75,71)` and `(75,68)`) are stuck since turns 3 and 23 and never complete, so
   every factory is a one-member complex and production never starts
   (Q-AI-GUI-01/02).

---

## 1. Relief — why a ground building ends up on a water cell

### 1.1 The AI site selection does check surface (the owner's premise is half-right)

The built-in AI (`max_core`) site search checks terrain in **one** of the two gates:

- `is_valid_building_site` (`ai/tasks/create/create_building_site.rs:14-44`) walks the
  2×2/1×1 footprint and calls `access::is_accessible(...,
  ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS)`. The surface check is inside
  `is_accessible` (`access/passability.rs:53-222`), final gate at `:216`:

  ```rust
  if props.land_type & surface == 0 { result = 0; }
  ```

  `LIGHTPLT` carries `land_type = 0x1` (`access/unit_types.rs:149`), so on a raw
  `WATER` (`0x2`) or `COAST` (`0x4`) cell `0x1 & surface == 0` → impassable → the site
  is rejected. `find_build_site_for_task` calls `is_valid_building_site` at
  `create_building_site.rs:623`.

- `is_safe_site` (`create_building_site.rs:183-300`, the port of
  `TaskManageBuildings::IsSafeSite`) **does not** check surface at all: it only reads
  construction-map markers (`area.marker(...) > AREA_FREE`, `:209-215`), the ring-walk
  enclosure (`:217-265`) and the perimeter exit (`:267-291`). The port's `AreaMap`
  initializes every cell to `AREA_FREE` (`site_marking.rs:91-95`) and does **not** mark
  water/coast/air — a documented simplification (`site_marking.rs:32-34`: "the port's
  accessibility check rejects unusable terrain on the footprint"). The
  `AREA_WATER_BLOCKED`/`AREA_WATER_RESERVED` constants exist (`site_marking.rs:60-63`)
  but are never written.

So in the built-in AI the two gates are always paired (`is_valid_building_site` at
`:623` + `is_safe_site` at `:625`), and the surface check in the first gate makes the
second gate's missing surface check latent, not active.

The reference driver (`max_drivers`, the one actually playing Q-AI-GUI-02) checks
terrain independently and correctly for building sites: `flat_site` /
`flat_for_search` require `is_land` on every footprint cell
(`bt/heuristics/geometry.rs:605-614`, `bt/heuristics/scoring.rs:177-192`;
`is_land` = `byte & 0x01`, `geometry.rs:392-401`), and the factory comment
(`bt/tree.rs:325-326`) confirms the tree's site search is **land-only**.

### 1.2 The water plant is the QA fixture, placed without a surface check

The concrete `LightVehiclePlant` "on water" in this scenario is **not** an AI site
selection at all — it is the QA fixture that `docs/qa/ai-vs-ai-gui-2026-12-18.md` §1.2
spawns to keep the survival rule from ending the match:

```text
qa/scripts/ai-vs-ai-gui.qa:59-60
spawn at 36 38 LightVehiclePlant
spawn at 73 68 enemy LightVehiclePlant
```

`spawn at X Y` → `QaRunner::spawn_at` (`max_app/src/qa/runner/spawn.rs:206-256`) checks
only two things per footprint cell: the cell is inside the map (`:236-241`) and the cell
is empty of units (`:242-247`). There is **no surface/`land_type` check**, so a water or
coast cell is accepted exactly like land. `spawn_unit` then places the 2×2 plant
(`:252-255`) with no terrain gate.

The same gap is present, as a defense-in-depth hole, in the engine's placement tail:
`deploy_construction_site` (`production/construction_site.rs:402-479`) lays the
tape/cones with no surface validation, and `spawn_new_unit`'s placement gate
`site_is_free_except` (`production/site_geometry.rs:333-358`) checks only units, not
surface. Both are safe only because the AI site search already rejected water; a
placement path that skips the search (the QA `spawn at`) drops straight through.

---

## 2. Connectivity — why the connector chain stalls

### 2.1 The engine completes a connector only when it is paid

A mobile builder (Engineer/Constructor) pays raw material **from its own `storage`**
each turn it is building (`game/economy.rs:284-349`):

- `update_production` charges `cost = cargo_raw_consumption_rate(builder, build_rate)`
  (`:339`); for an Engineer `rate = 2` (`victory/consumption.rs:16`).
- When `storage < cost`, the turn is marked `build_paused = true` (`:345`).
- `charge_units` (`production/manager_production.rs:25-175`) records a paused mobile
  builder (`:102-114`); `spawn_units` skips it (`:188`), so `build_time` never advances
  and `spawn_new_unit` (`:348-659`, connector branch `:537-605`) is never reached.

`CNCT_4W` is a 1-turn build (`unit_values_tables.in:32-33`, `turns: 1`), so it needs
only `2` raw to complete — but it needs **some** raw.

### 2.2 The driver's connector branch never supplies that raw

The reference driver (`max_drivers`) supplies materials for a building, but **not** for
a connector:

- `build_building` (`bt/tree/construction.rs:313-442`) calls `supply_builder(...)` at
  `:363-367` before `walk_or_build` — the port of the oracle's
  `TaskCreateBuilding::CheckMaterials` → `TaskGetMaterials`
  (`taskcreatebuilding.cpp:1033-1086`).
- `reconnect_building` (`bt/tree/construction/connection.rs:159-184`) and the shared
  `walk_or_build` tail (`construction.rs:458-514`) issue `ORDER_BUILD` for
  `CNCT_4W` **without** `supply_builder`.

So a connector assigned to an engineer with empty storage is issued `ORDER_BUILD` with
`build_time = turns(Connector) = 1` (`construction.rs:470`); `start_building` →
`deploy_construction_site` lays the `SmallTape`/`SmallCones`
(`unit_order/build.rs:34-80`, `production/construction_site.rs:402-479`); then
`update_production` marks the build `build_paused` every turn and the connector never
completes. The site decals stay, the engineer stays stuck in `ORDER_BUILD`
(`is_building` is true, so the driver never re-tasks it), and the detached factory never
joins the base complex.

The empty engineer is not a rare edge: the strategy's extra Engineers are landed with
`cargo = 0` (`ai/supplies.rs:85-118`, `add_unit_to_team_mission_supplies(..., supplies
= 0, ...)`) and `deploy.rs:605-632` writes `storage = supply.cargo`; only the
`DEFAULT_MISSION_LOADOUT` Engineer carries 20 raw (`deploy.rs:118-131`). The regression
test `an_engineer_connects_a_structure_that_is_still_building`
(`max_drivers/tests/bt_training.rs:9652-9707`) has to hand-set `engineer.storage = 60`
(`:9689`) precisely because the connector branch does not supply the builder — the
building branch supplies, the connector branch does not.

---

## 3. Oracle — the terrain and material contracts

### 3.1 Terrain (`taskcreatebuilding.cpp`)

The oracle validates a building's surface **at build time**, not inside `IsSafeSite`:

- `TaskCreateBuilding_DetermineMapSurfaceRequirements` (`taskcreatebuilding.cpp:1554-1615`)
  walks the footprint's `Access_GetModifiedSurfaceType` and returns `0` (unbuildable),
  `1` (buildable), or `2` (needs a water platform/bridge). For a land building on
  water/coast it returns `2` (`:1600-1605`), not a hard refusal — `RequestWaterPlatform`
  (`:982-1031`) then lays `WTRPLTFM`/`BRIDGE` under the footprint and `BuildBoardwalks`/
  `BuildBridges` (`:1105-1395`) attach the approach.
- `TaskCreateBuilding::Execute` aborts when the requirement is `0` (`:752-777`);
  `BeginBuilding` re-checks `Access_IsAccessible(unit_type, ..., site, ...)` and aborts
  on `0` (`:202`, `:272-275`).
- `TaskManageBuildings::IsSafeSite` (`taskmanagebuildings.cpp:731-837`) is the
  **construction-map** gate only (`construction_map[...] > AREA_FREE`, `:753-759` +
  ring walk); it does **not** look at surface — the surface is the separate
  `DetermineMapSurfaceRequirements`/`Access_IsAccessible` contract.

Net: the oracle never lets a ground building stand on a bare water/coast cell — it is
either fully land, or a platform/bridge has been laid first.

### 3.2 Materials (`taskcreatebuilding.cpp`)

`TaskCreateBuilding::CheckMaterials` (`taskcreatebuilding.cpp:1033-1086`) runs for
**every** construction including `CNCT_4W`: if `builder->storage < resource_demand`
(`:1066-1078`) it appends `TaskGetMaterials`, so a builder never starts a build it
cannot pay. The driver's `supply_builder` is that step; it is missing from the
connector branch (§2.2).

---

## 4. Root cause (the invariant, not the symptom)

1. **Relief.** The water `LightVehiclePlant` is not an AI site-selection defect. The AI
   (both `find_build_site_for_task` via `is_accessible`, and the driver's `flat_site`)
   correctly rejects water/coast. The plant is placed by the QA fixture `spawn at`
   (`qa/runner/spawn.rs::spawn_at`), which never validates surface. The invariant is
   therefore broken at the **placement command boundary**, not at site selection:
   a placement must verify the footprint surface against the type's `land_type`
   (`Surface::LAND` for a ground building; water/coast forbidden unless a platform has
   already modified the cell), exactly as `DetermineMapSurfaceRequirements` +
   `Access_IsAccessible` do in the oracle.

2. **Connectivity.** The driver's connector branch orders `CNCT_4W` without the
   material-supply step that the building branch performs, so a connector assigned to an
   empty Engineer is `build_paused` forever and never completes — the `SmallTape`/
   `SmallCones` site stays and the base stays split. The invariant is the oracle's
   `CheckMaterials`/`TaskGetMaterials`: **a builder must be able to pay for a build
   before it is ordered** — applied to connectors too, not only to buildings.

The two symptoms converge in the same observable (Q-AI-GUI-01/02): because the connector
never finishes, the fixture/factory plant stays a one-member complex, so no factory can
draw from the base pool and production is 0.

---

## 5. What to fix (by invariant, not a hack)

1. **Surface at the placement boundary.** Add a `land_type`-vs-surface check to
   `QaRunner::spawn_at` (and, as defense-in-depth, to `deploy_construction_site` /
   `spawn_new_unit`'s placement gate): a ground `BUILDING` requires every footprint cell
   to be `Surface::LAND` (or already platform-modified to land); water/coast are
   refused unless the type's `land_type` allows them. This mirrors
   `DetermineMapSurfaceRequirements` + `Access_IsAccessible`. Do **not** weaken the AI
   site search — it already enforces this and the simplification in
   `site_marking.rs:32-34` is acceptable while `is_valid_building_site` stays paired
   with `is_safe_site`.

2. **Supply materials for connectors.** Move `supply_builder` into the shared
   `walk_or_build` tail (or call it from `reconnect_building` for `CNCT_4W` before
   issuing `ORDER_BUILD`), so a connector, exactly like a building, is only ordered once
   the builder carries the raw it will spend (`cargo_raw_consumption_rate(builder, 1) ×
   turns`). This restores the oracle's `CheckMaterials`/`TaskGetMaterials` for the
   connector chain.

3. **Regression guards.**
   - (a) `spawn at` on a water/coast cell for a ground `BUILDING` is refused; the same
     cell on `Surface::LAND` is accepted.
   - (b) a connector build ordered by an empty Engineer either completes (after a
     supply transfer) or is never ordered — never a `build_paused` connector whose
     `SmallTape`/`SmallCones` outlive the builder.
   - (c) an AI-vs-AI run on "The Cooler" asserts that every factory ends in the primary
     complex (or a `CNCT_4W` chain to it is actively completing), not a singleton
     complex with stuck site decals.

## References

- Oracle: `taskcreatebuilding.cpp:1554-1615` (`DetermineMapSurfaceRequirements`),
  `:202`/`:272-275` (`Access_IsAccessible`), `:752-777` (`Execute`), `:982-1031`
  (`RequestWaterPlatform`), `:1033-1086` (`CheckMaterials`/`TaskGetMaterials`);
  `taskmanagebuildings.cpp:731-837` (`IsSafeSite`).
- Port (built-in AI): `ai/tasks/create/create_building_site.rs:14-44,183-300,526-663`;
  `access/passability.rs:53-222` (`:216` surface gate); `access/unit_types.rs:149`
  (`LIGHTPLT` `land_type 0x1`); `ai/tasks/create/site_marking.rs:32-34,60-63,91-95`.
- Port (reference driver): `bt/tree/construction.rs:313-442,458-514,526-604`;
  `bt/tree/construction/connection.rs:127-147,159-184,202-309`;
  `bt/heuristics/geometry.rs:392-401,605-614`; `bt/heuristics/scoring.rs:177-192`.
- Engine: `game/economy.rs:284-349` (`:345` `build_paused`),
  `production/manager_production.rs:25-175,180-238,348-659` (`:537-605` connector),
  `victory/consumption.rs:16`, `deploy.rs:118-131,605-632`, `ai/supplies.rs:85-118`.
- QA harness: `max_app/src/qa/runner/spawn.rs:206-256`, `qa/scripts/ai-vs-ai-gui.qa:59-60`.
- Prior analyses: `docs/analysis/water-platform-build-oracle.md`,
  `docs/analysis/ai-disconnected-base-oracle.md`,
  `docs/analysis/ai-site-placement-root.md`, `docs/qa/ai-vs-ai-gui-2026-12-18.md`.
