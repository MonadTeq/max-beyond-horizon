# Constructor not in place — root cause (save5.dta)

Date: 2026-12-17. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames).

Sources of truth: **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"; read
only), the Interplay Oracle for cross-checks. The oracles were not modified.

## Summary

The owner's "the constructor is not in place again" is the **same structural defect**
as `save4.dta` (recorded in `ai-port-status.md` §2026-12-17) but its residual, not the
symptom that was already fixed. The constructor↔site binding is **not persisted** in V70:
the save stores (a) the builder's `orders`/`state`/`grid`/`target_grid`/`build_list`/`parent`
and (b) the site decals (tape/cones/slab) with `parent = builder`, but **not** the AI
`TaskCreateBuilding`'s canonical `site` anchor nor the task's builder assignment. On load
both the original and the port re-derive the site from the builder. The original's
re-derivation is always correct because the original **guarantees the builder stands on the
tape cell** (`grid == site`); the port lost that invariant, so the builder can drift off its
tape, and the re-derived site no longer equals the tape — the constructor ends up "not in
place" relative to its own site.

| Fact | Value (save5.dta, see §1) |
|---|---|
| AI constructor (`CONSTRCT`) | id `8286`, grid **(83,55)**, `orders=Build`, `state=BuildInProgress`, `target_grid=(83,54)`, `build_list=[MiningStation]`, `build_time=4` |
| Its construction site | `LRGTAPE`/`LRGCONES`/`LRGSLAB` all at **(81,53)**, tape `parent = 8286` |
| Footprint of that site | 2×2 = cells (81..82, 53..54); the constructor (83,55) is **outside** it |
| Conclusion | builder build-anchor `target_grid=(83,54)` ≠ tape cell (81,53) — the oracle's "impossible" state (`unitinfo.cpp:3531` asserts against it) |

## 1. Dump — `saves/save5.dta` (turn 38, Peak-a-boo, "b", saved 2026-12-17 16:22)

Parsed with `max_core::save::SaveFile::parse` (the V70 reader). Only the
construction-relevant objects are listed; the file has 139 units.

### 1.1 AI team (Green, `TheChosen`) — the defect

| object | unit | grid | orders / state | target | build_time | parent | build_list |
|---|---|---|---|---|---|---|---|
| 506 | `LRGTAPE` id 8323 | (81,53) | Await / Executing | (81,53) | 0 | **8286** | — |
| 508 | `LRGCONES` id 8322 | (81,53) | Await / Executing | (81,53) | 0 | none | — |
| 382 | `LRGSLAB` id 8324 | (81,53) | Await / Executing | (81,53) | 0 | none | — |
| **507** | **`CONSTRCT` id 8286** | **(83,55)** | **Build / BuildInProgress** | **(83,54)** | **4** | none | **[MiningStation]** |
| 564 | `MININGST` id 8282 | (81,51) | PowerOn / Executing | (81,51) | 0 | **8286** | — (finished) |
| 565 | `POWGEN` id 8284 | (80,52) | PowerOn / Executing | (80,52) | 0 | none | — (finished) |

The tape/cones/slab at (81,53) mark a **live 2×2 site** (tape parent = constructor 8286).
The constructor 8286 is mid-build (`build_time=4`) but stands at (83,55) and builds at
`target_grid=(83,54)` — one cell east and one south of the site's SE corner (82,54). The
finished mine at (81,51) is the same constructor's earlier build (its `parent` still points
to 8286). `site_covers(LargeTape, (81,53), (83,55)) == false`
(`site_geometry.rs:238-245`: `x ∈ [81,83)`, `y ∈ [53,55)`).

### 1.2 Human team (Red, `TheChosen`) — no orphan, one stale cancelled order

| object | unit | grid | orders / state | prior orders / state |
|---|---|---|---|---|
| 503 | `ENGINEER` id 80 | (37,68) | Build / **UnitReady** | Await / Executing |
| 504 | `ANTIMSSL` id 172 | (37,68) | Idle / **BuildingReady** | Sentry / Executing |
| 519 | `ENGINEER` id 87 | (33,69) | **Await / Executing** | **Build / SelectSite** |

`id 80 + id 172` is a completed missile launcher waiting for the player to move the builder
off — normal. `id 87` is an idle engineer whose **deferred** order is `Build/SelectSite`: the
exact residue of `GameManager_SelectBuildSite`'s cancel branch
(`game_manager.cpp:3544-3546`, it restores the prior order but leaves the stale
`prior_orders`/`prior_state`). Benign in the original — the idle unit's prior slot is
overwritten on its next order.

