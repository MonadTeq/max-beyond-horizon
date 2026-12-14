# Owner bug list — 2026-12-14b: gold refinery placement (again), water-platform Z-order, X-FER complex source

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: three owner defects of 2026-12-14 (second batch). For every defect: the oracle rule
with file:line, the port status with file:line, and what to change. Item 1 revisits the gold
refinery of `gold-refinery-rubble-clearing-oracle.md` (`save4.dta`) and pins what remains after
the two placement fixes; item 2 is the Z-order of the water platform; item 3 is the X-FER
resource source.

Terminology (per `object-classifier.md` / `glossary.md`): "site" = the `LRGTAPE`/`LRGCONES`/
`LRGSLAB` decals of a mobile build; "ribbon"/"tape" = `LRGTAPE`; the "complex" = the connected
group of stationary buildings with a common `Complex` pool (`raw`/`fuel`/`gold`).

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port root (file:line) | What to change |
|---|---|---|---|---|
| 1 | Gold refinery again lands off its site (`save4.dta`) | `SpawnNewUnit` anchors the building on the site decal **at the builder's cell** — `Access_GetConstructionUtility(team, grid_x, grid_y)` (`access.cpp:1773-1791`, matches `LRGTAPE..SMLCONES`, no parent), deploy at `utility_unit->grid_x/grid_y` (`unitinfo.cpp:3529-3534`) | `construction_utility_for_builder` (`construction_site.rs:83-120`) = covering (parented tape) → **first parented (any cell)** → cell (tape only); the deploy guard `builder_site_overlaps` (`:261-281`) refuses only an *overlapping parented tape* | drop the "first parented" non-cell fallback and the parent/tape-only narrowing — make the anchor the oracle's cell lookup over `LRGTAPE..SMLCONES`; extend the deploy guard to refuse any second site of the same order |
| 2 | The water platform draws **over** the constructor and the site | `UnitInfoGroup::RenderGroups` draws `water_platform` before `ground_covers` (tape/cones) and before `sea_land_units` (constructor) (`unitinfogroup.cpp:181-237`, `:186-188/202-204/206-208`) | `unit_draw_layer` (`render/frames.rs:399-442`) collapses all ground-level groups into layer `0` and `draw_order_layered` sorts it by `(layer, y, x)` (`max_render/viewport.rs:615-627`) — no fixed sub-order | add a sub-layer (secondary sort key) that keeps `torpedo < water_platform < slab/road < rubble < mines < tape/cones < land/sea` before the `(y, x)` tie-break |
| 3 | X-FER takes resources from the unit's local storage, not the complex | `TransferMenu_GetUnitCargoInfo` uses the **complex stock** when the source's complex differs from the destination's (`transfermenu.cpp:37-73`); `UnitInfo::ProcessTransfer` deducts the complex pool and spills across members (`unitinfo.cpp:5294-5380`, `complex.cpp:149-203`) | already faithful: `transfer_menu_cargo_info` (`transfer.rs:338-370`) + `process_transfer` (`transfer.rs:270-330`) take from the complex; the only divergence is the no-complex shortfall (`transfer.rs:308-322` vs `SDL_assert`, `unitinfo.cpp:5318`) | reproduce first; if a transfer visibly drains one building only, the fault is in the complex-stock cache (`get_cargo_info`/`update_resources_total`, `alloc.rs:622-672`), not in `transfer.rs` |

---

## 1. Gold refinery — the placement anchor, again (`save4.dta`)

### 1.1 Oracle rule — the anchor is the site decal at the builder's cell

`UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3520-3592`), the mobile-builder branch, takes the
builder's **own cell** and resolves the site from it:

```cpp
// unitinfo.cpp:3520-3534 (abridged)
} else {
    int32_t position_x = this->grid_x;          // the builder's cell
    int32_t position_y = this->grid_y;
    ...
    utility_unit = Access_GetConstructionUtility(team, position_x, position_y);
    SDL_assert(utility_unit != nullptr);        // ← a correct game never reaches this off-site
    utility_unit = UnitsManager_DeployUnit(GetConstructedUnitType(), team, nullptr,
                                           utility_unit->grid_x, utility_unit->grid_y, 0, false, true);
```

`Access_GetConstructionUtility` (`access.cpp:1773-1791`) is **cell-only and parentless**:

```cpp
// access.cpp:1781-1785
for (auto it = units->Begin(); it != it_end; ++it) {
    if ((*it).team == team && (*it).GetUnitType() >= LRGTAPE && (*it).GetUnitType() <= SMLCONES) {
        unit = it->Get();
        break;
    }
}
```

`LRGTAPE..SMLCONES` (`resourcetable.hpp:44-49`: `LRGTAPE=0xF`, `SMLTAPE=0x10`, `LRGSLAB=0x11`,
`SMLSLAB=0x12`, `LRGCONES=0x13`, `SMLCONES=0x14`) is the **whole site** — tape, slab and
cones, all deployed at the same `site` cell, so the anchor is the site cell whichever decal is
found first. The lookup does **not** read `parent`: the builder is on the tape because
`PositionInTape` (`unitinfo.cpp:4414-4483`) drives it there, not because the tape is parented to
it.

### 1.2 Port root — three remaining non-oracle anchors/guards

The completion path is `spawn_new_unit` (`manager_production.rs:348-421`): the cell is
`construction_utility_for_builder(self.state, team, id, builder.grid)` (`:393`) and the building
is spawned there (`:423`). The lookup (`construction_site.rs:83-120`):

```rust
for id in state.unit_ids_in_order() {
    ... candidate.parent_unit == Some(builder) && matches!(candidate.unit_type, LargeTape | SmallTape) ...
    if parented.is_none() { parented = Some(candidate.id); }            // first parented
    if site_covers(candidate.unit_type, candidate.grid, site) {          // covering
        covering = Some(candidate.id); break;
    }
}
covering.or(parented).or_else(|| construction_utility(state, team, site))
```

Three things remain, matching the three areas the owner asked to check:

1. **Tape priority — the "first parented" fallback is a non-cell anchor.**
   `covering.or(parented)` (`construction_site.rs:117-118`). When no parented tape covers the
   builder's cell (the builder drifted off the footprint) the port returns the **first parented
   tape in list order**, which may be a stale tape of an earlier, un-cleaned site. The oracle has
   no such fallback: `Access_GetConstructionUtility` is cell-only, returns `nullptr`, and
   `SpawnNewUnit` asserts (`unitinfo.cpp:3531`). The fallback turns "the builder drifted" into
   "the building moved to the abandoned site" — exactly the reported symptom. It is the only
   remaining non-cell anchor in the completion path.

2. **Overlap — the deploy guard is narrower than the invariant it protects.**
   `deploy_construction_site` refuses a second site only when a tape already stands at the exact
   cell (`construction_site.rs:315`, tape-only) or a **parented tape overlaps** the new site
   (`builder_site_overlaps`, `:261-281`, tape-only). A second deployment at a **non-overlapping**
   cell (a drift of ≥ footprint cells) passes both checks and spawns a second tape; the
   completion then anchors on whichever tape covers the builder, moving the building off the
   plan's site. The oracle needs no guard because `StartBuilding`
   (`unitinfo.cpp:2776-2793`) deploys the site once per build order.

3. **Attribution — the lookup keys on `parent_unit` and on the tape only.**
   `construction_utility_for_builder` steps 1–2 and the guard `builder_site_overlaps` both
   require `parent_unit == Some(builder)`, and every lookup matches only `LargeTape | SmallTape`
   (not cones/slab). The oracle keys on **nothing but the cell** and on the whole
   `LRGTAPE..SMLCONES` range. So a site whose tape's parent was cleared/re-attributed, or whose
   tape was removed while its slab/cones remain, is invisible to the port's anchor while the
   oracle still resolves it (or, symmetrically, a stale *parented* tape is visible to the port
   but not to the oracle).

### 1.3 What to change

1. **Anchor by cell, like the oracle.** Reduce `construction_utility_for_builder`
   (`construction_site.rs:83-120`) to the cell lookup, matching
   `Access_GetConstructionUtility`: find the first team unit with
   `unit_type ∈ {LargeTape, SmallTape, LargeSlab, SmallSlab, LargeCones, SmallCones}` at
   `builder.grid`, and return its `grid`. Drop the "first parented" fallback; `spawn_new_unit`
   already recovers correctly when the lookup is empty (`manager_production.rs:397-412` drops
   the stale queue). If a parent-based "covering" convenience is kept for the drift-within-
   footprint case, it must be a fallback *after* the cell lookup fails, never a replacement for
   it, and it must pick the parented site nearest the builder's cell — not the first in list
   order.
