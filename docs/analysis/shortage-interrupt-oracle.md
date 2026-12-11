# Shortage interrupt and End Turn button colour — oracle

Date: 2026-12-12. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: two owner items. (1) A raw-materials (or any complex-balance) shortage at End Turn must
**interrupt** the turn transfer: the turn is not passed, the factories stop, the WARN is shown,
the player reallocates, and only a repeated End Turn (or the turn timer) passes the turn.
(2) After the player presses End Turn, the button text colour must be the **next active team's**
colour, not the pressing (own) team's.

Terminology (per `glossary.md`): "shortage"/"deficit" = a negative complex balance in any of
`material`/`fuel`/`gold`/`power`/`workers` after the end-of-turn resource recomputation.

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | A shortage does not stop the turn transfer | `game_manager.cpp:838-891` — `RefreshOrders` returns `false` when `!GameManager_OptimizeProduction(...) && !check_production` (`:854-856`); the click handlers re-enable the button on `false` (`:5449-5450`, `:5695-5696`); the timer forces it through with `check_production = true` (`:5033-5064`, `:5393-5413`) | `game/turn_orders.rs:263-304` `refresh_orders` discards the `IndustryOutcome` (`:291`), and `events/packets_barriers.rs:41-43` sets `finished_turn` unconditionally — no deficit check, no interrupt, no button re-enable | `refresh_orders` must report the deficit; the `06`/local-close path must **not** set `finished_turn` while a deficit exists and is not forced (timer/AI-retry) |
| 2 | End Turn is painted in the pressing team's colour | `game_manager.cpp:3977-3983` — the down image is `R_ENDT_D + ActiveTurnTeam`; `:2411` sets `ActiveTurnTeam` to the next team inside `UpdateGui` before the button is re-drawn | `panels/buttons.rs:540-555` — the non-network branch, once the local `finished_turn` is set, searches only `Player|Remote` teams and falls back to `player`, so a single-player computer turn keeps the pressing team's colour | the non-network shown team must be `active_turn_team()` |

---

## 1. Shortage — End Turn must be interrupted

### 1.1 Oracle rule

The End Turn click runs `GameManager_RefreshOrders(team, check_production)` for the closing
team. For every complex of that team the function first recomputes the stocks and then decides
whether the turn may be passed:

```cpp
// game_manager.cpp:851-863
for (auto it = complexes.Begin(), it_end = complexes.End(); it != it_end; ++it) {
    Access_UpdateResourcesTotal(it->Get());

    if (!GameManager_OptimizeProduction(team, it->Get(), is_player, true) && !check_production) {
        return false;                                   // ← turn NOT transferred
    }

    if (ProductionManager_UpdateIndustryOrders(team, it->Get()) && is_player) {
        ... // "which factory starts/resumes" notice
    }
}
```

`Access_UpdateResourcesTotal` (`game_manager.cpp:852`) credits the turn's mining income into
`complex->material/fuel/gold/power/workers`; the shortage is therefore judged on the
**credited** end-of-turn stocks.

`GameManager_OptimizeProduction` (`game_manager.cpp:2555-2584`) is the decision:

```cpp
// game_manager.cpp:2558-2580
if (complex->material >= 0 && complex->fuel >= 0 && complex->gold >= 0 &&
    complex->power >= 0 && complex->workers >= 0) {
    result = true;                       // no shortage → continue
} else {
    ...
    if (mode) {
        ... ProductionManager_OptimizeProduction(team, complex, ..., is_player_team);
        result = false;                  // a shortage was present → interrupt
    } else {
        result = false;
    }
}
```

The check is made on the stocks **before** optimization: a deficit that the optimizer then
clears by itself (a mine switched off, a station switched on) still returns `false`, so the
turn is still interrupted. The optimizer (`ProductionManager_OptimizeProduction`,
`production_manager.cpp:830-901`) is what does the "factories stop": it pauses constructions
(`ValidateIndustry` → `ORDER_STATE_BUILD_ABORT`, `production_manager.cpp:677-711`), switches
consumers off in order `RESEARCH` → `GREENHSE` → `COMMTWR` → constructions → `MININGST`
(`:865-885`), and composes the WARN (`ComposeIndustryMessage`/`DrawResourceMessage`,
`:897-899`).

The outcome of the decision is used in `RefreshOrders`:

```cpp
// game_manager.cpp:868-890
UnitsManager_TeamInfo[team].finished_turn = true;
...
if (GameManager_PlayerTeam == team || !GameManager_PlayMode) {
    GameManager_GameState = GAME_STATE_9_END_TURN;
    GameManager_MenuClickEndTurnButton(false);          // press the button (turn passed)
}
return true;                                            // turn transferred
```

