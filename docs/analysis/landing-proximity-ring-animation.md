# Landing proximity ring expansion — oracle cross-check

Date: 2026-12-15. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/max_app`).

Scope: the animation of the diverging concentric rings drawn on the landing-site
click. The owner observed the original expanding two rings from the chosen cell and
asked where and how the animation is produced (`game_manager.cpp` site select /
`GameManager_DrawProximityZones`): does the radius expand over time, how many rings,
at what frequency, in what colour. The port currently draws only the **settled**
(static) rings; this note records the oracle rule with `file:line` and what to add.

Related: `turn-timer-and-landing-circles-oracle.md` §3 (the same circles, static
geometry and colours), `landing-ui-tb-network.md` §1 (the `MASTER` site marker /
proximity zones), `glow-clan-landing.md` §3 (the proximity rules 3/14).

---

## 1. Where the animation lives and when it runs

* The trigger is the site select: `GameManager_SelectSite`
  (`game_manager.cpp:1324`, state `GAME_STATE_7_SITE_SELECT`). After the temporary
  `MASTER` unit is spawned and moved onto the chosen cell, **only while a proximity
  alert is active** (`proximity_alert_ack` = 1/2/3) the animation runs:

  ```c
  if (proximity_alert_ack == 1 || proximity_alert_ack == 2 || proximity_alert_ack == 3) {
      UnitsManager_MoveUnit(&*GameManager_SelectedUnit, starting_position_x, starting_position_y);
      GameManager_DrawProximityZones();
  }
  ```

  (`game_manager.cpp:1396-1399`). The rings are not drawn for an ordinary selection;
  they are the landing-zone distance markers shown during the overlap negotiation
  between human teams. The port draws the same two bands on every site select
  (deliberate difference, `landing.rs:73-77`).

* `GameManager_DisplayButtonScan` and `GameManager_DisplayButtonRange` are both set
  `true` for the site select (`game_manager.cpp:1380-1381`). These two flags gate the
  ring drawing (see §3) and are a precondition of the animation.

---

## 2. The expansion itself — `GameManager_DrawProximityZones`

`game_manager.cpp:8209-8244`. It is a blocking `for` loop that grows the two rings
one map cell per iteration and renders one frame per iteration:

```c
range = 0;
base_values->SetAttribute(ATTRIB_RANGE, range);          // :8219-8220