### 1.3 The AI task queue is absent from the file

`SaveFile` carries `AiPlayerState` (`strategy`, `target_team`, `target_location`, spotted
units, info/mine maps) but **no task list** — V70 has no `TaskManager` section
(`save.md` "Serialized AI Team Objects" stores only the `AiPlayer` fields). After a load
`task_count() == 0` and `need_init == true` (`mission_ai.rs:245-249`). The
constructor↔site↔`TaskCreateBuilding` link is therefore **reconstructed**, not restored.

## 2. Chain — how the constructor ends up separate from the site

Each hypothesis (a)–(e) is a *different surface* of one underlying fact: the binding is not
persisted and is re-derived from drift-prone fields.

- **(a) the site is placed far from the builder.** The oracle's `TaskManageBuildings::FindSite`/
  `EvaluateSiteValue` score only `-distance(site, building_site)` — the **fixed manager anchor**,
  not the builder (`taskmanagebuildings.cpp:892-921,590-636`, `:617`); `TaskCreateBuilding::FindBuildSite`
  delegates without testing the builder (`taskcreatebuilding.cpp:928-980`). The port already deviates
  deliberately (owner decision 2026-12-17) to keep the site within the builder's reach
  (`create_building_site.rs::find_build_site_for_task`, `ai-port-status.md` §2026-12-17). **Not the
  residual** in save5: the site (81,53) is adjacent to the base and the builder was assigned to it.

- **(b) the builder was assigned but never arrived / left.** The oracle sends the builder to the
  site and **only begins building when `grid == site`** (`taskcreatebuilding.cpp:751`, the
  `TaskMove` at `:804-806` with `MoveFinishedCallback`). The port mirrors this
  (`create_building_plan.rs:383-406`). A builder caught mid-walk by the save would be in
  `ORDER_MOVE`, not `Build/BuildInProgress` — save5's constructor is already building, so it
  *did* arrive. **Not the residual.**

- **(c) on load the task is lost (AI queue not serialized) and the constructor is restored Await.**
  This is the mechanism fixed for save4. The port's resume `resume_builder_construction`
  (`build/lifecycle.rs:253-318`) wraps only a builder still in `ORDER_BUILD`/`HALT_BUILDING`, and
  `clear_orphaned_construction_sites` (`strategy_turn.rs:480-545`) removes a site whose builder is
  fully idle (no `Build`, no `build_list`, no `parent`). save5's constructor is **still**
  `Build/BuildInProgress`, so it is resumed, and the site is **not** orphaned — yet the constructor
  is two cells off its tape. **This is where the residual lives** (see §4): the resume re-derives
  the site from the *builder's cell*, which has already drifted.

- **(d) build finish/cancel.** Cancel leaves `Await/ExecutingOrder` + stale
  `prior=Build/SelectSite` (the human `id 87` in §1.2). Finish parks the builder
  `Build/UnitReady` with the building `Idle/BuildingReady` (human `id 80`+`id 172`). Neither
  produces a displaced *active* constructor; both are consistent states. **Not the residual** for
  the AI builder in save5.

- **(e) the constructor is re-assigned to another task.** A re-tasked builder's `target_grid`
  (its movement goal) is rewritten, while a previously deployed tape stays where it was. This is
  the drift that *feeds* (c): the builder's `target_grid` is no longer the tape cell, and the next
  load/re-plan re-anchors on the wrong cell. **This is the concrete drift, not its own root** — the
  root is that `target_grid` is used as the site identity at all (see §4).

**Root (not symptom):** the site is identified by the **tape decal** (persisted, `parent =
builder`) in the original, and by the **builder's `target_grid`** (a movement goal that can
drift) in several port paths. Because V70 does not persist the task's `site`, every load
re-derives it from the builder's cell; once `target_grid`/`grid` have drifted off the tape,
the re-derived site ≠ the tape and the constructor is "not in place".

## 3. Oracle — how the original holds the constructor on the site

### 3.1 Assignment and MoveToSite (`TaskCreateBuilding`)

- The task is created **from the builder**, with `site = unit->grid` (`taskcreatebuilding.cpp:83-94`);
  the builder is obtained by `RequestBuilder` → `TaskObtainUnits` (`:111-128`) and bound in
  `FindBuilder`/`AddUnit` (`:588-594`: `builder = unit; builder->AddTask(this)`).
