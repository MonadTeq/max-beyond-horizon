# Owner bug list — 2026-12-07: oracle rules, port status, what to change

Date: 2026-12-07. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: the owner's five items of 2026-12-07 (items 1 and 4 are one group — complex
resources and auto-allocation). For every item: the oracle rule with file:line, the port
status with file:line, and what to change. The summary table below is the short form; the
sections after it carry the evidence.

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1+4 | Complex resources & auto-allocation | A complex is a **pooled** aggregate: `IsComplexMember` = `CONNECTOR_UNIT\|BUILDING\|STANDALONE` (`unitinfo.hpp:255-257`); `AttachComplex`/`AttachToPrimaryComplex` recursively **merge** the connected subgraph into the lowest-id complex (`unitinfo.cpp:1978-2131`); `Complex::GetCargoInfo` **sums** inventory+capacity per cargo type over all members (`complex.cpp:136-147`, `cargo.cpp:30-68`); withdrawal goes through the pool (`UpdateProduction` step 5 `unitinfo.cpp:3004-3021`, `StartBuilding` `unitinfo.cpp:2757`, `Complex::Transfer` `complex.cpp:178-203`, `ProcessTransfer` `unitinfo.cpp:5294-5364`, `TaskGetMaterials::DoTransfer` `taskgetmaterials.cpp:138-150`); auto-allocation reallocates mining for **raw, fuel and gold** when the balance is negative (`production_manager.cpp:830-901`, `:851-861`) | The facade is real and pooled (`complex.rs`, `alloc.rs:666-752`, `transfer.rs:145-181`, `production/construction_site.rs:248-308`, `power/industry.rs`). **Two gaps:** (1) auto-allocation reallocates only **fuel** mining (`power/industry.rs:121-135`); a raw/gold deficit only pauses a factory (`:200-217`)/shuts the comm tower (`:221-237`); (2) the AI material fetch reads the complex **cache** `complex.raw` instead of the storage sum (`ai/tasks/misc/supply.rs:178-185`) | (1) In the `power/industry.rs` deficit loop add `optimize_cargo_production(…, Raw, -totals.raw, false)` and `…, Gold, -totals.gold, false)` before the pause/off branches (mirror `production_manager.cpp:851-861`); (2) in `supply.rs:178-185` use `crate::alloc::get_cargo_info(...).0.raw` (mirror `taskgetmaterials.cpp:138-150`) |
| 2 | Generator sprite over the engineer | Fixed **layer** order, not a Y-sort across buildings/mobiles: `Populate` puts mobiles in `sea_land_units` (`unitinfogroup.cpp:97-98`) and stationary buildings (non-`LANDPAD`) in `elevated_bridge` (`:142-148`); `RenderGroups` draws mobiles (`:206-208`) **then** buildings (`:210-212`) → building always on top; fallback `RenderLists` `:248-250` same | `unit_draw_layer` (`render/frames.rs:309-333`) returns layer `0` for **both** mobile and stationary (no `STATIONARY` branch), so `draw_order_layered` (`viewport.rs:615-627`) Y-sorts them together by `(layer, y, x)` — the fixed building-vs-mobile order is lost and becomes grid_y-dependent | Give `STATIONARY` a distinct layer in `unit_draw_layer` (mirror `unitinfogroup.cpp:142-148`, exclude `LANDPAD`), above ground mobiles and below `air_units_on_ground`; renumber the `u8` layers and update `render_tests.rs:126`. **Direction flag:** confirm the Interplay DOS order (Klei "building on top" vs painter's Y-sort) before finalizing |
| 3 | Resource distribution always identical | Every new match seeds fresh: `Remote_RngSeed = time(nullptr)` (`game_manager.cpp:2983`, network host `networkmenu.cpp:188`); `GameManager_PopulateMapWithResources` re-seeds from it (`game_manager.cpp:4739`) and places deposits via the RNG (`resource_allocator.cpp:214-276`); the save stores `rng_seed` (`saveload.cpp:493-497`) | Map/RNG generation is seed-correct (`setup/resources.rs`, `generate_map` `setup/generation.rs:70-88`), **but** `NewGameConfig.seed` defaults to a constant `0` on every path (`types.rs:316`, `local/setup.rs:123`, `host.rs:218`) and is never varied — both RNGs are seeded from `0` (`boot.rs:89/207`) | Assign a fresh seed at match creation in the app layer (setup screen "Start" → `LocalSetup.seed`; host build → `HostSessionSettings.seed`), mirror `game_manager.cpp:2983`/`networkmenu.cpp:188`; keep `--seed`/save-load deterministic (already correct) |
| 5 | 'Built/Produced' hint outline-only | The **green blinking** text is the "New %s available" label over the factory/builder: `DrawMap_RenderNamesDisplay` `GNW_TEXT_OUTLINE \| 0x1F` (`drawmap.cpp:756/769`) = black drop shadow + **solid** slot-31 fill (`text.cpp:492-495/521-523`), blinking via the slot-31 cycle (`world.cpp:551`). The "Built/Currently building" **message box** is white `0xFF` + outline, no blink (`message_manager.cpp:102/112/114/220`) | The message box is already correct (`panels/status.rs:374`, `draw_text_gnw_outlined`). The **label** is the defect: `overlays/labels.rs:203-212` and `:310-319` use `draw_text_gnw_shadowed` (the `Text_TextLine` relief, `gnw.rs:444-516`) with `outline == shadow == COLOR_BLACK` → the fill is hollowed into an outline; the green+blink is already wired (`ready_label_color` → slot 31) | Replace the two `draw_text_gnw_shadowed` calls in `overlays/labels.rs` with `draw_text_gnw_outlined` (drop shadow + solid fill), keeping the animated slot-31 green — same fix class as the 2026-12-06 item 6 |

Already correct in the port (do not touch): the pooled complex facade (connectivity merge/split,
`get_cargo_info`/`update_resources_total`, `complex_transfer`, `spend_complex_raw_materials`,
`state_complex_pull`), the seed-deterministic map generator and the save-load
reproducibility (item 3), the "Built/Currently building" message box (item 5), and the
green+blink colour source of the "ready" label (only its draw primitive is wrong).

---

## 1+4. Complex resources and auto-allocation

### 1.1 Oracle rule

**Connectivity and complex membership.** A complex is a pooled aggregate, not a per-building
box. The membership gate is `UnitInfo::IsComplexMember()` (`unitinfo.hpp:255-257`):

```cpp
return (flags & (CONNECTOR_UNIT | BUILDING | STANDALONE)) && !(flags & GROUND_COVER) && id != NO_ID;
```

so a complex spans connected buildings **and** pipelines/connectors (`CONNECTOR_UNIT`) **and**
standalone members (`STANDALONE` — mines, power generators), excluding ground cover. Every
member spawns its own 1-building complex (`unitinfo.cpp:316-317`
`AttachComplex(CreateComplex(team))`).

- **Merge.** `UnitInfo::AttachComplex` (`unitinfo.cpp:1978-2052`) — `Grow` the new complex,
  `Shrink` the old, repoint `complex`, then recurse over all eight `CONNECTOR_*` directions.
  `UnitInfo::AttachToPrimaryComplex` (`unitinfo.cpp:2054-2131`) picks the neighbouring complex
  with the lowest id (`:2065` `building->complex->GetId() < unit_complex->GetId()`) or creates
  a new one (`:2126-2130`), then `AttachComplex` — this is the point where two groups joined by
  a new connector collapse into one pool. `UnitsManager_UpdateConnectors`
  (`units_manager.cpp:2051-2225`) sets the paired `CONNECTOR_*` bits and ends with
  `AttachToPrimaryComplex()` + `Access_UpdateResourcesTotal` (`:2221-2223`).
- **Split.** `UnitInfo::DetachComplex` (`unitinfo.cpp:2275-2313`) shrinks, then each remaining
  connected group gets a fresh `CreateComplex` + `AttachComplex` + `Access_UpdateResourcesTotal`.

**Per-type capacity and the summed pool.** `Cargo_GetInventory` / `Cargo_GetCargoCapacity`
(`cargo.cpp:30-68`) map one unit's `storage` / `ATTRIB_STORAGE` to exactly one of raw/fuel/gold
by `GetCargoType()` — a warehouse stores its own type only (and a `MININGST` reports its raw
buffer too). `Complex::GetCargoInfo` (`complex.cpp:136-147`) **sums** both over every member:

```cpp
if ((*it).GetComplex() == this) {
    materials += Cargo_GetInventory(it->Get());
    capacity  += Cargo_GetCargoCapacity(it->Get());
}
```

**Withdrawal goes through the pool.**

- `UnitInfo::UpdateProduction` step 5 (`unitinfo.cpp:3004-3021`) — the pool → member-storage
  distribution: `storage = min(complex->material, ATTRIB_STORAGE); complex->material -= storage;`
  per cargo type (same for fuel/gold).
- `UnitInfo::StartBuilding` (`unitinfo.cpp:2757`) — `complex->material -= Cargo_GetRawConsumptionRate(...)`.
- `Complex::Transfer` (`complex.cpp:178-203`) — changes the complex fields, then walks members in
  `UnitsManager_StationaryUnits` order and pours/takes per cargo type (`TransferCargo`).
- `UnitInfo::ProcessTransfer` (`unitinfo.cpp:5294-5364`) — the x-fer order: `target->TransferRaw(amount)`,
  `source->GetComplex()->material -= amount`, and on a `storage` shortage
  `source->GetComplex()->Transfer(-amount, 0, 0)` pulls the remainder from the whole complex.
- `TaskGetMaterials::DoTransfer` (`taskgetmaterials.cpp:138-150`) — the AI fetches against
  `source->GetComplex()->GetCargoInfo(materials, capacity)` (the **storage** sum).

**Auto-allocation.** `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`)
drives the end-of-turn deficit loop and reallocates mining for **all three** resources
(`:851-861`): `OptimizeCargoProduction(CARGO_MATERIALS/-FUEL/-GOLD, -total.raw/-fuel/-gold, false)`.
`AllocMenu_Optimize`/`AllocMenu_ReduceProduction` (`allocmenu.cpp:438-565`) iterate the complex's
`MININGST` units (`GetComplex() == complex`), adjusting `raw_mining`/`fuel_mining`/`gold_mining`
(sum ≤ 16) — allocation is per-complex across its mines.

