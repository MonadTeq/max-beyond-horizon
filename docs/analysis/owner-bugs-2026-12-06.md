# Owner bug list — 2026-12-06: oracle rules, port status, what to change

Date: 2026-12-06. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: the owner's nine items of 2026-12-06 (items 3/3.1/3.2 are one group). For every
item: the oracle rule with file:line, the port status with file:line, and what to change.
The summary table below is the short form; the sections after it carry the evidence.

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | AI mine/generator landed on water | AI site = flat 4×4 **raw-land** block (`aiplayer.cpp:3729-3757`, `continent.cpp:49-75/135-144`); `PopulateMapWithResources` re-validates **and** supplies materials/fuel around the AI's final point (`game_manager.cpp:3088-3104→:3106`, `:4745-4752`); mine spiral ends with `SDL_assert` (`game_manager.cpp:1794-1831`, `:1828`) | Per-cell checks faithful (`deploy.rs:197-220/255-291/300-330`, `passability.rs:216-218`), **but** the AI's `target_location` overwrites the deployment point **after** the map pass (`boot.rs:108` vs `:278`, `:312-327`) — no re-validation, no Optimize; the spiral then falls through to water with the assert dropped (`deploy.rs:290`) | Run the AI site choice **before** `populate_map_with_resources` and feed `target_location` into that pass; port the `SDL_assert` as a debug check in `start_position_mining_station`; feed the AI points into derelict `find_spot` (`bridges.rs:81-85`) |
| 2 | Spent units get charges and attack in the opponent's turn | Shots/speed restore **only at the unit's own team turn start** (`unitinfo.cpp:2939-2954` via `game_manager.cpp:2042-2067`, `:463`); foreign-turn fire only via reactions with `shots > 0` (`units_manager.cpp:4712-4715`, `:4653-4654`); attack dispatch gated by `GameManager_IsActiveTurn` (`aiattack.cpp:333/705-706`, `task_manager.cpp:150/198-200`); end of turn grants **no** shots (`access.cpp:1174-1193`) | All gates verified faithful (`economy.rs:328-339/42-43`, `combat/reactions.rs:47-49/94-106`, `ai/attack/attack_order.rs:43-45`, `attack_evaluation.rs:85-87`, `task_manager/reactions.rs:13-16`, `turn_orders.rs:307-337`). Divergences: AI `>120` close lost its in-core `RefreshOrders` (`strategy_turn.rs:503` vs `aiplayer.cpp:2845-2848`; app closes via `clock.rs:127-134`) → a re-arm window; unbudgeted instant reminder drain (`reminders.rs:131-162` vs C++ `TickTimer` budget) | Instrument first (only 3 writers of `shots` in `max_core`); then port the in-core `>120` `RefreshOrders` close; budget/throttle the reminder drain; regression tests: spent unit does not fire in the foreign turn, `>120` closes in-tick |
| 3 | When the constructor leaves, the **building** "drives away" | Only the **constructor** ever moves: entry `OffsetDrawZones` 8 px×4 (`unitinfo.cpp:4414-4483`), exit `ORDER_ACTIVATE` → tape DEINIT/LEAVE → `ORDER_MOVE` (`units_manager.cpp:2916-2926`, `:3407-3418`); the building only **scales in place** (`units_manager.cpp:4183-4252`) | No code path in HEAD moves the building: exit position goes to the constructor everywhere (`hud/orders.rs:326-356`, `orders_build.rs:327-361/476-576`), the building spawns `Idle/BuildingReady` and grows via `AwaitScaling/Expand` (`manager_production.rs:431-482`) | **Cannot reproduce statically.** Likely a stale build (the symptom matches the pre-2026-11-19 behavior in `visual-1to1-status.md` §31) or a frame-layer issue; capture a live frame sequence before changing code |
| 3.1 | No smooth drive onto the site at build start / no drive back on cancel | Entry: `ORDER_AWAIT_TAPE_POSITIONING` INIT→ENTER, 4×8 px (`unitinfo.cpp:2780-2785`, `:4417-4451`). Cancel: `ORDER_BUILD/BUILD_CANCEL` → `CancelBuilding` → CONSTRCT branch re-orders into tape **DEINIT** (`unitinfo.cpp:4264-4293`, `:4280-4286`) | Entry drive **implemented** (`unit_order/tape.rs:118-198`, `buildsite.rs:345-426`, `render/units.rs:193-198`, QA goldens). Cancel drive-back **missing**: `cancel_building` goes straight to `Await/ExecutingOrder` (`unit_order/build.rs:85-94`, TODO at `:94`) → the sprite snaps back 32 px in one frame | In `cancel_building`, mirror `unitinfo.cpp:4280-4286`: for `Constructor` set `AwaitTapePositioning/TapePositioningDeinit` (the `move_to = own cell` staging already exists in `menus_unit/unit_actions.rs:58-70`); add a per-tick test |
| 3.2 | At completion the constructor should drive off, not the building | Same exit chain as item 3: constructor → tape LEAVE → `ORDER_MOVE`; building revealed by `BuildingReady` in place (`units_manager.cpp:4183-4252`) | Same as item 3 — the port assigns the leave to the constructor (`orders_build.rs:71-98`, `tape.rs:152-174`) | Same as item 3 — verify live before changing anything |
| 4 | Hovering over wreckage shows a "Mk …" unit | Hover/description strip only for `Access_GetTeamUnit`/`Access_GetEnemyUnit` with `SELECTABLE` and `order != ORDER_IDLE` (`access.cpp:1804-1839`, `:1731-1771`; `game_manager.cpp:4215-4235`); rubble = `STATIONARY`, **no `SELECTABLE`** in `SC_UNITS`, deployed `ORDER_IDLE` (`units_manager.cpp:3678/3769`) | The hover **pick** is faithful (`hud/units.rs:37-102`; rubble flags without `SELECTABLE` in `access/unit_types.rs:126-129`), **but** the description strip reads the raw first unit of the cell (`panels/panel.rs:354-362`) — no filters → "Mk I Rubble N" | Reuse the `unit_at_screen` pick (or a shared helper) for the strip in `panel.rs` instead of the raw cell stack |
| 5 | Powered buildings at mission 1 start: menu says on, no working animation | The working frame is the **stored** `image_index` written by order side effects (`ProcessOrderPowerOn` → `image_base + 1`, `units_manager.cpp:2945-2961`) and rendered verbatim (`unitinfo.cpp:3138-3141`); mission saves store it (`FileLoad`, `:2372-2378`). Popup predicates differ per type: EcoSphere tests `orders == POWER_ON` (`units_manager.cpp:1060-1066`), PowerGenerators/GoldRefinery test `POWER_OFF` (`:1071-1080`) | Two divergences: (a) the port's `power_items` (`unitmenu/init.rs:198-204`) is shared with EcoSphere (`:305`) — an `AWAIT` eco-sphere shows "stop" (on) while C++ shows "start"; (b) the frame is **derived** from `orders` (`render/frames.rs:439-445`) and the stored `image_index` is ignored — mission saves store `image_base + 1` for `AWAIT` depots/hangars/docks/barracks (`SAVE1.CAM` team 1: DOCK 29,37, HANGAR 26,28, DEPOT 28,28/28,47, HANGAR 30,47 — all `AWAIT`, `image_index = 1`), so they render "off" in the port | (a) give EcoSphere the C++ predicate (mirror `units_manager.cpp:1060-1066`); (b) honor the stored on-frame for stationary buildings: `stored image_index == image_base + 1` ⇒ draw `+1` even with `orders == AWAIT` (do **not** weaken `factory_on_frame_active`) |
| 6 | Green fonts in the new-game setup drawn outline-only | `GNW_TEXT_OUTLINE` = black drop shadow **plus solid fill** (`text.cpp:492-495`, `:521-523`); the Options titles use it (`gameconfigmenu.cpp:110`, `:498-501`); clan description — the same flag (`clanselectmenu.cpp:216`) | `draw_panel_title` uses the wrong primitive: `draw_text_gnw_shadowed` (relief overwrite, `gnw.rs:496-513`) with black outline+shadow destroys the fill (`setup/draw.rs:49-71`) → outline-only look | Replace with `draw_text_gnw_outlined` (green fill + black shadow, `gnw.rs:518-532`) in `draw_panel_title` |
| 7 | Clan buttons get an extra white frame on hover/selection | Up/down sprite pair only; selection = pressed sprite (`clanselectmenu.cpp:71-73`, `:105-109`); hover image is `nullptr` (`button.cpp:357`) — no frame ever | The port draws a white `252,252,252` frame on hover of a non-selected card (`setup/rows.rs:526-530`) | Delete the hover block `setup/rows.rs:526-530` |
| 8 | Connectors are built automatically, they just appear (no engineer exit) | The engineer walks and builds **per segment** (`game_manager.cpp:4583-4596`, `unitinfo.cpp:1835-1844`), and `SpawnNewUnit` has a dedicated connector branch: finished immediately, `ORDER_AWAIT`, **no parent, no exit task** (`unitinfo.cpp:3552-3582`); continuation via `BuildNext` (`units_manager.cpp:3807-3824`) | `spawn_new_unit` has **no** connector branch — every mobile-built unit goes through `Idle/BuildingReady` + a builder-exit task (`manager_production.rs:431-482`, `orders_build.rs:476-576`); on top, the mobile builder teleports the site to `target_grid` (`production.rs:103-107`, `unit_order/build.rs:32-66`) | Port the connector branch into `spawn_new_unit` (`Await/ExecutingOrder`, no parent, `update_connectors`, continue the path via `build_next`); keep the per-tile `Build()` continuation |
| 9 | Movement over/under pipes and unit exit onto pipe cells | **Correct as reported.** Connectors never block a mobile unit (`access.cpp:151-156`, `:216-226`); the exit-cell search accepts pipe cells (`taskactivate.cpp:106-167`); unloading places the unit at the transporter's cell (`units_manager.cpp:4035-4072`) | Preserved faithfully (`passability.rs:142-151/194-204`, `orders_build.rs:275-315`, `orders_cargo.rs:36-91`) | **Nothing to fix.** Regression watch only |

