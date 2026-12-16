# Campaign mode — oracle

Date: 2026-12-16. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game
data, `origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then
**Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were read
only and not modified.

Scope: three questions about the campaign mode — (1) how the original stores and
drives the mission chain, (2) how a mission's victory/defeat goal is stored and
checked, (3) the left-panel **GOAL** button that replaces **CHAT** in a campaign —
plus what is broken/missing in the Rust port.

Terminology (per `glossary.md`): "mission" = one playable world with its own goal;
"campaign" = the ordered, progressively unlocked list of campaign missions; "goal" =
the human-readable objective text (the mission `description`); "win/loss condition" =
the machine-checked rule that ends the mission.

## Summary

| # | Area | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | Mission chain / progression | 9 campaign descriptors `SC_C0001…SC_C0009` (`resourcetable.hpp:1974-2041`) bucketed in resource order (`missionregistry.cpp:28-82`); progression is the persistent `game_file_number`/`last_campaign` settings (`settings.cpp:102,105`), advanced on a win (`menu.cpp:518-545`) and gating the list (`gamesetupmenu.cpp:257-298`) | Ported — `max_assets/src/mission.rs` (registry), `max_app/src/campaign.rs` (progression), `max_app/src/gamesetupmenu.rs`, `preferences.rs` | none (verify frames) |
| 2 | Mission goals (win/loss) | Per-descriptor `winloss_conditions` Lua (`mission.cpp:107,448-449`) run per team by `WinLossHandler` → `WinLossState` (`winlosshandler.cpp:66-95`), default `SC_L0002` (`scripter.cpp:1561-1576`), combined with generic end-game rules (`menu.cpp:548-614`) | Ported as hardcoded rules — `max_core/src/victory/mission.rs` covers all 9 campaigns; SC_C0006/C0007 correctly use the generic survival rule (identical to `SC_L0002`) | none (goals are already correct; Lua is a documented hardcode, not a bug) |
| 3 | **GOAL** button | `game_manager.cpp:7784-7801` swaps the CHAT icon/caption for `GOAL_OFF`/"Goal" when the mission has a description and it is not a network game; the click shows `title + "\n\n" + description` in a modal (`game_manager.cpp:3898-3916`) | **Not ported** — the panel keeps the `CHAT_OFF/CHAT_ON` icon (`panels/panel.rs:48`), the caption is always "Chat" (`panels/buttons.rs:154`), and a single-player click only logs "the mission goal box is not ported" (`input_panel.rs:135-149`) | Port the GOAL button: `GOAL_OFF/GOAL_ON` icon, "Goal" caption, and the title+description modal |

---

## 1. Mission chain

### 1.1 Original data layout (Interplay)

The original campaign is a flat set of files in the game directory:

| File | Content | Verified |
|---|---|---|
| `SAVE1.CAM … SAVE9.CAM` | the 9 mission maps — ordinary **V70 saves** (header `46 00` = 70, then the mission name) | `SAVE1.CAM` → `46 00 02 "Islands in the Sun"`, `SAVE9.CAM` → `"Price of Freedom"` |
| `INTRO1.CAM` | campaign intro text ("We are the Secret Council of Freedom…") | plain ASCII, 1212 bytes |
| `DESCR1.CAM … DESCR9.CAM` | the **objective/briefing** text of each mission (`"Objective: …"`) | `DESCR1.CAM` → `"Objective: First mission, …"` |
| `WIN9.CAM` | final victory text ("The last threat to the Great Ships…") | plain ASCII, 766 bytes |

So the "chain" in the original is not a single structure — it is the *sequence* of
`SAVE1…9.CAM` plus the parallel `DESCR1…9.CAM` objective texts and the bookend
`INTRO1.CAM`/`WIN9.CAM`. The `.CAM` extension is overloaded: `SAVE*.CAM` are V70
save worlds, the others are plain text briefings.

### 1.2 Klei port — JSON descriptors in `PATCHES.RES`

The Klei port replaces the text files with **JSON mission descriptors** packed into
`PATCHES.RES`, XOR-obfuscated with `ResourceManager_GenericTable`
(`missionregistry.cpp:35-40`):

- The nine campaign descriptors are the resources `SC_C0001 … SC_C0009`
  (`resourcetable.hpp:1974-1983`), listed in resource-id order between `SC_MIS_S`
  and `SC_MIS_E`.
- Each descriptor (`MissionObject`, `mission.cpp:94-111`) carries `author`/
  `copyright`/`license`, `category`, `mission` (the `SAVE*.CAM` file name) +
  `hash` (SHA-256), `title`, `description`, optional `intro`/`victory`/`defeat`
  story blocks, `winloss_conditions` (Lua) and `game_rules` (Lua)
  (`mission.cpp:425-455`).
- The category string `"Campaign"` maps to `MISSION_CATEGORY_CAMPAIGN`
  (`mission.cpp:173-195`); the mission file is resolved next to the game data and
  its hash is verified (`mission.cpp:272-325`).

The mapping original → Klei is:

| Original file | Klei descriptor field |
|---|---|
| `SAVE1…9.CAM` | `mission` (+ `hash`) |
| `DESCR1…9.CAM` | `description` (the goal text) |
| `INTRO1.CAM` | `intro` story block of `SC_C0001` |
| `WIN9.CAM` | `victory` story block of `SC_C0009` |

The registry builds one ordered vector per category by walking `SC_MIS_S…SC_MIS_E`
in resource order (`missionregistry.cpp:28-82`). **The position inside the category
vector is the mission index** (`MissionManager::GetMissionIndex`,
`missionmanager.cpp:143-159`), so `SC_C0001` = index 0, `SC_C0002` = index 1, …,
`SC_C0009` = index 8. The nine titles (from the registry inventory):

1. Islands in the Sun · 2. Heart of the Matter · 3. Element of Import ·
4. Stone Cold Deadly · 5. Slaughter Shore · 6. Repel Boarders ·
7. Bastion of Rebellion · 8. Bright Hope · 9. Price of Freedom.

### 1.3 Progression — persistent settings, not a chain pointer

There is no "next mission" pointer stored in a descriptor. The progression is two
numeric `SETUP` settings (`settings.cpp:101-105`, defaults `1`):

- `game_file_number` — 1-based index of the mission selected last;
- `last_campaign` — how many campaign missions are **unlocked** (a high-water mark).

How they are used:

- **Unlock rule.** `GameSetupMenu::DrawMissionList`
  (`gamesetupmenu.cpp:257-298`) disables a campaign row while its 0-based index
  `>= last_campaign` (`:281`), i.e. `last_campaign` is the number of open missions.
- **Opening the list.** `GameSetupMenu_Menu` (`menu.cpp:1968-1983`) clamps
  `last_campaign` to the mission count (writing the clamp), then sets
  `game_file_number = last_campaign` so the list opens on the first not-yet-won
  mission.
- **Victory advance.** `menu_wrap_up_game` (`menu.cpp:518-545`): after a **win** in
  `MISSION_CATEGORY_CAMPAIGN`, it walks the campaign list to the current mission,
  loads the next one, sets `game_file_number` to its 1-based index, raises
  `last_campaign` to it (never lowers, `:534-536`) and saves the settings. Winning
  the last mission (`next_it == end`) writes nothing.
- **Mission start.** `GameSetupMenu_Menu` loads the mission by
  `game_file_number - 1` (0-based) and records `game_file_number`
  (`menu.cpp:2052-2058`); the intro story screen is shown before the game loop, the
  victory/defeat story after it (`menu.cpp:2065-2098`).

---

## 2. Mission goals

### 2.1 How a goal is stored

A mission has **two** independent goal representations:

1. **Human-readable goal** — the `description` text (`DESCR*.CAM` in the original,
   the `description` field in the Klei JSON, `mission.cpp:433-434`). This is what
   the GOAL button and the briefing show.
2. **Machine-checked win/loss** — the `winloss_conditions` Lua script of the
   descriptor (`mission.cpp:107,448-449`), or the default `SC_L0002` when the
   descriptor has none (`winlosshandler.cpp:43-48`). A mission without the field
   returns `"return false"` from `Mission::GetWinLossConditions`
   (`mission.cpp:505-507`), which `WinLossHandler::LoadScript` replaces with the
   default script.

### 2.2 How win/loss is checked

`WinLossHandler::LoadScript` (`winlosshandler.cpp:30-57`) creates a
`Scripter::WINLOSS_CONDITIONS` Lua context and stores the script.
`WinLossHandler::TestWinLossConditions(team, state)` (`:66-95`) runs the script with
the team id as its single argument and reads back one `WinLossState`:

```cpp
// enums.hpp:345-350
enum WinLossState {
    VICTORY_STATE_GENERIC = 0,  // no mission rule — fall back to the generic rules
    VICTORY_STATE_PENDING = 1,  // the mission is not over yet
    VICTORY_STATE_WON    = 2,
    VICTORY_STATE_LOST   = 3,
};
```

The Lua API for these scripts is registered in `scripter.cpp:1917-1946`: the
`max_has_attack_power`, `max_has_production_infrastructure`,
`max_has_construction_infrastructure`, `max_has_materials`, `max_count_ready_units`,
`max_count_casualties`, `max_get_research_level`, `max_team_turn_value`, … predicates
and the `MAX_VICTORY_STATE` enum (`GENERIC`/`PENDING`/`WON`/`LOST`). The default
script `SC_L0002` (`scripter.cpp:1561-1576`, decoded from `PATCHES.RES`,
whitespace-normalized):

```lua
if max_has_attack_power(a,MOBILE_LAND_SEA) or max_has_attack_power(a,MOBILE_AIR)
   or max_has_attack_power(a,STATIONARY) or max_has_production_infrastructure(a)
   or max_has_construction_infrastructure(a)