### 1.2 Port status

The complex facade in the port is **real and pooled, not cosmetic**, and it matches the oracle:

- `Complex { raw, fuel, gold, power, workers, buildings, id }` (`max_types/team.rs:147-162`) — the
  `Access_UpdateResourcesTotal` cache; `grow`/`shrink` mirror `Complex::Grow/Shrink`.
- Connectivity: `complex.rs` — `attach_complex` (`:159`), `attach_to_primary_complex` (`:200`),
  `detach_complex` (`:294`), `remove_connections` (`:376`), `update_connectors` (`:547`).
- Summed pool: `alloc.rs:666-696` `get_cargo_info` (inventory + capacity over members, mines
  included), `alloc.rs:715-752` `update_resources_total`; `transfer.rs:145-181` `complex_transfer`
  (= `Complex::Transfer`), `transfer.rs:81-121` `transfer_cargo` (= `TransferCargo`).
- Production withdrawal: `production/construction_site.rs:248-308` `complex_raw_materials` +
  `spend_complex_raw_materials` (drains member raw storages in `Stationary` order), called from
  `production/manager_production.rs:161`; `game/digest.rs:296-325` `state_complex_pull`
  (= `UpdateProduction` step 5).
- Auto-allocation: `alloc.rs:523-551` `optimize_cargo_production` (generic over `MiningKind`) and
  `power/industry.rs:77-276` `optimize_complex` (= `ProductionManager_OptimizeProduction`).