Already correct in the port (do not touch): item 9 (connector passability and exits), the
constructor's entry drive (item 3.1 first half), the hover pick filter (item 4 first
half), the turn-start shots/speed restore and all `is_active_turn` gates (item 2), the
selected clan card pressed sprite (item 7), the per-cell land checks of item 1
(the defect there is ordering, not the checks), and the `POWER_ON`-order body frame
of item 5 (the save stores `orders = 0x07` with `image_index = image_base + 1` and the
port draws the same `+1`; only the EcoSphere menu predicate and the `AWAIT` stored
frames diverge).

---

## 1. AI mine/generator landed on water

### 1.1 Oracle rule

The AI's starting site is chosen in two steps, and both are land-only:

- **Continent and site selection.** `AiPlayer::SelectStrategy` builds the strategy
  access map from the **raw** surface: `LAND → 0x02`, `WATER/COAST → 0x01`
  (`aiplayer.cpp:3729-3737`). `ContinentFiller` flood-fills only cells equal to `2`
  (`continentfiller.cpp:29-57`), so a continent spans raw land only. The landing site
  must be a flat 4×4 block of the continent's filler
  (`Continent::IsViableSite`, `continent.cpp:49-75`, the 4×4 loop `:60-66`) outside
  the proximity ban of other teams (`continent.cpp:32-47`).
  `Continent::SelectLandingSite` rolls random points until `IsViableSite(true, …)`
  and stores the result in `UnitsManager_TeamMissionSupplies[team].starting_position`
  (`continent.cpp:135-144`, called from `aiplayer.cpp:4071`).
- **Post-validation and resources.** `GameManager_PopulateMapWithResources` runs
  **after** `Ai_SetupStrategy` (`game_manager.cpp:3088-3104` before `:3106`) and for
  every playing team applies `GameManager_FindValidStartingPosition` plus the
  materials/fuel `Optimize` to that team's final `starting_position`
  (`game_manager.cpp:4745-4752`). The mine is then placed by
  `GameManager_GetStartPositionMiningStation` (`game_manager.cpp:1794-1831`): each
  candidate is validated by `GameManager_IsValidStartingPosition`
  (`game_manager.cpp:4196-4213` — the 4×4 block `x-1..x+2` is
  `Access_GetModifiedSurfaceType == SURFACE_TYPE_LAND`), and the spiral ends with
  `SDL_assert(GameManager_IsValidStartingPosition(point.x, point.y))` (`:1828`).
  The generator scan (`game_manager.cpp:1833-1852`) accepts the first
  `Access_IsAccessible(POWGEN, …, SameClassBlocks)` cell — the ground-building rule
  `if (!(GetLandType() & surface_type)) result = 0;` (`access.cpp:247-249`) rejects
  water for `POWGEN`/`MININGST` (land_type = `LAND`).

There is no surface check inside the landing order itself
(`UnitsManager_ProcessOrderLand`, `units_manager.cpp:3043-3063` →
`UnitInfo::ProcessLanding`, `unitinfo.cpp:5139-5159`); the placement checks above are
the guard.

### 1.2 Port status

The per-cell checks are faithful:

- `deploy.rs:197-220` `is_valid_starting_position` = `game_manager.cpp:4196-4213`
  (4×4 modified surface == `LAND`, `mode = false`);
- `deploy.rs:255-291` `start_position_mining_station` = the same spiral
  (`game_manager.cpp:1794-1831`) **except** the `SDL_assert` is dropped: on failure
  the last scanned cell — often water — is returned silently (`deploy.rs:290`);
- `deploy.rs:300-330` `starting_position_power_generator` = the same scan with the
  same water fallthrough (`deploy.rs:327-329` = `game_manager.cpp:1849-1851`);
- `access/passability.rs:216-218` applies `land_type & surface == 0 → 0`;
  `POWGEN` land_type = `0x1` (`access/unit_types.rs:105`).

The **root divergence is ordering**. In the port `generate_map` →
`populate_map_with_resources` (`boot.rs:108`; `setup/placement.rs:154-189`) runs
**before** the AI strategy (`boot.rs:267-279`), and it anchors on `setup.teams` — for a
computer slot that is the `START_POSITIONS` quarter (`local/setup.rs:324-327`,
`local.rs:127-132`), **not** the AI's chosen site. The AI's `target_location` then
overwrites `deployment.position` (`boot.rs:287-328`) without ever passing
`FindValidStartingPosition` or the materials/fuel `Optimize`.

