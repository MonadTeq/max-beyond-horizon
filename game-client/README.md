# game-client — the M.A.X. client in Rust for Horizon

The client of the original M.A.X., rewritten from scratch in Rust. **Not a 1:1 port**: the
architecture is designed around client-server, where the game authority is a headless C++
server under Horizon.

## Architecture principles

1. **Clean module boundaries.** `max_core` knows nothing about the network and rendering; `max_net` knows
   nothing about rendering; the UI is a thin layer over events.
2. **The server is the only authority.** The client sends *input* (orders, landing-point
   selection, end of turn, chat), receives *authoritative state* (settings, snapshots,
   deltas) and renders it with interpolation. Local prediction exists only for responsiveness,
   the truth is always server-side (see PLAN.md v2, section 4).
3. **Two transport channels:**
   - WS to Horizon (`max_lobby:list_games/create_game/join_game`, `max_admin:*`) — JSON events,
     session tickets;
   - UDP to the session's headless server — a handshake (version + ticket + data-hash), orders up,
     state down.
4. **Determinism is not required of the client.** The client does not have to reproduce the
   simulation perfectly: a divergence is fixed by a server snapshot. The game logic in `max_core` is needed for
   display, interpolation and order preview, not as a second arbiter.

## Crates

| Crate        | Purpose                                                        |
|--------------|-------------------------------------------------------------------|
| `max_core`   | The pure game model: map, units, teams, orders, rules. No I/O. |
| `max_net`    | The wire protocol: WS Horizon events + UDP session packets (join/state/orders), tickets. |
| `max_assets` | Reading the original game's resources: RES/PATCHES, maps (WRL/SCE/MPS), sprites (RES tags), sounds (`*.SPW`, RIFF/WAVE PCM16), FLC/FON — planned. |
| `max_render` | The window and drawing (SDL3), the UI layer over core events.              |
| `max_app`    | The client library + the `game-client` binary: initialization, net+render startup, the game loop. |

## Status

- **Version 0.1.28a** (pre-alpha, 2026-11-28): the client is in development —
  three modes (single-player, hot-seat, Horizon network), production/construction,
  research (`R` — `ResearchMenu`, `O` — center power) and purchasable
  upgrades (`U`), V70 saves with autosave, 1:1 visuals (including the `HELPFRAM`
  Help screens: `OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP`/`CARGO_SETUP`),
  the QA factory (210 TC, golden, soak) and a green `ci.sh`.
- **The unit command menu** (C++ `GameManager_PopupButtons`) — a second click on
  a selected own unit: a vertical list `UNTBTN_U/D` with per-type entries
  (`Build`, `sentry`, `stop`, `enter`, `repair`, `reload`, power, `buy upg`,
  `resrch`, `x-fer`, mines, `Done`…). The entries whose mechanics are not ported
  (`attack`, `load`, `activate`, …) are visible but disabled —
  see `../docs/analysis/visual-1to1-status.md` §18.
- **GUI is the default mode**: `default = ["sdl-from-source", "sound"]` in
  `max_app` — `cargo run -p max_app` opens the game (SDL 3.5.0 is built from
  the vendored `vendor/SDL` through CMake, sound is enabled), no flags needed;
  headless builds use `--no-default-features`.
- The release checklist (gates, 2×10 live-smoke, the M4 human scenario,
  Linux/Windows builds, the tag) — `../docs/development/release-checklist.md`; the history —
  `../CHANGELOG.md`.
- The full detailed plan: `../PLAN.md` (v4.0, phases R2–R4 and milestones M3–M6).

## Sound (M6.2)

The `*.SPW` files in the game directory are ordinary WAVs (PCM, 22050 Hz, mono, 16 bit), and the
`MAX.RES` tags (`TANK1`, `KBUY0`, …) are ASCIIZ references to files next to `MAX.RES`.
The decoder always works and pulls in no external dependencies:

```rust
use max_assets::wav::WavClip;

let clip = WavClip::open("origins/max-original/KBUY0.SPW")?; // samples: Vec<i16>
println!("{} Hz, {} channels, {} frames", clip.sample_rate, clip.channels, clip.frames());
```

Playback — `max_app::audio::AudioPlayer` behind the **`sound`** feature
(rodio/cpal); without the feature a silent `NoopBackend` is used. `sound` is part of the
default GUI build: menu clicks and unit effects are part of the original
presentation. Headless builds, tests and Docker run without ALSA/CPAL:

```sh
# GUI — default: SDL 3.5.0 is built from source through CMake, sound is enabled
# (Linux: apt install pkg-config libasound2-dev)
cargo run -p max_app

# GUI without sound: the same SDL3 build, but without rodio/cpal
cargo run -p max_app --no-default-features --features sdl-from-source

# headless: SDL is not pulled in at all
cargo run -p max_app --no-default-features -- --demo ../origins/max-original/SAVE1.CAM --turns 5
```

`AudioPlayer::play_once("KBUY0")`/`play_loop("TANK1")` accepts a tag or a file
name; the lookup is case-insensitive, clips are cached, the output is non-blocking.
Menu clicks (`ui.rs`) are voiced; unit/shot sounds are still only decoded.

## CI and deployment

- Local CI (M6.3): `bash cicd/ci.sh` from the repository root — `cargo check` +
  `cargo test` of the whole `game-client` (default = GUI + sound: SDL3 from source through CMake;
  installs X11/Wayland/ALSA/GL dev headers, `cargo test` — with
  `LD_LIBRARY_PATH=target/debug`), `--features sound`, `--no-default-features`
  (headless) and `cargo test --workspace` of Horizon in `rust:1.94.0-bookworm`;
  `bash cicd/ci.sh --smoke` adds the live `cicd/scripts/live-smoke.sh`
  (2 clients × N turns). The GitHub equivalent — `../.github/workflows/ci.yml`.
- Release (M6.4): `bash ../release.sh` builds the Linux build with
  `--no-default-features --features sdl-from-source,sound`, packages
  `release/` and prepares the `v0.1.28-alpha` tag; the full procedure —
  `../docs/development/release-checklist.md`.
- Windows x64, the console client build (M6.4): a native MSVC build —
  `powershell -ExecutionPolicy Bypass -File ..\cicd\scripts\build-windows-console.ps1`
  (a VS with the "Desktop development with C++" workload: MSVC + the Windows SDK are found through
  `vswhere` → `vcvars64`; Docker and mingw are no longer needed for Windows):
  `cargo build --release --locked -p max_app --no-default-features` under the default
  target `x86_64-pc-windows-msvc` → PE32+ x86-64, **Subsystem=3 (Console)** (`maxgame.exe` +
  `bin/release/max_app-<ver>-windows-x86_64.zip`). The script checks
  Subsystem=3 and runs `--help`/`--demo SAVE1.CAM --turns 1` **natively**
  (no wine; the log — `build/smoke-logs/windows-msvc-console-smoke.log`): without the
  `sdl` feature the subsystem stays 3, the `--demo`/`--new-game`/`--connect` output
  is visible in the terminal/CI.
- Windows x64, the game build (an SDL3 window + sound): a native MSVC build on a
  Windows host through `powershell -File cicd\scripts\build-windows-ui.ps1`
  (`--no-default-features --features sdl-vcpkg,sound`, SDL3 from vcpkg) →
  `bin/release/max_app-<ver>-windows-x86_64-ui.zip` (`maxgame.exe` + `SDL3.dll`).
  The subsystem is **windows** (Subsystem=2): a double click opens an SDL3 window without
  a console; this build's `--help`/`--demo` are visible only with redirection
  (`maxgame.exe --help > help.txt`). Verified on MSVC 14.51 + SDL3 3.4.20
  (vcpkg package): the window `M.A.X. — Rust client (M4.2 HUD) v0.1.28a` opens,
  the sound is `rodio/cpal`
  (WASAPI, no separate DLLs). The toolchain requirements —
  `../docs/development/release-checklist.md` §6.1, the pitfalls walkthrough —
  `../cicd/scripts/README.md`.
- Horizon (the dedicated server) is suspended (owner decision 2026-12-05); the docker
  compose setup is removed from the tree. The native host mode (`--host`/`--connect`) —
  `../cicd/scripts/host-smoke.sh`.
- Reconnect (an M6.1 scaffold): `--reconnect-attempts`/`--reconnect-timeout`,
  recovery of the ENet+`TP 00` transport only; full game recovery —
  the M6.1 final, see `crates/max_app/README.md` and `docs/architecture/client/protocol.md` §9.

## 1:1 visuals with the original (in progress)

The benchmark is the C++ port in this same workspace: `build/run/dbg.png` (the main
menu), `build/smoke-window.png` (a game: snow, a hangar building, HUD panels).

Done:

- **The surface — real tiles.** `.WRL` stores `tile_ids[112×112]`,
  `tile_count` and the `64×64` tile pixels (a palette index) + a palette
  (`max_assets::wrl` already parsed this, but the renderer did not use them). Now
  `max_render::terrain::TerrainAtlas` blits them with the camera zoom
  (nearest-neighbour, like `Gfx_ZoomLevel`), the 6-bit palette channels
  are stretched to 8 bit. The procedural "checkerboard" `TileStyle` remains only
  as a fallback without data.
  A single-file check: `cargo run -p max_render --example terrain --
  ../origins/max-original/SNOW_1.WRL out` → `out-map.bmp` (the whole map, 8 px/cell) and
  `out-detail.bmp` (a 1:1 fragment, 64 px/cell). For SNOW_1 that is 337 tiles,
  12 544 cells; the snapshots — `build/wrl-snow-map.png`, `build/wrl-snow-detail.png`.
  The game's map comes from the same `WRL` (`App::new_game` →
  `assets.world.surface_map()`), so passability and the picture agree.
- **The landing screen — the same tiles.** `landing::LandingScreen` draws the `.WRL`
  through `TerrainAtlas::render_tile_cpp_into` (the exact sampling of
  `Gfx_DecodeMapTile`, zoom 4: 64×64 → 4×4), the `MessageManager` window
  (`"Select starting location."`, palette-based dimming) and the cursor
  `CURSOR_UNIT_GO`/`NO_GO` (`GameManager_GetWindowCursor`). C++ does not draw the `MASTER`
  marker, the sight circle and `BLDMRK*` in the ordinary selection — the `MASTER` spawn
  exists only in the proximity-check branch. The flat `TileStyle` remains only
  as a fallback without `WRL`.
- **Fog of war.** `visible_to_team` is initialized like
  `UnitInfo::InitStealthStatus` (own team + `AllVisible`), after landing
  `GameState::update_visibility_status` is called
  (`Access_UpdateVisibilityStatus`), and the map/minimap draw foreign units
  only when `is_visible_to_team`.
- **The sprites of all 93 unit types.** `UNIT_SPRITES` is a line-by-line port of
  `SC_UNITS`: all buildings (`HANGAR`, `DEPOT`, `POWERSTN`, `RADAR`…), vehicles,
  infantry, navy, air, aliens, mines, explosions and projectiles are loaded from
  `MAX.RES` together with the `S_*` shadows, and the hull, the shadow and the separate `D_*` turret
  (`TURRET_SPRITE`/`SPINNING_TURRET`, the `angle_offsets` shift) are drawn on the map
  by the same code as the HUD portrait. Only `MASTER` remains a team marker:
  its resource is neither in `MAX.RES` nor in `PATCHES.RES` (similarly `SUBMARNE` has no
  `S_SUBMAR` shadow). In the `--new-game` frame the sprite counter is visible in
  `render_frame_with_stats` (`units_drawn`/`units_marker`).
- **Resources** remain dots, but are drawn on top of real tiles
  (`map_render::render_resources_into`), not on top of a stub.
- **The 1:1 window from `FRAMEPIC` + the original layout.** `max_assets::image`
  parses both UI-image formats:
  `ImageSimpleHeader` (8 bytes `w,h,ulx,uly` + pixels; that is how
  `PANELTOP`/`PANELBTM`, 171×239/241 are structured) and `ImageBigHeader` (777 bytes: `ulx,uly,
  w,h`, an own 256×RGB palette, a transparent index, then **row-wise RLE**:
  `i16 n`, `n>0` — `n` literal bytes, `n<0` — a repeat of the next byte).
  `FRAMEPIC`'s RLE emits chunks wider than a row — the C++ behavior is reproduced
  (`WindowManager_DecodeBigImage` writes consecutively, the next row overwrites
  the tail), so the picture matches the original pixel for pixel.
  `max_render::layout` — the coordinates from the `windows[]` table of the C++ port:
  a 640×480 window, the `MAIN_MAP` map area = (180, 18) 448×448 (7×7 cells of
  64 px), the minimap (15, 356) 112×112, the End Turn/Files/Preferences buttons and
  the SURVEY…/HITS…/SCAN… grid — with tests for non-overlap with the map area.
  `max_app::chrome` fills the background and places the map into the map area; `max_app::panels`
  draws on top of it the top buttons/End Turn/counters, the portrait (a static sprite
  frame ×2), the four statistics lines, the SURVEY…/SCAN… toggle grid,
  the `ZOOMPNL1`+`ZOOMPTR` zoom, the unit coordinates/description and the minimap from
  the `minimap` layer of the `.WRL`. The text uses the original GNW bitmap fonts
  (`max_render::text::gnw`, the `FONT1/2/5.FON` files in `max_render/data/`),
  the built-in 8×8 one remains a fallback. The default frame size is 640×480, in a
  session the procedural HUD is not drawn.
  Verified: `cargo run -p max_app --example panel_frame -- ../build/frame-panels.ppm`
  produces the original window with a selected unit (`build/frame-panels.png`), in the live
  window — `build/ui-chrome-session-final.png`, the Windows artifact draws the same
  frame (`build/frame-windows-artifact.png`).