**Two concrete divergences remain.**

1. **Auto-allocation reallocates only fuel mining.** In the deficit loop of
   `power/industry.rs` (`:108-240`) only the fuel branch calls
   `optimize_cargo_production` (`:121-135`); a raw deficit only picks a factory to pause
   (`:200-217`, `Shortage::Raw | Shortage::Workers`), a gold deficit only powers the comm tower
   off (`:221-237`, `Shortage::Gold`). The oracle converts the other resources' mining into raw
   and gold too (`production_manager.cpp:851-861`). `optimize_cargo_production` already supports
   `Raw`/`Gold`; only the call sites are missing.

2. **The AI material fetch reads the complex cache instead of the storage pool.**
   `ai/tasks/misc/supply.rs:178-185` (`do_transfer`, the `TaskGetMaterials::DoTransfer` port):

   ```rust
   let available = match source_info.complex {
       Some(complex) => ctx.world.complex(source_info.team, complex.0 as u16)
           .map(|complex| i32::from(complex.raw)).unwrap_or(0),
       None => i32::from(source_info.storage),
   };
   ```

   `complex.raw` is the `Access_UpdateResourcesTotal` cache = storage **+ the current turn's
   mining production**; the oracle reads `GetCargoInfo` (`taskgetmaterials.cpp:138-150`), i.e. the
   storage sum only. The port can therefore order more than is physically in any member `storage`,
   and the truck stalls waiting. (Secondary, not pool-related: the port collapses the oracle's
   two-branch fill rule `materials.raw >= STORAGE*2 || materials.raw == capacity.raw`
   (`taskgetmaterials.cpp:140-146`) into one `min`.)