So on a shortage `RefreshOrders` returns `false` **before** reaching `finished_turn = true`:
the turn is not passed. The two End Turn click handlers re-enable the button so the player can
reallocate and press again:

```cpp
// game_manager.cpp:5443-5451 (KP_ENTER / the panel button)
if (!GameManager_RefreshOrders(GameManager_PlayerTeam, GameManager_RequestMenuExit)) {
    GameManager_MenuClickEndTurnButton(true);           // released → clickable again
}
// game_manager.cpp:5691-5697 (case 1003) — the same pattern
```

The desired cycle is therefore: **End Turn → shortage detected → turn NOT passed → factories
stop + WARN → player reallocates → repeated End Turn passes**. On the second press the stocks
are recomputed again and, once balanced, `GameManager_OptimizeProduction` returns `true` and
the turn passes.

**The timer force path.** `check_production` is `GameManager_RequestMenuExit`. The turn timer
(`GameManager_SyncTurnTimer`, `game_manager.cpp:5033-5064`) sets that flag on expiry
(`:5048-5051`), and `GameManager_ProcessInput` then synthesizes the End Turn click
(`:5393-5413`, `key = 1003`). With `check_production == true` the `&& !check_production` guard
in `RefreshOrders` (`:854`) is false, so the `return false` is skipped and the turn is passed
**even with a deficit** — the timer forces the turn through after the shutdowns and the WARN.

### 1.2 Port root

The port's `refresh_orders` (`game-client/crates/max_core/src/game/turn_orders.rs:263-304`) runs
the same two steps but throws the result away:

```rust
// turn_orders.rs:281-292
self.update_complex_resources(team);
...
for complex in complexes {
    let _ = crate::power::optimize_complex(self, team, complex, None, None, is_player);
}
```

- `crate::power::optimize_complex` (`power/industry.rs:77-278`) already does the shutdowns and
  returns an `IndustryOutcome` that carries `unresolved` ("a negative balance remains after all
  actions") and `message` (`power/totals.rs:94-109`). `refresh_orders` discards both (`let _`).
- `refresh_orders` has **no `check_production` parameter and no return value**; the C++
  `return false` has no counterpart.
- `apply_packet_06` (`events/packets_barriers.rs:41-43`) then sets `finished_turn = true`
  unconditionally, and the local close (`universe/universe_turn_machine.rs:44-87`) always
  advances the machine — there is no deficit gate anywhere on the End Turn path.

Consequences, both diverging from the oracle:

1. The turn is **always** passed on End Turn; the player never gets the "reallocate and press
   again" chance. The WARN message computed by `optimize_complex` (`IndustryOutcome::message`)
   is never surfaced either, because `refresh_orders` drops the outcome (the in-turn
   `push_industry_message` paths in `production/manager_queue.rs`/`manager_production.rs` are a
   different call site, not the end-of-turn one).
2. There is no "forced" pass: the local timer (`max_app/src/local/clock.rs:202-212`) and the
   AI `>120` retry both funnel into the same `local_close_turn` → `end_local_turn`, so nothing
   can pass the turn through a deficit the way the oracle's `check_production = true` does.

### 1.3 What to change

1. In `refresh_orders` (`turn_orders.rs:263-304`) return the shortage verdict instead of
   discarding it: after `update_complex_resources`, detect a deficit **before** optimization
   (mirror `GameManager_OptimizeProduction`, `game_manager.cpp:2558-2560` — the check is on
   the pre-optimization stocks, not on `IndustryOutcome::unresolved`, which is post-optimization)
   and propagate it. A `bool check_production` (force) parameter mirrors `GameManager_RefreshOrders`.
2. Gate the transfer on that verdict: in `apply_packet_06` (`events/packets_barriers.rs:41-43`)
   and the local close (`universe/universe_turn_machine.rs:44-87`) do **not** set `finished_turn`
   / advance the machine while a deficit exists and `check_production` is false; surface the
   WARN (`IndustryOutcome::message`) to the HUD notice (the oracle's
   `DrawResourceMessage`/`ComposeIndustryMessage`).
3. Re-enable the End Turn button on the interrupted close — the port's pressed latch
   (`end_turn_turn_passed`, `panels/buttons.rs:469-472`) is derived from `finished_turn`, so
   leaving it unset already releases the button; verify the frame.
4. Keep the forced pass for the timer path (`local/clock.rs` → `local_close_turn`) and the AI
   `>120` retry (`force_finish_ai_turn`, `universe_turn.rs:87-97`) as `check_production = true`,
   so those paths pass the turn through a deficit exactly like the oracle's
   `GameManager_RequestMenuExit`.

---

## 2. End Turn button — the colour must follow the next active team

### 2.1 Oracle rule

The End Turn button has a fixed raised `ENDTRN_U` up image and four team-coloured down images
`R_ENDT_D`/`G_ENDT_D`/`B_ENDT_D`/`W_ENDT_D` (`resourcetable.hpp:300-304`). The down image and
its baked caption always follow `GameManager_ActiveTurnTeam`:

```cpp
// game_manager.cpp:3977-3983
void GameManager_MenuClickEndTurnButton(bool rest_state) {
    GameManager_MenuItems[MENU_GUI_ITEM_ENDTURN_BUTTON].button->CopyDown(
        static_cast<ResourceID>(GameManager_ActiveTurnTeam + R_ENDT_D));
    ...
    GameManager_MenuItems[MENU_GUI_ITEM_ENDTURN_BUTTON].button->SetRestState(!rest_state);
}
```

`GameManager_UpdateGui(team, ...)` (`game_manager.cpp:2407`) assigns the **new** team to the
active-team variable **before** touching the button:

```cpp
// game_manager.cpp:2411
GameManager_ActiveTurnTeam = team;
```

then, by team type (`:2430-2488`): `TEAM_TYPE_PLAYER` → `MenuClickEndTurnButton(true)`
(released, `:2438`), `TEAM_TYPE_COMPUTER` → `MenuClickEndTurnButton(0)` (pressed in that team's
colour, `:2480`), `TEAM_TYPE_REMOTE` → no call (the latched state stays, `:2483-2487`).

The turn machine (`GameManager_TeamTurnTurnBased`, `game_manager.cpp:451-498`) transfers the
turn and calls `UpdateGui(next_team)` (`:474`) in the same loop after `RefreshOrders`, so the
button is re-coloured to the **next** active team: the next human's turn is released (yellow
`ENDTRN_U`), the next computer's turn is pressed in that computer's colour. The pressing team's
colour is transient — it is set at `RefreshOrders` → `MenuClickEndTurnButton(false)` (`:887`)
and replaced by `UpdateGui(next)`'s `MenuClickEndTurnButton` once the turn-close drain finishes
and the next team starts.