Consequence chain: at the AI's real site `is_valid_starting_position` passes (4×4
land), but `survey_resources_in_area` (`deploy.rs:139-191`) often lacks
`minimum_materials`/`minimum_fuel` (`deploy.rs:260-266`; formula =
`game_manager.cpp:1796-1798`) → the spiral (range 1..10) runs; on a small or coastal
continent (the AI prefers isolated/close-proximity ones, `strategy_choice.rs:238-256`)
no valid+rich cell exists in the 21×21 zone → the last scanned cell ≈ `(x-9, y+9)` —
often water — is returned. `spawn_unit(MiningStation, …)` does not check the surface
(like the C++ `DeployUnit`), so the mine lands on water; the generator scan then finds
nothing around it and falls through to water as well. A secondary consequence: the
alien-derelict separation `find_spot` (`setup/bridges.rs:56-116`) protects
`setup.teams`, not the AI's final point — in C++ `GameManager_FindSpot`
(`game_manager.cpp:4763-4803`) reads the final `TeamMissionSupplies` points.

### 1.3 What to change

1. Restore the oracle order for computer sites: run the AI site choice
   (`Ai_SetupStrategy` → `SelectLandingSite` → `target_location`) **before** the
   `populate_map_with_resources` pass, and make that pass run
   `find_valid_starting_position` + `materials.optimize(minimum_materials, 100)` +
   `fuel.optimize(minimum_fuel, 100)` over the AI's `target_location` (feed the AI's
   point into the `teams` slice iterated at `placement.rs:174-178`). Boot-level change
   in `max_app/src/boot.rs` (ordering around `:108` and `:278`, sync block
   `:128-136`/`:287-328`); `populate_map_with_resources` itself needs no change.
2. In `start_position_mining_station` (`deploy.rs:255-291`) port the C++
   `SDL_assert(GameManager_IsValidStartingPosition(…))` (`game_manager.cpp:1828`) as a
   debug/validation check so a water fallback is caught in tests.
3. Feed the AI's final points into the derelict `find_spot` exclusion
   (`bridges.rs:81-85`): the computer's `TeamStart` must carry `target_location`
   before `populate_map_with_alien_units` runs.

Uncertain: the exact repro map/seed was not available; the mechanism above is the
only verified path that puts the AI's mine on raw water. The legacy non-interactive
path (`boot.rs:352-357`) lands on Optimize-protected land and should not show the
defect.

## 2. Spent units get charges and attack during the opponent's turn

### 2.1 Oracle rule

- **Restore timing.** Shots/speed are refreshed only at the start of the unit's
  **own** team's turn: `UnitInfo::UpdateProduction` — `shots = ammo` or
  `shots = ATTRIB_ROUNDS` when `ATTRIB_ROUNDS != shots`, and
  `speed = ATTRIB_SPEED` (`unitinfo.cpp:2939-2954`). Driven per team by
  `GameManager_ManageEconomy(team)` → `GameManager_UpdateProductions`
  (`game_manager.cpp:2042-2047`, `:2058-2067`), called at the team's turn start:
  turn-based — inside the per-team loop (`game_manager.cpp:458-464`, the
  `ManageEconomy(team)` at `:463`); concurrent — for all teams at round start
  (`game_manager.cpp:507-512`).
- **Who may fire in a foreign turn.** Only the delayed reaction machine, and only
  with the **remaining** shots: `UnitsManager_CheckReaction` first gate
  `if (unit1->shots > 0 && !unit1->delayed_reaction && …)` (`units_manager.cpp:4712-4715`)
  plus `UnitsManager_ShouldAttack` (`units_manager.cpp:4623-4707`) — computer: true;
  player: `if (PLAY_MODE_TURN_BASED || unit1->GetOrder() == ORDER_SENTRY) result =
  true;` (`:4653-4654`), otherwise only return fire (`:4660-4691`). The machine itself
  is global — `UnitsManager_AssessAttacks` (`units_manager.cpp:4490-4611`) runs every
  tick round-robin over all teams — so a sentry **with shots left** may legally shoot
  while the opponent moves; it never receives new shots there.
- **Active attacks.** Gated by whose turn it is:
  `AiAttack_ProcessAttack` — `if (GameManager_IsActiveTurn(attacker->team))`
  (`aiattack.cpp:333`); `AiAttack_EvaluateAttack` — `if (unit->ammo > 0) &&
  GameManager_IsActiveTurn(unit->team)` (`aiattack.cpp:705-706`); task reactions —
  per-task `GameManager_IsActiveTurn` (`task_manager.cpp:150`) and
  `TaskManager_IsReadyToReact` = `IsActiveTurn(team) && speed > 0 &&
  Task_IsReadyToTakeOrders` (`task_manager.cpp:198-200`).
- **End of own turn grants no shots.** `GameManager_RefreshOrders` →
  `Access_RenewAttackOrders` re-enters a stopped move/attack with
  `speed > 0 && engine == 2` only (`game_manager.cpp:865-866`;
  `access.cpp:1174-1193`). In turn-based mode the AI closes its own turn at the
  `>120` retry counter via `GameManager_RefreshOrders(player_team, true)` **in-core**
  (`aiplayer.cpp:2844-2849`; the counter machine `:2828-2895`).

### 2.2 Port status

The gates are present and faithful:

- restore — `game/economy.rs:328-339` with the team filter `:42-43`, run only at the
  team's own turn start (`game/turn_orders.rs:356-365`, `game/turn.rs:143-157`);
- reaction gates — `combat/reactions.rs:94-106` (`shots == 0 → false`, =
  `units_manager.cpp:4712-4715`) and `:47-49` (TB/sentry, = `:4653-4654`), global
  `assess_attacks` `:255-301`;
- AI attack dispatch — `ai/attack/attack_order.rs:43-45` (= `aiattack.cpp:333`),
  `attack_evaluation.rs:85-87` (= `:705-706`), `ai/task_manager/reactions.rs:13-16`
  (= `task_manager.cpp:198-200`) and `:36` (= `:150`);
- `is_active_turn` — `game/turn.rs:349-354` (= `game_manager.cpp:8296`);
- `renew_attack_orders` — `game/turn_orders.rs:307-337` (= `access.cpp:1174-1193`),
  called from `refresh_orders` `:287` at the team's own 06.

The only writers that **increase** `shots` in `max_core`: `economy.rs:331-337`,
`game/spawn.rs:109` and packet 41 (`events/packets_order.rs:370-372`).

Two real divergences (candidates for the symptom):

- **D1 — the AI's `>120` turn close lost its in-core `RefreshOrders`.**
  C++ `AiPlayer::CheckEndTurn` closes the turn inside the simulation
  (`aiplayer.cpp:2845-2848`). The port's `check_end_turn` returns `false` at
  `value > 120` (`ai/strategy/strategy_turn.rs:503`), and the application closes the
  turn by watching the counter (`max_app/src/local/clock.rs:127-134`, then
  `:185-195` → packet 06 → `refresh_orders`). Between crossing 120 and the app's
  close several extra ticks run; `tasks_pending` re-set by any order processing
  resets the counter to 0 (`strategy_turn.rs:468-470` = `aiplayer.cpp:2882-2885`),
  so an acting unit keeps extending the AI's turn with fresh attack orders/reminders.