### 1.3 What to change

1. `game-client/crates/max_core/src/power/industry.rs` — in the deficit loop, **before** the
   factory-pause (`Shortage::Raw`) and comm-tower-off (`Shortage::Gold`) branches, attempt mining
   reallocation exactly as the fuel branch does: call
   `crate::alloc::optimize_cargo_production(state, team, complex, MiningKind::Raw, -totals.raw, false)`
   and `…, MiningKind::Gold, -totals.gold, false)`, and `continue` (recompute `totals`) when
   `added > 0`. This restores `production_manager.cpp:851-861`.
2. `game-client/crates/max_core/src/ai/tasks/misc/supply.rs:178-185` — compute `available` from
   `crate::alloc::get_cargo_info(&ctx.world.state, source_info.team, complex).0.raw` instead of
   `ctx.world.complex(...).raw` (mirror `taskgetmaterials.cpp:138-150`).

Both edits stay in `max_core` and reuse the existing pooled primitives — no new storage model.

---

## 2. Generator sprite over the engineer

### 2.1 Oracle rule

The map unit pass is `DrawMap_RenderUnits` (`drawmap.cpp:890-900`) → `UnitInfoGroup::ProcessDirtyZone`
(`unitinfogroup.cpp:290-303`) → `Populate()` + `RenderGroups()` (or the `RenderLists()` fallback).
The building-vs-mobile order is a **fixed layer order, not a Y-sort across categories**:

- `Populate` (`unitinfogroup.cpp:73-179`) classifies: `MOBILE_SEA_UNIT | MOBILE_LAND_UNIT` →
  `sea_land_units` (`:97-98`); `STATIONARY` (non-`LANDPAD`) → `elevated_bridge` (`:142-148`).
- `RenderGroups` (`:181-237`) draws the category arrays in a fixed sequence — mobiles first, then
  buildings:
  - `:206-208` `sea_land_units` (the engineer, `MOBILE_LAND_UNIT`);
  - `:210-212` `elevated_bridge` (the `POWGEN` generator — `STATIONARY | STANDALONE`, 1×1; the
    `POWERSTN` — `BUILDING | STATIONARY`, 2×2) — **drawn after** the mobiles.
- The fallback for large dirty zones is the same: `RenderLists` (`:247-250`) runs
  `GroundCoverUnits` → `MobileLandSeaUnits` → `StationaryUnits`.

With the painter's algorithm, "drawn after" = "on top", so in the Klei oracle a stationary
building is always drawn over a mobile unit of the same/adjacent cell. `UnitInfo::Render`
(`unitinfo.cpp:3138-3149`) has no per-type z/height — the ordering lives entirely in
`RenderGroups`/`RenderLists`.

### 2.2 Port status

- `App::draw_units` (`render/units.rs:60-147`) is the single unit+building pass; `hd_sprites.rs`
  has no cross-unit layer/sort (it draws shadow-then-sprite inside the already-ordered loop).
- `unit_draw_layer` (`render/frames.rs:309-333`) returns `4`/`2`/`3`/`1` for effects/missiles/air,
  and **`0` for everything else** (`:332`) — a stationary building (`POWGEN`/`POWERSTN`) has none of
  `EXPLODING`/`MISSILE_UNIT`/`MOBILE_AIR_UNIT`, so it lands in layer `0` together with the engineer
  (`MOBILE_LAND_UNIT`). There is no `STATIONARY` branch.
- `draw_order_layered` (`viewport.rs:615-627`) then sorts by `(layer, y, x)` ascending
  (`:618-624`), so the generator-vs-engineer occlusion becomes **grid_y-dependent** instead of the
  oracle's deterministic fixed order: with `engineer.grid_y > generator.grid_y` the engineer is
  drawn last (over the generator), with `engineer.grid_y < generator.grid_y` the generator is drawn
  last (over the engineer). The fixed building-vs-mobile order is lost.