- `Execute` (`:735-864`, the `MoveFinishedCallback`) is the MoveToSite gate: in `MOVING_TO_SITE`
  it begins only at `builder->grid == site` (`:751`); otherwise it appends
  `TaskMove(builder, …, site, &MoveFinishedCallback)` (`:804-806`). **The builder cannot build
  unless its cell equals the site.**
- `BeginBuilding` (`:192-239`) clears the queue, pushes the type, and — critically — writes the
  site into the builder's movement goal **and clears the path** before building:
  `builder->move_to_grid = site; builder->path = nullptr;` (`:227-230`) then
  `builder->BuildOrder()` (`:236`). `BuildOrder` (`unitinfo.cpp:1380`) → `StartBuilding` →
  `DeployConstructionSiteUtilities` (`unitinfo.cpp:3802-3827`) places the tape/cones/slab **on
  `move_to`** and sets `tape.parent = builder` (`:3826`).

### 3.2 Binding during construction

`PrepareConstructionSite`/`PositionInTape` (`unitinfo.cpp:4122-4145`, `:4414-4483`) resolve the
site by a **cell-only** lookup at the builder's own cell — `Access_GetConstructionUtility(team,
grid_x, grid_y)` (`access.cpp:1773-1791`) — never by `parent` and never by a movement goal. The
constructor drives 32 px into the 2×2 center **without changing its grid**
(`visual-1to1-status.md` §"the tape center"). `SpawnNewUnit` (`unitinfo.cpp:3520-3592`) anchors the
finished building on the **tape cell** (`:3529-3534`) and asserts if the builder is off it
(`:3531`). Net invariant: **`builder.grid == tape cell == site` throughout construction**, and the
site is always the tape, not `target_grid`.

### 3.3 What happens on save/load

- `UnitInfo::FileLoad` (V70, `unitinfo.cpp:2315-2535`) restores `orders`/`state`/
  `prior_orders`/`prior_state`/`target_grid`/`build_time`/`build_rate`/`path`/`parent`/
  `build_list` **verbatim**. The only normalisations are transient movement states →
  `EXECUTING_ORDER` (`:2527-2530`), `build_rate 0→1` (`:2514-2516`) and the two AI reminder bits
  (`:2512`). Nothing resets `Build` to `Await`, and nothing moves the builder.
- `Ai_FileLoad`/`Ai_Init` empties the task queue and sets `need_init` (`ai.cpp:164`, cited in
  `mission_ai.rs:14-16`). The first `Ai_BeginTurn`'s `need_init` block (`aiplayer.cpp:2335-2355`)
  re-creates the managers and, for every mobile unit still in `ORDER_BUILD`, calls `AddBuilding`
  → `TaskManageBuildings::AddUnit` → `new TaskCreateBuilding(&unit, this)`
  (`taskmanagebuildings.cpp:2168-2187`). That constructor re-derives `site = unit->grid`
  (`taskcreatebuilding.cpp:84`) — **valid only because the invariant of §3.2 guarantees
  `unit->grid == tape cell`**.

In short: the original survives the load because the builder is *always* standing on the tape, so
re-deriving `site = unit->grid` is lossless. There is no separate "site" field to persist.

## 4. Root cause

**The port kept the oracle's "re-derive `site = builder.grid`" resume but broke the invariant
that makes it correct (`builder.grid == tape cell`).** The builder's `target_grid` (movement goal)
is used as the site identity in several port paths, and it drifts off the tape; the persisted tape
(the one unambiguous, `parent=builder` anchor) is then ignored when the site is re-derived.

Evidence in the port:

- `build_order` (`ai/tasks/ctx.rs:160-189`) sets `target_grid = site` and issues `Build/Init` —
  correct at build start, and it matches the oracle's `BeginBuilding`.
- `start_building` (`unit_order/build.rs:32-66`) deploys the site at `unit.target_grid` (`:47`) —
  again fine at start, but it makes the site follow the **movement goal** rather than a stable cell.
- `active_build_site` (`unit_order/build.rs:125-157`) returns `unit.target_grid` (`:156`) — the
  drift-prone goal — as "the site cell" for the clearing/exit paths.
- `resume_builder_construction` (`build/lifecycle.rs:253-318`) re-creates the task with
  `site: info.grid` (`:296`) — the builder's possibly-drifted cell — instead of the parented tape.
- `clear_orphaned_construction_sites` (`strategy_turn.rs:480-545`) only removes sites whose builder
  is fully idle; a builder that is still `Build` but off its tape is treated as "fine", so the
  displaced site is preserved and the next save/load re-anchors on the wrong cell again.

In save5 the drift is already recorded in the file: the constructor 8286 builds at
`target_grid=(83,54)` while its own tape is at (81,53). `site_covers` over the tape's 2×2
footprint (81..82 × 53..54) is false for both (83,54) and (83,55). The constructor is therefore
"not in place"; on the next load `resume_builder_construction` will produce a task with
`site = (83,55)` while `spawn_new_unit` anchors the completed mine on the tape (81,53)
(`construction_site.rs::construction_utility_for_builder`), so the two sites diverge further.

The drift is fed by (e): any path that rewrites `move_to`/`target_grid` after the tape is
deployed — the exit of the previous build, a material-fetch re-task, or a re-search — leaves the
tape at the old cell while the builder's goal moves. The fix must remove `target_grid` as the
site authority, not chase each rewriter.

## 5. What to fix (by essence, not a hack)

Make the **tape the single source of truth** for the builder↔site relation, exactly as the
oracle's cell-only `Access_GetConstructionUtility` does, and re-pin the builder to the tape on
resume.

1. **Resume by the tape, not the cell.** In `resume_builder_construction`
   (`build/lifecycle.rs:253-318`), derive `site` from the parented tape
   (`tape.parent_unit == builder`, tape of the constructed size at/near the builder — reuse
   `construction_utility_for_builder_clearing`'s parent-first lookup,
   `construction_site.rs:134-164`), and if the builder's `grid` has drifted off the tape's
   footprint, re-pin `grid`/`target_grid`/`move_to` to the tape cell so the invariant
   `builder.grid == tape cell` is restored on load. This closes the (c)+(e) hole without guessing.

2. **Stop using `target_grid` as the site.** Change `active_build_site`
   (`unit_order/build.rs:125-157`) and every clearing/exit/completion lookup to resolve the site
   through the tape (cell lookup at the builder, parent-first fallback for the drifted builder),
   never `unit.target_grid`. `spawn_new_unit` already anchors on the tape — extend that discipline
   to the surrounding paths.

3. **Deploy against a stable anchor.** `start_building` (`unit_order/build.rs:47`) should deploy
   the site at the cell resolved from the tape/builder invariant, not the movement goal, so a
   re-task cannot move a site that is already on the map.

4. **Regression guard.** Add a load test that constructs a `Build/BuildInProgress` constructor
   whose `grid`/`target_grid` differ from its parented tape, then runs `init_tasks`/resume, and
   asserts the resumed task's `site` equals the tape cell and the builder is re-pinned to it
   (extend `build_tests.rs::load_style_begin_turn_resumes_the_in_progress_builder` with a
   drifted-builder variant). Re-run the `save4`/`save5` fixtures and the `ai-build`/`production`
   suites; the six phase-5 pins must not move (the changed logic is only the resume/anchor of an
   already-displaced builder).

The principle: the original never needs a separate persisted `site` because the builder **is** on
the site. The port should restore that invariant (builder re-pinned to the tape on load) rather
than add a new saved field or a cleanup pass that papers over the drift.

## References

- Oracle: `taskcreatebuilding.cpp:83-94,111-128,192-239,588-594,735-864,928-980`,
  `taskmanagebuildings.cpp:2168-2187`, `aiplayer.cpp:2335-2355`,
  `unitinfo.cpp:2315-2535,3520-3592,3802-3827,4122-4145,4414-4483`,
  `units_manager.cpp:1945-1982`, `access.cpp:1773-1791`, `game_manager.cpp:3529-3560`,
  `buildmenu.cpp:872-957`, `saveload.cpp` (`SaveLoad_LoadFormatV70`), `ai.cpp:164`.
- Port: `save.rs` (`SaveFile`), `ai/tasks/build/lifecycle.rs:253-318`,
  `ai/strategy/strategy_turn.rs:152-260,480-545`,
  `ai/tasks/create/create_building_plan.rs:337-457`,
  `ai/tasks/create/create_building_work.rs:7-177`, `ai/tasks/ctx.rs:160-189`,
  `unit_order/build.rs:32-157`, `production/construction_site.rs:103-164`,
  `production/site_geometry.rs:238-245`.
- Prior analyses: `ai-port-status.md` §2026-12-17 (save4),
  `mine-build-displacement-oracle.md`, `owner-bugs-2026-12-14b.md` §1,
  `gold-refinery-rubble-clearing-oracle.md` §1.2.
