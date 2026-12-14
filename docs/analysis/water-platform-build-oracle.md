# Building on water platforms (WTRPLTFM) — oracle and port status

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original-dasm/tools/SC_UNITS.json`, `game-assets/text/manual.txt`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not
modified.

Scope: the owner defect "the Constructor and the Engineer must be able to build **on water
platforms**, now they cannot". This note answers what a "water platform" is in the original,
which buildings are placed on water, how a builder places a building on a water cell, and
what the port actually does in its placement validator.

Terminology (per `glossary.md` / `object-classifier.md` / `unit-name-review.md`):
`WTRPLTFM` = **Water Platform** ("Provides a surface over water on which to construct other
buildings", `unit-name-review.md:46`). There is **no** `PONTON` unit type — "pontoon" is the
description of the **Bridge** (`BRIDGE`): "Pontoon bridge for crossing water"
(`unit-name-review.md:52`). "Constructor" = `CONSTRCT`, "Engineer" = `ENGINEER`.

## Summary

| # | Question | Oracle (Klei, file:line) | Port status | Answer / what to change |
|---|---|---|---|---|
| 1 | What is the "water platform"? | `WTRPLTFM` — a 1×1 `GROUND_COVER|STATIONARY` unit, `land_type = WATER|COAST`, built by `ENGINEER` | `unit_types.rs:166-167` (`0x0040_4201`, land 0x6) — 1:1 | `WTRPLTFM` (not `PONTON`; the pontoon is `BRIDGE`) |
| 2 | Which buildings go on water? | `DOCK`/`SHIPYARD` (`land_type = WATER`) directly on water; `WTRPLTFM`/`BRIDGE` (`WATER|COAST`) on water/coast; a land building only on a platform | `unit_types.rs:122-123,146-147,178-179` — 1:1 | 1:1 |
| 3 | How does a builder place on a water cell? | `Access_GetModifiedSurfaceType` (`access.cpp:950-984`) reports a platform cell as `LAND`; `Access_IsAccessible` `WTRPLTFM` case (`access.cpp:231-234`); validator `UnitsManager_IsAccessible` (`units_manager.cpp:4982-4996`) | `passability.rs:19-42`, `:206-209`; `site_geometry.rs:104-136` — 1:1 | **already ported** — see §3 |

---

## 1. The water platform in the original

### 1.1 Unit type and naming

The **Water Platform** is `WTRPLTFM` (`resourcetable.cpp:28`), unit id `0x21`
(`max_types/src/enums/unit_type.rs:86`). The Interplay description
(`origins/max-original-dasm/01-strings.txt`, `cargo_unit_data.json`):

> Provides a surface over water on which to construct other buildings, effectively
> extending your available building area. Engineers can build water platforms over shore as
> well as open water.

`game-assets/text/manual.txt:2861-2874` ("WATER PLATFORM") repeats it; the manual's
"BRIDGE" section (`:2844-2857`) says "This **pontoon** bridge allows land units to cross
otherwise unpassable bodies of water". So "pontoon" names the **bridge**, never the platform.

### 1.2 Flags and `land_type` (Interplay `SC_UNITS.json`)

| Type | `flags` | `land_type` | Where it is placed |
|---|---|---|---|
| `WTRPLTFM` | `GROUND_COVER, STATIONARY, UPGRADABLE, SELECTABLE` | `WATER\|COAST` (0x6) | water or coast (never land) |
| `BRIDGE` | `GROUND_COVER, STATIONARY, UPGRADABLE, SELECTABLE` | `WATER\|COAST` (0x6) | water or coast |
| `DOCK` | `BUILDING, STATIONARY, UPGRADABLE, SELECTABLE` | `WATER` (0x2) | open water |
| `SHIPYARD` | `BUILDING, STATIONARY, UPGRADABLE, CONSTRUCTOR_UNIT, ELECTRONIC_UNIT, SELECTABLE` | `WATER` (0x2) | open water |
| `ROAD` | `GROUND_COVER, STATIONARY, SELECTABLE` | `LAND` (0x1) | land |
| `CONSTRCT`/`ENGINEER` | `MOBILE_SEA_UNIT, MOBILE_LAND_UNIT, …` | `LAND\|WATER\|COAST` (0x7) | amphibious |

(Read from `origins/max-original-dasm/tools/SC_UNITS.json`; the port table
`max_core/src/access/unit_types.rs:99-286` `UNIT_TYPE_PROPERTIES` is a 1:1 copy —
`WTRPLTFM = 0x0040_4201, 0x6` at `:166-167`, `BRIDGE = 0x0040_4201, 0x6` at `:178-179`,
`DOCK = 0x0040_4210, 0x2` at `:122-123`, `SHIPYARD = 0x0068_4210, 0x2` at `:146-147`.)

Two distinct water cases therefore exist in the original:

1. **Build directly on water** — `DOCK` and `SHIPYARD` (2×2 `BUILDING`, `land_type =
   WATER`). The constructor places them on open water with no platform underneath.
2. **Build on a platform** — any `land_type = LAND` building is placed on a cell that a
   `WTRPLTFM` has converted to land. The engineer first lays the platform (itself
   `land_type = WATER|COAST`, so it can be laid only on water/coast), then the constructor
   (or engineer, for the 1×1 turrets/radar/etc.) places the land building on top.

The AI encodes case 2 explicitly: `TaskCreateBuilding::RequestWaterPlatform`
(`taskcreatebuilding.cpp:982-1022`) detects a site whose `DetermineMapSurfaceRequirements`
returns `2` ("land type lacks the cell surface", `:1597-1608`) and lays a `WTRPLTFM` on
every water cell of the footprint before building (`:1008-1020`).

### 1.3 The placement rule (Klei)

`Access_GetModifiedSurfaceType` (`access.cpp:950-984`) is the surface view used by
placement and movement:

```cpp
// access.cpp:953-977 (abridged)
if (surface_type == SURFACE_TYPE_WATER || surface_type == SURFACE_TYPE_COAST) {
    for (units on the cell) {
        if (mode) {                                  // sea view
            if (unit_type == WTRPLTFM) { surface_type = LAND; break; }
            else if (unit_type == BRIDGE) { break; } // bridge invisible to ships
        } else {                                     // land view (the default)
            if (unit_type == WTRPLTFM || unit_type == BRIDGE) { surface_type = LAND; break; }
        }
    }
}
```

`Access_IsAccessible` (`access.cpp:107-257`) applies it: it starts from
`Access_GetModifiedSurfaceType(grid_x, grid_y)` (land view, `:117`) and, when the cell is
occupied, its `STATIONARY` switch turns a `WTRPLTFM` cell into land and clears the block:

```cpp
// access.cpp:151-156 — a stationary (non-connector) structure is blocked by a BRIDGE,
//                      rubble/tape/slab/cones or a mine — NOT by a WTRPLTFM:
if ((unit_flags & STATIONARY) && unit_type != CNCT_4W &&
    ((*it).GetUnitType() == BRIDGE ||
     (*it).GetUnitType() >= LRGRUBLE && (*it).GetUnitType() <= SMLCONES ||
     (*it).GetUnitType() == LANDMINE || (*it).GetUnitType() == SEAMINE)) return 0;