The port's own doc comment admits the collapse — `render/frames.rs:290-308`: "The collapsed layer 0
is a port simplification: the relative order of the ground-cover sub-groups is the cell order of
`draw_order` anyway."

### 2.3 What to change

In `unit_draw_layer` (`render/frames.rs:309`) add a `STATIONARY` branch before the final `0`, giving
stationary buildings their own layer strictly between ground mobiles and `air_units_on_ground`
(mirror `unitinfogroup.cpp:142-148`: exclude `LANDPAD`, which the oracle puts in `ground_covers`).
Because the layer is a `u8` (`viewport.rs:615`), renumber: `0` = ground mobiles/ground cover,
`1` = stationary buildings (`elevated_bridge`), `2` = `air_units_on_ground`, `3` = `rockets`,
`4` = `air_units_in_air`, `5` = `air_particles_explosions`. Update the returns, the doc comment
(`frames.rs:290-308`) and the test `render_tests.rs:126`
(`the_unit_draw_layers_follow_the_render_groups`).

**Flag for the owner / Reverse Engineer.** The Klei oracle's fixed "building always on top" is the
file:line rule above, but it is itself a re-grouping of the Interplay original. Two points need a
disassembler confirmation before the layer direction is finalised: (a) whether the DOS original
sorts a building against a mobile by their grid_y (painter's algorithm — the task's "Y-sort?"
hint) rather than by a fixed layer, which would put an engineer standing *in front of* (south of)
the generator on top; (b) the within-group y-direction — the oracle iterates its category arrays
**descending** (`unitinfogroup.cpp:182` `GetCount()-1 … --i`) while the port sorts **ascending**
(`viewport.rs:596/618`), which affects unit-vs-unit and building-vs-building overlap (secondary,
independent of this defect). The owner's "generator over engineer" symptom matches the Klei fixed
order; confirm whether the intended rule is "building on top" (Klei) or "in-front unit on top"
(Interplay Y-sort) before implementing.

---

## 3. Resource distribution always identical

### 3.1 Oracle rule

- RNG: `Randomizer_SetSeed` = `Xoshiro128StarStar(SplitMix64(seed)())` (`randomizer.cpp:36-38`);
  consumption via `Randomizer_Generate` (`randomizer.hpp:32-35`).
- **Fresh seed per match**: `game_manager.cpp:2980-2985` — `Remote_RngSeed = time(nullptr);
  Randomizer_SetSeed(Remote_RngSeed);` (single-player/skirmish); network host —
  `networkmenu.cpp:188` `Remote_RngSeed = time(nullptr);` (broadcast via packet 13).
- `GameManager_PopulateMapWithResources` (`game_manager.cpp:4730-4761`) **re-seeds** at `:4739`
  `Randomizer_SetSeed(Remote_RngSeed)`, then places the deposits via `resource_allocator.cpp`
  (`PopulateCargoMap` `:214-220`, `ConcentrateResources` `:222-241`, `SeparateResources`
  `:254-276`) — the terrain surface is static per planet (`.wrl`), only the ore/gold/fuel cells
  are RNG-placed.
- The save stores the seed (`saveload.cpp:493-497` `uint32_t random_seed = rng_seed`); on load the
  map is read back from the file (`saveload.cpp:827-829`), not regenerated, and the RNG is
  re-seeded from the header — so a saved layout is reproducible.

### 3.2 Port status

The deterministic generator is already correct: `setup/resources.rs` threads the `rng` parameter
(`ResourceRange::value` `:23-29`), `populate_map_with_resources` (`setup/placement.rs:154-189`) and
`generate_map` (`setup/generation.rs:70-88`, "rng must be freshly seeded") are pure in the RNG, and
`setup_tests.rs:756-806` locks "same seed — identical map; another seed — another resource map".
Save-load reproducibility is also correct: `game/construct.rs:160` loads the map, `:181` re-seeds
from `save.header.rng_seed`.

The defect is that the seed is **never varied**:

- `boot.rs:89` `let mut rng = Randomizer::new(config.seed);` (map generation) and
  `boot.rs:207` `*state.rng_mut() = Randomizer::new(config.seed);` (simulation) both read
  `config.seed`.