for (int32_t proximity_range = 1; proximity_range <= ini_proximity_range; ++proximity_range) {
    base_values->SetAttribute(ATTRIB_SCAN, proximity_range);          // :8226
    if (range < ini_exclude_range) {
        ++range;
        base_values->SetAttribute(ATTRIB_RANGE, range);              // :8228-8231
    }
    bounds.ulx = GameManager_SelectedUnit->x - (proximity_range << 6);
    bounds.lrx = GameManager_SelectedUnit->x + (proximity_range << 6);
    bounds.uly = GameManager_SelectedUnit->y - (proximity_range << 6);
    bounds.lry = GameManager_SelectedUnit->y + (proximity_range << 6);  // :8233-8236
    GameManager_AddDrawBounds(&bounds);                                // :8238
    while (!GameManager_ProcessTick(false)) {                          // :8240-8242
        MouseEvent::ProcessInput();
    }
}
```

The settings come from `settings.cpp`: `exclude_range` = 3 (`:42`),
`proximity_range` = 14 (`:43`). The radius unit is the map tile
(`GFX_MAP_TILE_SIZE` = 64, `gfx.hpp:28`), hence `proximity_range << 6` = `n × 64`
world pixels per cell.

### Answers to the owner's questions

* **Does the radius expand over time?** Yes, but **discretely**, one cell per tick —
  the loop increments the attribute and re-renders one frame per iteration. There is
  no wall-clock interpolation between two integer radii; each step is a whole cell.
* **How many rings?** Two concentric circles around the chosen cell:
  * the **red RANGE ring** (hard ban band) — grows `1 → 3` over the first three
    iterations and then **holds at 3** (the `if (range < ini_exclude_range)` clamp,
    `:8228-8231`);
  * the **yellow SCAN ring** (warning band) — grows `1 → 14` over the whole loop
    (`:8226`).
* **Frequency.** One radius step per game tick. `GameManager_ProcessTick(false)`
  (`:5144-5218`) returns `true` once a tick is due, and `GameManager_IsTickDue`
  (`:5103-5115`) is `!TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))`
  (`ticktimer.cpp:41-43`: due when the time since the last tick exceeds 42 ms —
  `TIMER_FPS_TO_MS(fps) = 1000/fps + 0.5`, `timer.h:27`). So the rings advance at
  ≈ 24 FPS, one cell per ≈ 42 ms. The whole sequence is **14 steps** ≈ 588 ms
  (≈ 0.6 s).
* **Colour.** RANGE ring = `COLOR_RED` (`color.h:37`, 0x01) for ground units,
  `COLOR_CHROME_YELLOW` (`color.h:41`, 0x05) only for anti-air units
  (`game_manager.cpp:947-954`); the `MASTER` marker is a ground unit, so red. SCAN
  ring = `COLOR_YELLOW` (`color.h:40`, 0x04; `game_manager.cpp:956-958`).

---

## 3. The render path that paints each step

The loop itself does **not** draw pixels; it mutates the `MASTER` unit's base values
and marks the region dirty. The frame render then paints the rings at the current
radii:

* `GameManager_AddDrawBounds` (`game_manager.cpp:693-701`) marks the bounding square
  dirty and sets `GameManager_RenderFlag1 = true`, so the next
  `GameManager_RenderMap()` (`:1096`) re-renders the map.
* The rings are drawn by `GameManager_RenderScanRangeIndicators` (`:933-989`), called
  from `GameManager_RenderMap` (`:1203`). It draws them only while
  `GameManager_DisplayButtonRange` / `GameManager_DisplayButtonScan` are set, and for
  the selected unit:
  * RANGE ring → `GameManager_DrawCircle(unit, window, ATTRIB_RANGE, color)`
    (`:947-954`);
  * SCAN ring → `GameManager_DrawCircle(unit, window, ATTRIB_SCAN, COLOR_YELLOW)`
    (`:956-958`).
* `GameManager_DrawCircle` (`:7059-7096`): `radius *= GFX_MAP_TILE_SIZE` (×64),
  `scaled_radius = radius × GFX_SCALE_DENOMINATOR / Gfx_MapScalingFactor` (the
  site-select zoom 4 → `n × 4` screen px), `+1` for `COLOR_YELLOW` (`:7065-7070`),
  center = `grid × 64 + 32` (`:7079-7080`), then `Gfx_RenderCircle` (`:7082-7085`).
* `Gfx_RenderCircle` (`gfx.cpp:536-574`) is a Bresenham midpoint **outline**
  (single pixels, `buffer[y * full_width + x] = color`, `:538-539`), clipped to the
  map window.

### Correction to the port's own comment

`landing.rs:32-36` (module doc) and `landing.rs:523-526` (`draw_site_marker`) claim
"the scan/range rings stay off" because the temporary `MASTER` is spawned in
`ORDER_IDLE`. That is wrong: the gate at `game_manager.cpp:936-941` tests
**`GetOrderState()`**, not `GetOrder()`. `SetOrder(ORDER_IDLE)`
(`unitinfo.cpp:4946-4954`) changes only the order, and a fresh unit is constructed
with `state(ORDER_STATE_EXECUTING_ORDER)` (`unitinfo.cpp:202`). `MASTER` is not one
of the special cases that `UnitsManager_DeployUnit` re-states
(`units_manager.cpp:2396-2440`), so its state stays `ORDER_STATE_EXECUTING_ORDER`
and the rings **do** render during site select. The static rings the port already
draws are correct; the "stay off" remark should be removed.

---

## 4. Port status — what exists

* `landing.rs:451-483` `LandingScreen::draw_proximity_zones` draws the **settled**
  picture only: a red ring at `EXCLUDE_RANGE × LANDING_CELL` (3 × 4 = 12 px) and a
  yellow ring at `PROXIMITY_RANGE × LANDING_CELL + 1` (14 × 4 + 1 = 57 px)
  (`:462-480`). Constants: `EXCLUDE_RANGE` = 3 (`:105`), `PROXIMITY_RANGE` = 14
  (`:108`), `LANDING_CELL` = 4 (`:98`). The midpoint outline is already ported as
  `overlays/frames.rs:209-263` `draw_circle_in` (clipped; a faithful
  `Gfx_RenderCircle`), and the colours as `overlays.rs:71` `COLOR_RED` = 0x01 and
  `:77` `COLOR_YELLOW` = 0x04.
* `landing.rs:490-511` `draw_site_selection` calls it under the `MASTER` marker,
  gated on `site_selected`.
* `landing.rs:322-398` `draw` is a single immutable frame (`&self`), with no time
  parameter; `pregame.rs:423-439` `draw_stage_with_cursor` calls it the same way.
* There is an existing real-time animation clock to mirror:
  `landing_anim.rs:33-83` `LandingAnimation` (the match-start arrival zoom
  `4 → 8 → 16 → 32 → 64`, one 48 ms step each, `ZOOM_STEP_MS` = 48,
  `landing_anim.rs:30`). It is advanced from the frame clock via
  `dialogs.rs:214-219` `advance_landing_animation`, and `dt = 0` frames
  (QA/golden/headless) never move it — the deliberate policy that keeps static
  captures byte-identical (`landing_anim.rs:21-23`).

What is missing: the **expansion** — the port jumps straight to the settled radii;
there is no intermediate frame where the red ring is at 1 or 2 cells and the yellow
ring at 1…13 cells.

---

## 5. What to port

Add a ring-expansion clock, symmetric to `LandingAnimation`, so the rings grow one
cell per step like the oracle's `for` loop, and draw the two rings at the radii the
clock yields:

* **State.** A small `RingExpansion` (or reuse the `LandingAnimation` shape) holding
  `running` + `elapsed_ms`, started when the site is selected (the analog of the
  `proximity_alert_ack` 1/2/3 trigger). Advance it by the real frame `dt` exactly
  like `landing_anim.rs:71-82`, with the same `dt <= 0 → no movement` rule so QA and
  golden frames stay byte-identical.
* **Step = 42 ms, one cell.** `TIMER_FPS_TO_MS(24)` = 42 ms per step; the current
  cell index is `floor(elapsed_ms / 42) + 1`. The red ring radius is
  `min(step, EXCLUDE_RANGE)` (3) and the yellow ring radius is `min(step,
  PROXIMITY_RANGE)` (14). At the resting/final state (`step >= 14`, or `dt = 0`)
  draw the settled radii the port already draws — so the existing golden frames do
  not change.
* **Drawing.** In `draw_proximity_zones`, replace the two constant radii with the
  clock's radii: red `EXCLUDE_RANGE_step × LANDING_CELL` (no `+1`), yellow
  `PROXIMITY_RANGE_step × LANDING_CELL + 1` (keep the oracle's `++scaled_radius` for
  yellow, `game_manager.cpp:7068-7070`). The midpoint primitive, colours and clipping
  are already in place.
* **Plumbing.** `LandingScreen::draw` takes `&self`; the clock must either be
  advanced outside and the current step passed in (like `advance_landing_animation`
  returns the level), or the draw path extended to accept `dt`. Follow the
  presentation-only rule: the clock is a UI concern, not part of the snapshot/CRC.
* **Docs.** Remove the incorrect "the scan/range rings stay off" statements
  (`landing.rs:32-36` and `:523-526`) — the rings do render (see §3).