The menu (item E) and window scaling (item F) are wired up:

- `max_app::menu` draws the main menu on `MAINPIC` (the `BLANK_*`/`SBLNK_*` buttons,
  a `P_*` portrait in `BGRSCRN*` frames), the game-creation form on `PLANETSE`
  (an 8×3 grid + `MNUBTN4/5/6U`) and the game list on `MULTGAME` (a frame, 20 px
  rows, `BTNHIDE`, `MNUBTN3/4/5/6U`) — the coordinates from `menu.cpp`,
  `planetselectmenu.*`, `networkmenu.*`; labels — GNW `FONT1`, headers —
  `FONT5`, the `Fonts_GoldColor`/`DarkOrageColor` colors;
- `max_render::frame_scale` expands the fixed 640×480 frame into a window
  of any size with integer nearest-neighbour (`N×N` per pixel, black
  margins), and `SdlWindow::window_to_frame` translates clicks back; the window
  is resizable, `--scale N` sets the multiplier (by default — to fit the desktop).

The `CORNER_FLIC` portrait — an **FLC animation** (`max_assets::flic`): the 71 `F_*` resources
in `MAX.RES` are ASCIIZ `*.FLC` names next to the archive; frame 1:1 with the window palette,
15 FPS frame switching (`GameManager_AdvanceFlic`), looping, in headless/QA
`dt = 0` — frame 0. The decoder was cross-checked against C++ bit-for-bit on all 1115 frames of the 71 files.

The unit command menu — the **`UNTBTN_U/D` popup** (`max_app::unitmenu`): opened
by a repeated click on an already selected own unit (C++ `GameManager_ClickUnit`),
a vertical 42×21 list with a step of 24, anchored at `unit->x + 32`/the cell center, labels
in `FONT2` with the `COLOR_GREEN` color, the pressed item — `UNTBTN_D`; the item set — per
the `UnitInfo::Init` table (`units_manager.cpp:454-582`), mouse and hotkey
navigation (the position character or the first letter of the label), `Esc`/a click outside —
closes it, the map receives no orders in the meantime. The items call the existing
screens/orders (`Build` → `BuildMenu`, `sentry` → `ORDER_SENTRY`, `stop` →
`ORDER_AWAIT/CLEAR_PATH`, `enter` → `MOVE_TO_UNIT`, `repair`/`reload` →
cursor modes + `ORDER_REPAIR/RELOAD`, `x-fer` → `TransferMenu` +
`ORDER_TRANSFER` (08/P3), power, `buy upg`, `resrch`, mines,
`Done`); the unported ones (`attack`, `load`, `activate`,
self-destruction, `Upg. All`) are shown grayed with a reason. Details
and the "implemented/disabled" table — `../docs/analysis/visual-1to1-status.md` §18
and §29 (X-FER), §30 (storage).

The main-menu screens: `Introduction` — an **MVE video** (`INTROFLC` →
`maxint.mve`, `max_assets::mve`: 432×320, 4391 frames, 15 FPS, letterbox
640×474, frame 0 on entry), `Credits` — a line-by-line port of
`menu_credits_menu_loop` (the `CREDITS` background, 171 lines, 10 ms/pixel scrolling).
Remaining: the main menu's `Load Game`/`Setup` (status "screen is not ported
yet"; game loading is available in-game — `L`, V70).

The resource layout is dumped into `build/res_list.txt` (1828 tags, offset/size) — it
shows the 1:1 data suffices: graphics live in `MAX.RES`, the map — in
`.WRL`, sound — in `*.SPW`.


## License

The client code — GPL-3.0-or-later (GNU GPL v3 or later), see [`../LICENSE`](../LICENSE) and [`../CHANGELOG.md`](../CHANGELOG.md).
The original M.A.X. data (`MAX.RES`, `PATCHES.RES`, `COLOR.PAL`, `*.SPW`,
`*.WRL`, saves) is not covered by the client license: M.A.X. (C) 1996 Interplay
Productions, all rights reserved.