- `NewGameConfig.seed` defaults to `0`: `types.rs:316`, `local/setup.rs:123`, `host.rs:218`
  (`HostSessionSettings::default`); `p2_reference()` (`types.rs:313-335`) and `new_game_config()`
  (`local/setup.rs:352-354`) propagate it. No time/entropy assignment to the match seed exists in
  `max_app/src` (the only non-test `.seed =` writes are CLI `--seed` `cli.rs:754` and soak
  `--seed` `soak.rs:237`; `SystemTime` is used only for planet "Random" and for the save-time seed).
  `max_core` itself is correctly wall-clock-free (`rng.rs:19-21`, HR-3.4).

Result: both RNGs are seeded from the constant `0`, so the ore/gold/fuel layout is byte-identical
across matches.

### 3.3 What to change

Assign a fresh seed at **match creation in the app/setup layer** (not in `max_core`, which stays
wall-clock-free and already accepts an explicit seed):

1. Single-player/skirmish — in `LocalSetup::default()` (`local/setup.rs:123`) or the setup screen's
   "Start" transition that builds `LocalSetup`, replace `seed: 0` with fresh entropy (e.g. low
   32 bits of `SystemTime::now().duration_since(UNIX_EPOCH)`), mirroring `game_manager.cpp:2983`.
2. Network host — in `HostSessionSettings::default()` (`host.rs:218`) or where the host session is
   built (`run.rs:183-193`), generate a fresh seed when `--seed` was not passed, mirroring
   `networkmenu.cpp:188` (guests already consume `settings.rng_seed`, `net/game.rs:58`).
3. Keep determinism where required — `NewGameConfig.seed` stays an explicit field, so `--seed`
   (`cli.rs:754`), tests and save-load remain deterministic; load reproducibility already works
   (`construct.rs:160/181`).

---

## 5. 'Built/Produced' hint font — outline-only, should be filled green blinking

### 5.1 Oracle rule

There are two distinct hints; only one is green/blinking.

- **The green blinking "Produced" label ("New %s available").** `DrawMap_RenderNamesDisplay`
  (`drawmap.cpp:747-777`) branch 2 — a powered plant that produced a unit, or a builder that
  finished a building (`ORDER_STATE_UNIT_READY`) — draws `DrawMap_UnitCompletionLabels`
  (`drawmap.cpp:751`) with `GNW_TEXT_OUTLINE | 0x1F` (`drawmap.cpp:769`; research-completed `:756`
  uses the same). `DrawMap_RenderTextBox` (`:692-745`) → `Text_AutofitTextBox` → `Text_Blit`.
  `GNW_TEXT_OUTLINE` is a **drop shadow + solid fill** (`text.cpp:492-495` the black copy at
  `(+1,+1)`, `:521-523` `buf[offset] = color;`). The `0x1F` (palette slot 31) blinks via the
  slot-31 cycle `World::InitColorCycles` (`world.cpp:551` `{31, 31, 1, TIMER_FPS_TO_MS(6), 0}`).
- **The white "Built" message box.** `GameManager_DrawBuilderUnitStatusMessage`
  (`game_manager.cpp:7893-7933`) — "Currently building: %s. Turns to completion: %i." (`_(ee24)`),
  "Finished building %s …" (`_(1200)/(74d3)/(8c62)`, `_(276c)`) — delegates to
  `MessageManager_DrawMessage(string, MESSAGE_BOX_INFO, MESSAGE_BOX_MODELESS)` (`:7932`). The font
  and colour are in `MessageManager_DrawMessageBoxText` (`message_manager.cpp:102/112/114`):
  `Text_SetFont(GNW_TEXT_FONT_5)`, `color += flags + GNW_TEXT_OUTLINE`, `Text_Blit` — and the value
  passed is `0xFF` (white) (`MessageManager_DrawMessageBox` `:220`). No blink in
  `message_manager.cpp`.

### 5.2 Port status

- The **message box is already correct**: `panels/status.rs:374-382` draws it with
  `draw_text_gnw_outlined(frame, …, palette.rgba(0xFF), palette.rgba(0))` (white fill + black
  shadow); the HD twin `draw_status_message_hd` (`:405-493`) uses `draw_text_hd_outlined` likewise.
