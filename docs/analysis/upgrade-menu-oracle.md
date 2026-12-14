# Unit upgrade menu (BUY UPG) — oracle and port status

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/max_app/src/upgrademenu/`), QA (repro/frames), Coordinator (escalations).

Source of truth (project priority order): **Interplay Oracle** (original data,
`origins/max-original/*` + `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: the team-wide "Buy Upgrade" screen — C++ `UpgradeMenu` (`upgrademenu.cpp`), the concrete
subclass of `AbstractUpgradeMenu` (`abstractupgrademenu.cpp`). The per-row arrow widget and cost
live in `upgradecontrol.cpp`; the selected unit's statistics table lives in `unitstats.cpp`
(`UnitStats_DrawStats`). The right-click "Unit Status Screen" (`UnitStats_Menu`,
`unitstats.cpp:460-535`) is a separate window already covered by `unitstats.rs` and is referenced
only where it shares the same table renderer.

---

## Summary

| Aspect | Oracle rule (Klei, file:line) | Port (file:line) | Status |
|---|---|---|---|
| Entry point | `UnitsManager_Popup_OnClick_BuyUpgrade` → `UpgradeMenu(team, complex).Run()` (`units_manager.cpp:956-959`), button `_(1da0)` hotkey `1`, registered by `UnitsManager_Popup_InitGoldRefinery` (`units_manager.cpp:962-973`) | `unitmenu::ItemId::BuyUpgrade` ("buy upg", `'1'`) only under `InitKind::GoldRefinery` (`unitmenu/init.rs:407-410`); `App::open_upgrade_menu` (`menus_upgrade.rs:21-34`) | entry correct |
| Window/layout | `UPGRADE` 640×480; areas/buttons/labels `upgrademenu.cpp:32-87` | constants `upgrademenu.rs:82-115` | layout rects correct |
| Unit list | `PopulateTeamUnitsList` + `UnitTypeSelector` (`abstractupgrademenu.cpp:412-435`, `unittypeselector.cpp`) | `rebuild_list`/`step`/`page`/`ensure_visible` (`upgrademenu.rs:217-307`) | list model ported; list *render* is a text reconstruction |
| Stats table | `UnitStats_DrawStats` — `I_*` pips, base vs current, red separators, 19 px rows (`unitstats.cpp:98-458`) | text table, 13 hard-coded labels, 12 px rows (`upgrademenu/draw.rs:95-123`) | **broken (layout)** |
| Upgrade rows + cost | `UpgradeControl` rows at x=283/301, step cost, `0 < cost < 800` (`upgradecontrol.cpp`, `abstractupgrademenu.cpp:437-473`) | `UpgradeQuote` (bit-for-bit cost), arrows + cost text (`upgrademenu.rs:400-465`, `draw.rs:126-191`) | cost math correct; cost *display* differs |
| Gold bar | `LoadVerticalBar(..., VERTGOLD)` + chrome-yellow number (`abstractupgrademenu.cpp:476-507`) | flat yellow `fill_rect` + yellow number (`draw.rs:291-325`) | visual mismatch |
| Buttons | GNW toggle/disabled buttons (`Init`, `abstractupgrademenu.cpp:95-187`; scroll disable `unittypeselector.cpp:295-305`) | image blits, scroll arrows never disabled, description toggle is a no-op (`draw.rs:206-289`) | **broken (buttons)** |
| Commit / Mk | `UpdateVersion` + `MarkAsNotInUse` + `SetCurrentUnitValues` + packet **10**; gold via packet **09** (`abstractupgrademenu.cpp:512-527`, `upgrademenu.cpp:94-102`) | `commit()` → `Command::UpgradeUnitType`/`Command::TeamState` (`upgrademenu.rs:632-648`, `menus_upgrade.rs:52-110`) | commit ported (command channel) |

---

## 1. Entry point and scope

1. The "Buy Upgrade" command is registered **only** for the gold refinery:
   `UnitsManager_Popup_InitGoldRefinery` (`units_manager.cpp:962-973`) registers the button
   `_(1da0)` with hotkey `1` → `UnitsManager_Popup_OnClick_BuyUpgrade`
   (`units_manager.cpp:956-959`), which constructs `UpgradeMenu(unit->team, unit->GetComplex())`
   and calls `.Run()`. The `complex` is stored but never used by the menu itself
   (`upgrademenu.cpp:32`).
2. **Factories do not open this screen.** `UnitsManager_Popup_InitFactories`
   (`units_manager.cpp:869-886`) registers only "Build"/"Start Build"/"Stop Build"
   (`_(7b6d)` `:874`, `_(cced)` `:877`, `_(bcf7)` `:881`). The factory "Build" opens the
   *other* `AbstractUpgradeMenu` subclass, `CargoMenu` (`cargomenu.cpp:32`, the production/
   deploy screen ported as `mobilize.rs`). The task's "in the gold refinery and factories" is
   therefore, per the Klei oracle, accurate only for the gold refinery; the factories reach the
   shared upgrade-column UI through `CargoMenu`, not `UpgradeMenu`. (If the Interplay oracle shows
   a factory "Upgrade" button, escalate — the Klei port has none.)
3. `UpgradeMenu::ProcessKey` (`upgrademenu.cpp:104-132`) adds `LALT_P` → pause and
   `1001`/`Shift+/` → `HelpMenu_Menu("UPGRADES_SETUP")`, then delegates to the base.

---

## 2. Window and layout (`upgrademenu.cpp:32-87`)

The constructor builds the frame over the `UPGRADE` background (own palette) and sets the areas:

| Element | Rect | Source |
|---|---|---|
| Stats table | `stats_background` (11, 293) 250×174 | `upgrademenu.cpp:33` |
| Price column | `cost_background` (321, 293) 40×174 | `:34` |
| Arrow column | `button_background` (283, 293) 38×174 | `:35` |
| Gold bar | `gold_background` (361, 276) 40×140 | `:36` |
| Portrait | `unit_portrait_window` (11, 13) 280×240 | `:52-59` |
| Type list | `wininfo` (482, 80) → (625, 370) | `:66-71` |

Buttons (all `Button(up, down, x, y)`): scroll up `BLDUP__` (471, 387), scroll down `BLDDWN`
(491, 387), description `BLDDES` (292, 264), done `BLDONE` (447, 452), help `BLDHLP` (420, 452),
cancel `BLDCAN` (357, 452), filters `SELGRD`/`SELAIR`/`SELSEA`/`SELBLD`/`SELCBT`
(467/500/533/565/598, 411) (`upgrademenu.cpp:38-48`).

Labels (font 5): the title `_(0b85)` at (327, 7) 158×18, a description caption `_(7a2c)` at
(209, 264) 80×17, `Cost` `_(f199)` at (320, 283), `Gold` `_(fb18)` at (358, 284)
(`upgrademenu.cpp:73-78`). The team gold is captured `team_gold = start_gold = team_units->GetGold()`
(`:50`).

`Init()` (`abstractupgrademenu.cpp:95-187`) copies the disabled arrow frames (`BLDUP__X`,
`BLDDWN_X`), assigns captions/RValues/PValues/sfx to the buttons and, when
`buy_upgrade_toggle_state` is set (the `CargoMenu` variant, not this one), enables the five filter
buttons (`:168-174`). The five filter buttons are GNW **toggle** buttons whose rest state is the
static `button_*_rest_state` (`:176-180`): ground/air/sea/building default `true`, combat `false`
(`:89-93`).

---

## 3. Unit list (`PopulateTeamUnitsList`, `UnitTypeSelector`)

1. **Filter** — `IsUnitFiltered` (`abstractupgrademenu.cpp:699-725`): the type must have the
   `UPGRADABLE` flag and be buildable (`IsBuildable`, `:681-697`); it must match one of the
   on/off mobility filters (ground/air/sea/stationary, `:706-709`); and when the combat filter is
   on, its **team-0** base attack must be > 0 (`:710-711`).
2. **Order** — `PopulateTeamUnitsList` (`:412-435`) collects the filtered types and bubble-sorts
   them by `IsBetterUnit` (`:727-769`): mobility class first (ground before sea before air), then
   combat before non-combat, then ascending `ATTRIB_TURNS` (low-tech first), then ascending type
   id as a tiebreak.
3. **List widget** — `UnitTypeSelector` (`unittypeselector.cpp:39-85`) registers
   `max_item_count = (lry − uly)/32 = 9` rows (`:64`) of 32 px each; `GetLast()` returns
   `unit_types[page_max_index]` (`:89-99`); `AddItems` (`:119-136`) preserves the selection;
   `ProcessKeys` (`:168-259`) handles Up/Down/PageUp/PageDown and the two scroll buttons
   (`key_code = 2000` for `UpgradeMenu`); `Draw` (`:269-308`) repaints the window buffer,
   draws each item with `ReportStats_DrawListItem` and the selection frame with
   `GameManager_DrawUnitSelector`, and enables/disables the scroll buttons by page bounds
   (`:295-305`).

`ReportStats_DrawListItem` (`reportstats.cpp:323-328`) draws the unit's `GetIcon()` sprite
(32 px, turret frame if any, `:286-321`) at `ulx+16, uly+16`, and the unit's singular name at
`ulx+35, uly` (`Text_TextBox`, width `full−35`, height 32, color `0xA2`).

---

## 4. Selected unit — portrait and statistics (`DrawUnitInfo`, `DrawUnitStats`)

`DrawUnitInfo` (`abstractupgrademenu.cpp:347-388`) stores `unit_type`, then:

1. **Portrait** — `WindowManager_LoadBigImage(base_unit.GetPortrait(), ...)` draws the big `P_*`
   portrait into `unit_portrait_window` (11,13) 280×240; if it is missing, the area is cleared and
   the FLIC animation is constructed via `flicsmgr_construct` (`:356-361`).
2. **Description** — when `button_description_rest_state` is on, `Text_TextBox(..., 16, 17, 280,
   230, GNW_TEXT_OUTLINE | 0xA2)` renders `GetDescription()` over the portrait (`:363-367`).
3. **Rebuild controls** — deletes the previous `UpgradeControl`s, resets
   `upgrade_control_next_uly = cost_background->GetULY()` (293) and, if the type is buildable,
   calls `AddUpgradeMilitary` → `AdjustRowStorage` → `AdjustRowConsumptions` →
   `AddUpgradeGeneric` → `AddUpgradeMobile` (`:370-385`), then `DrawUnitStats` (`:387`).

`DrawUnitStats` (`:437-510`):

1. **Stats table** — `stats_background->Write` then `UnitStats_DrawStats` at
   `(stats_background.ulx, stats_background.uly)` with `unitvalues_actual[unit_type]` as the
   editable/current side and `GetBaseUnitValues(unit_type)` as the base side
   (`:442-449`, `unitstats.cpp:98-123`).
2. **Price column** — for each control, `UpdateControlState()` then `GetCost()`; when
   `0 < cost < UPGRADECONTROL_UPGRADE_COST_LIMIT` (800) it draws the number right-aligned via
   `ReportStats_DrawNumber` and the `I_GOLD` icon via `UnitStats_DrawImage` at fixed column
   offsets (`:460-473`). A cost ≥ 800 draws **nothing** (the arrow is disabled instead).
3. **Gold bar** — `gold_background->Write`, then `height = (bar_height × team_gold) / start_gold`
   (`:482-486`) and `LoadVerticalBar(..., VERTGOLD)` filling from the bottom (`:488-492`); the
   numeric gold value is printed in `COLOR_CHROME_YELLOW`, centered (`:495-507`).

### The statistics table (`unitstats.cpp`)

`UnitStats_DrawStats` (`unitstats.cpp:98-123`) composes, in order, only the rows the unit actually
has: military (`ATTRIB_ATTACK` → attack/rounds/range/ammo, `:104-106`), cargo (`ATTRIB_STORAGE`,
`:108-110`), usage (`:112`), common (armor/hits/scan, `:113`), speed (`:115-117`) and the cost row
(`ATTRIB_TURNS`, `:119-122`). Each row is 19 px tall (`buffer = &buffer[screen_width * 19]`) and is
drawn by `UnitStats_DrawText` (`:125-141`): the localized label (`_(98a8)` "Attack", `_(5e40)`
"Rounds", `_(2540)` "Range", `_(d510)` "Ammo", `_(49d1)` "Armor", `_(6e4e)` "Hits", `_(d10e)`
"Scan", `_(6136)` "Speed", `_(054b)` cargo, `_(527f)`/`_(3641)`/`_(9e61)` usage, `_(7dfb)` cost),
the count, and a red `draw_line` separator at the bottom of the row.

The pip block is `UnitStats_DrawIcons` (`:157-260`): it draws `current` **full** `I_*` icons
(base value) and, after a red separator, `original − current` **empty** icons (the upgrade delta),
scaling the pip width to fit `image_width`; `UnitStats_DrawImage` (`:82-96`) blits a transparent
image. The `I_*` ids are `I_HRDATK`/`I_SHOTS`/`I_RANGE`/`I_AMMO`/`I_ARMOR`/`I_HITS`/`I_SCAN`/
`I_SPEED` (military/common/speed, `:265-296`, `:404-438`), `I_RAW`/`I_FUEL`/`I_GOLD` for cargo
(`:304-333`) and `I_POWER`/`I_LIFE`/`I_RAW`/`I_FUEL`/`I_GOLD` for usage (`:340-402`). The cost row
(`UnitStats_DrawCost`, `:440-458`) shows the build cost in raw materials
(`Cargo_GetRawConsumptionRate(Builder_GetBuilderType(...)) × turns`) as a pip pair, and is display
only — it is not a purchasable control.

---

## 5. Upgrade controls and rows (`AddUpgrade*`, `UpgradeControl`)

`AddUpgrade` (`abstractupgrademenu.cpp:214-222`) creates one `UpgradeControl` per row at
`ulx = cost_background->GetULX() − 38 = 283` (left = Decrease at x=283, right = Increase at
x=301, `upgradecontrol.cpp:31-45`), with RValues `count + 1015` (Increase) and `count + 1025`
(Decrease), then advances `upgrade_control_next_uly += 19`. The purchasable rows are:

| Control | Attribute | Factor | Added by |
|---|---|---|---|
| `UPGRADE_CONTROL_1` | Attack | 4 | `AddUpgradeMilitary` `:231-233` |
| `UPGRADE_CONTROL_2` | Rounds | 4 | `:235-239` (only if base rounds > 0) |
| `UPGRADE_CONTROL_3` | Range | 8 | `:241-245` |
| `UPGRADE_CONTROL_4` | Ammo | 2 | `:247-250` (research factor 0) |
| `UPGRADE_CONTROL_5` | Armor | 2 | `AddUpgradeGeneric` `:301-305` |
| `UPGRADE_CONTROL_6` | Hits | 2 | `:307-311` |
| `UPGRADE_CONTROL_7` | Scan | 8 | `:313-317` |
| `UPGRADE_CONTROL_8` | Speed | 4 | `AddUpgradeMobile` `:323-329` |

`ATTRIB_TURNS` (`UPGRADE_CONTROL_9`) is **never** added as a row in this menu — it only appears in
the statistics table's cost row and in the AI/`TeamUnits` upgrade path. The factor array is
`UpgradeControl_Factors[9] = {4, 4, 8, 2, 2, 4, 8, 16, 2}` indexed by `ATTRIB_*`
(`upgradecontrol.cpp:29`, `unitvalues.hpp:71-87`).

`AdjustRowStorage` (`:254-270`) adds one 19 px spacer row for the storage types
`ADUMP`/`FDUMP`/`GOLDSM`/`ENGINEER`/`CONSTRCT`/`CARGOSHP`/`SPLYTRCK`/`FUELTRCK`/`GOLDTRCK` when the
type has storage. `AdjustRowConsumptions` (`:272-294`) adds a spacer per negative power/life
consumption and one more if any of raw/fuel/power/life consumption is positive — this keeps the
upgrade arrows vertically aligned with the statistics-table rows.

### Cost calculation (`upgradecontrol.cpp`)

`UpgradeControl::Init` (`upgradecontrol.cpp:102-132`) sets `upgrade_amount`: `ATTRIB_TURNS` → 1,
otherwise the `TeamUnits_UpgradeOffsetFactor` step — `< 10 → 1`, `< 25 → 2`, `< 50 → 5`, else 10
(`:113-125`); for Hits/Speed it clamps the step so `actual + amount` does not overflow `UINT16_MAX`
(`:127-131`).

`UpgradeControl_CalculateCost` (`:214-228`) is the level function:

- `ATTRIB_TURNS`: `pow(base / (current − factor), 7.5) × 2`;
- otherwise (`base > 0`): `pow((current − factor) / base, 7.5) × factor_id`;
- `base == 0` → 0.

`CalculateCost` (`:58-83`) returns the step cost: `GetLevelCost(actual + amount) −
GetLevelCost(actual)` (for Turns — `GetLevelCost(actual − amount) − GetLevelCost(actual)`), minimum
1. `factor` is `ResearchMenu_CalculateFactor` (`researchmenu.cpp:258-306`) = `base_attr ×
research_level / 10` (0 without research). `Increase`/`Decrease` (`upgradecontrol.cpp:134-168`)
move gold accordingly (Turns is the inverse direction, but again not exercised here).
`UpdateControlState` (`:170-210`) enables the Increase arrow only when `cost < 800` and
`cost ≤ gold` (and, for Hits/Speed, `actual < UINT16_MAX`), and the Decrease arrow only when
`actual > control_base` (`:201-205`).

---

## 6. Keys and commit

`ProcessKey` (`abstractupgrademenu.cpp:529-679`): `1015..1024` → `Increase` + redraw;
`1025..1034` → `Decrease` + redraw; `1002`/`Esc` → cancel; `1000`/`Enter` → `CommitUpgradeChanges`;
`1003..1012` → toggle the five filters and repopulate the list; `1013/1014` → toggle the
description and redraw the portrait; everything else goes to `type_selector->ProcessKeys`.
`Run` (`:771-788`) draws and loops until `event_click_done`, returning
`event_click_cancel == false`.

`CommitUpgradeChanges` (`abstractupgrademenu.cpp:512-527`) iterates all types and, for each where
`unitvalues_actual[i] != unitvalues_base[i]`, calls `UpdateVersion()` (bumps the **Mk**), 
`MarkAsNotInUse()` (obsoletes existing units of that type), `SetCurrentUnitValues(i, ...)`, and
sends packet **10**; finally `stats_gold_spent_on_upgrades += start_gold − team_gold`. The
`UpgradeMenu` override (`upgrademenu.cpp:94-102`) additionally `SetGold(team_gold)` and sends
packet **09**. The Mk bump is what turns "Scout" into "Mk II Scout" for newly produced units; the
"not in use" mark is what lets the repair shop upgrade an existing unit to the new Mk.

---

## 7. Port status (`upgrademenu.rs` + `upgrademenu/draw.rs`)

The **model** is ported faithfully:

- Constants/rects match the oracle (`upgrademenu.rs:82-115`).
- `UpgradeMenu::new` captures `current_values` as `base`/`actual`, gold as `start_gold`/`gold`
  (`:191-213`); `rebuild_list` mirrors `PopulateTeamUnitsList` + `IsBetterUnit` (`:217-243`,
  `:664-703`); `is_unit_filtered` mirrors `IsUnitFiltered` (`:250-279`); `rebuild_controls`
  reproduces `AddUpgradeMilitary/AdjustRow*/Generic/Mobile` with the exact 19 px uly arithmetic
  (`:318-397`).
- **Cost is correct and bit-for-bit verified** — `UpgradeQuote`/`upgrade_control_cost`/
  `upgrade_cost_step_with`/`upgrade_amount`/`research_factor` (`max_core/src/research.rs:43-254`,
  `:501-585`) reproduce `upgradecontrol.cpp` with integer `pow(x, 7.5)`; the vectors are pinned
  against `std::pow` in `max_core/tests/research.rs::cost_vectors_match_cpp_bit_for_bit`. `quote()`
  (`upgrademenu.rs:400-428`) wires `team_base` (base value), `control_base` (current value),
  `research_factor` (base × level / 10) exactly as `AddUpgrade` + `ResearchMenu_CalculateFactor`.
- `commit()` (`:632-648`) reproduces `UpdateVersion`/`MarkAsNotInUse`/packet-10 payloads;
  `commit_upgrade_menu` (`menus_upgrade.rs:52-110`) queues `Command::UpgradeUnitType` +
  `Command::TeamState` (packet 09) instead of writing the simulation directly (read-only screen).

The **render** (`upgrademenu/draw.rs`) is a "text reconstruction" with three broken areas:

### 7.1 Layout — the statistics table is wrong

`draw.rs:95-123` draws a **flat text table** of all 13 attributes (`Attack`, `Rounds`, `Range`,
`Ammo`, `Armor`, `Hits`, `Speed`, `Scan`, `Turns`, `Storage`, `Fuel`, `Blast`, `Agent`) with hard-
coded English labels, one number per row (the editable `actual`), at `STATS.uly + 16 + row × 12`
(12 px rows). Against `UnitStats_DrawStats` (`unitstats.cpp:98-458`) this breaks:

1. **Wrong row set** — the oracle draws only the rows the unit has (military/cargo/usage/common/
   speed/cost); the port always shows all 13, including zeros (e.g. `Blast`/`Agent` on a scout).
2. **Wrong row height and offset** — 12 px vs the oracle's 19 px rows, so the text table does not
   line up with the 19 px upgrade-arrow rows.
3. **No pips / no base-vs-current** — the oracle renders full `I_*` pips (base) + a red separator +
   empty pips (the upgrade delta); the port shows a single integer and loses the base reference and
   the `I_*` icons entirely.
4. **Wrong labels** — the port hard-codes English labels instead of the localized `_(...)` strings
   (the port's own comment at `upgrademenu.rs:25-27` acknowledges this is deliberate, "the golden
   frame records our version").

The shared renderer already exists for the *other* window: `UnitStatsMenu` (the right-click status
screen) draws the real pip rows through `mobilize::stats_rows_for` + `mobilize::draw_stats`
(`unitstats.rs:160-166`, `:274-277`). `UpgradeMenu` does not reuse it.

### 7.2 Buttons — three defects

1. **Description toggle is a no-op.** `click()` toggles `self.description` (`upgrademenu.rs:541-544`)
   and the button is blitted (`draw.rs:231-240`), but no description text is ever drawn over the
   portrait — `GetDescription()`/`Text_TextBox(..., 16, 17, 280, 230, ...)` (`abstractupgrademenu.cpp:363-367`)
   is unported (acknowledged at `upgrademenu.rs:28-29`).
2. **Scroll arrows never show the disabled state.** `draw.rs:270-289` always blits the enabled
   frames; the oracle disables `BLDUP__`/`BLDDWN` at the page bounds
   (`unittypeselector.cpp:295-305`) and copies the disabled frame (`BLDUP__X`/`BLDDWN_X`,
   `abstractupgrademenu.cpp:112-113`).
3. **Cost column adds a `max` label.** `draw.rs:170-172` prints `max` when `cost ≥ 800`; the oracle
   prints nothing and simply disables the Increase arrow (`UpdateControlState`,
   `upgradecontrol.cpp:188-199`).

The list rows are also a reconstruction: `draw.rs:194-204` draws plain text (green when selected)
instead of `ReportStats_DrawListItem` (unit icon + singular name) and the
`GameManager_DrawUnitSelector` frame (`unittypeselector.cpp:278-293`, `reportstats.cpp:323-328`).

### 7.3 Cost — value correct, display differs

The cost **value** is not broken (see §7). The display diverges from `abstractupgrademenu.cpp:457-473`:

1. **Number/icon positions** — the port draws the `I_GOLD` icon at `COST.ulx + 2` and the number
   right-aligned at `COST.ulx + COST.width − width − 2` (`draw.rs:155-168`); the oracle right-
   aligns the number to a fixed column offset and draws the icon just right of it (`buffer_text`/
   `buffer_icon`, `:457-458`).
2. **`max` string** — see §7.2(3).
3. The gold bar is a flat yellow `fill_rect` (`draw.rs:300-313`) instead of the `VERTGOLD` vertical
   bar graphic (`LoadVerticalBar`, `abstractupgrademenu.cpp:492`); the numeric gold is drawn in the
   palette's `YELLOW.0` rather than `COLOR_CHROME_YELLOW` (`:506`).

The portrait is also a deliberate substitution: a 2× `SpriteRenderer` draw + turret frame
(`draw.rs:45-83`) instead of `WindowManager_LoadBigImage(GetPortrait())` with the FLIC fallback
(`abstractupgrademenu.cpp:356-361`) — the FLIC path is unported.

---

## 8. What to port

1. **Reuse the existing pip renderer for the statistics table.** Replace the text table
   (`upgrademenu/draw.rs:95-123`) with `mobilize::stats_rows_for` + `mobilize::draw_stats`
   (already used by `unitstats.rs:160-166`), wired with the *editable* `actual` side and the team
   base side exactly as `UnitStats_DrawStats` does (`unitstats.cpp:98-123`). This restores the
   correct row set, the 19 px rows, the full/empty pips, the red separators and the localized
   labels, and makes the stats rows align with the upgrade arrows. Verify the icon ids
   (`I_HRDATK`…`I_SPEED`, `I_RAW`/`I_FUEL`/`I_GOLD`, `I_POWER`/`I_LIFE`) pass through unchanged.
2. **Fix the price column** to match `abstractupgrademenu.cpp:457-473`: the number right-aligned to
   the oracle's column offset + the `I_GOLD` icon, only when `0 < cost < 800`, and drop the `max`
   label.
3. **Restore the gold bar** as `VERTGOLD` (`LoadVerticalBar`) and the gold number in
   `COLOR_CHROME_YELLOW` (`abstractupgrademenu.cpp:476-507`).
4. **Buttons:** draw the disabled scroll frames (`BLDUP__X`/`BLDDWN_X`) at the page bounds
   (`unittypeselector.cpp:295-305`); implement the description toggle by rendering
   `GetDescription()` over the portrait when `self.description` is on
   (`abstractupgrademenu.cpp:363-367`).
5. **List rows:** use the unit icon + singular name (`ReportStats_DrawListItem`,
   `reportstats.cpp:323-328`) and the selection frame (`GameManager_DrawUnitSelector`) instead of
   plain text.
6. **Portrait (optional/visual):** if the `P_*` big images are available in `MAX.RES`, prefer
   `WindowManager_LoadBigImage`-equivalent over the 2× sprite; keep the FLIC fallback unported or
   escalate for a decision.

No changes are needed to the cost math, the list model, the filters or the commit path — those are
already oracle-accurate; only the render diverges.