2. **Widen the deploy guard to "one site per order".** `builder_site_overlaps`
   (`construction_site.rs:261-281`) must refuse a second deployment whenever the builder already
   carries **any** live site (tape, slab or cones) for the same order — regardless of whether the
   new footprint overlaps and regardless of the tape's parent link. The safest form: if any
   team site decal of the `LRGTAPE..SMLCONES` set is already parented to the builder (or stands
   on the builder's current site footprint), refuse to deploy again.
3. **Lock with a regression test** that covers the two uncovered cases: (a) the builder drifts
   off the footprint **and** carries a stale tape (completion must not move to the stale site),
   and (b) a second, non-overlapping deployment is refused. Extend
   `completion_ignores_a_stale_tape_of_the_same_builder` and
   `gold_refinery_repro_from_save4_stays_on_its_site` (`tests/production.rs:1430/1512`) with
   these variants.

---

## 2. Water platform — Z-order above the constructor and the site

### 2.1 Oracle rule — the platform is the lowest ground layer

The on-map sprite order is `UnitInfoGroup::RenderGroups` (`unitinfogroup.cpp:181-237`), a fixed
group order (bottom to top):

```text
torpedos                     :182-184
water_platform               :186-188   ← WTRPLTFM
passeable_ground_cover       :190-192   ← SMLSLAB/LRGSLAB/ROAD/WALDO/BRIDGE (not elevated)
land_rubbles                 :194-196
sea_land_mines               :198-200
ground_covers                :202-204   ← LRGTAPE/LRGCONES/SMLTAPE/SMLCONES + LANDPAD
sea_land_units               :206-208   ← CONSTRCT/ENGINEER/tanks/ships
elevated_bridge              :210-212   ← stationary buildings
air (shadow, ground, air), rockets, explosions :214-236
```

`Populate` (`unitinfogroup.cpp:97-165`) classifies `WTRPLTFM` into `water_platform`
(`:128-130`), the tapes/cones into `ground_covers` (`:137-139`), and the constructor/engineer
(`MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`) into `sea_land_units` (`:97-98`). `GetDrawLayer`
(`unitinfo.cpp:1191-1228`) gives `WTRPLTFM = 2` (`:1200-1202`) for the list-order path.

Net rule: a `WTRPLTFM` is drawn **before** (below) the site tape/cones and **before** (below) the
constructor, whatever their `grid_y`. No Y value can promote a platform over a builder or a site.

### 2.2 Port root — the ground layer was flattened to a Y-sort

The sprite pass (`render/units.rs:125-151`) assigns each unit a layer with `unit_draw_layer`
(`render/frames.rs:399-442`) and sorts with `draw_order_layered` (`max_render/viewport.rs:615-627`).
`unit_draw_layer` returns `0` for **all** of: torpedoes, the water platform (`GROUND_COVER`,
`:430-432`), every other ground cover (tape/cones/slab/road/mines), and every land/sea mobile
(the final `0` at `:441`); only the stationary building (`:437-439`), aircraft and effects get
higher layers. `draw_order_layered` then sorts layer `0` purely by `(layer, y, x)`
(`viewport.rs:618-624`), so within that layer the platform, the tape and the constructor compete
by screen row. A platform cell south of the constructor/tape (a larger `y`) is drawn after them
— **on top** — which is the reported defect. The oracle's fixed sub-order (platform below tape
below constructor) is lost.

The existing test `the_unit_draw_layers_follow_the_render_groups`
(`render_tests.rs:156-224`) pins the coarse layer for the *tape* (layer `0`) and for a building
(layer `1`) but does **not** pin the platform-versus-tape/mobile sub-order;
`a_stationary_building_keeps_its_fixed_layer_over_a_mobile_unit` (`:236-275`) covers only the
building-over-mobile separation.

### 2.3 What to change

Restore the within-layer `0` order of `RenderGroups` as a **secondary sort key**, keeping the
coarse layers (0–5) intact for the aircraft/building separations:

- In `unit_draw_layer` (`render/frames.rs:399-442`) return a sub-layer for ground-level units:
  `torpedo = 0`, `water_platform = 1`, slab/road/waldo/`BRIDGE` (not elevated) = 2,
  rubble = 3, mines = 4, tape/cones/`LANDPAD` = 5, and any other land/sea mobile = 6. This is
  the `RenderGroups` order `:182-208` and already exists in the simulation-side `draw_layer`
  (`game/groups.rs:267-277`) — reuse it rather than re-derive it.