- The **"Produced" label is the defect**. `overlays/labels.rs` `draw_map_label` (`:144-220`) draws
  every unit label (research-completed, "New %s available", the yellow name) with the **relief**
  primitive, not the outlined one:

  ```rust
  // overlays/labels.rs:203-212 (and the clipped-row path :310-319)
  draw_text_gnw_shadowed(frame, x, y, font, row,
      color,                       // ready_label_color → slot 31 GREEN (blinking)
      palette.rgba(COLOR_BLACK),   // outline
      palette.rgba(COLOR_BLACK),   // shadow   ← outline == shadow == BLACK
  )
  ```

  `draw_text_gnw_shadowed` (`max_render/src/text/gnw.rs:444-516`) is the `Text_TextLine` **relief**
  algorithm: it fills `base` first (`:487-494`), then overwrites every fill pixel's down-right
  neighbour with `outline` when it is also fill, else `shadow` (`:500-513`). With
  `outline == shadow == opaque black` the down-right diagonal of every stroke is repainted black
  **inside the glyph** — the fill is hollowed into an outline. The correct primitive exists and is
  used elsewhere (`setup/draw.rs:65`): `draw_text_gnw_outlined` (`gnw.rs:521-532`) = shadow copy at
  `(+1,+1)` + solid fill on top, 1:1 with `text.cpp:492-495`. The green+blink is **not** missing —
  `draw_unit_label` (`labels.rs:67`) passes `ready_label_color(app)` → slot `0x1F` through
  `app.animated_palette()` (`labels.rs:377-390`, `overlays.rs:119`); only the primitive destroys the
  fill.

### 5.3 What to change

Replace the two `draw_text_gnw_shadowed` calls in `game-client/crates/max_app/src/overlays/labels.rs`
with `draw_text_gnw_outlined`:

1. `overlays/labels.rs:203-212` (centred row in `draw_map_label`):
   `draw_text_gnw_outlined(frame, x, y, font, row, color, palette.rgba(COLOR_BLACK))`.
2. `overlays/labels.rs:310-319` (clipped row in `draw_clipped_row`):
   `draw_text_gnw_outlined(&mut boxed, 0, 0, font, text, color, palette.rgba(COLOR_BLACK))`.

Keep `color` as the animated slot-31 green from `ready_label_color`, so the fill blinks exactly as
`world.cpp:551`; the yellow unit name (branch 3) goes through the same two call sites and is fixed
by the same replacement. Do not touch `panels/status.rs` (the white message box is already correct).

---

## Appendix A. Verification notes

- Sub-research was performed by four read-only subagents (complex resources & auto-allocation;
  generator/engineer z-order; map-resource seed; 'Built/Produced' hint font). Their file:line
  evidence is incorporated above and cross-checked by the Analyst against first-hand reads of
  `complex.cpp`, `unitinfo.cpp:1978-2131/2904-2973`, `access.cpp:912-934`, `cargo.cpp:30-130`,
  `production_manager.cpp:84-209`, `unitinfogroup.cpp` (full), `drawmap.cpp:747-777`,
  `game_manager.cpp:7610-8072`, `message_manager.cpp:96-114/206-220`, `text/gnw.rs:433-532`, and
  the port files `complex.rs`, `alloc.rs`, `transfer.rs`, `production.rs`, `power/*`,
  `render/frames.rs`, `render/units.rs`, `viewport.rs`, `overlays/labels.rs`, `panels/status.rs`,
  `setup/*`, `rng.rs`. The oracles were not modified.
- Cross-referenced existing docs: `docs/analysis/visual-1to1-status.md` §15.2/§20.3/§28/§46.2,
  `docs/analysis/owner-bugs-2026-12-06.md` (item 6 — the same `draw_text_gnw_shadowed` →
  `draw_text_gnw_outlined` fix class as item 5 here), `docs/glossary.md`, `docs/domain-map.md`.
- Terminology per the glossary: `raw` (materials) / `fuel` / `gold` / `power` / `workers`; the
  complex is the pooled `Complex`; "x-fer" = the transfer order (`ORDER_TRANSFER`); "auto-allocation"
  = the mining reallocation of `ProductionManager_OptimizeProduction`/`OptimizeCargoProduction`.
- Open questions to confirm before finalising: the Interplay DOS z-order direction for
  building-vs-mobile and the within-group y-direction (item 2) — flagged in §2.3.
