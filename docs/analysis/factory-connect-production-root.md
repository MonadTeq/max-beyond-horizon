# Factory connect & production — root cause (separate complexes + produce=0 after the connector fix)

Date: 2026-12-18. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (original game data,
`origins/max-original/*`), then **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line").
The oracles were read only and were not modified. The observed run is the BT driver
(`plugin.bt-tree`, `game-client/crates/max_drivers/`), recorded in
`docs/qa/ai-vs-ai-gui-2026-12-18-fix.md`; its artifacts are
`qa/out/ai-vs-ai-gui-2026-12-18-fix/{summary.txt,log.md}`.

Scope: after the materials-deadlock fix (`fcf6e7e9`), the connector orders themselves
complete, but the factories stay in **separate complexes** (RED `Light Vehicle Plant #37`
complex 3, `Air Units Plant #283` complex 5, `Heavy Vehicle Plant #295` complex 1; GREEN
`Heavy Vehicle Plant #8479` complex 3, `Air Units Plant #8491` complex 4) and every factory
reports **`produce=0`** with an **empty queue** and `paused=false`. This document records the
connector-chain ranking that leaves the factories single, the production gate that keeps
`produce=0`, and the one invariant to fix.

Terminology (per `object-classifier.md`/`glossary.md`): "complex" = the connected group of
stationary buildings/connectors sharing one `Complex` pool (`raw`/`fuel`/`gold`/`power`);
"connector" = `CNCT_4W`; `LIGHTPLT`/`LANDPLT`/`AIRPLT` = the light / heavy / air plant;
"produce=0" below means **no `ORDER_BUILD` was ever issued to any factory** (empty queue),
not a paused build.

## Summary

| Aspect | Oracle rule (Klei, file:line) | What actually runs (BT driver) | Verdict |
|---|---|---|---|
| Connector plan is a **full orthogonal chain** ordered in **one pass**, building by building in list order | `taskmanagebuildings.cpp:2441-2519`, `:1982-2061` | one `CNCT_4W` per tick, greedy **nearest-first** (Chebyshev), no factory priority | fidelity gap — §1 |
| Connector merge is **orthogonal** for a 1×1 `CNCT_4W` | `units_manager.cpp:2051` (`UpdateConnectors`; port `complex.rs:560-710`, non-quad sets 4 dirs only) | ranking metric is **Chebyshev 8-neighbour** (`heuristics/geometry.rs:20-39`) | metric mismatch — §1.3 |
| Unit production needs the factory's **own complex** `material > 10 && fuel > 10` | `taskattackreserve.cpp:136-164` (`:139`) | `tree.rs:209-225` (`FACTORY_MATERIAL_FLOOR = 10`) | faithful gate, unreachable floor — §2 |
| `produce=0` = split complex (mine complex has no producer, factory complex no raw) | `production_manager.cpp:729-774`, `access.cpp:912-934` | confirmed, but a **second, independent blocker** (fuel floor) is also hit | two layers — §2.2 |

---

## 1. CHAIN — why `ReconnectBuildings`/`CNCT_4W` leaves the factories single

### 1.1 The oracle: full path, list order, no distance ranking

`TaskManageBuildings::ReconnectBuildings` (`taskmanagebuildings.cpp:2441-2519`):

1. Fresh `AccessMap` from the live world (`:2446`).
2. `MarkBuildings` (`:2449`, body `:1727-1810`) marks every live built square
   `MARKER_BUILT_SQUARE`, every active construction `MARKER_CONSTRUCTION_SQUARE`, and the
   connectors by cell (`:1793-1807`). It also picks the flood **anchor** — "the mining
   station of the largest complex, else the first building" (`:1744-1750`, `:1753-1757`).
3. `MarkConnections(anchor, MARKER_BUILT_SQUARE)` (`:2452`, body `:1812-1910`) flood-fills
   the anchor's connected component as `MARKER_CONNECTED_SQUARE`.
4. The construction pass (`:2454-2473`) floods active-construction squares that already
   touch a connected square.
5. For every finished building and every active construction **not** a
   connector/platform/bridge/static weapon (`:2477-2506`), `ReconnectBuilding`
   (`:2063-2132`) → `ConnectBuilding` (`:1982-2061`).
