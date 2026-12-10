# The site when the builder dies, the factory smoke and the working factory frame

Date: 2026-12-05. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates`; the art bank regeneration — with the Graphics Programmer, if
needed).

Sources of truth (in the project's priority order): **Interplay Oracle** (the original
game's data: `origins/max-original/MAX.RES`, the empirical DOS footage and the parsed formats
in `origins/max-original-dasm/`), then **Klei Oracle** (`origins/max-cpp-port/` — "file:line"). The
oracles were not modified. The port — `game-client/crates` (`max_core`, `max_app`,
`max_render`) and the art bank `qa/tools/art-bank`.

Terminology — per `object-classifier.md` and the project's accepted one: the site =
the `LRGTAPE`/`SMLTAPE` tape + the `LRGCONES`/`SMLCONES` cones + the
`LRGSLAB`/`SMLSLAB` slab; "constructor" — `CONSTRCT`, "engineer" — `ENGINEER`;
"plants" — the producing buildings `LIGHTPLT`/`LANDPLT`/`AIRPLT`/`SHIPYARD`/`TRAINHAL`;
"power station" — `POWERSTN`, "generator" — `POWGEN`.

---

## 0. Summary

| # | Symptom | Oracle rule (file:line) | Root in the port | Fix |
|---|---|---|---|---|
| 1 | The site stays when the building constructor dies | `units_manager.cpp:3646-3805` (BuildClearing: `:3759-3778` + `access.cpp:1583-1627`) | a double order restoration in `start_explosion` (`max_core/src/unit_order.rs:3712-3714`): the dead builder arrives at the clearing with the `AWAIT` order, not `BUILD`, the `access.rs:2423` condition is false | one `restore_orders()` call instead of the manual assignment and the second restoration; align the clearing condition with C++ |
| 2 | The factory smoke became a bright-blue glow | the smoke — the pixels of the `image_base + 1` frame in the cyclic slots 17–30 (`world.cpp:542-557`, measured from `MAX.RES`); the colors — the gray 25–30 | the HD sprite bank is quantized by **COLOR.PAL**, where slots 9–31 are the placeholder magenta; all smoke indices "stuck" and the tie-break reduced them to index 9 (runtime — light blue) | the quantizer's preview palette — the game's real system palette; regenerate the bank |
| 3 | A factory without raw looks working | the `image_base + 1` frame only on a really building factory: `unitinfo.cpp:2768` (StartBuilding), `:3517` (SpawnNewUnit), `:4262` (CancelBuilding), `production_manager.cpp:702` (ValidateIndustry → BUILD_ABORT) | `factory_on_frame_active` (`max_app/src/render.rs:311-318`) does not account for the `build_paused` pause — the port keeps the pause in `ORDER_BUILD` (`production.rs:1781-1804`) | use the ready predicate `production::is_construction_running` (`production.rs:311-317`) |

---

## 1. Bug 1. "When the building constructor is destroyed, the site stays"

### 1.1 The oracle rule

**What the site and TempTape are.** The site-selection ghost is a temporary tape
`GameManager_TempTape` with the builder parent (spawn — `buildmenu.cpp:924`). A
placed site is real world units: `DeployConstructionSiteUtilities` places the tape
and the cones, and the tape gets **the builder as its parent** (`unitinfo.cpp:3802-3827`,
`SetParent(this)` at `:3826`); the slab is added by `PrepareConstructionSite`
(`unitinfo.cpp:4122-4145`).

**TempTape clearing on death.** `UnitsManager_DestroyUnit` removes the selection
ghost whose parent is the dying unit: `units_manager.cpp:2289-2293`
(`GameManager_TempTape->GetParent() == unit` → the tape is destroyed and
`TempTape = nullptr`). On selection cancel the ghost is removed by
`GameManager_SelectBuildSite` (`game_manager.cpp:3539-3542`).

**Clearing a placed site when the builder dies.** The death goes through the
explosion:

1. Receiving lethal damage (`UnitInfo::AttackUnit`, `unitinfo.cpp:1612-1616`): after
   `CheckIfDestroyed()` the unit moves to `ORDER_EXPLODE`/`ORDER_STATE_INIT`.
2. `UnitsManager_StartExplosion` (`units_manager.cpp:3915-4004`) places the
   explosion effect and calls `unit->RestoreOrders()` (`:3993`). An important
   nuance: before the explosion the builder's `prior_orders` is already
   `ORDER_BUILD` (written by `SetNewOrderInt` at the `EXPLODE` transition), and
   `orders` is `EXPLODE`, so the special case `prior == orders` in `RestoreOrders`
   (`unitinfo.cpp:3783-3794`) **does not fire** — the dead builder returns to
   `ORDER_BUILD`/`BUILD_IN_PROGRESS` with a non-zero `build_time`. That is exactly
   the flag the clearing reads.
3. `UnitsManager_ProgressExplosion` (`units_manager.cpp:4006-4032`) in the middle of
   the explosion animation releases the parent and, if it died, calls
   `UnitsManager_BuildClearing(parent, true)` (`:4015-4023`).
4. `UnitsManager_BuildClearing` (`units_manager.cpp:3646-3805`):
   - `is_build_unfinished = unit->build_time != 0` (`:3656`);
   - `UnitsManager_DestroyUnit(unit, mode)` (`:3753`);
   - **the site clearing rule** (`:3759-3778`): if the unit has the
     `BUILDING|STANDALONE` flags, or `orders == ORDER_BUILD` and the construction is
     unfinished, or `orders == ORDER_CLEAR`, then `Access_DestroyUtilities(cell,
     remove_slabs = true, remove_rubble = …, false, false)` (`:3777`) — i.e. **the
     tape and the cones are always removed, the slab — by `remove_slabs`**;
   - for a constructor (`CONSTRCT` + `ORDER_BUILD` + the small rubble `SMLRUBLE`)
     the cell is first moved to the site's anchor
     (`Access_GetConstructionUtility`, `:3761-3774`) — a constructor can stand in a
     corner of a 2×2 site.
5. `Access_DestroyUtilities` (`access.cpp:1583-1627`): `SMLTAPE`/`LRGTAPE`/
   `SMLCONES`/`LRGCONES` — always (`:1591-1596`), the slabs — at `remove_slabs`
   (`:1604-1609`).

**The oracle result:** when the builder dies during construction, the site (tape,
cones and slab) is **removed from the map**, the rubble (`SMLRUBLE`/`LRGRUBLE`)
stays on the cell per the usual rules. The selection ghost (TempTape) is removed
separately — in `DestroyUnit` by the parent.

**A reservation on the Interplay Oracle.** There is no direct disassembly of the
DOS `BuildClearing` analog in `origins/max-original-dasm/` at the snapshot moment; the rule
above is per the Klei Oracle, which is a line-by-line port of the original and per
the project rules serves as the structure/name reference. If the owner needs an
Interplay-grade proof, the cross-check point is the RE bench (`origins/max-original-dasm/`,
DOSBox-X), see `README.md` and `findings-order-state-cargo.md` (the methodology:
`maxrun.flat` + LE fixups).

### 1.2 The probable root in the port

The port has the full clearing analog — `access::build_clearing`
(`game-client/crates/max_core/src/access.rs:2368-2441`) — and calls it from
`unit_order::progress_explosion` (`unit_order.rs:3746-3779`). But the utility
clearing condition in `access.rs:2418-2426` requires `unit.orders == Build` (or
quad/`STANDALONE`), and the dead builder arrives there with the **`AWAIT`** order
due to the double restoration in `start_explosion`:

- `game-client/crates/max_core/src/unit_order.rs:3712-3714`: first the manual
  `orders = prior_orders; state = prior_state` (→ `BUILD`/`BUILD_IN_PROGRESS`), then
  `restore_orders(...)` (`unit_order.rs:205-220` — the full port of
  `UnitInfo::RestoreOrders`). The second call sees `prior == orders == Build` and
  for `CONSTRCT` (which is not in the exception list `unitinfo.cpp:3784-3785`)
  moves both the order and the prior to `AWAIT`/`EXECUTING_ORDER`.
- Then `state` is overwritten with `Destroy` (`unit_order.rs:3723`), and the order
  stays `AWAIT`. In C++ at this moment the order is `ORDER_BUILD` (one restoration,
  `units_manager.cpp:3993`).
- So in `access.rs:2423` the condition `unit.orders == UnitOrder::Build` is false,
  `destroy_utilities` is not called — **the tape, the cones and the slab stay on
  the map** with the dead builder as the "parent".

Secondary divergences of the same function (close together with the fix):

- no `ORDER_CLEAR` branch (the bulldozer: C++ removes the utilities and does **not**
  touch the rubble — `skip_rubble_removal`, `units_manager.cpp:3741-3745, 3759-3778`);
- no cell move to the site's anchor for `CONSTRCT` (`:3761-3774`);
- the condition without the `build_time != 0` refinement (C++ clears only the
  unfinished construction).

The selection ghost in the port is pure presentation (`max_app/src/buildsite.rs`),
there is no world unit, so the `DestroyUnit` clearing is not needed for it; when
the builder dies in the `SELECT_SITE` mode the ghost must be removed by the UI
(check that the selection/order reset removes it).

### 1.3 What the Developer must change

1. In `start_explosion` (`max_core/src/unit_order.rs:3712-3714`) remove the manual
   `orders/state` assignment — keep **one** `restore_orders()` call (it already
   contains the C++ `RestoreOrders` special case). The post-fix invariant: the dead
   constructor has `orders == prior_orders == Build`, as in C++.
2. Align the clearing condition in `access::build_clearing` (`access.rs:2418-2426`)
   with the C++ `:3759-3778`: `BUILDING|STANDALONE` (already there as
   `is_quad()|STANDALONE`), `Build && build_time != 0`, `Clear`; for `CONSTRCT` +
   `Build` + `SMLRUBLE` — move the cell to the site's anchor
   (`construction_utility`) before `destroy_utilities`; for the bulldozer in
   `Clear` — do not remove the rubble.
3. Check the removal of the UI site ghost when the builder dies in `SELECT_SITE`.

### 1.4 Regression test

- **Unit** (`max_core/src/unit_order_tests.rs`): after `start_explosion` a
  constructor in `ORDER_BUILD` with `build_time > 0` keeps the order and the prior
  as `Build` (one restoration, the special case does not fire) — a direct test of
  the double restoration.
- **Integration** (`max_core/tests/*.rs`): the site stands, the constructor builds
  (`build_time > 0`) → kill it (an attack/`hits = 0` → `ORDER_EXPLODE`) → run the
  ticks to the explosion animation end → the map has **no** `LRGTAPE`/`LRGCONES`/
  `LRGSLAB`, there is `SMLRUBLE` (on land), the builder is removed. The `ENGINEER`
  variant (1×1, `SMLTAPE`/`SMLCONES`/`SMLSLAB`) — the same.
- **QA** (optional, `qa/scripts/`): the "constructor builds → the enemy
  kills → frame: no site, the rubble in place" scenario.

---

## 2. Bug 2. "The factory smoke became a bright-blue glow"

### 2.1 The oracle rule: how the original animates a plant

**There is no frame cycle and no FLC.** The plants in `MAX.RES` are multi-frame
sprites (`ImageMultiHeader`/SPW) of exactly 10 frames: **2 body frames** (0 —
off/empty, 1 — on, the smoke is drawn in it) + **8 connector frames** (`D_*`,
`connector_image_base = 2`). The body has no per-frame time animation: the DOS
footage (`origins/max-original-dasm/formats/unit-animation.md` §7.2) shows a static body;
the "working" look is holding the `image_base + 1` frame, not flipping (closed per
the oracle in `visual-1to1-status.md` §44, C1/C2). `UnitInfo::Animate`
(`unitinfo.cpp:5056`) flips frames only for `ANIMATED` types (radar, explosions,
missile smoke) and sways the rest — it has nothing to do with the plants.

**The smoke is palette slots, not separate sprites.** The smoke pixels are drawn in
frame 1 with the indices of the system palette's cyclic ranges. Measured from
`MAX.RES` (the decoder `origins/max-original-dasm/tools/spw_parser.py`, frame 1 of the
plants):

| Sprite | Frames | Smoke pixels in 17–30 | of which 25–30 (gray) | 17–20 | 21–24 |
|---|---:|---:|---:|---:|---:|
| `LIGHTPLT` (84×124) | 10 | 1073 | 696 | 196 | 181 |
| `LANDPLT` (71×123) | 10 | 898 | 698 | 58 | 142 |
| `AIRPLT` (117×96) | 10 | 740 | 614 | 71 | 81 |
| `POWERSTN` (117×124) | 10 | 614 | 0 | 606 | 8 |

The frame 0 of all plants contains no cyclic indices at all — the smoke appears
only in the "on" frame. Besides the smoke slots, frame 1 contains 5–22 pixels in
the 9–12/13–16 ranges (the glow/beacon on the body) — this matters for bug 2:
index 9 belongs to the frame's index set.

**The slot colors.** The game's system palette = the `FRAMEPIC` own palette for
slots 0–63/160–255 + the `.WRL` world palette for 64–159 (`world.cpp:329-334` —
`ApplyPaletteAndTints`; the port — `max_app/src/assets.rs:946-976`, the
`system_palette_bytes` overlay `assets.rs:721-729`). The smoke slot colors
(measured from the `FRAMEPIC` palette):

| Slots | Color (R,G,B) | What it is |
|---|---|---|
| 9–12 | (203,203,255)/(171,171,227)/(99,91,223)… | the light-blue "glow" |
| 13–16 | (255,255,159)/(243,171,103)/(235,51,51)… | the beacon (yellow/orange/red) |
| 17–20 | (23,99,135)/(43,63,75)/(15,15,15)… | dark turquoise |
| 21–24 | (183,103,0)/(75,59,39)/(15,15,15)… | brown |
| **25–30** | **(15,15,15)…(87,83,83)** | **gray — the main smoke color** |
| 96–127 (in the system palette — `.WRL`) | for `SNOW_1` 96–116 and 123–127 — (79,127,163)…(99,139,163) | water (blues); 117–122 are also cyclic, but terrain colors (mixed on `SNOW_1`) |

**The cycles.** `World::InitColorCycles` (`world.cpp:542-557`) — 11 ranges, the DAC
slot rotation in `UpdateColorAnimations` (`world.cpp:190-240`): 9–12 @9 fps,
13–16 @6 fps, 17–20 @9 fps, 21–24 @6 fps, **25–30 @2 fps**, 31 @6 fps,
96–102/103–109 @8 fps, 110–116 @10 fps, 117–122/123–127 @6 fps. The smoke "flows"
exactly by the rotation of slots 17–20/21–24/25–30, the color stays gray-brown.

**The oracle result:** the factory smoke — gray (gray-brown with dark turquoise/
brown inclusions) pixels of the `image_base + 1` frame, animated by the palette
cycles; there is no blue glow in the data.

### 2.2 The probable root in the port: a foreign palette of the HD index-map quantizer

The HD sprites are index maps (one palette index per texel) that the runtime
recolors with the system palette (`max_render/src/hd_sprites.rs`; the R4 contract).
The Phase-4 bank is built like this (`qa/tools/art-bank/README.md`
§"Index domain", lines 165–187): the frame is expanded into a preview through the
palette → xBRZ 1.8 → **quantization into the source frame's index set by the RGB
distance in the preview palette**, the tie-break — the smaller index
(`art-bank/src/scale.rs:215-252`).

The quantizer's preview palette is **COLOR.PAL** (`art-bank/src/data.rs:182-195`,
`preview_palette`), not the game's system palette. In `COLOR.PAL` slots 9–31 and
64–127 are the placeholder magenta (measured: (53,1,63)·4 = (212,4,252) for **all**
these slots), while the runtime colors the same indices with the real
`FRAMEPIC`/`.WRL` colors. In the preview all the smoke indices 17–30 have **the
same** color, so the nearest-index search for every smoke texel ties, and the
"smaller index" tie-break reduces all the smoke to the frame set's smallest
"magenta index": **9** for the plants whose frame contains slots 9–12
(`LIGHTPLT`/`LANDPLT`/`AIRPLT`), **15** for `POWERSTN`, 13–16 for `SHIPYARD`/
`TRAINHAL`.

At runtime index 9 is light blue (203,203,255), index 15 is red (235,51,51), 13 is
the yellow beacon one. Hence "the smoke became a bright-blue glow" for the plants
and "animates differently" for the power station (the steam turned red).

Measurement of the committed bank
(`game-assets/hd/sources_x2/unit_sprite_*_001_x2.png`, the payload — the R
channel):

| Sprite | In the original, texels in 17–30 | In the bank: index 9 (9–12) | In the bank: 13–16 | In the bank: 17–30 |
|---|---:|---:|---:|---:|
| `LIGHTPLT` | 1073 | **4122** | 0 | 0 |
| `LANDPLT` | 898 | **3532** | 0 | 0 |
| `AIRPLT` | 740 | **3036** | 0 | 0 |
| `POWERSTN` | 614 | 0 | **2372 (=15)** | 0 |
| `SHIPYARD` | 212 (in 21–24) | 0 | **916** | 0 |

**The link to the recent fixes.** The double palette rotation in the sprite HD
path ("the generator lights did not blink") was fixed by commit `6f0aa0ae` — the HD
renderer now receives the static system palette and the cycle frame
(`max_app/src/render.rs:1462-1473, 1522-1528`). The blue smoke is **another** defect
of the same zone: not the double rotation, but a **foreign palette at the bank
build stage** (the frame indices were written by `COLOR.PAL`, but are colored with
the system palette). The water/tile index-map fix (`a3241769`) does not cause it —
it touches the `HdTile` tiles, not the sprites. The defect shows only in the HD
mode (at the time of the analysis HD S=2 was the default; since 2026-12-10 the
default is 1:1); in 1:1 the smoke is gray,
because the original frames and the system palette are drawn.

### 2.3 What the Developer must change

1. `art-bank/src/data.rs:189-195` (`preview_palette`): build the preview palette
   from the **game's real system palette** — the `FRAMEPIC` own palette from
   `MAX.RES` (in `art-bank/src/chrome.rs:345-356` there is already "the window
   palette as the quantizer table" — reuse it), not from `COLOR.PAL`. For slots
   64–159 (at runtime — `.WRL`, its own per planet) the decision is the Graphics
   Programmer's: either a canonical planet for the quantizer distances, or the
   explicit rule "do not quantize the cyclic slots at a tie"; the **minimum** for
   this defect — slots 0–63/160–255 from `FRAMEPIC`, so that 9–31 get the real
   beacon/smoke colors.
2. Regenerate the bank: `extract` (the sprite mode from `meta/recipe.json`) →
   `freeze` → `encode` → `check` (gates G0/G1/G2/G2'/G3/G5); deliberately re-freeze
   `game-assets/hd/meta/sources.sha256` (the sprite bytes will change).
3. (Recommended) Extend the `check` gate: the bank texel distribution over the
   frame's cyclic ranges must match the source frame by the ranges (the smoke
   17–30 cannot move into 9–16), not just "the indices ⊆ the source" (G2).

### 2.4 Regression test

- **art-bank** (a test or the `check` gate): for the frames 1 of `LIGHTPLT`/
  `LANDPLT`/`AIRPLT` the bank has **zero** texels in the 9–16 ranges, and the 17–30
  texels are present in a count comparable with the source frame; for `POWERSTN` —
  zero in 13–16 and the 17–20 preservation. The same criterion — in `check.rs` for
  all the plant sprites.
- **max_app** (`max_app/tests/hd_presentation.rs`): the working plant's HD frame at
  `dt > 0` — the smoke area pixels are gray (not (203,203,255) and not red); at
  `dt = 0` — statically gray.
- **Visual** (User/owner): an A/B of the HD plant frame against the original — the
  smoke is gray, undulating.

---

## 3. Bug 3. "A factory without raw is shown as working"

### 3.1 The oracle rule: which state selects the plant frame

The plant's body frame changes **only by the order**, not by time:

- **started** — `UnitInfo::StartBuilding` (`unitinfo.cpp:2751`), the stationary
  branch: the plant spends the raw/energy/workers, sets
  `ORDER_STATE_EXECUTING_ORDER` and draws `DrawSpriteFrame(image_base + 1)`
  (`:2757-2768`);
- **spawned a unit** — `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3488-3518`):
  `orders = ORDER_BUILD`, `state = ORDER_STATE_UNIT_READY`,
  `DrawSpriteFrame(image_base)` (`:3513-3517`) — the smoke goes out until the
  player moves the unit out/the queue continues;
- **stop/cancel** — `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231-4262`): the
  stationary branch moves the plant to `ORDER_HALT_BUILDING(_2)` and draws
  `DrawSpriteFrame(image_base)` (`:4235-4241, :4262`);
- **power off** — `PowerDown` draws `image_base` (`unitinfo.cpp:5132`), power on —
  `image_base + 1` (`units_manager.cpp:2945-2962`, `:2954`).

**A raw shortage extinguishes the frame through BUILD_ABORT.** `ProductionManager::
ValidateIndustry` (`production_manager.cpp:677-711`): if the plant's complex does
not cover the demand (raw/energy/workers), the plant gets `ORDER_BUILD`/
`ORDER_STATE_BUILD_ABORT` (`:702`). `UnitsManager_ProcessOrderBuild`
(`units_manager.cpp:2900-2904`) handles `BUILD_ABORT` by calling `CancelBuilding` —
i.e. **a factory without raw moves to `HALT_BUILDING_2` and draws the `image_base`
frame (no smoke)**, the queue and `build_time` are kept. When the resources appear,
`ProductionManager_UpdateIndustryOrders` (`production_manager.cpp:806-828`) finds
the plants in `HALT_BUILDING_2` with `storage == 0`, pays and calls `BuildOrder()`
(`:819`) → `StartBuilding` → the frame is `+1` again.

**The oracle result:** the smoke (`image_base + 1`) is visible exactly when the
plant **really builds this turn**: `ORDER_BUILD`, not `UNIT_READY`, the payment
went through (no `BUILD_ABORT`/`HALT_BUILDING*`), `build_time > 0`, the queue is
not empty. This is the same predicate by which the panel shows the `Usage` line
(in the port it is already shared: `max_core/src/production.rs:308-310` and
`max_app/src/panels.rs:2662`).

### 3.2 The probable root in the port

The port models the pause not through `BUILD_ABORT`/`HALT_BUILDING`, but with the
`build_paused` flag **without leaving `ORDER_BUILD`**
(`max_core/src/production.rs:1781-1804`, `power.rs:953-967`). And the frame
predicate `factory_on_frame_active` (`max_app/src/render.rs:311-318`) checks only
`orders == Build` and excludes the `UnitReady`/`BuildCancel`/`BuildAbort` states —
it does **not look** at `build_paused`, the queue and `build_time`. So a paused
plant (no raw in the complex, the `PausedNoMaterials` event) keeps drawing the
`image_base + 1` frame with the smoke — "a factory without raw looks working". An
internal port inconsistency: the panel already says `Usage 0/…` (the same
`is_construction_running`, `panels.rs:2662`), while the sprite "works".

### 3.3 What the Developer must change

1. Replace `factory_on_frame_active` (`max_app/src/render.rs:311-318`) with the
   pair `production::is_factory(unit_type) &&
   production::is_construction_running(unit)` — the ready predicate
   `max_core/src/production.rs:311-317` (`Build`, not `UnitReady`, `!build_paused`,
   `build_time > 0`, the queue not empty). The `BuildCancel`/`BuildAbort` check of
   the old predicate is not lost: a cancel in the port immediately moves the order
   to `HaltBuilding(_2)` (`production.rs:1618-1623`), and the `BuildAbort` state is
   not used by the port.
2. Make sure that after the bug 2 fix (gray smoke in HD) and the bug 3 fix (pause →
   frame 0) the 1:1 and HD behavior matches: a paused plant — no smoke, a building
   one — gray smoke.

### 3.4 Regression test

- **Unit** (`max_app/tests/building_frames.rs`): a plant with `build_paused = true`
  draws `image_base` (off); a plant with a queue and `build_time > 0` —
  `image_base + 1`; an empty queue — `image_base`; `UNIT_READY` — `image_base`.
- **Integration** (`max_core/tests/*.rs` + `max_app`): a plant in a complex without
  a mine/warehouse → a turn: the `PausedNoMaterials` event, the off-plant frame;
  connect an `ADUMP` → the next turn — the on frame. The panel's `Usage` line is
  consistent with the frame (one predicate).
- **QA** (optional): the "factory without raw" scenario — the frame without the
  smoke, `Usage 0/…`.

---

## 4. The source summary table

| Defect | Oracle rule | Root in the port | Fix | Regression |
|---|---|---|---|---|
| 1. The site when the builder dies | `units_manager.cpp:3759-3778` (+ `:3646-3805`), `access.cpp:1583-1627`, TempTape — `units_manager.cpp:2289-2293` | the double `restore_orders` — `max_core/src/unit_order.rs:3712-3714`; the `access.rs:2423` condition does not fire | one `restore_orders()`; the clearing condition per C++ `:3759-3778` (+ the `CLEAR` branch, the cell move to the anchor) | unit: the order after the explosion = `Build`; integration: no site, the rubble present |
| 2. The blue smoke | the smoke = the 17–30 slots of the `image_base+1` frame, the cycles `world.cpp:542-557`, the `FRAMEPIC` colors (25–30 — gray) | the quantizer's preview palette = `COLOR.PAL` (`art-bank/src/data.rs:189-195`), the magenta tie → index 9/15 (`scale.rs:215-252`) | the preview palette from the real system palette; regenerate the bank (`extract`→`freeze`→`encode`→`check`) | gate: 0 texels 9–16 in the plant smoke; the HD frame — gray smoke |
| 3. A factory without raw "works" | `unitinfo.cpp:2768`/`:3517`/`:4262`; the pause — `production_manager.cpp:702` + `units_manager.cpp:2900-2904`; the return — `production_manager.cpp:806-828` | `factory_on_frame_active` (`max_app/src/render.rs:311-318`) does not see `build_paused` (`production.rs:1781-1804`) | the predicate = `is_factory && is_construction_running` (`production.rs:311-317`) | unit: pause/empty queue/`UNIT_READY` → frame 0; integration: `ADUMP` connected/disconnected |

## 5. The measurement methodology (reproducibility)

- The sprite frame indices: `python origins/max-original-dasm/tools/spw_parser.py
  origins/max-original/MAX.RES:<TAG>` (`frame(index)` → the pixel indices); the `FRAMEPIC`
  palette — the first 768 bytes of the resource (an 8-byte header offset), the
  `.WRL` palette — `origins/max-original-dasm/tools/wrl_parser.py`, the `COLOR.PAL` palette
  — the first 768 bytes ×4 (6-bit).
- The bank payload: PNG `game-assets/hd/sources_x2/
  unit_sprite_<TAG>_<FRAME>_x2.png`, the R channel = the palette index, A = the
  coverage.
- The key references: `origins/max-original-dasm/formats/unit-animation.md` (§2, §7.2,
  §7.3 — the empirical DOS footage), `docs/analysis/visual-1to1-status.md`
  §44 (C1/C2 per the oracle), `qa/tools/art-bank/README.md` (the
  index-domain pipeline and the gates).