- **D2 — unbudgeted instant reminder drain.** `execute_reminders`
  (`ai/task_manager/reminders.rs:131-162`) processes the whole queue in one call, and
  `tick` runs it every tick in every phase (`game/turn.rs:537-543` → `ai/turn.rs:145-170`),
  while C++ throttles by `TickTimer_HaveTimeToThink` (`task_manager.cpp:290-322`).
  A burst of `Reminder::Attack`/`Reminder::MoveFinished` created at `Ai_BeginTurn`
  (`strategy_turn.rs:136-141`) can therefore execute inside a single foreign-turn
  tick. Their **actions** stay gated (`evaluate_attack` `attack_evaluation.rs:85`,
  `process_attack` `attack_order.rs:43`, the reminder itself `reminders.rs:151-160` =
  `reminders.cpp:105-113`), so no path issuing `ORDER_MOVE_TO_ATTACK` to a non-active
  team was found statically.
- **D3 — freeze exemption (owner decision, oracle-legal).** `order_pass_frozen`
  (`game/turn_orders.rs:179-193`) exempts `Fire`/`Explode`/`Destroy`/missile
  particles, and `assess_attacks` runs globally — a foreign sentry with shots legally
  fires during the active team's turn; this matches the oracle and must not be
  "fixed".

### 2.3 What to change

1. **Instrument before fixing.** At the moment of the observed foreign attack record
   the attacker's `shots`/`speed`/`orders` and the writer of `shots` (the three paths
   above). If the attacker's shots are non-zero while it should be spent, the restore
   ran for a non-active team → check D1's counter-reset window (`clock.rs:127-134` +
   `strategy_turn.rs:468-470`) and whether `local_close_turn` can be skipped while
   the counter re-arms. Distinguish the oracle-legal TB sentry reaction
   (`reactions.rs:47-49`) from a true restore bug.
2. **Most defensible structural fix.** Port the oracle's in-core close: at
   `value > 120` in `check_end_turn` (`strategy_turn.rs:503`) run the
   06/`refresh_orders` path in-core (as `aiplayer.cpp:2845-2848` does), so the AI turn
   ends deterministically at tick 121 and no re-arm window exists; keep `clock.rs` as
   the timer path only.
3. **Regression tests.** (a) an AI team whose units spent shots/speed must not fire
   during the next human turn (the `shots == 0` gate, `combat/reactions.rs:94`);
   (b) `end_turn_retry_counter > 120` closes the AI turn in the same tick;
   (c) a reminder burst created at `Ai_BeginTurn` does not survive into the next
   team's turn with pending `Reminder::Attack` execution.

Uncertain: the exact restore path for a non-active team was not reproduced by reading;
the runtime trace is the required next step, and the observation may be partly the
oracle-legal sentry reaction.

## 3. Constructor / build site: 3, 3.1, 3.2

### 3.1 Oracle rule

- **Entry drive.** `UnitInfo::StartBuilding`, mobile branch
  (`unitinfo.cpp:2751-2793`): `moved = 0; state = ORDER_STATE_BUILD_IN_PROGRESS;`
  and for the constructor
  `UnitsManager_SetNewOrderInt(this, ORDER_AWAIT_TAPE_POSITIONING,
  ORDER_STATE_TAPE_POSITIONING_INIT)` (`:2780-2785`). `PositionInTape`
  (`unitinfo.cpp:4414-4483`): `TAPE_POSITIONING_INIT` → `moved = 0; state =
  TAPE_POSITIONING_ENTER` (`:4417-4420`); while `moved < 4` the constructor turns
  toward the 2×2 center (`Paths_UpdateAngle`, `GetTargetUnitAngle` `:4147-4193`) and
  shifts its **draw zone** by
  `OffsetDrawZones(DIRECTION_OFFSETS[target_angle] * 8)` (`:4478`) — 4 ticks × 8 px =
  32 px = half a cell. The grid never changes on entry.
- **Cancel drive-back.** `GameManager_SelectBuildSite`
  (`game_manager.cpp:3548-3552`) → `ORDER_BUILD/ORDER_STATE_BUILD_CANCEL` →
  `UnitInfo::CancelBuilding` (`unitinfo.cpp:4264-4293`): destroys the utilities
  (`:4269`), then the **CONSTRCT branch**:
  `move_to_grid = own cell; SetNewOrderInt(this, ORDER_AWAIT_TAPE_POSITIONING,
  ORDER_STATE_TAPE_POSITIONING_DEINIT); DrawSpriteFrame(angle);` (`:4280-4286`).
  `PositionInTape` DEINIT→LEAVE then drives the sprite 4×8 px back and recomputes the
  grid from the pixel (`unitinfo.cpp:4453-4464`). So cancel = the constructor
  smoothly drives back the same 32 px it entered.

### 3.2 Port status

- The **entry drive is implemented**: `unit_order/tape.rs:118-198`
  (`position_in_tape`, INIT→ENTER, the 4-tick turn, the LEAVE cell recompute at
  `:152-174`) + `max_app/src/buildsite.rs:345-426` (`tape_center_offset`, the 8 px×moved
  sprite shift) + its application in `max_app/src/render/units.rs:193-198`. Locked by
  tests (`max_app/tests/build_site.rs:592-686`) and QA goldens.
- The **cancel drive-back is missing**: `unit_order/build.rs:85-94` — the mobile
  branch of `cancel_building` goes straight to `Await/ExecutingOrder` with the TODO at
  `:94`; the C++ CONSTRCT branch (`unitinfo.cpp:4280-4286`) is absent. The processor
  (`orders_build.rs:29-37`) then destroys the utilities, and
  `tape_center_offset`'s match (`buildsite.rs:386-425`) falls to `(0, 0)` for
  `(Await, ExecutingOrder)` — the sprite snaps from the tape center back to the cell
  center in one frame instead of 4 ticks of 8 px. The `move_to = own cell` staging the
  C++ needs is already produced by the port (`menus_unit/unit_actions.rs:58-70`) but
  never consumed.

### 3.3 What to change (3.1)

In `max_core/src/unit_order/build.rs` `cancel_building`, for
`unit_type == Constructor` (and bulldozer-on-building), mirror
`unitinfo.cpp:4280-4286`: keep `move_to` = own cell, set
`AwaitTapePositioning/TapePositioningDeinit` via `set_new_order_int` instead of
`Await/ExecutingOrder`. `tape.rs` `position_in_tape` + `buildsite.rs`
`tape_center_offset` already implement DEINIT→LEAVE, so the drive-back comes for free.
Add a unit test: cancel → `TapePositioningDeinit`→`Leave`, 4 ticks, builder back on its
original cell with `Await/ExecutingOrder`.

### 3.4 Items 3 and 3.2 — who drives off at completion

#### 3.4.1 Oracle rule

