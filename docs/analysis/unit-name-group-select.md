# Unit names and group selection — original mechanics

Version 0.1 (Analyst) · 2026-11-28. Sources: Klei (file:line), Interplay (anchor strings in the binary).

## 1. The ordinal number of a unit instance ("Scout 1", "Mk II Scout 7")

### Two independent components

| What | Where it comes from | Example |
|---|---|---|
| "Scout 7" — the instance number | a production counter per team and type (`unit_counters`) | the production order |
| "Mk II" — the mark level of the upgrade | `UnitValues::version` (in Roman numerals) | grows with upgrades |

The full name: **"Mk II Scout 7"** (an original frame: "Mk I Engineer 1").

### Storage (Klei)
- `UnitInfo::name` — the user name (Option), `unitinfo.hpp:86`.
- `UnitInfo::unit_id: u8` — the type number within the team, `unitinfo.hpp:414`.
- `UnitInfo::id: u32` — the global hash id (NOT the number in the name), `unitinfo.hpp:475`.
- `CTInfo::unit_counters[UNIT_END]` — a per-team counter, starts at 1, wraps at 256 (`ctinfo.hpp:103,49-51`; V70 — a u8 array, `saveload.cpp:839,852-856`).

### Formation
- Issued: `unit->unit_id = unit_counters[type]; ++unit_counters[type]` (`units_manager.cpp:2377-2379`).
- `GetName`: `name` or `"%s %i"` (type + number), `unitinfo.cpp:757-779`.
- `GetDisplayName`: `"Mk %s %s"` = Roman version + name, `unitinfo.cpp:781-803, 805-826, 915-925`.
- The default version is 1 → "Mk I".

### Where it is shown
the corner portrait panel, the description bar (hover), the `UnitStats` title, the unit list, the name overlay, build messages ("Scout 7 will be available in N turns" — the counter BEFORE the increment, `buildmenu.cpp:944-946`).

### Renaming
A click on the name in the corner window → `TextEdit` (the field after the "Mk I " prefix) → Enter → `SetName` → network packet 43. The counter is untouched.

### What to port
the data (unit_id/name/unit_counters, persistence), the formatting (GetName/GetDisplayName + Roman numerals), the UI (5 places), production messages, the rename network packet.

## 2. Drag-box group selection + group movement

### The box
- The anchor on press, the **16 px** threshold (`game_manager.cpp:4280-4288`), the yellow box (`RenderMultiSelectIndicator`, `:997-1035`), release → `Access_MultiSelect` (`:6513-6525`).
- Cells: `(ulx+16)/64 … (lrx-16)/64` (`access.cpp:2183-2186`).

### Multi-select rules (`Access_MultiSelect`, access.cpp:2177-2253)
- The anchor = the selection: own, mobile, `EXECUTING_ORDER`, inside the box, not disabled.
- Members: own mobile `EXECUTING`/`READY`, not disabled; pulled out of old groups.
- **The limit is 10** (box and Shift+click); only the unit itself → no group is created.
- `Access_UpdateMultiSelection`: members get `ORDER_AWAIT`, `move_to = attack_site = own cell` (a formation snapshot).

### The group order (the formation is preserved)
- The order goes to the leader only (`game_manager.cpp:4152-4194`) → `Access_GroupAttackOrder` (`access.cpp:1218-1289`).
- `group_speed = min(speed)+1` (`:1195-1216`) — the shared turn budget.
- The member's target = `attack_site − leader.attack_site + leader.move_to` (`:1252-1253`), clamped to the map.
- All start after all routes are ready (`Access_ProcessNewGroupOrder`, `:2321-2368`); if the leader's route fails → the group is disbanded.
- `ORDER_MOVE_TO_UNIT` (loading into a transport) → the group is disbanded.

### Display
yellow corner marks on members (`drawmap.cpp:674-690`), the full selector on the leader (`:813-833`), the leader = the head of `unit_list`.

## Open questions for the owner
1. DSL names: `unit_counters → team_unit_counters`; a group → `UnitGroup`; `group_speed → the group's turn budget` (to be agreed before editing domain-map).
2. **"Scout Mk2"**: in the original "Mk" is the upgrade version, the instance number is an Arabic digit ("Scout 7"). If "Mk" is needed as the instance number — that is a deviation from the original, to be decided.
3. The exact function addresses in the original are the Reverse Engineer's job by the anchor strings (0x00171ED1 "%s %i" etc.).
