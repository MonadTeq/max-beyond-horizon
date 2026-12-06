# QA save fixtures — facts for discussion

Version 0.1 (Analyst) · 2026-12-07.

Scope: what the oracle save files are, what the port already reads/writes, how a QA
fixture with a specific state can be produced, and what infrastructure is still missing.
Source-of-truth references are `file:line`.

## 1. Oracle save types

The original stores saves as **one file per slot**, `save<slot>.<ext>` (lowercase); the
shipped DOS data uses the uppercase form `SAVE<slot>.<ext>`. The extension depends only on
the **mission category**, not on the content (`SaveLoad_GetSaveFileName`,
`saveload.cpp:1695-1739`).

| Category | Ext | Slots shipped in the original (`origins/max-original/`) | Notes |
|---|---|---|---|
| Custom | `.dta` | — | written at runtime |
| Training | `.tra` | `SAVE1.TRA` … `SAVE15.TRA` | |
| Campaign | `.cam` | `SAVE1.CAM` … `SAVE9.CAM` | also `DESCR*.CAM`/`WIN9.CAM`/`INTRO1.CAM` (cutscene data, not saves) |
| HotSeat | `.hot` | — | written at runtime |
| Multiplayer | `.mlt` | — | written at runtime |
| Demo | `.dmo` | `SAVE1.DMO` | |
| Scenario | `.sce` | `SAVE1.SCE` … `SAVE24.SCE` | also `DESCR*.SCE` |
| Multi-player scenario | `.mps` | `SAVE1.MPS` … `SAVE12.MPS` | also `DESCR*.MPS` |

**Slots:** 1–10. Slot **10 is the autosave** (`GameManager_UpdateGui` →
`SaveLoadMenu_Save` with `backup=true`, `game_manager.cpp:2507`; `save-load.md:24`). The
quick save/load default slot is also 10 (`SaveLoadMenu_SaveSlot`, `game_manager.cpp:3053`).

**How the categories are distinguished:**

* Directory — `SaveLoad_GetFilePath` (`saveload.cpp:69-92`): `Custom`/`HotSeat`/`Multi` →
  `ResourceManager_FilePathGamePref`; all mission categories (campaign/training/demo/
  scenario/multi-scenario) → `ResourceManager_FilePathGameData`
  (`resource_manager.cpp:160/162`). Lowercase name first, uppercase fallback
  (`saveload.cpp:86-89`).
* Slot bank in the Save/Load window — `SaveLoad_GetSaveFileCategory` (`saveload.cpp:1741-1793`)
  maps a category to the "save type" group shown: `Custom`/`Training`/`Campaign`/`Demo`/
  `Scenario` → Custom; `HotSeat` → HotSeat; `Multi` → Multi; `MultiPlayerScenario` → Multi
  (network) / HotSeat (hot-seat) / Custom (otherwise).
* Per-class serialization — `FileSave`/`FileLoad` on each object
  (`UnitInfo::FileSave`/`FileLoad` `unitinfo.cpp:2461/2489`, `TeamUnits::FileSave`,
  `UnitValues::FileSave`, `HeatMap::LoadV70` `heatmap.cpp:212`, `AiPlayer::FileSave`/
  `FileLoad` `aiplayer.cpp`). Top level: `SaveLoad_Save` (`saveload.cpp:371`) writes,
  `SaveLoad_LoadFormatV70` (`saveload.cpp:748/756`) reads.

**Autolog:** there is **no** separate "autolog"/replay file in either oracle or the shipped
data (no `.LOG`/`AUTOLOG` string; only the slot-10 autosave). Confirm with a disasm pass if a
replay feature is required.

The header carries the type as `save_game_type` (`FileType`, `teams.rs:122-136`): Custom=0,
Tutorial=1, Campaign=2, HotSeat=3, Multiplayer=4, Demo=5, Debug=6, Text=7, Scenario=8,
MultiScenario=9.

## 2. What the port implements

Format: **V70 only** (`SAVE_VERSION_V70 = 70`, `save.rs:72`). The header
(`SaveFormatHeader`, `save.rs:264-291`) is version(u16), `save_game_type`(FileType),
`save_name[30]`, `world`(Planet), `mission_index`(u16), `team_names[4][30]`,
`team_type[TeamKind;5]`, `team_clan[TeamClan;5]`, `rng_seed`(u32), `opponent`,
`turn_timer_time`(u16), `endturn_time`(u16), `play_mode`.

**No embedded CRC/checksum.** The file integrity check is "parse the whole buffer + a
consistent object table + no trailing bytes" (`SaveFile::parse`, `save.rs:629-634`); a wrong
version fails with `SaveError::UnknownVersion` (`save.rs:157`). The project's "CRC" is the
in-memory canonical digest `GameState::snapshot_bytes()` (`state-model.md` §3.12), used for
golden drift checks — it is **not** stored in the file.

| Aspect | Where | What |
|---|---|---|
| Full read | `save.rs:590-626` | header, `IniOptions` (12×i32), `IniPreferences` (7×i32), `SurfaceMap`/`ResourceMap`, `TeamInfo`×4 + UI, `GameManagerState`, `TeamUnits`×4 (93 base + 93 current `UnitValues` + complexes), 5 `UnitInfo` lists, `UnitHash`, `MapHash`, heat maps×4, message logs×4, `AiPlayer`×4 |
| Full write | `save_write.rs:76-83` | `GameState::to_save()` → `build_save_file` → `to_bytes`; byte-exact round-trip (`save1_load_to_save_is_byte_identical`) |
| Modes | `victory.rs:45/51`, `saveload.rs:270-282` | header `FileType` → `MissionCategory` → extension (`dta/tra/cam/hot/mlt/dmo/sce/mps`) + dir (`uses_pref_dir`) |
| Load into a game | `construct.rs:118/156`, `local.rs:325` | `GameState::from_save` + `load_state` (C++ normalizations), `App::start_local_game_from_save` |
| CLI | `cli.rs:176-178`, `cli.rs:494-497` | headless start from a save is `--demo <save>` (not `--load`); `--data-dir` picks MAX.RES/COLOR.PAL/.WRL |