- **Completion.** `UnitInfo::SpawnNewUnit`, mobile branch
  (`unitinfo.cpp:3520-3592`): the building is deployed on the tape cell in
  `ORDER_IDLE/ORDER_STATE_BUILDING_READY` (`:3543`) and is **not drawn** while the
  builder is on the site; parents are set mutually (`:3540-3541`); the builder gets
  `ORDER_BUILD/ORDER_STATE_UNIT_READY` (`:3585-3586`) and stands at the tape center.
- **Exit order.** Player click — `game_manager.cpp:6879-6890`: `move_to_grid =
  MousePosition; SetNewOrder(selected, ORDER_ACTIVATE, ORDER_STATE_IN_TRANSITION)`
  (the selected unit is the **builder**). AI — `TaskActivate::Activate`
  (`taskactivate.cpp:104-167`) searches the first passable cell and orders the same
  on the builder.
- **Drive-off.** `UnitsManager_ProcessOrderActivate` (`units_manager.cpp:2916-2926`):
  for `CONSTRCT` — `ORDER_STATE_BUILD_IN_PROGRESS` +
  `SetNewOrderInt(ORDER_AWAIT_TAPE_POSITIONING, TAPE_POSITIONING_DEINIT)`. The
  **constructor** goes through `PositionInTape` DEINIT→LEAVE, then
  `UnitsManager_ActivateEngineer` (`units_manager.cpp:3407-3418`) destroys the
  utilities and issues `ORDER_MOVE/ORDER_STATE_INIT` — the constructor walks off.
- **Building reveal.** `UnitsManager_BuildingReady` (`units_manager.cpp:4183-4252`)
  waits until the builder is outside the 2×2 bounds (`:4197-4199`), then
  `RestoreOrders(); scaler_adjust = 4; SetParent(nullptr);
  ScaleUnit(ORDER_STATE_EXPAND)` (`:4240-4244`) — the building **grows in place**; its
  grid/x/y never change. The building never drives anywhere.

#### 3.4.2 Port status

The exit/leave position is assigned to the **constructor** in every port path found:
HUD click — `hud/orders.rs:326-356` (packet 08/P3 addressed to the selected builder);
AI — `unit_order/orders_build.rs:327-361` (`issue_builder_exit`: `move_to` = exit cell,
`set_order(builder, Activate, InTransition)`); the order machine —
`orders_build.rs:71-98` (`process_order_activate`, the Constructor InTransition branch
mirrors `units_manager.cpp:2919-2922`); `tape.rs:152-174` shifts the **builder's**
grid on LEAVE; `orders_build.rs:248-265` (`activate_engineer`) issues `Move/Init` to
the builder. The building: `manager_production.rs:447-465` gives it
`Idle/BuildingReady` with prior preserved, and `orders_build.rs:476-576`
(`building_ready`) only expands it in place (`:568-571`) — its grid/x/y never change
(`game/spawn.rs:201-208` sets them once). Locked by
`max_app/tests/build_lifecycle_interactive.rs` (real dt: builder `Activate` → reveal,
builder outside bounds, building `scaler_adjust = 4`), `max_core/tests/production.rs`
(`completion_waits_for_the_builder_to_leave_before_the_building_appears`) and QA
production goldens.

**No code that assigns the leave/exit position to the building, or that moves the
building's sprite, was found in the current HEAD.** The frame layer also cannot move
it: `render/units.rs:108-110` skips `ORDER_IDLE` units, `buildsite.rs:346-348` returns
`(0, 0)` for non-constructors, and `visuals.rs:319-363` interpolates only units whose
`x/y` changed — the building's never do.


**Developer status (2026-12-06).** A live repro was attempted on the working tree:
`qa/scripts/build-cancel.qa` (placed → refused move → explicit `stop` → turn) and
`qa/scripts/production.qa` (order → 10 build turns → `SpawnNewUnit` → constructor
exit) were run through `qa_run` and their frames/state assertions inspected. In
both runs the **building stays on its site cell**; the leave order, the tape
`DEINIT`/`LEAVE` and the `ORDER_MOVE` walk are assigned to the constructor, and the
existing invariants (`max_app/tests/build_lifecycle_interactive.rs`,
`max_core/tests/production.rs::completion_waits_for_the_builder_to_leave_before_the_building_appears`)
hold. **Not reproducible after the item 3.1 fix on the new build; the owner's save
is needed** if the frame sequence still shows the building moving.