// access.cpp:231-234 — the WTRPLTFM case:
case WTRPLTFM: {
    surface_type = SURFACE_TYPE_LAND;
    result = 4;
} break;

// access.cpp:247-249 — the final surface filter:
if (!(ResourceManager_GetUnit(unit_type).GetLandType() & surface_type)) result = 0;
```

So a land building (`land_type = LAND`) on a `WTRPLTFM` cell sees `surface_type = LAND`,
`LAND & LAND != 0` — **accessible**. On a raw water cell it sees `WATER`, `LAND & WATER == 0`
— **refused** (this is correct, not the defect). A `DOCK`/`SHIPYARD` (`land_type = WATER`)
on raw water sees `WATER & WATER != 0` — accessible directly.

The placement validator is the 2×2 footprint check `UnitsManager_IsAccessible`
(`units_manager.cpp:4982-4996`), four calls of `Access_IsAccessible(..., AccessModifier_
SameClassBlocks)`; it is reached through `UnitsManager_MoveUnitAndParent`
(`units_manager.cpp:1447-1482`, which removes the builder and the tape from the hash and
uses `parent->GetConstructedUnitType()` — the building type, not the tape) and
`UnitsManager_IssueBuildOrder` (`units_manager.cpp:4998-5025`).

## 2. What the port does

The port's placement validator is a **1:1 port** of this chain and already admits a land
building on a platform:

- surface override — `modified_surface_type` (`max_core/src/access/passability.rs:19-42`),
  identical to `access.cpp:950-984` (`mode=false` → `WTRPLTFM`/`BRIDGE` = `LAND`);
- cell check — `is_accessible_ignoring` (`passability.rs:53-222`): the initial
  `modified_surface_type(state, grid, false)` (`:90`), the "stationary structure blocked by
  BRIDGE/rubble/mines, not by WTRPLTFM" gate (`:142-151`), the `WaterPlatform` case
  `surface = LAND; result = 4` (`:206-209`), and the final `land_type & surface` filter
  (`:216-218`);
- 2×2 validator — `is_site_accessible_ignoring` (`max_core/src/production/site_geometry.rs:
  104-136`), the port of `UnitsManager_IsAccessible`, using
  `ACCESS_MODIFIER_SAME_CLASS_BLOCKS` (`:126`);
- the player's gate — `BuildSiteSelect::anchor_is_placeable` / `is_valid_at`
  (`max_app/src/buildsite.rs:231-247`, `:270-303`) call `is_site_accessible_ignoring` with
  the **building** type and the builder ignored, exactly like
  `UnitsManager_MoveUnitAndParent`.

The data is also 1:1: `WTRPLTFM`/`BRIDGE` = `land_type 0x6` (`WATER|COAST`), `DOCK`/
`SHIPYARD` = `0x2` (`WATER`), the constructor/engineer are amphibious `0x7`
(`unit_types.rs:166-167,178-179,122-123,146-147,198-199,222-223`); the builder capability
table `BUILDABLE` (`production/build_rules.rs:10-104`) gives the constructor `Shipyard`
(`:19`) and `Dock` (`:23`), and the engineer `Bridge` (`:45`) and `WaterPlatform` (`:46`).

**Conclusion: the "WATER does not pass" reading is only true for a bare water cell, and the
oracle itself refuses that case.** A cell covered by a `WTRPLTFM` is reported as `LAND` by
`modified_surface_type` and admitted by `is_accessible_ignoring`, so the placement validator
does **not** forbid building on a water platform. The passability side needs no change.

## 3. What to allow / port

1. **Do not weaken `is_site_accessible`/`is_accessible_ignoring`** to admit raw water for
   land buildings — the oracle refuses raw water (`access.cpp:247-249`), and a platform is
   required exactly for that reason. A change there would let a land building float on open
   water, which is not in the original.
2. **Reproduce first** (QA). Build the scenario and, for each step, assert the facts the
   code already guarantees:
   - the engineer can lay a `WTRPLTFM` on the water/coast cell: `is_site_accessible_ignoring
     (WTRPLTFM, …)` is `true` because `WTRPLTFM.land_type (0x6) & WATER|COAST != 0`
     (`unit_types.rs:167`, `passability.rs:216-218`);
   - the finished platform unit exists and sits in `map_hash` at its cell
     (`production/manager_production.rs:507-527` — `ROAD|BRIDGE|WTRPLTFM|CNCT_4W` are
     completed right away, `orders = Await`, wired by `update_connectors`), so
     `modified_surface_type` sees it (`passability.rs:22-38` iterates `units_at`);
   - the constructor/engineer can stand on the platform (amphibious `land_type 0x7`,
     `unit_types.rs:199/223`);
   - the land building's 2×2 site over the platform passes `is_valid_at`
     (`buildsite.rs:270-303`).
3. **If a step fails**, the divergence is in that step (platform spawn / `units_at` /
   builder reachability), not in the passability rule; localize there and fix only the
   failing link. If the whole scenario passes on the current HEAD, the defect is
   environment/repro-specific — lock it with an end-to-end test (mirror
   `mechanics-coast-shot-splash.md` §1.6): "a constructor places a `PowerStation` on a 2×2
   `WTRPLTFM` platform; a `DOCK`/`SHIPYARD` is placed directly on open water; a land
   building on **raw** water is refused".

There is nothing to "port" from the oracle for the passability rule itself — it is already
there. The only missing artefact is a regression test that locks the platform-build case
end-to-end through the order pipeline.

---

## 4. Developer status (2026-12-14)

The passability chain of §3 is unchanged. The reproduction found two port gaps **outside**
the placement validator, both closed now:

1. **The build-site search treated a finished own platform as an occupied cell.**
   `find_build_site`/`site_is_free` (`production/site_geometry.rs`, used by
   `ProductionManager::commit` and by the AI `TaskCreateBuilding`) required an empty cell,
   so the platform footprint was never a candidate (`commit_build` returned
   `BuildError::NoSite`). C++ un-blocks the own platform cell for a non-water building and
   keeps it `AREA_BUILT_IN` for a water-only one (`TaskManageBuildings::
   ClearPlannedBuildings`, `taskmanagebuildings.cpp:435-453`). The port now mirrors the rule
   in `platform_is_build_surface` / `site_is_free[_except]`: an own `WTRPLTFM` is a build
   surface unless the built type is water-only (`land_type == SURFACE_TYPE_WATER`); a
   foreign platform still blocks, as it is not in the team's unit list in C++.
2. **The 1×1 direct-commit branch skipped `UnitsManager_IssueBuildOrder`.**
   `MobileBuildMenu::Build` (`buildmenu.cpp:889`) validates the site before the order, so
   the engineer cannot start a land building on raw water (or a platform on land). The
   port's `BuildMenu::command` used the builder's cell unconditionally; it now runs
   `is_site_accessible_ignoring` and keeps the screen open with the `NoSite` status,
   matching the oracle's `Invalid square` branch (`buildmenu.cpp:960-968`).

The player's explicit 2×2 selection (§3.2) was already correct. The cases are locked by
`game-client/crates/max_core/tests/water_platform_build.rs` (site search, production turn,
dock on open water, refusal on raw water, dock vs platform) and
`game-client/crates/max_app/tests/water_platform.rs` (player input: platform-block site,
dock on open water, engineer's platform, the two refusals).
