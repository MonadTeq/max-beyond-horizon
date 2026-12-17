# AI site placement — root cause (save8.dta: engineers, off-deposit mines, blocked factory exits)

Date: 2026-12-17. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth: **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"; read
only), the Interplay Oracle for cross-checks. The oracles were not modified.

## Summary

`save8.dta` ("bd", turn 102 of a 400-turn Duration match; RED = human slot 0, GREEN =
built-in AI slot 1) shows three defects of the **same structural class** — the AI
construction-site search is an *incomplete* port of the oracle's
`TaskManageBuildings::FindSite` construction-map contract:

| Symptom (owner) | Dump fact (§1) | Oracle rule that is missing/wrong in the port |
|---|---|---|
| Engineers out of place | AI has 6 idle builders (5 `CONSTRCT` + 1 `ENGINEER`), one of them with a stale `target_grid`; the human engineers `135`/`132` stand **on** their 1×1 tape but `target_grid` is one cell off | the tape is the site identity, `builder.grid == tape cell` (`unitinfo.cpp:3531`); see `constructor-site-root-cause.md` |
| Mines not on resources | mines `8442 (91,20)`, `8453 (92,22)`, `8417 (92,26)` sit on footprints of 2 / 4 / **0** resources while the deposit sits 1–3 cells away; their `raw/fuel/gold_mining` allocation **exceeds** `*_mining_max` | `EvaluateSiteValue` scores `Survey_GetTotalResourcesInArea(site, 1)` = the **2×2** footprint (`taskmanagebuildings.cpp:593-600`); `IsSafeSite` requires `IsFavorableMiningSite` ≥ 10 (`:739`, `:638-685`) |
| Factory exits blocked | 16 GREEN factories are packed flush (no gap, no `CNCT_4W` connector) in a solid 84–94 × 16–28 block | `ClearPathways` (`:320-350`) + `LimitBlockSize`/`ClearBlocks` (`:503-588`) + the `IsSafeSite` ring enclosure check (`:761-798`) — **all not ported** |

The port keeps the *marking* half of the contract (`MarkMiningAreas` /
`MarkBuildingAreas`, ported in `site_marking.rs`, commit `be60aead`) but drops the
*exit/access-reservation* half. The mines/exit-blockage recorded in `save8.dta` are the
accumulated result of that half-contract over 102 turns, plus the pre-fix displacement
already documented for `save4`/`save5`.

---

## 1. Dump — `saves/save8.dta` (turn 102, "bd")

Parsed with `max_core::save::SaveFile::parse` (the V70 reader). 254 objects.
`team_type = [Player, Computer, None, None]`; `opponent = Average`; resources level
raw/fuel/gold = 2/2/2. Full dump: `.tmp/save8-dump.txt` (generated this session).

### 1.1 Engineers / constructors

**AI (GREEN, team 1).**

| object | unit | grid | orders / state | target_grid | build_time | tape | build_list |
|---|---|---|---|---|---|---|---|
| 617 | `CONSTRCT` id 8334 | (91,30) | **Build / BuildInProgress** | (91,30) | 2 | `LRGTAPE` 8528 @(91,30) parent=8334 | **[AirVehiclePlant]** |
| 629 | `CONSTRCT` id 8348 | (84,17) | Await / ExecutingOrder | (84,17) | 0 | — | — |
| 630 | `CONSTRCT` id 8346 | (80,16) | Await / ExecutingOrder | (80,16) | 0 | — | — |
| 631 | `CONSTRCT` id 8345 | (90,30) | Await / ExecutingOrder | (90,30) | 0 | — | — |
| 632 | `CONSTRCT` id 8344 | (83,21) | Await / ExecutingOrder | **(81,19)** | 0 | — | — |
| 633 | `CONSTRCT` id 8343 | (93,26) | Await / ExecutingOrder | **(96,21)** | 0 | — | — |
| 636 | `ENGINEER` id 8335 | (90,21) | Await / ExecutingOrder | (90,21) | 0 | — | — |