**Developer fix status (2026-12-07).** The owner's save `build/repro/crash-turn16.dta`
reproduced the defect in the state, not in the frame sequence: the completed
`AIRPLT` stands at `(57,36)` while its `LRGTAPE` site is at `(58,37)` (one cell
off, overlapping the `POWGEN` at `(58,36)`), and the site utilities survived.
Root cause: `ProductionManager::spawn_new_unit` placed a mobile builder's
building on `builder.target_grid`, while C++ `UnitInfo::SpawnNewUnit`
(`unitinfo.cpp:3529-3534`) places it on the **construction tape**
(`Access_GetConstructionUtility(team, this->grid_x, this->grid_y)` →
`utility_unit->grid_x/grid_y`). `target_grid` is the builder's movement goal and
can drift away from the site; the building then appears on the builder's cell
and the tape is left behind — the owner's "the building moves instead of the
constructor". The stale tape then captured the **next** build's sprite:
`buildsite::tape_center_offset` searched tapes by `parent_unit` only, so the
first (stale) tape won. The cancel cleanup in `unit_order::tape` used
`target_grid` too, so a drifted goal also left the tape behind on cancel.
Fixed: spawn on the tape at the builder's cell; `tape_center_offset` requires
the tape to cover the builder; cancel removes every tape whose parent is the
builder (fallback: the builder's cell) instead of `target_grid`. Regression
tests: `production.rs::completion_places_the_building_on_the_tape_not_the_builder_target`,
`buildsite_tests.rs::tape_center_offset_skips_a_stale_tape_of_the_same_builder`,
`builder_cancel.rs::explicit_stop_removes_the_site_when_the_builder_target_drifted`;
`production.qa`/`build-cancel.qa` PASS, production goldens 0 px. The crash from
the same save is not reproduced headlessly (see the hand-off note in the
developer report).

#### 3.4.3 What to change (3 and 3.2)

No code change identified in HEAD. Recommended action: reproduce on the current build
with per-tick frame captures and assert the invariants (builder: `Build/UnitReady` at
the tape center → `Activate/InTransition` → tape `Deinit`→`Leave` with the 8 px×4
shift → `Move/Init` walking out; building: `Idle/BuildingReady` undrawn →
`AwaitScaling/Expand` at the site cell, constant grid). If the symptom reproduces,
re-target the analysis at the frame layer (`update_visual_units`/`draw_units`/HD
path); if it does not, the defect is fixed in HEAD and only the cancel drive-back
(item 3.1) remains open. Note: the symptom matches exactly the pre-2026-11-19 port
behavior documented in `visual-1to1-status.md` §31 — a stale build is a real
possibility.

## 4. Item 4 — wreckage shown as a unit on hover ("Mk …")

### 4.1 Oracle rule

- Wreckage exists as real `UnitInfo` objects (`LRGRUBLE`/`SMLRUBLE`,
  `resourcetable.hpp:42-43`; deployed `ORDER_IDLE` by `UnitsManager_DeployUnit`,
  `units_manager.cpp:3678/3769`), but in `SC_UNITS` both carry `STATIONARY`
  (`0x200`) **without `SELECTABLE`** (`0x400000`) — flags `0x211`/`0x201`.
- The hover and the description strip use only
  `Access_GetTeamUnit(x, y, team, SELECTABLE)` then
  `Access_GetEnemyUnit(team, x, y, SELECTABLE)`
  (`game_manager.cpp:4215-4221`, strip at `:4228-4234`):
  - `Access_GetTeamUnit` (`access.cpp:1804-1839`): `team` match,
    `flags & SELECTABLE`, `GetOrder() != ORDER_IDLE`, id ≠ `NO_ID`, not a tape, and
    (first pass) not `GROUND_COVER`; a tape maps to its parent (`:1833-1835`).
  - `Access_GetEnemyUnit` (`access.cpp:1731-1771`): additionally not `ORDER_EXPLODE`
    and not `ORDER_STATE_DESTROY`.
  Rubble and effects fail both the `SELECTABLE` and the `ORDER_IDLE` gates, so the
  original never shows a name or a panel for them; rockets/torpedoes/pads are
  excluded the same way (`SELECTABLE` is set only for real units in `SC_UNITS`).

### 4.2 Port status

- The hover **pick** is faithful: `max_app/src/hud/units.rs:37-102` (`unit_at_screen`)
  ports both access functions with the `SELECTABLE` + `order != Idle` + tape→parent
  rules; the port's flags table gives rubble no `SELECTABLE`
  (`access/unit_types.rs:126-129`).
- **The description strip is the defect**: `max_app/src/panels/panel.rs:354-362`
  takes the **first unit of the cell stack** (`units_at(cell).iter().find_map(…)`,
  the cell from `panel.cursor_grid`, set on mouse move in
  `ui/input_session.rs:381-388`) with no team/`SELECTABLE`/order filter and prints
  `unit_display_name` — for a wreckage cell that is `"Mk I Rubble N"`
  (`unit_names.rs:176-181`, `GetDisplayName` = `unitinfo.cpp:781-803`). The same
  missing filter also leaks invisible/foreign units into the strip. The fallback to
  the selected unit is a port deviation too (C++ shows the strip only for the unit
  under the cursor), but the hover lookup is the bug.

### 4.3 What to change

In `panel.rs:354-362` replace the raw `find_map` over the cell stack with the same
pick `unit_at_screen` uses (or extract a shared "unit under cursor for the
description" helper from `hud/units.rs`): own `SELECTABLE` (non-`GROUND_COVER` first
pass, then any `SELECTABLE`), else enemy `SELECTABLE`, `orders != Idle`, tape resolves
to parent — keeping the selected-unit fallback only when the cursor is off the map.
Result: hover over rubble/explosions/projectiles shows an empty strip, as in the
original. No simulation change.

## 5. Item 5 — powered buildings at mission 1 start: menu says on, no working animation

### 5.1 Oracle rule

- A new `COMMTWR`/`HABITAT`/`MININGST` is deployed with `ORDER_POWER_ON`/`INIT`
  (`units_manager.cpp:2403-2410`); `POWERSTN`/`POWGEN`/`RESEARCH` start `POWER_OFF`
  (`:2423-2428`).
- `UnitsManager_ProcessOrderPowerOn` (`units_manager.cpp:2945-2961`): at
  `ORDER_STATE_INIT` — `PowerUp(-1)` and `DrawSpriteFrame(image_base + 1)` (`:2954`)
  — the "working" frame is set **by the order itself**, not by a power flag.
- `UnitInfo::StartBuilding` draws the factory's working frame `image_base + 1`
  (`unitinfo.cpp:2751-2768`, `:2768`); `PowerDown` draws the base frame
  (`unitinfo.cpp:5132`).
- The renderer draws the **stored** `image_index` (`UnitInfo::Render`,
  `unitinfo.cpp:3138-3141`); `FileLoad` restores `image_base`/`image_index` from the
  save (`unitinfo.cpp:2372-2378`). There is no time-based frame advance for powered
  buildings — the "blinking" is palette cycling (`World::InitColorCycles`).

Mission 1 ground truth (`origins/max-original/SAVE1.CAM`, parsed byte-by-byte with
the port's own V70 layout): every starting powered building stores `orders = 0x07`
(`POWER_ON`) **and** `image_index = image_base + 1` (e.g. `MININGST` `imgBase=4,
imgIndex=5`; `POWGEN`/`HABITAT`/`POWERSTN`/`GREENHSE`/`RESEARCH` `imgBase=0,
imgIndex=1`); the off ones store `POWER_OFF`/`AWAIT` with `imgIndex == imgBase`.

### 5.2 Port status

- The frame is derived, not stored: `render/frames.rs:415-455`
  (`unit_frame_index_for_angle`) draws `image_base + 1` when
  `unit.orders == UnitOrder::PowerOn` **or** `factory_on_frame_active(unit)`
  (`:443-445`). The stored `image_index` is ignored for non-animated units (only
  `EXPLODING` and bridge elevation use it, `frames.rs:661-665`, `:423-428`), so any
  building whose on-frame lives in the save but whose order is not `PowerOn` renders
  "off". `factory_on_frame_active`/`is_construction_running`
  (`frames.rs:130-133`, `production/build_rules.rs:192-198`) is itself oracle-faithful
  and is **not** the defect.
- **Divergence (a) — the EcoSphere menu predicate.** The port's `power_items`
  (`unitmenu/init.rs:198-204`) implements the PowerGenerators predicate
  (`orders == PowerOff → "start"`) and shares it with `InitKind::EcoSphere`
  (`init.rs:305`). C++ `UnitsManager_Popup_InitEcoSphere`
  (`units_manager.cpp:1060-1066`) tests `orders == POWER_ON` instead. A mission
  eco-sphere stored with `orders = AWAIT` (`SAVE1.CAM` team 0 `GREENHSE(91,53)`:
  `AWAIT`, `image_index = 0`; `SAVE4.CAM` team 0 `GREENHSE(81,12)` likewise) therefore
  shows "stop" (looks powered on) in the port while the original shows "start" — and
  its sprite is static. That is exactly "menu as if powered on, no working animation".
- **Divergence (b) — the stored working frame of `AWAIT` storage buildings.** Mission
  saves store `image_index = image_base + 1` for buildings whose order is `AWAIT`
  (`SAVE1.CAM` team 1: `DOCK(29,37)`, `HANGAR(26,28)`, `DEPOT(28,28)`, `DEPOT(28,47)`,
  `HANGAR(30,47)` — all `AWAIT`, `image_index = 1`; the same pattern in `SAVE2.CAM`/
  `SAVE4.CAM`). C++ renders the stored frame (working/door-open look); the port
  derives `0` — these buildings look "off" at mission start.
- For the `POWER_ON` buildings themselves the port agrees with the oracle: the save
  stores `orders = 0x07` and `image_index = image_base + 1`, and the `orders ==
  PowerOn` derivation draws the same `+1` (verified on `SAVE1.CAM`: `MININGST`
  `imgBase=4, imgIndex=5`; `POWGEN`/`HABITAT`/`POWERSTN`/`GREENHSE`/`RESEARCH`
  `imgBase=0, imgIndex=1`). Palette cycles and the `ANIMATED` radar spin are
  implemented (`max_render/palette/cycles.rs`, `anim.rs:196-214`,
  `visuals.rs:13-80`).

### 5.3 What to change

1. `max_app/src/unitmenu/init.rs`: give `InitKind::EcoSphere` the C++ predicate —
   "start"/`PowerOn` unless `orders == PowerOn` (mirror
   `units_manager.cpp:1060-1066`); keep `power_items` for PowerGenerators/GoldRefinery
   (their C++ test is `POWER_OFF`, `units_manager.cpp:1071-1080`).
2. `max_app/src/render/frames.rs` `unit_frame_index_for_angle` (the condition at
   `:443`): for **stationary** types also honor the stored on-frame — when
   `unit.image_index == unit.image_base + 1`, draw `+1` even with
   `orders == AWAIT` (the C++ renderer draws the stored `image_index`; the mission
   saves store `+1` for powered depots/hangars/docks/barracks). The V70 loader
   already reads both fields (`save/reader_units.rs:76-81`), and the byte-identical
   round trip keeps them, so the fix is presentation-only. Caution: the stored-frame
   rule must not override `PowerOff` (in C++ `PowerDown` re-draws the base frame, so a
   building the player turned off must render "off" even if its stale stored frame is
   `+1`) — apply it only to orders the C++ never re-draws (`AWAIT` and the other
   non-power orders of storage buildings), or keep the frame in `image_index` on the
   `PowerOn`/`PowerOff` side effects like C++ does. Do **not** weaken
   `factory_on_frame_active`.

## 6. Item 6 — green fonts in the new-game setup drawn outline-only

### 6.1 Oracle rule

`menu_draw_menu_title(window, &game_config_menu_items[…], GNW_TEXT_OUTLINE |
COLOR_GREEN, true)` (`gameconfigmenu.cpp:110` — the "Options Menu" title;
`:498-501` — the six panel titles). `menu_draw_menu_title` (`menu.cpp:616-625`) →
`Text_TextBox` (`text.cpp:700-743`) → `Text_Blit` (`text.cpp:485-544`).
`GNW_TEXT_OUTLINE` is a **drop shadow, not an outline-only style**:

```c
if (color & GNW_TEXT_OUTLINE) {
    color &= ~GNW_TEXT_OUTLINE;
    Text_Blit(&buf[fullw + 1], str, swidth, fullw,
              (color & (~GNW_TEXT_COLOR_MASK)) | Color_RGB2Color(0));  // text.cpp:492-495
}
… buf[offset] = color;                                                // text.cpp:521-523
```

A black copy one row/column down-right, then the glyph **fill** on top — solid green
with a black shadow. The clan bonus description uses the same flag
(`clanselectmenu.cpp:216`); the other green setup texts are plain `COLOR_GREEN`.

### 6.2 Port status

`setup/draw.rs:49-71` `draw_panel_title` (the seven Options titles) uses the **wrong
primitive**: `draw_text_gnw_shadowed(frame, x, y, font, item.text,
palette.rgba(GREEN), Rgba::rgb(0,0,0), Rgba::rgb(0,0,0))`. `draw_text_gnw_shadowed`
is the `Text_TextLine` **relief** algorithm (`max_render/src/text/gnw.rs:433-516`):
after the fill it overwrites every pixel `(x+1, y+1)` with `outline` when that pixel
is also ink, else `shadow` (`:496-513`). With outline = shadow = opaque black the
lower-right diagonal of every stroke is replaced by black **inside the glyph** — the
fill is destroyed and the text reads as outline-only. The oracle-equivalent exists:
`draw_text_gnw_outlined` (`gnw.rs:518-532`) — the shadow copy under the fill, 1:1 with
`text.cpp:492-495`. The clan description (`setup/rows.rs:562-571`) uses the relief
variant with light-gray `0xA7/0xE6` and still reads solid — that is why the owner sees
the clan text solid and the setup text outline-only. Same font (FONT5), same palette
index — only the draw call differs.

### 6.3 What to change

In `setup/draw.rs` `draw_panel_title` (`:61-70`) replace `draw_text_gnw_shadowed` with
`draw_text_gnw_outlined(frame, x, y, font, item.text, palette.rgba(GREEN),
palette.rgba(0x00))` (index `0x00` = `Color_RGB2Color(0)`). Optionally align the clan
description/name texts (`setup/rows.rs:548-571`) to `_outlined` for exactness (the
oracle is green + black shadow there too).

## 7. Item 7 — clan buttons get an extra white frame on hover/selection

### 7.1 Oracle rule

Clan buttons are an up/down sprite pair (`CH_CN1_U`/`CH_CN1_D` … `CH_CN8_U/D`,
`clanselectmenu.cpp:105-109`; table `clanselectmenu.hpp:67-74`). Selection is a radio
group (`win_group_radio_buttons(8, …)`, `clanselectmenu.cpp:57`) with a persistent
pressed sprite: `buttons[team_clan_selection - 1]->SetRestState(true);`
(`:71-73`). Hover does **nothing**: every `Button` is registered with a `nullptr`
hover image (`win_register_button(..., up_data, down_data, nullptr, flags)`,
`button.cpp:357`); `win_set_button_rest_state` only draws the down sprite
(`button.c:1049-1054`). No white (or any) frame is ever drawn.

### 7.2 Port status

`setup/rows.rs:526-530` (in `draw_clan`) draws the extra frame:

```rust
// Hover: highlight with a frame (C++ does not draw hover, …).
if mouse.is_some_and(|(x, y)| rect.contains(x, y)) && !selected {
    draw_box(frame, rect, Rgba::rgb(252, 252, 252), 1);
}
```

`draw_box` = `setup/draw.rs:194-214`. This is the only `252,252,252` frame in the
setup screens. The selected card itself is correct: `rows.rs:509-517`
`pair.image(selected)` shows the down sprite — the oracle rest state.

### 7.3 What to change

Delete the hover block `setup/rows.rs:526-530` (keep the sprite, logo and name label).
No replacement — the oracle has no hover feedback on clan cards.

## 8. Item 8 — connectors built automatically with no engineer exit

### 8.1 Oracle rule

The Klei oracle does not contain the original `Builder_BuildPath`/`ORDER_BUILD_PATH`
subsystem (`builder.cpp` is a 37-line stub; `0x13` is reused as `ORDER_RELOAD`,
`enums.hpp:88`), but it retains the path-build chain that matches the owner's
description:

- **Order.** Map click `CURSOR_MAP2` → `GameManager_PathBuild(&*GameManager_SelectedUnit)`
  (`game_manager.cpp:6948-6950`). For an `ENGINEER` whose target differs from its
  cell, a linear `GroundPath` is built and the **first segment** starts where the
  engineer stands (`game_manager.cpp:4583-4596`) → `UnitsManager_StartBuild`.
- **Segment by segment.** On every completed tile of the walk `UnitInfo::Move` starts
  the next segment — `unitinfo.cpp:1835-1844` (`orders == ORDER_BUILD &&
  build_list > 0 && Access_IsAccessible(*build_list[0], …)` → `Build()`). Each
  segment is a full site + build cycle: `UnitInfo::Build` (`unitinfo.cpp:1697-1728`)
  — `UnitsManager_IssueBuildOrder` + `build_time = BuildMenu_GetTurnsToBuild` +
  `StartBuilding`.
- **Completion — the connector branch.** `UnitInfo::SpawnNewUnit`
  (`unitinfo.cpp:3520-3592`) has a dedicated branch for
  `ROAD || BRIDGE || WTRPLTFM || CNCT_4W` (`unitinfo.cpp:3552-3582`):
  `Access_DestroyUtilities(…, false, false, false, false); SetParent(nullptr);
  utility_unit->SetOrder(ORDER_AWAIT); … UnitsManager_UpdateConnectors(…); if (path)
  state = ORDER_STATE_UNIT_READY; else orders = ORDER_AWAIT,
  state = ORDER_STATE_EXECUTING_ORDER;` — the connector is finished and wired into
  the complexes **immediately**; there is **no parent link and no building-style
  exit order** (an ordinary building, `:3584-3592`, goes `ORDER_BUILD`/`UNIT_READY`
  with mutual parents and waits for the player's `ORDER_ACTIVATE` click / AI
  `TaskActivate`).
- **Continuation.** `UnitsManager_BuildNext` (`units_manager.cpp:3807-3824`): while
  `storage` can pay the next segment and the path has cells left — destroy the
  utilities (keeping connectors/roads under the next site), `ORDER_STATE_IN_PROGRESS`;
  otherwise clear the queue/path. Cost per segment = `turns_to_build ×
  Cargo_GetRawConsumptionRate(ENGINEER, 1)` raw.

### 8.2 Port status

The walk chain is ported (`buildsite.rs:629-726` sends the linear path + build order;
per-tile continuation `unit_order/movement_units.rs:424-460`; `build_next`
`production/manager_production.rs:551-598`, 1:1 with `UnitsManager_BuildNext`). The
divergence is the completion:

- `ProductionManager::spawn_new_unit` (`manager_production.rs:431-482`) has **no**
  connector branch: every mobile-built unit — including `UnitType::Connector` — gets
  `parent_unit = Some(id)`, `Idle/BuildingReady` (`:447-465`), the engineer is parked
  in `Build/UnitReady` (`:474-481`), and the connector is finished only later by
  `building_ready` (`unit_order/orders_build.rs:476-576`) **after an explicit
  engineer exit** (player click → `issue_builder_exit`, `orders_build.rs:327-361`;
  AI → `TaskActivate`). The port even carries a compensating special case
  (`orders_build.rs:533-552`) the oracle never needs.
- Supporting divergence: the mobile builder never walks to the site — "a mobile
  builder places the building on target_grid without the move animation/StartBuilding
  teleport; the construction site appears immediately on order"
  (`production.rs:103-107`; `unit_order/build.rs:32-66` `start_building` deploys the
  site at `target_grid` instantly). Combined with the missing branch, the port's
  connector appears remotely (instant site, exit-gated completion) instead of the
  oracle's engineer walking the route and building each segment itself with no exit
  task.

### 8.3 What to change

Port the oracle branch into `spawn_new_unit` (`manager_production.rs`, after `:431`):
for `unit_type` in {`Connector`, `Road`, `Bridge`, `WaterPlatform`} — destroy the
site utilities at the cell, `parent_unit = None` on both sides, set the new unit to
`Await/ExecutingOrder`, run the `UnitsManager_UpdateConnectors` equivalent
(`complex.rs`), and set the engineer `Await/ExecutingOrder` when `path.is_none()`
else `Build/UnitReady` (continuation via the already-ported `build_next`). Do not
route connectors through `building_ready`. Keep the per-tile `Build()` continuation
(`movement_units.rs:424-460`). If the owner wants the full pipeline drag of the
Interplay original, that is the absent `Builder_BuildPath` subsystem — out of scope
for the Klei oracle.

## 9. Item 9 — movement over/under pipes and unit exit onto pipe cells

### 9.1 Oracle rule (owner statement verified — the behavior is correct)

- **Connectors do not block movement.** `Access_IsAccessible` (`access.cpp:107-249`):
  the stationary-blocker list (`:151-156`) does **not** contain `CNCT_4W`; the
  connector case (`:216-226`) blocks only (a) another connector being placed on the
  same cell and (b) an enemy **stationary** unit that is not
  `WTRPLTFM`/`BRIDGE`/`ROAD`. A mobile unit always passes; the surface filter
  `land_type & surface` (`:247-249`) is the only other constraint.
- **Exit from buildings.** `TaskActivate::Activate` (`taskactivate.cpp:106-167`)
  searches the first cell passable for the exiting type
  (`Access_IsAccessible(client_type, …, SameClassBlocks)`) — a cell with a friendly
  pipe is passable and can be the exit target.
- **Unloading from transports.** `UnitsManager_ProgressUnloading`
  (`units_manager.cpp:4035-4072`) places the released unit at the **transporter's own
  cell** — no neighbor-cell passability involved.
- Factory production spawns the unit at the factory's cell in `ORDER_IDLE/
  ORDER_STATE_STORE` (`unitinfo.cpp:3488-3518`); it exits later via the same
  `ORDER_ACTIVATE` path.

### 9.2 Port status — preserved, no regression

- `access/passability.rs:142-151` (the stationary-blocker list without `Connector`)
  and `:194-204` (the connector case) are a 1:1 port of `access.cpp:151-156/216-226`;
  the surface filter is `:216-218`.
- `unit_order/orders_build.rs:275-315` (`activation_exit_cell`) = `taskactivate.cpp:106-167`,
  via `is_accessible` — pipe cells qualify.
- `unit_order/orders_cargo.rs:36-91` (`progress_unloading`) = `units_manager.cpp:4035-4072` —
  the client is placed at the transport's cell.

**Nothing to change.** Keep a regression test/watch: a unit routed across a pipe cell
and a building exit onto a pipe cell must stay passable.

---

## Appendix A. Verification notes

- `SAVE1.CAM`–`SAVE4.CAM` (V70 mission saves, 183 047 bytes each for SAVE1) were
  parsed byte-by-byte with the port's own V70 layout (`max_core/src/save/*`):
  312 units in `SAVE1.CAM`; the starting powered buildings store `orders = 0x07` and
  `image_index = image_base + 1`, while mission `AWAIT` storage buildings
  (depots/hangars/docks/barracks) store the on-frame with `image_index = 1` (see §5).
- Sub-research was performed by four read-only subagents (build-site lifecycle;
  landing/turn attacks; wreckage hover/power animation; fonts/clan buttons/connectors);
  their file:line evidence is incorporated above. The oracles were not modified.
- Cross-referenced existing docs: `docs/analysis/visual-1to1-status.md` (§23, §31,
  §32, the two-drawer note at lines 596-609), `tape-factory-anims.md`,
  `glow-clan-landing.md` §3, `sentry-manual.md`,
  `playtest-2026-11-26-seven-defects.md` (the `SELECTABLE` filter for effects).