then b=GENERIC else b=LOST end; return b
```

i.e. "alive (any military/production/construction assets) → `GENERIC`, otherwise
`LOST`".

`WinLoss_EvaluateStatus` (`winloss.cpp:53-119`) calls `TestWinLossConditions` for
every non-`NONE` team and fills `team_status`, `teams_total`, `teams_in_play`,
`teams_humans_in_play`, `teams_non_computers`, then ranks the surviving teams by
points and asset worth (`:98-116`).

The actual end-of-mission decision is `menu_check_end_game_conditions`
(`menu.cpp:548-614`), called from `GameManager_TeamTurnFinish`
(`game_manager.cpp:583-610`) at every end of turn. It ORs the mission rule with the
generic rules:

- the local player is `WON` or `LOST` (`menu.cpp:566,569`);
- one team remains and it is not `PENDING` (`:572-573`);
- no team remains (`:576`);
- all humans eliminated (`:579`);
- `VICTORY_TYPE_DURATION` turn limit reached (`:582`);
- `VICTORY_TYPE_SCORE` limit reached (`:585-587`).

This is why several campaign objectives are phrased in the `description` as "in N
turns" while their `winloss_conditions` only does survival: the **turn limit is the
generic `DURATION` rule**, not the Lua. The two layers cooperate.

### 2.3 The nine campaign win/loss rules

Decoded from `PATCHES.RES` and matched against the port (`max_core/src/victory/mission.rs`):

| Mission | Win/loss rule (Lua, verbatim semantics) |
|---|---|
| 1 Islands in the Sun | red loses if GREEN has no `ResearchCentre`; red wins when GREEN has no `EcoSphere`; else `PENDING` |
| 2 Heart of the Matter | red loses on any red `ResearchCentre` casualty; red wins at the `DURATION` turn limit |
| 3 Element of Import | red loses if red+GREEN `SupplyTruck` count `< 2`; red wins if red `SupplyTruck > 1`; `PENDING` while red has an `Infiltrator` |
| 4 Stone Cold Deadly | red wins when GREEN has no `EcoSphere` |
| 5 Slaughter Shore | red wins when GREEN has no `EcoSphere` |
| 6 Repel Boarders | **generic survival** (`SC_L0002`: assets → `GENERIC`, none → `LOST`); the "100 turns" goal is the `DURATION` limit |
| 7 Bastion of Rebellion | **generic survival** (`SC_L0002`); "highest eco-sphere rating by turn 100" is the score/turn generic rule |
| 8 Bright Hope | alien-unit count (red+GREEN of `AlienPlane`+`AlienTank`+`AlienAssaultGun`+`Juggernaut`) `< 4` → red loses; red `> 3` → `GENERIC`; turn limit reached → red loses; else `PENDING` |
| 9 Price of Freedom | red wins when GREEN has no `EcoSphere` |

`SC_C0006` and `SC_C0007` carry a `winloss_conditions` field, but its decoded body
is byte-for-byte the default `SC_L0002` survival script — so routing them to the
default in the port is **correct**, not a gap.

---

## 3. GOAL button

The in-game left panel has one slot that is **either** CHAT **or** GOAL
(`MENU_GUI_ITEM_CHAT_BUTTON`, index 10, `game_manager.cpp:259`).

### 3.1 Which button is shown

`GameManager_MenuInitButtons` (`game_manager.cpp:7784-7801`) decides per session:

```cpp
// game_manager.cpp:7794-7800
if (mission_description.empty() || Remote_IsNetworkGame) {
    GameManager_MenuItems[MENU_GUI_ITEM_CHAT_BUTTON].gfx   = CHAT_OFF;
    GameManager_MenuItems[MENU_GUI_ITEM_CHAT_BUTTON].label = _(ea1a);   // "Chat"
} else {
    GameManager_MenuItems[MENU_GUI_ITEM_CHAT_BUTTON].gfx   = GOAL_OFF;
    GameManager_MenuItems[MENU_GUI_ITEM_CHAT_BUTTON].label = _(cdbf);   // "Goal"
}
```

`mission_description` is `mission->GetDescription()` (`game_manager.cpp:7790`).
The resources are consecutive: `CHAT_OFF=0x2A9`, `CHAT_ON=0x2AA`,
`GOAL_OFF=0x2AB`, `GOAL_ON=0x2AC` (`resourcetable.hpp:710-713`); the pressed image
is always `gfx + 1` (`game_manager.cpp:7810-7812`). The caption hashes resolve to
`ea1a → "Chat"`, `cdbf → "Goal"` (`assets/language.json`).

So: a single-player mission with a description (all nine campaigns, all training,
all scenarios) shows the **GOAL** button; a network game, or a `Custom`/`HotSeat`/
`Multiplayer` game with an empty description, shows **CHAT**.

### 3.2 What the click does

`GameManager_MenuClickChatGoalButton` (`game_manager.cpp:3898-3916`):

```cpp
// game_manager.cpp:3901-3915
if (Remote_IsNetworkGame) {
    GameManager_DisableMainMenu();
    ChatMenu_Menu(GameManager_PlayerTeam);            // the CHATWNDO window
    GameManager_EnableMainMenu(&*GameManager_SelectedUnit);
} else {
    const auto mission = ...GetMission();
    if (mission->GetDescription().length()) {
        const auto mission_goal = std::format("{}\n\n{}",
            mission->GetTitle(), mission->GetDescription());
        MessageManager_DrawMessage(mission_goal.c_str(), MESSAGE_BOX_INFO, MESSAGE_BOX_MODAL);
    }
}
```

The GOAL box is therefore **`title` + blank line + `description`** in a modal info
box — i.e. exactly the objective text (`DESCR*.CAM`), with no per-team detail. The
button is wired to window id 1021 (`game_manager.cpp:5753-5756`).

---

## 4. Port — what is broken and what to port

### 4.1 Chain / progression — ported, no change

- Registry: `max_assets/src/mission.rs` — `MISSION_RESOURCE_TAGS`
  (`:54-64`, resource order = mission index), `MissionDescriptor` with
  `title`/`description`/`intro`/`victory`/`defeat`/`winloss_conditions`/`game_rules`
  (`:151-191`), `MissionRegistry::missions(category)` (`:307-309`).
- Progression: `max_app/src/campaign.rs` — `menu_open` (clamp, `:59-71`),
  `victory_advance` (high-water mark, `:87-105`), `advance_campaign_after_victory`
  (`:148-187`), `apply_campaign_clamp` (`:130-136`); the settings live in
  `Preferences::game_file_number`/`last_campaign` (`preferences.rs:195-213`).
- Menu: `max_app/src/gamesetupmenu.rs` (list + lock rule), `max_app/src/newgame.rs`.

This is stages 0–3b of `docs/development/campaign-missions.md`; gated by
`max_app/tests/campaign_progress.rs` and `game_setup_menu.rs`. Nothing to change.

### 4.2 Goals — ported, no change

- `max_core/src/victory/mission.rs:394-504` hardcodes all nine campaign rules
  (Table in §2.3); `SC_C0006/C0007` fall to the default (`:502-503`), which is
  correct (their Lua equals `SC_L0002`, verified above).
- The default is `default_win_loss_conditions` (`victory/status.rs:36-38`); the
  status evaluation and the generic end-game rules are `victory/end_game.rs:10-86`
  and `:105-152` (a verbatim port of `winloss.cpp` and `menu.cpp:548`).

Lua is deliberately not embedded (rule data is hardcoded) — a documented design
choice, not a defect. Nothing to change.

### 4.3 GOAL button — NOT ported

Three pieces are missing, all in `max_app`:

1. **Icon.** `panels/panel.rs:48` always loads `("CHAT_OFF","CHAT_ON")` for the
   aux button; `GOAL_OFF`/`GOAL_ON` are never loaded or drawn. The oracle swaps
   them per session (`game_manager.cpp:7795/7799`).
2. **Caption.** `panels/buttons.rs:154` returns the constant `"Chat"`; the oracle
   shows `"Goal"` (`_(cdbf)`) in a single-player mission.
3. **The goal box.** `ui/input_mouse/input_panel.rs:135-149` handles
   `PanelButton::Chat`: a lockstep match opens the chat window, but a single-player
   session only pushes `"Chat: the mission goal box is not ported"` to the HUD log
   (`:146-147`). The oracle shows `title + "\n\n" + description` in a modal
   (`game_manager.cpp:3907-3913`).

### 4.4 What to change (GOAL button)

1. Load the `GOAL_OFF`/`GOAL_ON` button pair in `PanelAssets`
   (`panels/panel.rs:48`) alongside `CHAT_OFF`/`CHAT_ON`, and draw whichever the
   session resolves — mirror `game_manager.cpp:7794-7800`: `CHAT` when the mission
   `description` is empty **or** the game is network, else `GOAL`.
2. Make the caption follow the same decision: `"Chat"` vs `"Goal"` (oracle
   `_(ea1a)`/`_(cdbf)`, `panels/buttons.rs:154`).
3. Wire the single-player click to show the goal box: read the current mission's
   `title` and `description` (both already in `MissionDescriptor`, and the resolved
   `MissionDescriptor` is available to `App` during a mission — the stage-3b story
   flow already looks it up by V70 `mission_category`+`mission_index`), format
   `"{title}\n\n{description}"`, and present it as a modal info box (the Rust
   equivalent of `MessageManager_DrawMessage(..., MESSAGE_BOX_INFO,
   MESSAGE_BOX_MODAL)`). Replace the `"not ported"` log in
   `input_panel.rs:146-147`.
4. Keep the network branch unchanged (chat window opens).

The mission side needs no data change: `title`/`description` are already decoded
(`max_assets/src/mission.rs:178-180`) and localized
(`MissionDescriptor::title_text`/`description_text`, `:194-202`).

### 4.5 Verification

- A single-player campaign/training/scenario session shows the `GOAL_OFF` icon and
  the `"Goal"` caption; a network game and a `Custom`/`HotSeat`/`Multiplayer`
  session keep `CHAT_OFF`/`"Chat"`.
- Clicking GOAL opens a modal whose text equals the mission's `description`
  (byte-for-byte the `DESCR*.CAM` objective), preceded by the title and a blank
  line. Golden frame against the in-game UI (per AGENTS.md §8 — the panel, not the
  menu/splash).
- The goal box is presentation-only: `snapshot_bytes`/CRC do not change, and the
  progression/win-loss behaviour of §1–§2 is untouched.
