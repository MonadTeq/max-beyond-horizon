# Connected-sites oracle — build-site selection and split-reconnect (A2)

Author: Analyst (DeepSeek v4 Pro). Purpose: two oracle questions about how the
original AI relates building placement to the **complex** (the connected set of
buildings + connectors):

1. Does the original consider **connectivity with the complex** when it picks a
   BUILD SITE (`FindBuildSite`/`FindSpot`/`PlanNextBuildJob`/
   `IsViableMiningSite`), or is the site chosen only by resources / a free cell?
2. Does the original **repair** connectivity when a building/connector is
   destroyed — i.e. does the every-turn `ReconnectBuildings`
   (`taskconnectionassistant.cpp:37`) recompute from scratch when the complex
   SPLITs (destroyed connector → two components → order a new connector)?

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/taskmanagebuildings.cpp`,
  `taskcreatebuilding.cpp`, `taskconnectionassistant.cpp`, `game_manager.cpp`,
  `aiplayer.cpp`.
- Port: `game-client/crates/max_core/src/ai/tasks/build.rs`,
  `…/build/connection.rs`, `…/build/connection/route.rs`,
  `…/create/create_building_plan.rs`, `…/build/census.rs`.

## 1. Verdicts at a glance

| # | Question | Verdict |
|---|---|---|
| 1 | Connectivity to the complex is a BUILD-SITE selection factor | **No.** Site selection never tests connectivity. The only proximity factor is `-distance(site, building_site)` — distance to the **fixed initial base** anchor, not to the complex — and it applies only to non-mining buildings. Mining stations are chosen by resources alone. |
| 2 | Destruction of a connector that SPLITs the complex is repaired | **Yes.** `ReconnectBuildings` is a whole-board recompute every turn; a detached component's buildings fail the "already connected" check and a new connector chain is ordered to rejoin them. |

---

## 2. Q1 — is connectivity a BUILD-SITE selection factor?

### 2.1 The site-search chain

`TaskCreateBuilding::FindBuildSite` (`taskcreatebuilding.cpp:928-980`) does not
choose a location itself. It delegates to the manager — `manager->ChangeSite`
(`:940`) — and aborts outright for the two types whose cells are chosen by the
connection logic instead (`unit_type != CNCT_4W && unit_type != WTRPLTFM` gate
at `:937`; abort at `:971-975`). `ChangeSite` (`taskmanagebuildings.cpp:2754`)
routes RADAR → `FindSiteForRadar`, turrets → `FindDefenseSite`, everything else
→ `FindSite` (`:2766-2768`).

`FindSite` (`taskmanagebuildings.cpp:892-924`) builds a `construction_map`,
marks it, then delegates the actual choice to `EvaluateSite` (`:920`):

```text
MININGST → MarkMiningAreas   (:900-902, marking at :162-197)
else     → MarkBuildingAreas (:906-914, marking at :199-259)
→ ClearBuildingAreas (:917) → ClearPlannedBuildings (:918)
→ LimitBlockSize (:919) → EvaluateSite (:920)
```

`EvaluateSite` (`:839-890`) scans **every map cell** and keeps the maximum
`EvaluateSiteValue` among the cells that pass `IsSafeSite` (`:848-858`).

### 2.2 What each function actually scores

`EvaluateSiteValue` (`taskmanagebuildings.cpp:590-636`) is the whole scoring
model:

- **MININGST** (`:593-612`): `raw + gold + fuel` from the resource survey, plus
  demand bonuses. **No distance, no connectivity.** Resources only.
- **everything else** (`:614-633`):
  `cargo_total = -Access_GetApproximateDistance(site, building_site)` (`:617`),
  then penalties `-2000`/`-3000`/`-1000` for water-blocked / water-reserved /
  reserved markers (`:620-632`). The single proximity term is distance to
  `building_site`, a **fixed anchor**.

`building_site` is set **once**, in the constructor
(`taskmanagebuildings.cpp:104-107`) from the manager's `site` argument, and is
never updated (grep: only `:106` assigns, `:617`/`:2650` read). The manager is
created by `AiPlayer::FindManager` with the position of the first building it
receives (`aiplayer.cpp:2178`, called from `AddBuilding` `:68` with
`unit->grid_x/grid_y`). So `building_site` is the **initial base**, not the
current complex.

The surrounding marking only spaces buildings, it never checks connectivity:

- `MarkMiningAreas` (`:162-197`) fills a **10-tile** `AREA_BLOCKED` radius around
  every existing building (`:174`) and reserves ore cells (`:188-189`). Effect:
  keep the next mining station away from other buildings — spacing, not
  connection.
- `MarkBuildingAreas` (`:199-259`) fills `AREA_RESERVED` corridors
  (`area_expanse` 4 or 10) around existing buildings (`:215-218`) plus the
  immediate `AREA_BLOCKED` offsets (`:240-243`). Effect: nudges the next
  building away from existing footprints — spacing, not connection.
- `IsViableMiningSite` (`:687-729`) checks a rectangle for cargo ≥ 8 and free
  cells (`:699-723`); it is a guard inside `IsSafeSite` (`:818-820`) so a
  non-mining building does not occupy a viable ore spot. Resources / free cell,
  not connectivity.
- `IsSafeSite` (`:731-837`) checks a free footprint, the boundary markers and
  danger; no reachability test.
- `PlanNextBuildJob` (`:1011-1218`) decides **what** to build (type + priority
  ordering, then `CreateBuilding`), not **where**; it contains no location or
  connectivity logic.
- `GameManager_FindSpot` (`game_manager.cpp:4763-4803`) is not AI site selection
  at all — it is a spiral search for **alien derelict** placement that avoids
  team starting positions (squared distance < 256, `:4780-4784`) and air cells
  (`:4790-4793`). No base/complex proximity (the opposite: it moves away from
  starting positions).

### 2.3 Verdict

**No.** The original never tests whether a candidate build site is connected (or
connectable) to the complex. The only proximity term is
`-distance(site, building_site)` (`taskmanagebuildings.cpp:617`), which is
distance to the **fixed initial base**, applied to non-mining buildings only;
mining stations are placed purely by resources (`:593-612`) with a 10-tile
clearance from other buildings (`:174`). Connectivity is *deferred*: the site is
chosen first, and the connection assistant attaches the new building afterwards
(§3).

### 2.4 What to port / add

- **Do not add** a connectivity gate to site selection — it is absent from the
  oracle, and adding one would diverge (the oracle's contract is "place, then
  connect").
- The weak proximity the oracle *does* have is the `-distance(site,
  building_site)` anchor (`:617`). The port already reproduces this behaviour
  through `find_build_site_for_task`
  (`create_building_plan.rs:71-97`, a radius-8 scan around the manager's
  `building_site` — `census.rs:26-29,105,180` — scored `ore×1000 − distance`),
  so non-mining buildings cluster near the base like the oracle.
- **Closed 2026-12-16 (Developer).** The spacing marking is now ported:
  `MarkBuildingAreas` / `MarkMiningAreas` (`taskmanagebuildings.cpp:162-259`, the
  `AREA_RESERVED`/`AREA_BLOCKED` corridors and the 10-tile mining clearance) live in
  `ai/tasks/create/site_marking.rs` and the generic site search accepts only the
  marked candidate anchors (`EvaluateSite`, `:850`).
- **Closed 2026-12-17 (Developer).** The exit/access half of `FindSite` is ported
  too: `ClearPathways` (`:320-350`), `LimitBlockSize`/`ClearBlocks` (`:486-588`)
  with the per-block `SiteMarker` flood fill, and the `IsSafeSite` ring/usable-
  perimeter/`IsViableMiningSite` checks (`:731-837`). The mine is scored on its
  own 2×2 footprint (`Survey_GetTotalResourcesInArea(site, 1)`, `:593-600`) and
  gated by `IsFavorableMiningSite` (`:638-685`) with the manager's
  `cargo_demand`; the oracle's demand term stays unported as a score, but the
  gate enforces the demanded resource. The oracle's water/coast/air terrain
  conversion of `ClearPlannedBuildings` remains unported; the port's
  accessibility and free-cell checks stand in for it.
- **Builder proximity (2026-12-17, Developer — owner decision).** The oracle keeps
  scoring the fixed base anchor (`EvaluateSiteValue`, `:617`); the port additionally
  keeps the construction site within the search radius of the **assigned builder**.
  When the builder stands farther than the radius from the planned site, the search
  re-anchors on the builder's cell, requires the candidate to be reachable from it
  (a flood fill, like the following move path), and falls back to an unmarked free
  cell near the builder when no marked placement band is there (a mining station
  still needs its deposit reserve). A site already inside the radius is left
  untouched. The change lives in `ai/tasks/create/create_building_site.rs`; the
  spacing marking and the connected-site bonus still apply. The phase-5 pins do not
  move: their builders stay inside the radius (the mine/plant routes are unchanged).

---

## 3. Q2 — how the original repairs connectivity on destruction

### 3.1 The per-turn recompute

`TaskConnectionAssistant::BeginTurn` (`taskconnectionassistant.cpp:37`) calls
`manager->ReconnectBuildings()` **every turn** — there is no event-driven hook
on unit death; `TaskManageBuildings::RemoveUnit` only drops the unit from the
list (`taskmanagebuildings.cpp:2356`).

`ReconnectBuildings` (`taskmanagebuildings.cpp:2441-2519`) is a **full recompute
from scratch**, not an incremental patch:

1. Fresh `AccessMap` from the live world (`:2446`).
2. `MarkBuildings` (`:2449`, body `:1727-1810`) re-marks every **live** built
   square `MARKER_BUILT_SQUARE` and every active construction square
   `MARKER_CONSTRUCTION_SQUARE`, and the connectors by their cell (`:1793-1807`).
   A destroyed connector/building is simply absent from `units`/`tasks`, so it is
   not marked. It also picks the flood anchor `site` — the mining station of the
   largest complex, else the first building (`:1744-1750`, `:1753-1757`).
3. `MarkConnections(access_map, site, MARKER_BUILT_SQUARE)` (`:2452`, body
   `:1812-1910`) flood-fills from the anchor and marks only that connected
   component `MARKER_CONNECTED_SQUARE` (`:1843-1848`).
4. The construction pass (`:2454-2473`) flood-fills active-construction squares
   that touch a connected square.
5. For every finished building (`:2477-2490`) and every active construction
   task (`:2492-2506`) that is not a connector/platform/bridge/static weapon —
   `ReconnectBuilding` (`:2063-2132`), which returns immediately if the
   footprint's top-left is already `MARKER_CONNECTED_SQUARE` (`:2072-2074`) and
   otherwise calls `ConnectBuilding` (`:1982-2061`) on the footprint and edge
   cells (`:2076-2129`).
6. `ConnectBuilding` ray-marches four directions via `GetConnectionDistance`
   (`:1922-1980`); when the nearest connected square is reachable it orders
   connector cells with `UpdateConnectors` (`:1912-1920`) →
   `MakeConnectors` (`:1352-1381`, a `TaskCreateBuilding(CNCT_4W, site)` per
   cell, `:1375-1378`).

### 3.2 Split behaviour (destroyed connector → two components)

When a connector is destroyed the complex SPLITs into two components. On the
next `BeginTurn`:

- `MarkBuildings` rebuilds the board without the dead connector, so the two
  components are no longer joined by any marked cell.
- `MarkConnections` floods from the anchor and marks **only the anchor's
  component** as `MARKER_CONNECTED_SQUARE`. The buildings of the other component
  stay `MARKER_BUILT_SQUARE`.
- `ReconnectBuilding` therefore does **not** hit the "already connected"
  early-out (`:2072-2074`) for those buildings, so `ConnectBuilding` finds the
  shortest path back to the connected set and orders a **new connector chain**
  to rejoin the two components.

So yes — the split is detected and repaired by the same whole-board recompute
that runs every turn; no special "split" branch is needed.

### 3.3 Verdict and nuances

**Yes.** The original repairs a connector-loss split by recomputing the connected
component every turn and ordering new connectors for every detached building
(`taskmanagebuildings.cpp:2441-2519`, driven by `taskconnectionassistant.cpp:37`).

Nuances (do not treat as defects, but record them):

- It is **turn-based**, not instant: the repair is ordered at the start of the
  next turn, not at the moment of destruction (`RemoveUnit` `:2356` does nothing
  but forget the unit).
- It heals by laying a **new** connector chain to the anchor component, not by
  restoring the destroyed connector's exact cell.
- The anchor is "mining station in the largest complex, else first building"
  (`:1744-1750`). Either way the two components get joined; the anchor choice
  only decides *which* side is treated as "already connected".

### 3.4 What to port / add

- **Already ported.** `build/connection.rs` reproduces the whole pass —
  `reconnect_buildings` (`:176-231`, mirroring `taskmanagebuildings.cpp:2441`),
  `mark_buildings` (`:273-347`), the stack flood fill that replaces the recursive
  `MarkConnections`, and `route.rs` `reconnect_building`/`connect_building`/
  `get_connection_distance`/`update_connectors` (`route.rs:82,149,389,462`). The
  split-reconnect behaviour is therefore present on the port side.
- **Close with a test.** Add an integration/golden test in `tests/` (not `src/`):
  build a base, destroy the one connector that joins two complexes, run the
  manager's next turn, and assert `ReconnectBuildings` orders a `CNCT_4W` chain
  that re-joins the detached component (and that the detached building returns
  to the connected set only after the connector finishes, matching
  `crate::complex::update_connectors`).
- **Minor anchor divergence to note.** The port picks "first mining station,
  else first building" (`connection.rs:292-295`); the oracle tracks the
  **largest mine complex** (`:1744-1750`). Functionally equivalent for a single
  base (any member of the base component yields the same connected set — the
  port's own comment, `connection.rs:269-272`), but flag it for the bit-for-bit
  cross-check.