- Extend `draw_order_layered` (`max_render/viewport.rs:615-627`) to sort by
  `(layer, sub_layer, y, x)` — the sub-layer only re-orders within a layer, so the aircraft/
  effect guarantees are unchanged.
- Add a test: a `WTRPLTFM` and a constructor (and a `LRGTAPE`) on the same/adjacent cells must
  draw the platform first on both Y orders, mirroring
  `a_stationary_building_keeps_its_fixed_layer_over_a_mobile_unit`.

---

## 3. X-FER — the resource must come from the complex pool

### 3.1 Oracle rule — transfer reads and drains the complex

Two sides decide the resource source.

**The menu amount** — `TransferMenu_GetUnitCargoInfo` (`transfermenu.cpp:37-73`): when the
source has a complex **different** from the destination's, the stock is the whole complex
(`GetCargoInfo`, `:43-68`); only otherwise is it the unit's local `storage` (`:70-71`).

**The movement** — `UnitInfo::ProcessTransfer` (`unitinfo.cpp:5294-5380`), reached from
`UnitsManager_ProcessOrderTransfer` (`units_manager.cpp:3136-3139`). For RAW (`:5307-5325`),
FUEL (`:5327-5343`) and GOLD (`:5345-5363`) it does the same three steps:

```cpp
target->TransferRaw(transfer_amount);                    // target storage + complex
if (source->GetComplex()) {
    source->GetComplex()->material -= transfer_amount;   // (1) the complex pool
}
if (source->storage >= transfer_amount) {
    source->storage -= transfer_amount;                  // (2) the source's own storage
} else {
    SDL_assert(source->GetComplex());                    // a mobile source can never run short
    transfer_amount -= source->storage; source->storage = 0;
    source->GetComplex()->Transfer(-transfer_amount, 0, 0); // (3) drain the rest of the complex
    source->GetComplex()->material += transfer_amount;      //     compensate the double take
}
```

`Complex::Transfer` (`complex.cpp:178-203`) spreads the delta over member storages in
`UnitsManager_StationaryUnits` order via `Complex::TransferCargo` (`:149-176`). So the amount
comes from the **complex pool**: the source's own storage first, then the connected buildings.
The entry point `GameManager_TransferCargo` (`game_manager.cpp:4634-4678`) resolves the target
(`GetUnitWithCargoType`, `:4642-4643`), `SetParent` (`:4646`), runs the menu (`:4648`) and issues
`ORDER_TRANSFER` with the signed `transfer_cargo` (`:4653-4655`).

### 3.2 Port root — already complex-based; the only gap is the no-complex shortfall

The port is a faithful port of both sides:

- the menu — `transfer_menu_cargo_info` (`transfer.rs:338-370`): complex stock for a foreign
  target (`:353-364`), local storage otherwise (`:366-369`);
- the movement — `process_transfer` (`transfer.rs:270-330`): target `transfer_cargo_kind`
  (`:297`), complex-field deduction (`:300-302`), source storage (`:306-307`), and on shortage the
  spill `complex_transfer` + compensation (`:308-322`); `transfer_cargo_kind` (`:188-235`) =
  `TransferRaw/Fuel/Gold`, `complex_transfer` (`:145-181`) = `Complex::Transfer`,
  `transfer_cargo` (`:81-121`) = `TransferCargo`;
- the AI supply path `do_transfer` (`ai/tasks/misc/supply.rs:155-207`) also reads the complex
  stock for a stationary source (`:183-190`);
- the order processor `process_order_transfer` (`unit_order/orders_misc.rs:256-269`) calls
  `process_transfer`.

The one divergence: when the source has **no** complex and its storage is short, the oracle
asserts (`SDL_assert(source->GetComplex())`, `unitinfo.cpp:5318`) — a correct game never reaches
it — while the port silently zeroes the storage and drops the remainder (`transfer.rs:308-322`
guards the spill with `source_complex.is_some()`). That is a crash-safety divergence, not the
"takes from local storage" symptom.

### 3.3 What to change

1. **Reproduce before changing `transfer.rs`.** The transfer already drains the complex; a
   "drains only one building" symptom is not produced by `transfer.rs`. Capture the live X-FER
   and assert, per the oracle: the menu `give_max` equals the complex stock
   (`transfer_menu_cargo_info`), and after `Done` the source's `storage` plus the connected
   members' storages drop by the amount while the target rises by it. Re-run
   `xfer_takes_materials_from_the_whole_connected_complex` (`tests/transfer.rs:135`) and
   `process_transfer_from_complex_spills_across_buildings` (`src/transfer_tests.rs:183`).