### 2.2 Port root

The port draws the down image and the caption from `end_turn_shown_team` (`panels/panel.rs:145-188`),
which for a **non-network (single-player/hot-seat)** match is:

```rust
// panels/buttons.rs:540-555
let active = state.active_turn_team();
if !end_turn_turn_passed(state) {
    return active;
}
(0..PLAYER_TEAM_COUNT)
    .map(|team| TeamId(team as u8))
    .find(|&team| {
        team != player
            && state.team(team).is_some_and(|info| {
                matches!(info.team_type, TeamKind::Player | TeamKind::Remote) && !info.finished_turn
            })
    })
    .unwrap_or(player)
```

`end_turn_turn_passed` (`:469-472`) is the **local team's** `finished_turn`. In a single-player
match (human `RED` vs computer `GREEN`) `finished_turn` stays set for the whole computer turn —
it is only cleared at the round close (`game/turn.rs:454-456`) — so after the human ends the
turn the "turn passed" branch is taken. The search accepts only `TeamKind::Player | TeamKind::Remote`
and **excludes the computer team**; finding none, it falls back to `unwrap_or(player)` = the
pressing human's team. The button therefore stays pressed in the pressing team's (`RED`) colour
for the whole computer (`GREEN`) turn, instead of the next active team's (`GREEN`) colour.

(The network branches are correct: Turn Based returns `active_turn_team()` (`:519-521`), and the
concurrent branch deliberately derives the acting team from `finished_turn` (`:528-537`), which
is the oracle's `TeamTurnConcurrent` rule. Only the non-network branch is wrong, because the
sequential local machine already keeps `active_turn_team` on the currently acting team.)

### 2.3 What to change

Replace the non-network "find the next human" fallback with the acting team: in
`end_turn_shown_team` (`panels/buttons.rs:540-555`) the non-network match should return
`state.active_turn_team()`. `active_turn_team` is exactly `GameManager_ActiveTurnTeam`
(`game/turn.rs:181-185`, set by `start_team` for every team, computer included), so this is 1:1
with the oracle's `CopyDown(ActiveTurnTeam + R_ENDT_D)` and the `UpdateGui` assignment at
`game_manager.cpp:2411`. No change is needed in `end_turn_shown_pressed` (`:561-569`) or in
`panel.rs`: both already take the team from `end_turn_shown_team`, so the pressed state and the
caption colour follow the fix automatically.

Add a regression test that mirrors the oracle: a local single-player match (`RED` = `Player`,
`GREEN` = `Computer`), `RED`'s `06` applied and `start_next_team` → `GREEN`; assert
`end_turn_shown_team == GREEN` and `end_turn_caption_color(end_turn_shown_team) ==
end_turn_caption_color(GREEN)` while `RED.finished_turn` is still set. The existing
`panels_tests.rs` cases cover only `Remote` peers, so they do not catch this single-player
computer-turn path.
