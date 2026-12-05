# Plan for bringing the Rust client's visuals to the original (updated 2026-11-20)

> **The detailed visual plan.** The big picture and the backlog are in
> [`../PLAN.md`](../PLAN.md) (agent "Developer" → "Visuals — remainder").

Summary: what is already 1:1, what remains and in what order to do it. The
source of truth for the details is [visual-1to1-status.md](visual-1to1-status.md)
(sections §1–§30) and the Test-Suite `max-brh-qa/suite/`.

## 0. Already done 1:1 (for context)

Menus (main, Multiplayer, Hot Seat), setup screens (Options/Planet/Players/
Clans), CargoMenu (icons, portrait, descriptions, pips, upgrade), the landing
phases (tile map, point selection, build site), the FRAMEPIC game window, the
panels (per-class unit stats, timers, portrait, the toggle grid, zoom, the
bottom bar), the map (WRL tiles, sprites of 93 types, towers, connectors, FOV,
the 2x/TNT/frame minimap), cursors (30, contexts), GNW fonts (FONT1/2/5), the
WRL palette cycles (beacons at 6 fps), animations (RADAR 16 frames, the
constructor's work cycle, the engineer's pose, smoke/POWGEN pipes via
connectors), window scaling, the golden gate.

## A. Direct divergences noticed by the user (top priority) — **A1–A3 done (2026-11-20)**

| # | What | Expectation (original) | Status |
|---|---|---|---|
| A1 | The builder leaving the site after construction is complete | The building does not appear until **the player himself** moves the builder away; the ribbon/cones are removed after it leaves, the slab stays | **done**: no auto-leave; a player click → `ORDER_ACTIVATE`/`IN_TRANSITION` (`game_manager.cpp:6879`), for the AI — `TaskActivate`; the `BLDMRK1..5` markers around the site; QA `production.qa`, golden re-shot (§31) |
| A2 | The turn-time counter position | exactly per `windows[]`/`GameManager_DrawTurnTimer` | **done**: window (534,2) 61×21, `FONT5`, `"%2.2i:%2.2i"`, centered on both axes, `COLOR_RED` at `<= 20`; the value is the live turn timer (`00:00` in red when off); the "01:41" geometry = x 551…575, y 9…15 as in the DOS frame (§31) |
| A3 | The End Turn button | pressed look until the opponents' turns end; text in the active team's color | **done**: AI turn → `R_ENDT_D/G/B/W_ENDT_D` + caption `FontColor(team+1, team+1, 0x3F)`; human/hot-seat turn → `ENDTRN_U` + `FontColor(0xA0,0xA2,0xE6)`; QA `ai-turn.qa`, golden `golden/ai-turn` (§31) |

The previous attempt (branch `wip/build-lifecycle`) was judged by the user not
to match the original and removed. The listed items were redone strictly per
the C++ oracle; details and line references are in §31 of
[visual-1to1-status.md](visual-1to1-status.md).

## B. Under-ported interface elements

| # | What | Status |
|---|---|---|
| B1 | Unit menu items: `attack` (targeting), `load` (Land), `activate`, factory `start`/`stop`, building `remove`, bulldozer, `Upg. All`, master, `disable`/`steal` | **done (2026-11-20)** except `activate` (`RepairShopMenu`) and master — see §33 |
| B2 | Help mode | **done**: the `HelpMenu_Menu` mode + the entry under the cursor (`Help::GetEntry`), scroll and `Keys` — §33 |
| B3 | The engineer's site cursor (`GetBuilderUnitCursor` for ENGINEER) | **done**: the `Path` button (`BLDPTH_U`), a 1×1 ribbon, row/column — §33 |
| B4 | Preferences that only get saved: `click_scroll`, `quick_scroll`, `fast_movement`, `follow_unit`, `auto_select`, `enemy_halt`, `disable_music/voice/movie`, `enhanced_graphics`, `host/port`, `Turn Time`/`End Turn Time`, `Player Name` | **done (2026-11-20)**: camera/scroll, sprite speed, follow, auto-select, `enemy_halt` in the simulation, the turn timers and the player name — §34. Only `disable_music/voice/movie`, `enhanced_graphics`, `host_address`/`host_port` remain (there is no music/video layer, networking is CLI) |
| B5 | Camera/selection control from Preferences (scroll, speed) | **done** as part of B4: edge scroll (`click_scroll`), `quick_scroll`, `follow_unit`, `auto_select` — §34 |
| B6 | The debug Preferences section (`invalid`) | **implemented (2026-11-24)**, QA/owner acceptance — §43 of `visual-1to1-status.md` |

## C. Animations

