# Turn timer and landing proximity circles — oracle cross-check

Date: 2026-12-10. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates`).

Scope: three questions from the owner, answered against the Klei oracle
(`origins/max-cpp-port/src/`, read-only). Each item gives the oracle rule with
`file:line` and what to change in the port. The two timer settings are
`timer` = 180 (the turn timer) and `endturn` = 45 (the "End Turn" delay),
`settings.cpp:117-118`.

Related: `landing-ui-tb-network.md` §1 (the `MASTER` site marker / proximity zones),
`glow-clan-landing.md` §3 (the proximity rules 3/14), `network-screens-oracle.md`
§1.7/§8 (turn passing and the End Turn button).

---

## 1. Turn timer expiry → end turn

**Oracle — the timer does not call `EndTurn` directly, but the net effect is an
unconditional forced pass of the turn.**

* `GameManager_SyncTurnTimer` (`game_manager.cpp:5033-5064`) decrements
  `GameManager_TurnTimerValue` by the elapsed wall seconds (`:5042-5046`). At
  `<= 0` it calls `GameManager_UpdateTurnTimer(false, 0)` and sets
  `GameManager_RequestMenuExit = true` (`:5048-5051`). It runs only while
  `Remote_UpdatePauseTimer` is armed, which `GameManager_UpdateTurnTimer(true, …)`
  does once per turn (`:2225-2239`, armed from `GameManager_UpdateGui`,
  `:2490-2492`).
* `GameManager_ProgressTurn` (`:5393-5413`) reacts to `GameManager_RequestMenuExit`:
  for an unfinished PLAYER/COMPUTER active team it disables the main menu and forces
  `key = 1003` (`:5402-5411`). `case 1003` (`:5691-5698`) plays `MBUTT0` and calls
  `GameManager_RefreshOrders(GameManager_PlayerTeam, GameManager_RequestMenuExit)`
  with the force flag `true`, then presses the button
  (`GameManager_MenuClickEndTurnButton(true)`).
* So the expiry is **unconditional**: there is no confirmation, no
  "only if the player is idle" gate — the active team's turn is closed by force via
  `RefreshOrders(…, force=true)`. The timer path just does not call `EndTurn()`
  directly; it goes through `RequestMenuExit → key 1003 → RefreshOrders(force)`.

**What to change.** Keep the unconditional semantics. In the port the expiry must
force `end_turn` for the active team (the analog of `RequestMenuExit → 1003 →
RefreshOrders(force)`), not a soft "suggest end turn".

---

## 2. AI turn limit

**Oracle — there is no dedicated AI limit and no 20 s AI rule. The AI does not end
its turn by the timer at all.**

* The AI's turn close is driven by `Ai_CheckEndTurn` (`ai.cpp:239-271`), called from
  the game tick (`game_manager.cpp:5200`), **not** from the timer.
* `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828-2895`) is a retry-counter FSM
  (0 → 10 → 20 → 30 → 60 → >120): at 60 it calls `TaskManager.EndTurn(player_team)`
  (`:2854`), at >120 `GameManager_RefreshOrders(player_team, true)` (`:2845-2848`).
  It reads **no wall clock** — the AI passes the turn when its tasks are done plus a
  tick retry margin.
* The AI's turn **countdown value** (display + safety net only) is set in
  `GameManager_UpdateGui` by team type (`:2430-2488`): PLAYER →
  `GetNumericValue("timer")` (default 180, `:2416/2422`); COMPUTER →
  `GetNumericValue("endturn")` with a hard minimum of 45 (`:2471-2476`); then
  `GameManager_UpdateTurnTimer(true, ini_timer_setting)` (`:2492`). So the AI gets
  the `endturn` setting (≥ 45 s), the human gets `timer`.
* The only literal "20" is a **display warning**, not a deadline:
  `GameManager_DrawTurnTimer` (`:2193-2223`) paints the countdown red at
  `turn_time <= 20` and plays a voice warning at `== 20` when `timer > 20`
  (`:2197-2207`).
* `GameManager_HandleTurnTimer` (`:893-916`), for non-turn-based (simultaneous)
  mode, forces a minimum 15 s countdown if any computer team is unfinished
  (`:898-905`) — again not an AI deadline.

**What to change.** The owner requires **AI always 20 s, unconditional transition;
human from the party settings**. The oracle has neither, so this is a deliberate
change, not a restoration:

* AI active team: run a fixed 20 s budget and force `end_turn` at expiry,
  independent of `timer`/`endturn` (the analog of `RequestMenuExit → 1003 →
  RefreshOrders(force)` from §1). The AI's own `CheckEndTurn` may end earlier, but
  the 20 s is the hard cap.
* Human active team: keep `timer` from the party settings (already the case — the
  human branch reads `timer`, default 180).

---

## 3. Landing proximity circles

**Oracle — the concentric rings are drawn during site select by
`GameManager_DrawProximityZones`, not in `menu.cpp`, and there is no
`DrawCircle`/`ColorCircle` helper: the circles are a Bresenham midpoint fill in
`gfx.cpp`.**

* Trigger: in `GameManager_SelectSite`, after moving the temporary `MASTER` unit to
  the chosen cell, when a proximity alert is active (`proximity_alert_ack` 1/2/3):
  `GameManager_DrawProximityZones()` (`game_manager.cpp:1396-1399`).
* `GameManager_DrawProximityZones` (`:8209-8244`) reads
  `proximity_range` = 14 and `exclude_range` = 3 (`settings.cpp:42-43`) and loops
  `proximity_range = 1 .. ini_proximity_range` (`:8225`). Each iteration:
  * sets `ATTRIB_SCAN = proximity_range` → a **YELLOW scan ring** growing 1…14;
  * while `range < ini_exclude_range`, increments `range` and sets
    `ATTRIB_RANGE = range` → a **RED range ring** growing 1…3 (`:8228-8231`);
  * sets the dirty bounds `unit->x ± (proximity_range << 6)` (`:8233-8236`) — the
    ring radius is `n × 64` pixels (`GFX_MAP_TILE_SIZE = 64`, `gfx.hpp:28`);
  * renders one step with `GameManager_ProcessTick(false)` (`:8240-8242`).
* The render path is `GameManager_RenderScanRangeIndicators`
  (`:933-989`) → `GameManager_DrawCircle` (`:7059-7096`):
  `radius *= GFX_MAP_TILE_SIZE` (×64), `scaled_radius` divided by the zoom scale,
  `+1` for `COLOR_YELLOW` (`:7065-7070`), then `Gfx_RenderCircle(…)` (`:7082`).
  Range colour is `COLOR_RED` (ground) / `COLOR_CHROME_YELLOW` (air), scan colour is
  `COLOR_YELLOW` (`:947-958`).
* `Gfx_RenderCircle` (`gfx.cpp:536-574`) is a Bresenham midpoint circle writing
  single pixels `buffer[y * full_width + x] = color` (`:538-539`).

**What to change.** The port currently draws only the cursor and no site marker
(`landing-ui-tb-network.md` §1.3.2). When the site-select marker is restored, the
rings around the chosen cell must be the oracle's two families: a **red range ring**
of radius 1…`exclude_range` (3) and a **yellow scan ring** of radius
1…`proximity_range` (14), each ring at `n × 64` px, drawn as per-pixel circles
(the Rust analog of `Gfx_RenderCircle`), redrawn one radius step per frame like the
C++ `for` loop. The visual encodes the two proximity bands — inside `exclude_range`
(hard ban, red) and inside `proximity_range` (warning, yellow) — around the landing
zone.