6. `ConnectBuilding` ray-marches four **orthogonal** directions via
   `GetConnectionDistance` (`:1922-1980`) and, for the shortest reach, orders a `CNCT_4W`
   at the endpoint through `UpdateConnectors` (`:1912-1920`) → `MakeConnectors`
   (`:1352-1381`). Its `do … while (is_site_found)` loop (`:1997-2058`) orders **one cell
   per iteration until the chain reaches the connected set**, so the whole path is planned
   **in full in a single pass**; the builders execute those cells over the following turns.

Two properties matter here. First, the pass iterates the manager's `units` list in **list
order (creation order)** — a factory built later is reconnected later, but it **is**
reconnected; there is no distance ranking and no "nearest first". Second, the pass is run
**every turn** (`TaskConnectionAssistant::BeginTurn`, `taskconnectionassistant.cpp:37`), so
a gap is re-planned until every non-ignored building is a member of the anchor complex.
`CNCT_4W` is `TASK_PRIORITY_BUILDING_CONNECTOR = 0x0800` (`task.hpp:120`) — more urgent than
power/habitat/radar/heavy plant, less urgent than the first mine/light plant.

### 1.2 The BT driver (the actual runtime): greedy nearest-first, one cell per tick

The observation runs `plugin.bt-tree`, which reimplements the pass in
`max_drivers/src/bt/tree/construction/connection.rs` ("the oracle's
`TaskConnectionAssistant` direction, without its full `AccessMap`", module header). The
relevant pieces:

- `primary_complex` = the complex with the **most** own stationary buildings (lowest id on
  a tie), `tree/conditions.rs:259-279`.
- `station_detached` = any own stationary non-connector building outside that complex,
  `tree/conditions.rs:286-297`.
- `connector_builder_available` = a free builder that can place a connector,
  `connection.rs:127-133`.
- `reconnect_building` picks the **lowest-id free builder**, then `connector_site`,
  `connection.rs:159-184`.
- `connector_site` (`connection.rs:202-309`) is the ranking:

  1. `target_cells` = footprint cells of **every** detached own building **and** every
     unconnected construction plan (`:209-229`) — a factory is one entry among mines,
     storages, habitats and sites, with **no factory priority**.
  2. `connected_cells` = footprint cells of the primary complex.
  3. For every free cell in the Chebyshev **ring 1** of a connected cell (`:287-306`), the
     distance is `min over targets chebyshev(target, cell)`; the cell with the smallest
     `(distance, x, y)` wins.

So the driver orders **one `CNCT_4W` per tick toward the Chebyshev-nearest detached target**
— not the full path, not list order, and with no notion that a factory is more important
than a mine or a storage. The branch sits at `builder.rs:354` (`base_connection_branch`,
priority 4c) and the advance pass at `builder.rs:491` (11b), but the leaf is still guarded by
`connector_builder_available`, i.e. it competes with every other build order for a free
builder.

### 1.3 Why LVP/Air/Heavy stay single — evidence and two concrete defects

The final state (`qa/out/.../log.md` "Final state", turn 101):

- RED: `complex 2` = primary (11 members, `raw=37 fuel=2 power=0`);
  `LVP #37` → `complex 3` (1 member); `HVP #295` → `complex 1` (3 members);
  `Air #283` → `complex 5` (1 member).
- GREEN: `complex 2` = primary (14 members); `HVP #8479` → `complex 3` (1);
  `Air #8491` → `complex 4` (1).

The connector **orders** do not simply stop — the chain **stalls**. RED completes six
connectors (turns 3–15: `(39,41)`, `(37,41)`, `(37,40)`, `(41,41)`, `(42,42)`, `(42,41)`),
then orders a seventh at `(36,41)` on turn 18 which **never completes**: its
`SmallTape #217`/`SmallCones #216` decals are still present at turn 101 and `Engineer #18`
re-issues `move → (36,41)` every turn for the rest of the match (`log.md` turn 18 → turn
101). GREEN completes seven connectors (turns 5–27) and then hits the same stall on a
`(75,72)` connector that is re-ordered but never built. So the chain stops extending toward
the factories before it ever ranks them.

Two concrete defects, both confirmed in source:

1. **No factory priority.** A factory is ranked by Chebyshev distance to the *nearest*
   detached target exactly like any mine/storage/habitat (`connection.rs:293-303`). Because
   the base keeps placing nearer structures (mines, storages, turrets, habitats, plants),
   the greedy walk keeps serving nearer targets and the far fixtures never win the
   `min(distance)` comparison. The oracle has no such competition: it plans a full path to
   **each** building in list order every turn.

2. **Metric mismatch (ranking ≠ merge).** The ranking uses the Chebyshev **8-neighbour**
   ring and distance (`heuristics/geometry.rs:20-39`; `blackboard::chebyshev`), but a 1×1
   `CNCT_4W` merges only **orthogonally**: `update_connectors` sets only
   `NORTH_LEFT`/`SOUTH_LEFT`/`EAST_TOP`/`WEST_TOP` for a non-quad structure
   (`complex.rs:603-672`), the diagonal bits being `is_quad()`-only
   (`complex.rs:628-650, 674-696`). Consequence, visible in the run: the RED fixture
   `Light Vehicle Plant #37` sits at `(43,43)` and the chain placed `Connector #202` at
   `(42,42)` (turn 14) — Chebyshev distance 1 to the plant, so the driver considered the
   target "reached", but `(42,42)` is **diagonal** to the plant's top-left and a 1×1
   connector does not merge diagonally. The plant stays `complex 3` even though the chain
   stopped one cell away; the one cell that would have merged it (`(43,42)`, orthogonally
   north of the plant) was never ordered.

Both defects have the same effect: the chain **converges to "near" a factory but not to
"merged with" it**. This is compounded by the stall above — the next `CNCT_4W` after the base
ring (RED `(36,41)`, GREEN `(75,72)`) never completes, so the chain never advances far enough
to rank the fixtures, and the fixture stays a singleton forever.

---

## 2. PRODUCTION — why `produce=0` (empty queue, `paused=false`)

### 2.1 The gate: the factory's own complex must have `material > 10 && fuel > 10`

The oracle's unit-production entry point is `TaskAttackReserve::AddUnit`'s factory branch
(`taskattackreserve.cpp:136-164`): only when
`unit.GetComplex()->material > 10 && unit.GetComplex()->fuel > 10` (`:139`) does the AI roll
`GetFilteredWeightTable(INVALID_ID, 3)` and order a type through `TaskObtainUnits` →
`TaskCreateUnit` (`:140-162`). `TaskCreateUnit::WaitForMaterials` then funds the build from
the factory's **own complex** (`taskcreateunit.cpp:212-340`, `raw >= 10`).

The BT driver reproduces the gate verbatim:

- `FACTORY_MATERIAL_FLOOR: i16 = 10` (`tree/economy.rs:42`).
- `factories_needing_units` (`tree.rs:209-225`): a factory qualifies only if
  `build_list.is_empty() && parent_unit.is_none() && orders != Build` **and**
  `complex.raw > 10 && complex.fuel > 10`.
- `factory_needs_unit` = `!factories_needing_units(...).is_empty()`
  (`tree/conditions.rs:153-155`); it guards every `ProduceUnit` branch
  (`builder.rs:416-458`), so **no factory passes the floor ⇒ no `ORDER_BUILD` ⇒
  `produce=0`**.

### 2.2 Two independent blockers, not one

The `produce=0` is **not** caused only by the split complex. Both are hit at once:

1. **Detached factories have no stock.** `LVP #37`/`Air #283` (RED) and `HVP #8479`/
   `Air #8491` (GREEN) are 1-member complexes with `raw=0 fuel=0`, so the floor
   `raw > 10 && fuel > 10` fails immediately (§1).

2. **Even the connected factory fails the fuel floor.** GREEN `LVP #8230` is a member of
   the primary `complex 2` (`raw=37 fuel=2 gold=-5 power=0`), yet its queue is also empty.
   `raw=37 > 10` passes; **`fuel=2` does not pass `fuel > 10`**. The fuel stock stays at 2
   because the driver's mine fuel allocation tops out at
   `MINE_FUEL_GENERATOR_CAP × MINE_FUEL_PER_GENERATOR = 6`
   (`tree/economy.rs:24-32, 245-251`), and the running generator consumes 2 fuel/turn
   (`POWGEN` −1 power / +2 fuel), leaving a steady-state `fuel ≈ 2` — structurally below the
   10 floor. `raw` accumulates to 37 only because no factory consumes it, which is the
   smoking gun: the binding constraint is fuel, not the complex split.

So the owner's question has a definitive answer: **`produce=0` has a second blocker that is
independent of the complex split** — the production floor (`fuel > 10`) is unattainable
under the driver's own fuel economy (`fuel ≈ 2`), so even a correctly-wired factory would
never receive an `ORDER_BUILD` in this fixture. The "empty queue, `paused=false`" signature
is the floor gate, not a power-off or a paused build.

---

## 3. ORACLE — consolidated `file:line`

| Concern | Klei oracle | Classic port (`max_core/src/ai`) | BT driver (runtime, `max_drivers`) |
|---|---|---|---|
| Reconnect pass, every turn | `taskconnectionassistant.cpp:37` → `taskmanagebuildings.cpp:2441-2519` | `tasks/build/connection.rs:176-231` | `tree/construction/connection.rs:137-184` |
| Anchor / primary complex | `taskmanagebuildings.cpp:1727-1810` (`:1744-1757`) | `connection.rs:273-350` | `tree/conditions.rs:259-279` |
| Flood `MARKER_CONNECTED` | `taskmanagebuildings.cpp:1812-1910` | `connection.rs:363-382` | n/a (live complex ids) |
| Detached test | `taskmanagebuildings.cpp:2477-2506` | `connection.rs:236-248` | `tree/conditions.rs:286-297` |
| Path march (`ConnectBuilding`) | `taskmanagebuildings.cpp:1982-2061` | `connection/route.rs:150-216` | `connection.rs:202-309` |
| Connector order | `taskmanagebuildings.cpp:1352-1381, 1912-1920` | `connection/route.rs:462-531` | `connection.rs:183` (`walk_or_build`) |
| Connector priority `0x0800` | `task.hpp:120` | `ai/task.rs` | n/a (branch order `builder.rs:354`) |
| Merge rule (1×1 = orthogonal) | `units_manager.cpp:2051` (`UpdateConnectors`) | `complex.rs:560-710` | `complex.rs:560-710` (shared) |
| Factory production gate | `taskattackreserve.cpp:136-164` (`:139` `material > 10 && fuel > 10`) | `tasks/build/demand.rs:330-375` (`:373`) | `tree.rs:209-225`, `tree/economy.rs:42` |
| Unit funding from own complex | `taskcreateunit.cpp:212-340` | `tasks/create/create_unit.rs` | (the `Build` order commit) |

---

## 4. ROOT CAUSE

Two independent roots, both introduced when the oracle's "plan a full chain to every
building, every turn, in list order" was replaced by the BT driver's greedy cell-by-cell
walker:

1. **Factories stay single because the connector walker has no factory priority and ranks
   by the wrong metric.** `connector_site` (`tree/construction/connection.rs:202-309`)
   picks the Chebyshev-nearest detached target and one cell per tick; a factory is one
   target among many, and the Chebyshev ring lets the chain stop a **diagonal** neighbour
   of a 1×1-merging factory (RED `LVP #37` @ `(43,43)` vs `Connector #202` @ `(42,42)`),
   so the plant is counted "reached" without ever merging. The chain then **stalls** on a
   connector that never completes (RED `(36,41)` ordered turn 18, decals still present at
   turn 101; `Engineer #18` loops `move → (36,41)`), so it never advances to rank the
   fixtures, leaving them as singletons.

2. **`produce=0` is the floor gate, and the floor is unreachable.** `factories_needing_units`
   (`tree.rs:209-225`) requires `complex.raw > 10 && complex.fuel > 10`
   (oracle `taskattackreserve.cpp:139`). Detached factories fail on `raw=0/fuel=0`; the one
   connected factory (GREEN `LVP #8230`) fails on `fuel=2 ≤ 10`. The driver's mine fuel
   allocation caps at 6 (`tree/economy.rs:245-251`) and the generator consumes 2, so the
   complex fuel equilibrates at ≈2 — the floor can never be met in this fixture. This is a
   **second blocker, independent of the complex split**.

The two symptoms (separate complexes **and** `produce=0`) are therefore **not** one bug: the
complex split strands the factories' stock, and even after the split is fixed the fuel floor
would still keep `produce=0`.

---

## 5. WHAT TO FIX (invariant, not symptom)

1. **Connector invariant — "a factory merges, it does not merely approach."**
   Reconnect logic must (a) **prioritise factories** in the target ranking (or port the
   oracle's per-building full path in list order, which needs no ranking), and (b) **use the
   merge adjacency** (orthogonal for a 1×1 `CNCT_4W`, `complex.rs:603-672`) for both the
   candidate selection and the "is it connected yet" test — never treat a Chebyshev-diagonal
   neighbour as reached. Regression guard: after the fix, assert every own factory is a
   member of `primary_complex` (the same complex as the mine/generator), not just within
   Chebyshev distance 1 of a connector.

2. **Production invariant — "the floor is reachable by the economy that sets it."**
   Do not leave `FACTORY_MATERIAL_FLOOR = 10` (`fuel > 10`) while the mine fuel allocation
   caps at 6 and the generator drains it to ≈2 (`tree/economy.rs:245-251`). Either
   (a) lower/remove the **fuel** floor to match the achievable steady-state stock, or
   (b) make the economy accumulate fuel first (a fuel storage `FDUMP` and/or a second fuel
   mine) so `fuel > 10` is actually attainable, and gate production on the real invariant:
   **a factory produces ⇔ it is in the powered complex with `raw > 10` and `fuel > 10` that
   the economy can genuinely supply.** Regression guard: with one mine + one generator + one
   fuel storage, the connected factory must receive an `ORDER_BUILD` within N turns.

The production gates themselves (`tree.rs:209-225`, `demand.rs:373`, `WaitForMaterials`)
are faithful to `taskattackreserve.cpp:139` and are the **symptom**, not the cause — do not
change them in isolation; fix the connector convergence (§1) and the fuel-floor reachability
(§2) above.

---

## Appendix A. Evidence snapshot (turn 101, `qa/out/ai-vs-ai-gui-2026-12-18-fix/`)

`summary.txt`: `RED built=18 produced=0 … orders: build=19 produce=0`;
`GREEN built=17 produced=0 … orders: build=48 produce=0`. `log.md` "Final state":

- RED primary `complex 2` (11) `raw=37 fuel=2 power=0`; `LVP #37` → `complex 3`;
  `HVP #295` → `complex 1`; `Air #283` → `complex 5`.
- GREEN primary `complex 2` (14) `raw=37 fuel=2 power=0`; `LVP #8230` → `complex 2`;
  `HVP #8479` → `complex 3`; `Air #8491` → `complex 4`.
- Every factory: `queue=[] parent=- paused=false btime=0 orders=Await/ExecutingOrder`.
- RED completes 6 connectors (turns 3–15), then orders a 7th at `(36,41)` (turn 18) that
  never completes — `SmallTape #217`/`SmallCones #216` stay at turn 101 and `Engineer #18`
  loops `move → (36,41)`. GREEN completes 7 connectors (turns 5–27), then the same stall on
  a `(75,72)` connector.

## Appendix B. Cross-checked first-hand

Klei: `taskmanagebuildings.cpp:1352-1381, 1727-2160, 2441-2519`, `task.hpp:118-125`,
`taskattackreserve.cpp:75-164`, `taskcreateunit.cpp:212-340`,
`taskconnectionassistant.cpp:37`. Port: `max_core/src/complex.rs:560-710`,
`max_core/src/ai/tasks/build/{connection.rs, demand.rs}`,
`max_drivers/src/bt/tree/{tree.rs, conditions.rs}`,
`max_drivers/src/bt/tree/{construction.rs, construction/connection.rs, economy.rs}`,
`max_drivers/src/bt/builder.rs`, `max_drivers/src/bt/heuristics/geometry.rs`.
Related: `docs/analysis/ai-disconnected-base-oracle.md`,
`docs/analysis/complex-connectivity-power-gold-oracle.md`,
`docs/qa/ai-vs-ai-gui-2026-12-18-fix.md`. The oracles were not modified.