| # | What | Status |
|---|---|---|
| C1 | The mine's drill frames during active mining (`MINING_DRILL_FRAMES_ENABLED = false`) | **closed per the oracle (2026-11-24)**: there are no drill frames — the 16 body frames of `MININGST` are 8 clan pairs `off/on` (identical alpha, 8 emblems; `unitinfo.cpp:281-283`), frames 16–23 are connectors; enabling it would recolor the mine into another clan. Activity only gives the palette cycle of the indicator (21–24, 6 fps). Test lock `building_frames::mining_station_body_frames_are_eight_clan_pairs_not_a_drill_cycle`; details — §44 of `visual-1to1-status.md` |
| C2 | The "working" factory frame cycle | **closed per the oracle (2026-11-24)**: there is no frame cycle — `UnitInfo::StartBuilding` holds `image_base + 1`, `SpawnNewUnit`/`CancelBuilding` — `image_base`; the blinking comes from palette cycles (9–30). The interim 1/30 s formula was removed, the body is static; tests `building_animation`/`building_frames` (§44) |
| C3 | The MVE intro: sound and subtitles (`INTROSUB`) | **done (2026-11-24)**: the audio track (`ALLOC_AUDIO_BUFFERS` 0x03 / `AUDIO_FRAME` 0x08 / `SILENCE_FRAME` 0x09, port `sndDecompM16/S16`, track selection by mask) and the `INTROSUB` subtitles (JSON next to `MAX.RES`, `moviesubtitle.cpp`: font 5, 90 % height, outline); without data — a stub and visible diagnostics — §45 of `visual-1to1-status.md` |
| C4 | MVE formats `0x06/0x10` | **done (2026-11-24)**: 0x06 (`nfDecomp` — raw 8×8 blocks), 0x10 (`nfDecompChg` — a 0x0E change map + a 0x0F code map); 0x11 stays bit-for-bit; 0x06/0x10 do not occur in M.A.X. data — the contract is locked by synthetic tests — §45 |

## D. Sound

| # | What | Status |
|---|---|---|
| D1 | Menu/popup sounds (`V_M093`, `NDONE0`, `KCARG0`, build/transport sounds) | **done**: `sfx.rs` + `AudioPlayer`, C++ codes and voices — §33 |
| D2 | Music | **done (2026-11-24)**: `max_app::music::MusicDirector` — menu `MAIN_MSC`, the planet track + shuffle in a match, `WINR/LOSE`; via `GameEvent`/`EventStream` (not GameState), `disable_music`/`music_level` work, `*.MSC` — PCM16 WAV; no files — silence and a visible log — §45 |
| D3 | `Alt-P` (pause/settings in game) | **done**: `PauseMenu_Menu` → the "Game Paused" `DialogMenu`, `Alt+P` — §33 |

## E. Other / low priority

| # | What | Status |
|---|---|---|
| E1 | The simulation update of complex connectors (`UnitsManager_UpdateConnectors`) | **done (2026-11-21)**: §40 — `max_core::complex` (UpdateConnectors/AttachComplex/DetachComplex/RemoveConnections), the complex's shared stock for the factory and x-fer |
| E2 | The `find_build_site` fallback | kept for the AI/tests |
| E3 | Packet 09 (team gold/distribution) for Upgrade/ResearchMenu | **done (2026-11-24)**: `Command::TeamState` — a bit-for-byte broadcast per `remote.cpp:2067/2088`; the `channel_equivalence.rs` gate |

## Work order

1. ~~**A1–A3** — three direct complaints~~ — **done (2026-11-20)**: §31, tests,
   QA (`production.qa`, `ai-turn.qa`), the golden set re-shot.
2. ~~**B1** — the remaining unit menu items~~ — **done (2026-11-20)**: §33,
   except `activate`/master (the reasons are there).
3. ~~**C1/C2** — shooting DOS active mining, clarifying the cycles~~ — **closed
   per the oracle (2026-11-24)**: there are no drill frames and no factory
   frame cycle; details — §44 of `visual-1to1-status.md`.
4. ~~**B2/B3** — Help paging and the engineer cursor~~ — **done**: §33.
5. ~~**D1/D3** — menu/popup sounds and Alt-P~~ — **done**: §33.
6. ~~**B4/B5/B6** — bring Preferences to full effect.~~ **B4/B5
   done (2026-11-20)**: §34 (camera/scroll, `fast_movement`, `follow_unit`,
   `auto_select`, `enemy_halt`, timers, `Player Name`). B6 (the debug section)
   and the settings without a layer in the client (`disable_music/voice/movie`,
   `enhanced_graphics`, `host/port`) remain.
7. ~~**C3/C4/D2** — MVE audio/subtitles, formats 0x06/0x10, music.~~ **done
   (2026-11-24)**: §45 of `visual-1to1-status.md`; the layers are independent,
   each with a fallback and no effect on `snapshot_bytes`/CRC.
8. ~~**E1** — the connector simulation.~~ **done (2026-11-21)**: §40.

## The "1:1 visuals" criterion

- All elements of the original UI/map are available and behave as in the C++ port.
- The golden set covers every screen; drift = 0 (threshold 1 %).
- A live windowed run (mouse) confirms the key scenarios: landing, construction
  (ghost → site → builder → player-driven completion), the unit menu, End Turn,
  Preferences, x-fer, allocate, research.
