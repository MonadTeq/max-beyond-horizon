# Logistics — attack-unit delivery planning (transports, bridges, shipyards)

Author: Analyst (DeepSeek v4 Pro). Purpose: record, with line-precise Klei-oracle
(`origins/max-cpp-port`) citations, how the original **plans the delivery** of
attacking units across water — by transport (`SEATRANS`/`AIRTRANS`/`CLNTRANS`) or
by bridges (`BRIDGE`) — and how it decides which mode is cheaper; then map the
port (`max_core/src/ai`) against it and specify what to change so the AI again
plans delivery instead of stalling on a shore. This is the source of truth for
the owner's **logistics** work item.

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/` — `transportermap.{cpp,hpp}`,
  `tasktransport.{cpp,hpp}`, `taskmove.{cpp,hpp}`, `transportorder.{cpp,hpp}`,
  `taskassistmove.cpp`, `taskobtainunits.cpp`, `taskmanagebuildings.cpp`,
  `taskcreatebuilding.cpp`, `pathrequest.cpp`, `taskpathrequest.cpp`,
  `paths_manager.cpp`, `aiattack.cpp`, `aiplayer.cpp`.
- Port: `game-client/crates/max_core/src/` —
  `ai/tasks/move_tasks/{transport_base,transport_cargo,transport_clients,move_orders}.rs`,
  `ai/tasks/create/obtain_units.rs`, `ai/tasks/build/plan.rs`,
  `ai/attack/attack_order.rs`, `ai/tasks/combat/attack_lifecycle.rs`,
  `ai/strategy.rs`, `production/build_rules.rs`,
  `max_types/src/enums/unit_type.rs`.
- Related: [ai-port-status.md](ai-port-status.md) (phase A.6 — the ferry mechanics
  and its accepted deviations), [ai-combat-domains-oracle.md](ai-combat-domains-oracle.md)
  (the SEA/AIR attack strategy split), [ai-production-threat-oracle.md](ai-production-threat-oracle.md)
  (strategy-steered production).

> **Naming note.** The oracle identifiers are the C++ `ResourceID`s. There is no
> unit literally named "`TRNSPORT`"; the three **unit** transports are `SEATRANS`
> (sea), `AIRTRANS` (air) and `CLNTRANS` (the amphibious stealth APC). `CARGOSHP`
> and `SPLYTRCK` are **cargo** carriers (raw/fuel/gold), not unit ferries — see
> §1.1. The port DSL names are `SeaTransport`, `AirTransport`,
> `ArmouredPersonnelCarrier`, `CargoShip`, `SupplyTruck`.

---

## 1. Oracle — transports, bridges, shipyards, routing

### 1.1 Two kinds of "transport": units vs cargo

The original keeps the two roles apart:

- **Unit transporters** — the only units that hold *combat units* (`storage` =
  unit slots): `SEATRANS`, `AIRTRANS`, `CLNTRANS`. They share one popup
  (`unitinfo.cpp:568-572`) and are grouped as one transport class by the order log
  (`order_log.cpp:406`).
- **Cargo carriers** — `SPLYTRCK`, `CARGOSHP` (and `FUELTRCK`, `GOLDTRCK`)
  carry *raw/fuel/gold*, not units (`unitinfo.cpp:551-566`). They feed
  `TaskReload`/`TaskSupportAttack` (`taskreload.cpp:49-134`,
  `tasksupportattack.cpp:56-186`) and are **not** part of the attack delivery
  flow below.

So "logistics for attackers" is exclusively about `SEATRANS`/`AIRTRANS`/`CLNTRANS`
and about `BRIDGE`.

### 1.2 `TransporterMap` — routing through a transport

`TransporterMap` (`transportermap.cpp:29-81`) is the reachability primitive that
"sees through" a transporter. It builds an `AccessMap` seeded by the client's own
mobility (`map.GetMap().Init(unit, flags, caution_level)`), then — when a
transporter type is requested and the client is a `MOBILE_LAND_UNIT` — overlays a
second `AccessMap` for a **dummy** `UnitInfo(unit_type, team, NO_ID)`:

- a cell the transporter alone reaches becomes `(cost × 3) | 0x80`;
- a cell the client alone reaches becomes `… | 0x40`
  (`transportermap.cpp:48-65`).

One `PathFill` flood (`:68`) then answers `Search(site)` in O(1): `true` iff the
fill reached `site` and it is **not** a transporter-only cell (`:73-80`).
`UpdateSite` (`:83-94`) lets callers mark/clear a claimed landing cell.

This map is the load-bearing piece for *every* transport-aware decision in the
original: attack-site choice (`aiattack.cpp:186`, `:1181`), the attack march
(`taskattack.cpp:1320`), the transport's own client search
(`tasktransport.cpp:177`), the proactive ferry (`taskassistmove.cpp:196`),
escorts, kill-unit moves, rendezvous, retreat and auto-survey
(`taskescort.cpp:75`, `taskkillunit.cpp:163/213`, `taskrendezvous.cpp:42`,
`taskretreat.cpp:109`, `taskautosurvey.cpp:77`).

### 1.3 `TaskMove` — the delivery plan (board / bridge / fly)

When a ground unit's plain path search fails, `TaskMove` plans delivery:

1. **Transporter choice** — `TaskMove::AttemptTransport` (`taskmove.cpp:370-406`):
   a water-blocked unit uses `CLNTRANS` if it is infantry/commando, the team owns
   one and the boarding cell is not watched (`:375-397`); otherwise `AIRTRANS` if
   it is buildable and the team already has one (`:399-400`); otherwise `SEATRANS`
   (`:403`). `AttemptTransportType` (`:408-422`) wraps a `TaskPathRequest` with
   `CreateTransport(type)` (`pathrequest.cpp:96-105`) — the pathfinder then builds
   the merged access map of §1.2 (`paths_manager.cpp:255-272`).
2. **Split the trip** — `FullPathResultCallback` (`taskmove.cpp:560-612`) records
   a reusable `TransportOrder` for long `AVOID_ALL_DAMAGE` trips (`:579-586`) and
   calls `TranscribeTransportPath` when a transporter is set.
3. **Board / disembark cells** — `TranscribeTransportPath` (`taskmove.cpp:847-937`)
   walks the returned path and marks the water segment: `transport_waypoint` (the
   last reachable cell) and `passenger_destination` (the first reachable cell after
   the water) (`:856-879`).
4. **Bridge-vs-sea decision** — `taskmove.cpp:898-920`. Only when the transporter
   would be `SEATRANS` but the team owns no `SEATRANS`: the number of blocked
   (water) cells `block_count` is counted along the segment; if there is **no**
   `SHIPYARD`, `block_count -= 20`; and if `block_count < 10` after that, a
   `TaskManageBuildings::BuildBridge(position, this)` is issued for each cell where
   `BRIDGE` is passable but the passenger is not (`:913-918`). In words:

   | State | Bridge is chosen when the water gap is |
   |---|---|
   | a `SHIPYARD` exists | fewer than **10** cells |
   | no `SHIPYARD` | fewer than **30** cells (the `-20` amortizes a shipyard + transport) |

   Otherwise (a wide gap, or a shipyard already available) the unit goes by sea
   transport.
5. **Get a ferry** — `FindTransport` (`taskmove.cpp:1399-1434`) reuses the nearest
   `TaskTransport` with free slots (`WillTransportNewClient`,
   `tasktransport.cpp:70-161`), else creates one.

### 1.4 `TaskTransport` — the ferry and its on-demand production

`TaskTransport` (`tasktransport.cpp`) is a multi-client ferry task:

- **Obtain the transporter** — `Init` (`:433-446`): with no transporter yet it
  creates a `TaskObtainUnits(waypoint)` and calls `AddUnit(transporter_type)`.
  `TaskObtainUnits::RequestUnits` (`taskobtainunits.cpp:295-343`) then issues
  `TaskCreateUnit` **in the matching factory** (shipyard for `SEATRANS`, air plant
  for `AIRTRANS`, light plant for `CLNTRANS`). This is exactly where the original
  *builds transports on demand*.
- **Ferry loop** — `Execute` (`:496-586`): `ChooseNewTask` picks the nearest
  client reachable through a `TransporterMap` (`:163-277`); it moves to the
  boarding cell, `LoadUnit` (`:758-838`), moves to the disembark and
  `UnloadUnit` → `TaskTransport_FinishTransport` (`:718-756`).
- **Reachability gate** — `TaskTransport_Search` (`:660-710`) requires both the
  client cell and a cell within one of the destination (exact for air) to be
  transporter-reachable.

### 1.5 `TaskAssistMove` — the proactive transport pool

Beyond the reactive ferry, `TaskAssistMove::BeginTurn` (`taskassistmove.cpp:93-176`)
keeps a small pool of fast transports ready:

- `AIRTRANS`: build one while `transport_count < (land_units + 10) / 20`
  (`:127-132`);
- `CLNTRANS`: build one while `transport_count < (infantry + commandos + 8) / 10`
  (`:168-172`).

`SEATRANS` is **not** proactively pooled — it is produced only when a
`TaskTransport` actually needs one (§1.4). `TaskAssistMove::Execute`
(`:186-284`) then ferries any land unit whose `TaskMove` is ready to board,
mirroring `TaskTransport` with the same `TransporterMap` search.

### 1.6 Bridges, shipyards, air plants — the build side

- **Bridges** — `TaskManageBuildings::BuildBridge` (`taskmanagebuildings.cpp:111-126`)
  deduplicates against existing task bounds and spawns
  `TaskCreateBuilding(BRIDGE, site)`; the actual chain-building logic lives in
  `TaskCreateBuilding::BuildBridges` (`taskcreatebuilding.cpp:1157-…`).
- **Shipyards / air plants** — `PlanNextBuildJob` (`taskmanagebuildings.cpp:1011-1217`)
  builds them by strategy: `AI_STRATEGY_AIR` → `AIRPLT`, `AI_STRATEGY_SEA` →
  `SHIPYARD` (`:1083-1103`); the generic path builds `LIGHTPLT` → `LANDPLT` →
  `AIRPLT` → support, and a `SHIPYARD` only as a fallback once an `AIRPLT`
  already exists (`:1161-1163`). `SelectStrategy` (`aiplayer.cpp:3719-3878`)
  scores `AIR` by `continents_in_close_proximity × 2` (`:3870`) and `SEA` by
  `isolated_continents × 2` (`:3876`) — so a shipyard appears mainly under the SEA
  strategy or the post-airplant fallback.

### 1.7 Attack planning is transport-aware

- `AiAttack_ChooseSiteForAttacker` builds a `TransporterMap`
  (`aiattack.cpp:186`) so the chosen firing cell can lie across water.
- The attack-group leader selection (`aiattack.cpp:1165-1235`) picks a
  `transporter_type` from ready `AIRTRANS`/`SEATRANS` (`:1172-1179`), builds a
  `TransporterMap` with it (`:1181`) and walks a spiral for a reachable
  `target_location`, then issues the `TaskMove` (`:1221-1228`).

---

## 2. Port — what exists, what is missing

| Capability | Oracle | Port (status) |
|---|---|---|
| Unit types (`SeaTransport`, `AirTransport`, `APC`, `CargoShip`, `SupplyTruck`) | yes | yes — `unit_type.rs:149-176` |
| Buildability (shipyard→`SEATRANS`, air plant→`AIRTRANS`, light plant→`APC`) | yes | yes — `production/build_rules.rs:79-104` |
| `TaskMove::AttemptTransport` ferry split | yes | partial — `transport_base.rs:128-195` (straight-line split + `find_ground_path`, no `TransporterMap`) |
| `TaskTransport` ferry + `TaskObtainUnits` on-demand build | yes | yes (sea/APC only) — `transport_cargo.rs:104-139`, `create/obtain_units.rs:239-266` |
| **Air transport in the ferry flow** | yes (`AIRTRANS` preferred) | **no** — `is_transporter_type`/`choose_transporter` admit only `SeaTransport`/`APC` (`transport_base.rs:27-35,106-121`) |
| **`TransporterMap`** (transport-aware routing) | yes | **no** — documented deviation (`ai/attack.rs:23-24`, `attack_lifecycle.rs:617-620`, `ai-port-status.md` A.6) |
| **Bridge fallback** (`block_count` heuristic + `BuildBridge`) | yes (`taskmove.cpp:898-920`) | **no** — `transport_route` always requests a transporter |
| **Delivery-mode cost comparison** (bridge vs air vs sea) | heuristic via `block_count` | **no** |
| `TaskAssistMove` proactive transport pool | yes | **stub** — `move_turn.rs:73,151`, empty `transporters` |
| `TransportOrder` precalculated-path reuse (`MatchPath`) | yes (`aiplayer.cpp:3660-3717`) | **no** — `transport_orders` declared+cleared, never filled (`ai/strategy.rs:179-180,310`) |
| Attack-site selection sees transports | yes | **no** — `choose_site_for_attacker` uses `Access_IsAccessible` only (`attack_order.rs:272-344`) |
| Strategy-steered `SHIPYARD`/`AIRPLT` build | yes | yes — `build/plan.rs:262-338,515-532` |

Net effect (the owner's symptom): an attacker that must cross water can only
board a `SeaTransport`/`APC` that happens to be **reactive** to the move
(`TaskTransport` → `TaskObtainUnits` → `TaskCreateUnit`); there is **no** choice
of mode, **no** bridge alternative, **no** air transport, **no** transport-aware
attack-site planning, and **no** proactive transport pool. The cost model that
drives "drive + bridge vs shipyard + sea transport vs air plant + air transport"
is absent.

---

## 3. What to change — a delivery plan with a cost model

The goal: when an attack order exists or an enemy is scouted on a water-separated
cell, the AI must pick the cheapest delivery mode by **turns + raw materials**.

### 3.1 The evaluation (what "cheaper" means)

Three modes, one score per mode ≈ `production turns × raw rate + travel turns`,
where an already-owned factory amortizes its build cost to zero (the oracle's
`-20` on `block_count` is exactly this amortization in disguise):

1. **Drive + bridge** — cost ≈ `Σ BRIDGE cells × bridge turns × rate` +
   `CONSTRCT`/`ENGINEER` travel to the crossing. Cheap for narrow gaps, no new
   factory.
2. **Air transport** — cost ≈ (`AIRPLT` + `AIRTRANS` build turns × rate if not
   owned) + ferry turns. Fast, terrain-independent, but needs an air plant.
3. **Sea transport** — cost ≈ (`SHIPYARD` + `SEATRANS` build turns × rate if not
   owned) + ferry turns. Reusable, but slow and needs a shipyard.

The build numbers already exist in the port: `turns_to_build` and
`cost_per_turn`/`total_cost` (`production/build_rules.rs:281,335,341`) feed
`TaskObtainUnits::request_units` (`create/obtain_units.rs:247-265`); the missing
piece is the *comparison*.

### 3.2 Ordered changes

1. **Restore the bridge fallback** in `transport_route`
   (`transport_base.rs:128-195`) or its caller: count the water cells of the
   segment (`block_count`); when the transporter would be `SeaTransport` and the
   gap is small (no shipyard → < 30 cells, shipyard → < 10), issue
   `TaskCreateBuilding(Bridge)` on each crossing cell instead of creating a
   `TaskTransport`. This restores "drive + bridge" and the cheapest mode for
   narrow straits (`taskmove.cpp:898-920`).
2. **Add the mode selection** with the §3.1 cost model, replacing the raw
   `block_count` threshold with an explicit turns+raw comparison across the three
   modes, taking factory ownership into account.
3. **Put `AirTransport` back into the ferry flow**: extend
   `is_transporter_type`/`choose_transporter` (`transport_base.rs:27-35,106-121`)
   so `AIRTRANS` is preferred when the team already owns an `AirTransport` or an
   `AirUnitsPlant` (matching `taskmove.cpp:399-403` and the `AIRTRANS` retry in
   `PathResultCallback`, `taskmove.cpp:548-552`).
4. **Port `TaskAssistMove::BeginTurn`** (`taskassistmove.cpp:93-176`): build an
   `AirTransport` while `count < (land_units + 10) / 20` and an `APC` while
   `count < (infantry + commandos + 8) / 10` when the factory is buildable — so
   transports are ready before the attack, not built mid-march.
5. **(Parity, larger)** port `TransporterMap` (or a cheaper reachability flood,
   cf. `pathfinding/costs.rs:84-133`) and thread it through
   `choose_site_for_attacker` (`attack_order.rs:272-344`) and the attack-group
   march (`attack_lifecycle.rs:617-620`) so attack/recon planning sees transporter
   reachability; then restore `AiPlayer::MatchPath`/`TransportOrder` precalculated
   path reuse via `transport_orders` (`ai/strategy.rs:179-180`,
   `aiplayer.cpp:3660-3717`).

Items 1–4 are the owner's logistics scope; item 5 is the structural parity work
behind them (it removes the accepted `TransporterMap` deviation and is a
prerequisite for transport-aware attack-site selection).