Only `8334` is building; five constructors and the single engineer are idle. `8344`
and `8343` carry a stale `target_grid` far from their cell (the `save5` "movement goal
used as the site" residue). The AI has **no** 1×1 tape (`SMLTAPE`/`SMLCONES`/`SMLSLAB`)
— its engineer is not assigned a site at all.

**Human (RED, team 0) — orphaned 1×1 sites.**

| object | unit | grid | orders / state | target_grid | tape (parent) |
|---|---|---|---|---|---|
| 620 | `ENGINEER` id 135 | (57,42) | Await / ExecutingOrder | **(57,41)** | `SMLTAPE` 278 @(57,42) parent=135 + `SMLCONES` 277 + `SMLSLAB` 279 |
| 623 | `ENGINEER` id 132 | (52,41) | Await / ExecutingOrder | **(52,40)** | `SMLTAPE` 201 @(52,41) parent=132 + `SMLCONES` 200 + `SMLSLAB` 202 |
| 637 | `ENGINEER` id 137 | (52,45) | Await / ExecutingOrder | (52,45) | — |

Both `135` and `132` stand **on** their tape (`grid == tape`) but are idle (`Await`) and
their `target_grid` is one cell off the tape — the exact engineer-level twin of the
`save5` constructor defect (see §2a).

### 1.2 Mines — `MININGST` grid vs deposit (gold/raw/fuel)

`*_mining` is the allocation, `*_mining_max` is the deposit in the mine's 2×2 footprint
(`Survey_GetTotalResourcesInArea`, radius 1). Footprint = the four cells at the mine's
grid (NW corner of its 2×2).

| mine | grid | footprint resources (type+amount) | raw | fuel | gold | total | verdict |
|---|---|---|---|---|---|---|---|
| 8442 | (91,20) | RAW0 RAW0 FUEL2 RAW0 (**2**) | **7 / 0** | 4 / 2 | **5 / 0** | 16 | **off-deposit** (main deposit RAW14/GOLD1/FUEL9 at (90–92,22–23), 2 cells S); allocation exceeds deposit |
| 8457 | (88,21) | RAW0 FUEL3 RAW0 GOLD1 (**4**) | 0 / 0 | 3 / 3 | 1 / 1 | 4 | marginal fringe, within max |
| 8453 | (92,22) | RAW4 RAW0 ·0 RAW0 (**4**) | **7 / 4** | **4 / 0** | **5 / 0** | 16 | **off-deposit** (only RAW4 in footprint, allocation exceeds it) |
| 8330 | (90,22) | RAW14 GOLD1 ·0 FUEL9 (**24**) | 9 / 14 | 4 / 9 | 3 / 1 | 16 | **on-deposit** (gold allocation 3 > gold_max 1, a minor over-shoot) |
| 8418 | (94,24) | RAW3 GOLD0 ·0 FUEL16 (**19**) | 3 / 3 | 13 / 16 | 0 / 0 | 16 | **on-deposit** |
| 8417 | (92,26) | RAW0 RAW0 RAW0 RAW0 (**0**) | **16 / 0** | 0 / 0 | 0 / 0 | 16 | **totally barren**; mines 16 raw from nothing |
| 127 (human) | (55,42) | GOLD1 RAW14 FUEL9 ·0 (**24**) | 12 / 14 | 4 / 9 | 0 / 1 | 16 | **on-deposit**, within max |
| 264 (human) | (54,47) | ·0 FUEL4 RAW16 GOLD0 (**20**) | 14 / 16 | 2 / 4 | 0 / 0 | 16 | **on-deposit**, within max |

The human mines are correctly on-deposit and within `*_mining_max`. Three GREEN mines
(`8442`, `8453`, `8417`) sit on a barren/near-barren footprint yet carry a **full 16-unit
allocation** — the tell-tale of a mine that was allocated from one cell and ended up on
another.

### 1.3 Factories — the surroundings are occupied, exits blocked

The GREEN factories are packed flush in a solid block (no free ring, no connectors).
Representative rings of the 2×2 footprints (12 perimeter cells; occupant in brackets):

- `LIGHTPLT` 8468 (90,24): W=(89,24) free, N=(90,23) free, **E=(92,24) `COMMTWR` 8409**,
  **SE=(92,26) `MININGST` 8417**, S=(90,26) `LRGRUBLE`, NW=(89,23) `POWGEN` 8332.
- `LIGHTPLT` 8480 (90,18): **E=(92,18) `AIRPLT` 8518** (flush, no gap).
- `AIRPLT` 8526 (86,16): **S=(88,17) `LANDPLT` 8505**, SW=(85,18) `AIRPLT` 8535.
- `LANDPLT` 8510 (88,26): **SW=(89,28) `AIRPLT` 8530**, S=(88,28) water.
- `AIRPLT` 8530 (89,28): E=(91,28) `LANDPLT` 8509, S=(88,30)/(89,30) water + builders.

There is **no `CNCT_4W` connector for team 1** at all (the human team has four: `248`,
`247`, `251`, `239`). The GREEN base is a single flush block — factories and mines share
edges, so a produced unit has no free exit cell, and the complex merges only by 8-adjacency.

---

## 2. Chain — how each symptom arises

### (a) Why the engineers are not in place (tape vs target_grid; a separate 1×1 path?)

The engineer defect is **the same class as `save5`**, and there is no separate "1×1
path" that avoids it. The site is the tape decal (`SMLTAPE`/`LRGTAPE`, `parent = builder`),
but the port used the builder's **movement goal** `target_grid` as the site identity in
several paths (`constructor-site-root-cause.md` §4). In `save8` the human engineers
`135`/`132` stand *on* their tape but their `target_grid` is one cell off (`(57,41)` vs
tape `(57,42)`; `(52,40)` vs `(52,41)`) and their order is `Await` — the build was
interrupted and the tape stayed. The AI engineer `8335` is simply unassigned: with the
base packed flush (§1.3) there is no connector work for a 1×1 builder, and the idle
`target_grid` on `8344`/`8343` is the same drift feeding the next load
(`resume_builder_construction`, `build/lifecycle.rs:253-318`, re-anchors on the drifted
cell). The `b786ea26` fix (tape is the site authority, re-pin the builder to the tape)
closes the *re-derivation*, but `save8` is already a post-drift snapshot.

### (b) Why the mines are not on the deposits (site selection vs marking)

The oracle's `EvaluateSiteValue` for `MININGST` scores **only the 2×2 footprint** —
`Survey_GetTotalResourcesInArea(site.x, site.y, 1, &raw, &gold, &fuel, …)`
(`taskmanagebuildings.cpp:593-600`, `survey.cpp:157-191`: radius 1 = `[grid, grid+1]`),
and `IsSafeSite` refuses a site unless `IsFavorableMiningSite` (raw+gold+fuel ≥ 10,
`:638-685`). So the oracle can never place a mine on a footprint of 0–4 resources.

The port's ore score (`create_building_site.rs:376-386`) sums a **4×4** window
(`dy/dx in -1..=2` = the 2×2 footprint **plus a 1-cell border**) instead of the 2×2.
This is a documented divergence (`create_building_plan_tests.rs:60`) — it inflates a
candidate with ore that lies *outside* its own footprint.

The marked pass added in `be60aead` (`site_marking.rs::mark_mining_areas`, the port of
`MarkMiningAreas` `:162-197`) now restricts mine anchors to the 2×2 `AREA_RESERVED`
around a deposit ≥ 8, which keeps a *freshly placed* mine on its deposit. But it does
not repair mines already misplaced, and it runs only at *site selection* — it has no
effect on a mine that was already displaced at spawn (the pre-`mine-build-displacement`
inversion) or whose `grid` was recorded off-deposit before the fix. The over-allocation
(`raw_mining = 16` with `raw_mining_max = 0` on the barren `8417`) is impossible for the
current `spawn_unit` + `set_initial_mining` (`game/spawn.rs:269-271`, `deploy.rs:330-350`)
and the re-allocation (`alloc.rs::optimize_masked:398`, which re-surveys the cell) —
it is the residue of a mine that was **allocated from the deposit cell and spawned on the
barren cell** (the exact inversion recorded in `mine-build-displacement-oracle.md` §2).

### (c) Why the factory exits are blocked (no margin/exits around factories)

The oracle reserves the access margin in three passes that the port **does not port**
(`build.rs:44-47` "NOT ported … block maps (`MarkBuildingAreas`, `LimitBlockSize`,
`ClearBlocks`)"; `site_marking.rs:28-32` "Deliberate simplification … the
`LimitBlockSize` pass [is] not ported"):

1. `ClearPathways` (`taskmanagebuildings.cpp:320-350`, called at `:470`/`:481`): for a
   plant (`BARRACKS`/`DEPOT`/`DOCK`/`TRAINHAL`/`LIGHTPLT`/`LANDPLT`/`SHIPYARD`) it marks
   the reachable perimeter cells `AREA_PATHWAY` — the reserved exit.
2. `LimitBlockSize` + `ClearBlocks` (`:503-588`): assigns each built-in block a unique
   marker and turns an over-sized `AREA_BLOCKED` block into `AREA_PATHWAY`, so a blocked
   band cannot grow into a wall.
3. `IsSafeSite`'s ring walk (`:761-798`): walks the footprint perimeter and rejects a
   site when the **same** built-in marker appears on two separated arcs — i.e. the
   candidate would be enclosed by one building.

The port's `mark_building_areas` (`site_marking.rs:280-413`) does reproduce the reserved
cross and the blocked top-left ring, but `AREA_BLOCKED` (0) remains a **valid, zero-penalty
candidate** (`marker_penalty` default `_ => 0`, `:117-123`; the oracle is the same,
`EvaluateSiteValue` `:618-632`), so a new factory fills the ring flush against its
neighbour, and with no `ClearPathways`/`LimitBlockSize`/ring-check nothing reserves an
exit. Over 102 turns this packs the base into the solid block seen in §1.3.

---

## 3. Oracle — how the original picks a mine site and reserves the factory margin

### 3.1 Mine site — only on the deposit

- `TaskManageBuildings::FindSite` (`taskmanagebuildings.cpp:892-921`): for `MININGST`
  → `MarkMiningAreas(construction_map)` (`:900-901`); then `ClearBuildingAreas`
  (`:917`), `ClearPlannedBuildings` (`:918`), `LimitBlockSize` (`:919`),
  `EvaluateSite` (`:920`).
- `MarkMiningAreas` (`:162-197`): blocks a 10-cell band around each building; for each
  cell in the band, a surveyed deposit `(cargo & hash_team_id) && (cargo & 0x1F) >= 8`
  reserves a 2×2 (`FillMap(x-1, y-1, x+1, y+1, AREA_RESERVED)`, `:189`); a non-deposit
  becomes `AREA_FREE`.
- `EvaluateSite` (`:839-890`) only iterates cells with `marker < AREA_FREE` (`:850`), so
  a mine anchor is a reserved deposit cell.
- `EvaluateSiteValue` (`:590-636`), `MININGST` branch: `Survey_GetTotalResourcesInArea(
  site.x, site.y, 1, &raw, &gold, &fuel, false, m_team)` → `cargo_total = raw+gold+fuel`
  (`:598-600`); `survey.cpp:157-191` radius 1 = the 2×2 `[grid, grid+1]`.
- `IsSafeSite` (`:731-837`): for `MININGST` it first requires `IsFavorableMiningSite`
  (`:739`); `IsFavorableMiningSite` (`:638-685`) requires `raw+gold+fuel >= 10` in the
  area and, when a specific resource is demanded, `>= 8` of that resource (`:663-670`).

Net rule: **the mine's scored area and its mining footprint are the same 2×2 cell, and
that cell must hold ≥ 10 resources.**

### 3.2 Factory margin — exits and access

- `FindSite` non-mine branch: `MarkBuildingAreas(construction_map, area_expanse,
  unit_size)` with `area_expanse = 4` (10 for shipyard/depot/hangar/dock/barracks) and
  `unit_size = 2` (`:903-914`).
- `MarkBuildingAreas` (`:199-259`): reserves a cross band `area_expanse + area_offset`
  around each building, clears a 2-cell ring `AREA_FREE`, and blocks the top/left ring
  (`AREA_BLOCKED`) so new buildings stack on the open bottom/right side.
- `ClearPathways` (`:320-350`): marks the reachable exit cells of plants `AREA_PATHWAY`.
- `LimitBlockSize`/`ClearBlocks` (`:503-588`): limits an `AREA_BLOCKED` block to ≤ 6 cells
  and turns the excess into `AREA_PATHWAY` — a building can never be walled in.
- `IsSafeSite` (`:731-837`), the ring walk (`:761-798`): rejects a candidate whose
  perimeter touches the same built-in marker (`>= 10`) on two separated arcs (enclosure).

---

## 4. Root cause (systemic, not the symptom)

**The port's AI construction-site search ports only the *marking* half of the oracle's
`FindSite` construction-map contract and drops the *exit/access-reservation* half.**

- Marking is present and faithful: `MarkMiningAreas`/`MarkBuildingAreas` →
  `site_marking.rs` (`be60aead`), so a *freshly placed* mine is anchored to a deposit
  reserve and a *freshly placed* building fills the marked cross.
- Reservation is absent: `ClearPathways`, `LimitBlockSize`/`ClearBlocks`, and the
  `IsSafeSite` ring enclosure check are **not ported** (`build.rs:44-47`,
  `site_marking.rs:28-32`). Because `AREA_BLOCKED` is a valid zero-penalty candidate,
  factories are placed flush against each other with no reserved exit and no walling-in
  protection — the blocked base of §1.3.
- The mine score over-surveys a **4×4** window instead of the oracle's **2×2**
  (`create_building_site.rs:376-386`), scoring ore that is outside the mine's own
  footprint — a divergence that mis-ranks candidates.
- The off-deposit mines and the `raw_mining > raw_mining_max` over-allocation in `save8`
  are the **accumulated residue** of the pre-fix displacement (`mine-build-displacement-
  oracle.md` §2, `constructor-site-root-cause.md`): the mines were allocated from the
  deposit cell and spawned/recorded on a barren cell, and the current marked pass and
  tape-anchor fix prevent this going forward but do **not** repair already-misplaced
  mines.

The symptoms are therefore one root: **the port never completes the oracle's site
contract — it decides *where a building may go* but not *what space it must keep free
around it* — and it lets the builder's movement goal stand in for the site identity,
so a drifted/barren cell can become a building's final place.**

---

## 5. What to fix (by essence, not a hack)

1. **Reserve the factory margin.** Port `ClearPathways` (`taskmanagebuildings.cpp:320-350`)
   and `LimitBlockSize`/`ClearBlocks` (`:503-588`) into `site_marking.rs`, and port the
   `IsSafeSite` perimeter enclosure check (`:761-798`) into
   `find_build_site_for_task` (`create_building_site.rs`). This is the missing
   exit/access reservation: a candidate whose perimeter is enclosed (or whose block
   would exceed 6 cells) must be rejected, and a plant must keep its `AREA_PATHWAY`
   exits.

2. **Score the mine on its own 2×2 footprint.** Replace the 4×4 ore sum
   (`create_building_site.rs:376-386`) with the oracle's
   `Survey_GetTotalResourcesInArea(site, radius=1)` equivalent
   (`deploy::survey_resources_in_area(state, site, 1)`), and add the oracle's
   `IsFavorableMiningSite` gate (`≥ 10` total, `≥ 8` of a demanded resource) as a hard
   refusal, not just a score.

3. **Repair already-misplaced mines on load.** In `AiPlayer::init_tasks` (or the load
   repair next to `clear_orphaned_construction_sites`), re-survey every `MININGST`'s
   footprint; a mine whose footprint total is `0` (or whose `*_mining` exceeds the
   re-surveyed `*_mining_max`) must be re-run through `set_initial_mining` with its own
   cell so the allocation cannot exceed the cell's actual deposit. This heals the
   `save8` residue without moving buildings.

4. **Close the engineer drift.** Finish the `save5` work end-to-end: for a 1×1 build the
   tape (`SMLTAPE`) is the site identity exactly as for a 2×2 (`LRGTAPE`); the human
   orphaned sites (`135`, `132`) need the same "builder idle + tape present" cleanup
   that the AI path already has, and `resume_builder_construction` must re-pin the
   builder to the tape before re-deriving the site.

5. **Regression guards.** (a) a mine-site test that a candidate whose 2×2 footprint is
   barren but whose 1-cell border has ore is **rejected**; (b) a factory-placement test
   that a new plant cannot be placed flush against a neighbour on its open side without
   a free exit cell, and cannot enclose an existing plant; (c) a load test that a
   displaced mine (`grid` off the deposit, `raw_mining > raw_mining_max`) is re-surveyed
   and clamped on `Ai_BeginTurn`. Re-run the six `phase5_ai_determinism` pins and the
   `ai-build`/`production`/`ai-turn` suites; the changed logic is site selection and
   load repair, so the pins move only if a scenario's build plan changes.

The principle: the original never places a building without reserving the space around
it, and never mines a cell it has not surveyed. The port should restore both halves of
`FindSite` (mark **and** reserve) instead of adding a cleanup pass that papers over the
already-packed base.

## References

- Oracle: `taskmanagebuildings.cpp:162-197,199-259,261-318,320-350,352-484,503-588,
  590-636,638-685,687-729,731-837,839-890,892-924`; `survey.cpp:157-209`;
  `unitinfo.cpp:3529-3541,3802-3827`; `taskcreatebuilding.cpp:83-94`.
- Port: `ai/tasks/create/site_marking.rs` (mark_mining_areas `:224-269`,
  mark_building_areas `:280-413`), `ai/tasks/create/create_building_site.rs`
  (`find_build_site_for_task:277-417`, ore score `:376-386`),
  `ai/tasks/create/create_building_plan.rs`, `ai/tasks/build/radar.rs::find_site_for_task
  :497-529`, `ai/tasks/build.rs:44-47`, `production/manager_production.rs::spawn_new_unit
  :348-429`, `game/spawn.rs:269-271`, `deploy.rs::set_initial_mining:329-350`,
  `alloc.rs::optimize_masked:369-442`, `alloc_swap.rs`.
- Prior analyses: `constructor-site-root-cause.md` (save5),
  `mine-build-displacement-oracle.md`, `build-site-placement-oracle.md`,
  `ai-port-status.md` §2026-12-17 (save4/save5), `ai-disconnected-base-oracle.md`.
