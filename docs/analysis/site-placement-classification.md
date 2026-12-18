# Construction site (LRGTAPE/LRGCONES/LRGSLAB) — classification and site-overlap root cause

Date: 2026-12-18. Author: Analyst (DeepSeek v4 Pro). Addressee: **owner (joint
decision)**, Developer (the Rust port, `game-client/crates/`), QA (repro/frames),
Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game
data, `origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then
**Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were read
only and not modified.

Scope: the owner's thesis, in two parts — (1) the construction site (the
`LRGTAPE`/`SMLTAPE` tape, the `LRGCONES`/`SMLCONES` cones, the `LRGSLAB`/`SMLSLAB`
slab) is **not a unit** but a **construction effect** (like rubble/decoration);
(2) constructors/engineers can **still** place **intersecting** construction sites,
so the problem is not solved. This document classifies the site in the oracle and
in the port, traces the placement path, locates the exact place where an overlap
can be laid, and separates the classification question from the placement question.

Terminology (per `object-classifier.md` / `glossary.md`): "site" = the tape + cones
+ slab decals of one mobile build; "decal" = any of the six `LRGTAPE..SMLCONES`
types; "footprint" = the 2×2 (`BUILDING`) or 1×1 area a site/building occupies.

---

## Summary

| # | Question | Finding |
|---|---|---|
| 1 | Is the site a unit in the **oracle**? | Type-wise **yes** — it is six flat `ResourceID` values (0x0F–0x14, `resourcetable.hpp:44-49`), in `SC_UNITS`, spawned via `UnitsManager_SpawnUnit` into `UnitsManager_GroundCoverUnits`. "Not a unit" is **behavioral only**: call sites exclude it by the `GROUND_COVER` flag and explicit type checks (`drawmap.cpp:772`, `access.cpp:1566/1815`, `quickbuild.cpp:344-345`, …). There is **no** separate Effect enum. |
| 2 | Is the site a unit in the **port**? | The port mirrors the oracle **faithfully**: `UnitType` variants with the same flags, in the `GroundCover` list, `is_complex_member() == false`. `object-classifier.md:123` already declares it `Decoration` (Non-unit) and calls the coexistence "technical debt" (`:147-149`). |
| 3 | What does the port do **wrong**? | Not the enum, but an **asymmetry**: the decal is a "unit" for the live-occupancy (`units_at` → `site_is_free_except`) and passability (`is_accessible`) checks, yet a "non-unit" for the AI construction map (`area_units`/`occupancy_units` filter it out). The deploy tail trusts **neither**. |
| 4 | Why can two sites intersect? | `deploy_construction_site` (`construction_site.rs:435-522`) is the **only** unguarded placement tail for the site: it runs no footprint-occupancy check. It is fed by `start_building` at `unit.target_grid` (`build.rs:54`) — a movement goal that can drift. |
| 5 | Root | Classification asymmetry (a decal that is neither consistently an obstacle nor consistently a decoration) + the unguarded deploy tail. |

---

## 1. Classification — oracle vs port

### 1.1 The oracle: one flat list; "not a unit" is per-call-site, not a type

The Klei oracle keeps the six site decals in the **same** `ResourceID` enum as the
93 game types, in the `UNIT_START..UNIT_END` block, immediately after rubble:

```cpp
// resourcetable.hpp:42-49
LRGRUBLE = 0xD,  SMLRUBLE = 0xE,
LRGTAPE  = 0xF,  SMLTAPE  = 0x10,
LRGSLAB  = 0x11, SMLSLAB  = 0x12,
LRGCONES = 0x13, SMLCONES = 0x14,
```

Their `SC_UNITS` flags (read by the port into `UNIT_TYPE_PROPERTIES`,
`access/unit_types.rs:130-141`) are:

| type | flags (bits) | meaning |
|---|---|---|
| `LRGTAPE` | `0x0040_0211` | `GROUND_COVER` + `BUILDING` + `STATIONARY` + `SELECTABLE` |
| `SMLTAPE` | `0x0040_0201` | `GROUND_COVER` + `STATIONARY` + `SELECTABLE` |
| `LRGSLAB`/`LRGCONES` | `0x0000_0211` | `GROUND_COVER` + `BUILDING` + `STATIONARY` |
| `SMLSLAB`/`SMLCONES` | `0x0000_0201` | `GROUND_COVER` + `STATIONARY` |

`AddToDrawList` (`unitinfo.cpp:1230-1299`) places them in
**`UnitsManager_GroundCoverUnits`**, not `StationaryUnits`, because `STATIONARY` and
`GROUND_COVER` are both set (`unitinfo.cpp:1242-1256`). That is the same list as
rubble, mines, road and platforms.

"Not a unit" is therefore realized **ad hoc, at each consumer**, never in the type
system:

- `drawmap.cpp:772` — the `SELECTABLE` name display excludes `LRGTAPE`.
- `access.cpp:1566,1575` — `Access_GetUnit2` skips `GROUND_COVER` and maps a tape to
  its parent builder.
- `access.cpp:1815` — the site range check `GetUnitType() >= LRGTAPE && <= SMLCONES`.
- `hash.cpp:170` — map-hash insertion mode `0` pushes a tape to the front (ground cover).
- `order_log.cpp:410` — "is a site" predicate: tape **and** cones, deliberately
  **not** the slab.
- `quickbuild.cpp:344-345` — the six decals are excluded from the quick-build list.
- `reportmenu.cpp:579`, `scripter.cpp:144`, `task.cpp:540` — `GROUND_COVER` excluded
  from the report/selection.

Conclusion for §1.1: **the oracle does not classify the tape as an Effect/Decoration
enum value — it keeps it in the flat unit enum/list and excludes it behaviorally,
exactly like rubble.** The owner's thesis (1) is behaviorally right and type-wise
not literally present in the oracle.

### 1.2 The port mirrors the oracle exactly

- The six decals are `UnitType` variants `LargeTape=0x0F … SmallCones=0x14`
  (`enums/unit_type.rs:49-60`); `tag()` labels the block "0x0D–0x14: decorations —
  debris, tracks, plates, cones" (`:243-251`).
- The same flags come from `SC_UNITS` (`access/unit_types.rs:130-141`); the flag
  constants are `unit_flags::{GROUND_COVER=0x1, BUILDING=0x10, STATIONARY=0x200,
  SELECTABLE=0x400000}` (`constants.rs:14,22,32,56`).
- `add_to_draw_list` (`game/groups.rs:307-333`) is a faithful port of
  `AddToDrawList`: `STATIONARY ∧ GROUND_COVER` → `UnitListKind::GroundCover`.
- `UnitInfo::is_complex_member` (`unit.rs:579-584`) returns **false** for the
  decals: `GROUND_COVER` clears the `CONNECTOR_UNIT | BUILDING | STANDALONE`
  predicate.
- The DSL classifier already separates them: `is_decoration() == true`
  (`classification/classify.rs:53-54,141-150`), and `object-classifier.md:123`
  places them under "Decoration/construction site (Decoration)", with the note
  (`:147-149`) that effects/decors coexisting with `UnitType` (93 types) "is
  technical debt".

### 1.3 The concrete divergence is an *asymmetry*, not the enum

Because the decal carries `STATIONARY | GROUND_COVER` but is **not** a complex
member, it is seen in some occupancy views and hidden in others:

| View | Reads | Sees the tape/cones/slab? |
|---|---|---|
| live occupancy `units_at` → `site_is_free_except` | `MapHash` cell units (`site_geometry.rs:365-390`) | **yes** (a 2×2 decal is in the hash on all 4 cells, `hash.rs:285-292` = `MapHash::Add` `hash.cpp:177-193`) |
| passability `is_accessible` | `MapHash` + flags (`passability.rs:142-151,153-211` = `access.cpp:151-156,158-239`) | **yes** (a stationary building is blocked by `LRGRUBLE..SMLCONES`) |
| AI construction map `is_safe_site` | `area_units`/`occupancy_units` (`site_units.rs:37-71`, `site_marking.rs:163-231`) | **no** — `structural_units` filters `!is_complex_member()` (`:46`) and takes only `WTRPLTFM`/`BRIDGE` from `GroundCover` (`:50-54`) |

The owner's suspicion "the tape lands in unit lists/census/targets" is **not** where
the port diverges: the tape is in `GroundCover` (like rubble), and neither the
oracle's census (`attack_census.cpp:88-89` walks `MobileLandSeaUnits` +
`MobileAirUnits`) nor its `ClearBuildingAreas` (`taskmanagebuildings.cpp:308-317`
walks `StationaryUnits`) reads it. The real divergence is the **third row**: the
decal is invisible to the one construction-wide occupancy view (`is_safe_site`),
while it blocks the two per-cell views. The oracle hides it from `ClearBuildingAreas`
too, but compensates by reserving the **plan's footprint** (not the decals) in the
construction map — see §3.

---

## 2. Placement — how a site is laid and what is (not) checked

### 2.1 The three guarded gates (search → commit → building placement)

A mobile build passes three checked points, all of which **do** see a foreign site:

1. **Site selection** — `find_build_site_for_task`
   (`ai/tasks/create/create_building_site.rs:526-663`): `is_valid_building_site`
   (`:14-44`, passability), the `site_is_free` closure
   (`:536-546` → `site_is_free_except`, live occupancy), and `is_safe_site`
   (`:183-300`, construction map) — the last one does **not** see the decals.
2. **Commit** — `create_building_begin` (`ai/tasks/create/create_building_work.rs:99-149`)
   re-runs `site_is_free_except` with `allowed = [builder + own utilities]`.
3. **Building placement** — `spawn_new_unit`
   (`production/manager_production.rs:422-461`) re-runs `site_is_free_except` +
   `site_surface_allowed` and refuses on violation.

The human path is also guarded at the anchor: `commit`
(`production/manager_queue.rs:154-161`) → `find_build_site` → `site_is_free`
(`site_geometry.rs:36-73`, live occupancy + passability), and the ghost movement uses
`is_site_accessible_ignoring` (`site_geometry.rs:133-165`, passability).

### 2.2 The unguarded tail — `deploy_construction_site`

The site decals are laid by **one** function, and it runs **no footprint-occupancy
check**:

```rust
// construction_site.rs:435-522 (abridged)
pub(crate) fn deploy_construction_site(state, builder, unit_type, site) {
    if !site_surface_allowed(state, unit_type, site) { return None; }   // :451 — surface only
    if live_site_decal_at(state, team, site).is_some() { return None; } // :455 — anchor cell only
    if builder_has_live_site(state, team, builder, builder_grid) { return None; } // :459 — own builder
    // … displace hidden units, spawn cones/tape/slab at `site` — no occupancy gate
}
```

The two decal guards are far weaker than a footprint check:

- `live_site_decal_at` (`construction_site.rs:95-101`) looks only at the **anchor
  cell** (`units_at(site)`), not at the other three cells of a 2×2 footprint. Two
  sites whose anchors differ by one cell (the `save3.dta` offset-by-one pattern)
  both pass it.
- `builder_has_live_site` (`:363-377`) checks only **this builder's** own live site,
  not another builder's site or a building.

The function spawns the tape/cones/slab via `state.spawn_unit` (`:478,484,494`) with
nothing refusing a cell that already carries another site or a building.

### 2.3 `ORDER_BUILD` Init feeds it the movement goal

`process_order_build` (`unit_order/orders_build.rs:7-12`) on `Init` calls
`start_building` (`unit_order/build.rs:34-76`), which deploys at **`unit.target_grid`**:

```rust
// build.rs:54-57 (abridged)
let site = unit.target_grid;                 // ← the movement goal, not a stable cell
production::clear_abandoned_sites(state, unit.team, unit.id, site);
let _ = production::deploy_construction_site(state, unit.id, unit_to_build, site);
```

`target_grid` is written by `ctx.build_order` (`ai/tasks/ctx.rs:160-189`: `:176` sets
`target_grid = site` then issues `Build/Init`) from a site that *was* searched — but
`target_grid` is the same drift-prone movement goal documented in
`constructor-site-root-cause.md` §4, and `start_building` does **not** re-validate it
against the current map before deploying.

The other three deploy call sites are equally unguarded:

- `production/manager_queue.rs:262-265` (the player `Done` commit),
- `events/packets_order.rs:165` (packet 08/P4, map click confirm),
- `unit_order/movement_units.rs:444` (the path-build hook in `UnitMove`).

Each reaches `deploy_construction_site` after a validated anchor, but none re-checks
the footprint at the moment of deploy.

---

## 3. Intersection — why two sites can overlap

The three hypotheses of the brief map to concrete code:

**(a) The site is not an obstacle for another site in the construction map.**
`is_safe_site` (`create_building_site.rs:183-300`) reads `AreaMap`
(`site_marking.rs:163-231`), whose obstacle cells come from `area_units` /
`occupancy_units` (`site_units.rs:19-71`). `structural_units` skips the decals:
`!unit.is_complex_member()` (`:46`) and, for `GroundCover`, only
`WaterPlatform | Bridge` (`:50-54`). A live site's footprint is therefore never
`AREA_BUILT_IN`, and a candidate overlapping it is not refused by `is_safe_site`.
The oracle has the same blind spot in `ClearBuildingAreas`
(`taskmanagebuildings.cpp:308-317`, walks `StationaryUnits` only) but compensates by
reserving the **plan** footprint — `ClearPlannedBuildings` (`:352-374`) marks every
other committed task's footprint, and `MarkBuildingAreas` (`:247-258`) marks the
actively-building tasks.

**(b) The placement tail has no occupancy check, and its only decal check is the
anchor cell.** `deploy_construction_site` (§2.2) is the one point that lays the
decals and it neither runs `site_is_free_except` nor `is_accessible`. Its
`live_site_decal_at` guard is anchor-cell-only, so an offset-by-one second site is
laid on top of the first. The port's equivalent of `ClearPlannedBuildings` is the
`planned`/`active` footprint set (`site_marking.rs:212-220`, fed by
`manage_create_building` → `planned_build_footprints`), and it **evaporates** as
soon as a plan finishes or is re-pinned on load — after which only the decals
represent the site, and the deploy tail does not see them.

**(c) `site_units`/`area_units` do not see a site.** Confirmed at
`site_units.rs:37-71`; this is the `is_complex_member()` + `GroundCover`-only filter
of §1.3. The port's `resume_builder_construction` (`ai/tasks/build/lifecycle.rs:343-363`)
does re-run `site_is_free_except` on load, so a *resumed* site is now checked — but
that is the builder's own-site check, not a construction-map reservation that other
plans would consult.

**Net mechanism.** The AI site search and commit are guarded against a foreign site
through `is_accessible` and `site_is_free_except` (which read the live decals). The
single unguarded point is `deploy_construction_site` at `unit.target_grid`
(`build.rs:54-57` and the three other call sites): a builder whose `target_grid` has
drifted onto (or beside) another site — a re-task, a path-build continuation, or an
offset-by-one plan — lays a second tape/cones/slab without any footprint check. The
offset-by-one case is exactly the `save3.dta` slab-overlap geometry
(`building-overlap-root.md` §1.3), now reproduced at the **site** level rather than
the building level.

---

## 4. Root cause, fix, open questions

### 4.1 Root cause

Two reinforcing facts:

1. **Classification asymmetry.** The decal is modeled as a `UnitType` variant that is
   `STATIONARY | GROUND_COVER` and not a complex member, so it blocks the per-cell
   live-occupancy and passability checks while being invisible to the AI's
   construction-wide map (`area_units`/`occupancy_units`). The oracle keeps the same
   type-level reality but resolves it by reserving the **plan's** footprint in the
   construction map (`ClearPlannedBuildings` `:352-374`, `MarkBuildingAreas`
   `:247-258`) — the port's `planned_build_footprints` equivalent disappears once a
   plan finishes or is resumed.

2. **Unguarded deploy tail.** `deploy_construction_site` (`construction_site.rs:435-522`)
   is the one place that lays the site, and it runs no footprint-occupancy check; it
   is fed `unit.target_grid` (a drift-prone movement goal) by `start_building`
   (`build.rs:54`). Every other gate (search/commit/building-placement) checks, but
   the site deploy does not.

The owner's thesis (1) is therefore **directionally correct but not literally about
the enum**: making the site "an effect, not a unit" is the *architectural* fix for
the asymmetry; the *behavioral* fix is to give the site's footprint a first-class
reservation and to gate the deploy tail — exactly what the oracle does with the task
list, which the port does not reproduce at the same strength.

### 4.2 What to fix

1. **Gate the deploy tail (immediate).** In `deploy_construction_site`, before
   spawning the decals, run `site_is_free_except(state, team, unit_type, site,
   allowed = [builder, own utilities])` over the whole footprint (and keep the
   surface check). On violation return `None` / drop the stale order — the exact
   discipline `spawn_new_unit` (`manager_production.rs:438-460`) already applies to
   the finished building. This makes an overlapped site unreachable regardless of
   which call site fed the function.

2. **Reserve the site footprint in the construction map.** Make `build_area_map` mark
   a **live site's** 2×2/1×1 footprint `AREA_BUILT_IN` (a scan of the team's live
   tape/cones/slab, mirroring `ClearPlannedBuildings`' treatment of committed plan
   footprints), so `is_safe_site` refuses a candidate that overlaps an already-laid
   site even when its plan is no longer in the census. This is the port's missing
   equivalent of `taskmanagebuildings.cpp:352-374`.

3. **Never trust a drifted `target_grid` at deploy.** `start_building`
   (`build.rs:54`) should resolve the site through the tape/builder invariant (as
   `active_build_site` already does) rather than the movement goal, so a re-task
   cannot move a site that is already on the map.

4. **Classifier hygiene (the owner's architectural point).** Either (a) split the six
   decals out of the unit enum/lists into a first-class `ConstructionSite`/
   `Decoration` non-unit (per `object-classifier.md`'s "technical debt" note), or (b)
   keep them in `UnitType` but make their obstacle-ness **consistent** (a decal is
   either always an obstacle or always a decoration, never both). This is the design
   fork in §4.3 — it is not required to close the overlap, only to remove the
   asymmetry that keeps re-introducing it.

5. **Regression guards.** (a) a deploy test: `deploy_construction_site` on a cell
   whose 2×2 overlaps another site's decals (and one offset by a single cell) is
   refused; (b) a search test: `is_safe_site`/`find_build_site_for_task` rejects a
   candidate overlapping a live site's footprint; (c) a load test: a builder whose
   saved `target_grid` drifted onto another site is refused at deploy, not laid on
   top. Re-run the six `phase5_ai_determinism` pins and the `ai-build`/`production`
   suites.

### 4.3 Open questions for the owner

1. **Architectural vs behavioral fix.** Should the decals be removed from `UnitType`
   (a new `Effect`/`Decoration` enum, touching save/CRC/network/order_log), or stay
   oracle-faithful in the flat enum and only gain the missing gates (§4.2.1–4.2.3)?
   The overlap is closed by the behavioral fix alone; the split is a larger,
   CRC-affecting refactor.

2. **Oracle divergence.** The oracle itself keeps the tape in the flat `ResourceID`
   enum + `GroundCoverUnits` and excludes it behaviorally; it never models it as a
   separate Effect. If the owner wants "effect, not unit" **beyond** the oracle, that
   is a deliberate divergence and should be signed off as such (like the
   connected-site bonus in `create_building_site.rs:306-335`), not implemented
   silently as a "fix".

3. **CRC/golden pins.** Any change to the decal model or to `deploy_construction_site`'s
   refusal changes the spawn sequence and therefore the deterministic digest. Which
   phase-5 pins may move, and against which oracle snapshot must the new CRC be
   re-pinned (HR-3.2)?

4. **Residue repair.** `save3.dta`/`save8.dta` contain already-overlapped
   sites/buildings. Should the load repair also split/remove an overlapped **site**
   (tape/cones), not just an overlapped building — or is a forward-looking fix plus
   the existing `clear_orphaned_construction_sites` enough?

---

## References

- Oracle: `resourcetable.hpp:42-49`; `unitinfo.cpp:1230-1299,1316`;
  `hash.cpp:170-174,177-193`; `access.cpp:151-156,158-239,1566,1575,1815`;
  `taskmanagebuildings.cpp:247-258,261-318,352-374`; `drawmap.cpp:772`;
  `order_log.cpp:410`; `quickbuild.cpp:344-345`; `attack_census.cpp:88-89`.
- Port: `enums/unit_type.rs:49-60,243-251`; `access/unit_types.rs:130-141`;
  `enums/constants.rs:14,22,32,56`; `game/groups.rs:307-333`; `unit.rs:579-584`;
  `classification/classify.rs:53-54,141-150`; `ai/tasks/create/site_units.rs:37-71`;
  `ai/tasks/create/site_marking.rs:163-231`; `production/construction_site.rs:95-101,
  363-377,435-522`; `unit_order/build.rs:34-76`; `unit_order/orders_build.rs:7-12`;
  `production/manager_queue.rs:154-161,262-265`; `events/packets_order.rs:165`;
  `unit_order/movement_units.rs:444`; `production/site_geometry.rs:36-73,133-165,
  365-390,406-477`; `access/passability.rs:142-151,153-211`;
  `production/manager_production.rs:422-461`; `ai/tasks/create/create_building_work.rs:99-149`;
  `ai/tasks/build/lifecycle.rs:343-363`; `ai/tasks/ctx.rs:160-189`; `hash.rs:285-292`.
- Docs: `object-classifier.md:116-125,147-149`; prior analyses
  `building-overlap-root.md`, `ai-site-placement-root.md`,
  `constructor-site-root-cause.md`, `build-site-placement-oracle.md`,
  `terrain-placement-root.md`.