2. **If the complex stock is wrong**, the fault is the complex cache, not the transfer:
   `get_cargo_info` (`alloc.rs:622-652`) must sum every member's `storage` and
   `update_resources_total` (`alloc.rs:671+`) must rebuild the `Complex::{raw,fuel,gold}` fields
   so `process_transfer`'s `add_complex_field`/`complex_transfer` stay in sync with the physical
   storages. A desync there would make the "pool" drain the wrong amount.
3. **Optionally** align the no-complex shortfall with the oracle by treating it as an invariant
   (drop the excess rather than fabricate debt), and document the deliberate divergence in the
   `transfer.rs` header so it is not mistaken for the reported defect.

---

## Resolution

Developer, 2026-12-14. No oracle was modified.

- **Item 1 — anchor by cell, one live site per order.** `construction_utility_for_builder`
  is now the oracle's cell lookup over `LRGTAPE..SMLCONES` (no parent, no first-parented
  fallback); a builder off the footprint drops the stale order instead of moving the
  building to an abandoned tape. The clearing lookup stays parent-aware as the documented
  `owner-bugs-2026-12-07c.md` §1 port extension. The deploy guard refuses a second live
  tape/cone of the same builder at any cell; permanent `LRGSLAB`/`SMLSLAB` foundations
  are not live sites and still allow a later construction. Tests:
  `completion_ignores_a_stale_tape_of_the_same_builder`,
  `completion_with_a_builder_off_site_drops_the_order`,
  `completion_off_the_site_drops_the_order_instead_of_using_the_parent_tape`,
  `gold_refinery_repro_from_save4_stays_on_its_site` (both overlapping and
  non-overlapping second deployments), `a_foundation_slab_does_not_block_a_new_site`.
- **Item 2 — ground-level Z sub-order.** `unit_draw_layer` now returns a `DrawLayer`
  (`layer`, `sub_layer`) and `draw_order_layered` sorts by `(layer, sub_layer, y, x)`.
  The sub-layer order is `torpedos` < `water_platform` < passable cover < rubble <
  mines < `ground_covers` (tape/cones/`LANDPAD`) < land/sea mobiles, with elevated
  bridges in the building layer. The code moved to `render/layers.rs` under HR-2.2.
  Tests: `the_unit_draw_layers_follow_the_render_groups`,
  `a_stationary_building_keeps_its_fixed_layer_over_a_mobile_unit`,
  `a_water_platform_is_drawn_below_the_site_and_the_constructor`, and the viewport
  sub-layer sort test.
- **Item 3 — complex-less mobile units and X-FER.** The root cause was
  `spawn_new_unit` copying the builder's `complex` onto every spawned unit; C++
  `UnitsManager_DeployUnit` ignores its complex argument and only a complex-member type
  gets a complex from `UnitInfo::UnitInfo`. The copy is removed. Loading repairs
  port-produced saves by clearing a complex on a non-member unit and shrinking the
  complex count. The BT driver now issues the `TaskGetMaterials::DoTransfer` equivalent
  (a raw source transfers to the mobile builder) so a factory-produced Engineer can
  build. Tests: `factory_produced_mobile_unit_has_no_complex_and_xfer_reads_the_pool`,
  `load_clears_a_complex_from_a_non_member_unit`; the existing BT training suite is green.
- **save4.dta reproduction (local, gitignored).** Before the fix the loaded save had
  mobile `Constructor 357` (team 0) with `complex = Some(1)`; after the fix it has
  `complex = None` and the X-FER menu from `MaterialStorage 285` (local storage 47)
  reports the complex pool **107**. For item 1, moving builder 129 off its site while
  its stale tape 288 sits at `(85,16)` adds no GoldRefinery on the stale site. For item
  2, the saved scene's platform `(78,21)` has layer `(0,1)`, tape `(77,20)` `(0,5)` and
  constructor `(78,20)` `(0,6)`: the draw order is platform, tape, constructor.
- **Gates.** `cargo nextest run --profile ci`: 3792 passed, 28 skipped; `cargo fmt
  --check` and the workspace clippy block pass; all lock scripts pass (including the
  file-size lock after splitting `render/layers.rs` and `render_draw_tests.rs`);
  `phase4_crc`/`phase5_ai_determinism`/`p7` CRC pins are unchanged; all 26 QA scripts run
  and all 20 golden checks pass (no frame re-capture).