**Already written/read:** everything above. **Honest defaults on write** (not recoverable
from runtime state, `save_write.rs:26-44`): `TeamInfo` UI fields (markers/camera/selected/
zoom/display_*), `AiPlayer::unused_v70`/`target_team_v70`, raw `stats_gold_spent_on_upgrades`,
message logs, `movement_wait_count`/`experience`/`transfer_cargo`/`stealth_dice_roll`. The V70
**parser** deliberately preserves these values losslessly; the normalizations live in
`GameState::load_state` (`save.rs:34-41`, `construct.rs:123-155`), so "load → tick" is
deterministic while "parse → write" stays byte-exact.

## 3. How to model a save with a given state

| Route | What exists | What is missing |
|---|---|---|
| **(a) QA-runner drives to a state and saves** | `qa_run` (`max_app/examples/qa_run.rs`), `.qa` commands `save_v70 FILE` / `load FILE` / `save FILE` (`commands.rs:258-264`, `parse.rs:109-111`). Save point: `qa/runner/model.rs:533` (`save_v70` → `App::save_v70_to`), `:518` (`save` → MXLS), `:560` (`load` → `start_local_game_from_save`). Deterministic: frame budget, no wall-clock (HR-3.4). All saves go to the QA out dir (`model.rs:17-21`) | A slot-addressed form (`save <slot>` with category → `save<slot>.<ext>`); a `qa/saves/` target + a manifest; a reproducible "reach state X" recipe per fixture |
| **(b) State constructor in a test** | `GameState::with_setup(map, team_kinds)` (`construct.rs`), `GameUniverse::with_setup`/`with_setup_and_dispatcher` (`universe_lifecycle.rs:30`), `GameState::from_save` (`construct.rs:118`), `GameState::to_save_bytes` (`save_write.rs:81`). `GameUniverse::new(state, dispatcher)` is `pub(crate)` | No public "builder" DSL: a mid-game state must be assembled through the command channel (`GameUniverse::submit` + `tick`) — i.e. (b) is (a) at the core level without the App/UI. A shared fixture builder in `tests/` that emits committed bytes would be new |
| **(c) Manual byte edits** | `SaveFile::parse` → mutate → `to_bytes` is the only safe path | Not recommended: no CRC, but the object table (`u16` indices in first-appearance order, `save.rs:14-24`) and fixed offsets mean a shifted byte corrupts the whole graph |

**Recommendation:** (a) for end-to-end/UI fixtures (it already exists), (b) for
unit/`max_core` fixtures and for cheap regeneration. (c) only as a last-resort inspection
tool, never as a source of committed fixtures.

## 4. What the infrastructure still needs

* **Commands.** `save_v70`/`load` already exist and are file-name based; `save <slot>` /
  `load <slot>` (category + slot → `save<slot>.<ext>`) is **not** implemented. Decide
  file-based vs slot-based addressing.
* **Directory.** No `qa/saves/` yet. Saves currently land in `qa/out/` (gitignored,
  `.gitignore:111`). Real-data fixtures (`save1_v70.cam`/`save2_v70.cam`) are **gitignored**
  (`.gitignore:179-183`) and copied from the licensed oracle at build time (`build.rs`).
* **Manifest.** None. `qa/suite/07-save-load.md` lists test cases but not a per-fixture map
  (save → test → preconditions). A `qa/saves/` manifest (JSON or MD) is new.
* **Git storage.** A V70 save is ~183 KB (`SAVE1.CAM`) / ~216 KB (`SAVE2.CAM`) — small enough
  to commit. The blocker is licensing: `origins/max-original/*` is never committed, and
  port-generated saves embed the licensed map/sprite bytes.
* **Versioning.** The format is V70 with no embedded CRC; a format bump (`UnknownVersion`) or
  a field-layout change breaks every fixture. Mitigation: record the producing commit/tool in
  the manifest, store the `snapshot_bytes()` digest as the golden (the file has none), and
  regenerate fixtures from the (a)/(b) recipe — the byte-exact round-trip tests are the canary.

## Questions for the owner

1. **Licensing/git:** may port-generated V70 saves (which contain the licensed map/surface/
   resource bytes) be committed, or do fixtures stay local + regenerated like the current
   `.cam` fixtures?
2. **Addressing:** `qa_run save <slot>`/`load <slot>` (category + slot, 1:1 with the game) or
   keep the current file-based `save_v70 <name>`?
3. **Manifest format & location:** `qa/saves/manifest.json` (machine-readable, per-fixture:
   producer commit, category/slot, preconditions, expected `snapshot_bytes` digest) vs a
   Markdown table in `qa/suite/07-save-load.md`?
4. **Autolog:** confirm there is no replay/autolog to port (only the slot-10 autosave), or
   schedule a disasm pass to close it.
5. **Versioning policy:** pin fixtures to V70 forever, or own a regeneration script
   (`save_v70` recipe) that re-emits fixtures after any format change? Who owns it — QA or
   Developer?
