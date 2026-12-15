# max_app

The M.A.X. client in Rust: **`max_core`** (simulation) + **`max_net`**
(Horizon gRPC / ENet) + **`max_assets`** (RES/WRL/sprites) + **`max_render`**
(palette/map/sprites) wired into one game loop. **The default build is GUI**:
`cargo run -p max_app` opens the game (`default = ["sdl-from-source", "sound"]`,
SDL 3.5.0 is built from the vendored `vendor/SDL` through CMake, sound is
enabled). The headless modes (`--demo`,
`--new-game`, `--connect` without `--sdl`), tests, QA and CI run without a window and without
SDL — they are built with `--no-default-features`.

```
max_app (lib)  ── App::tick / apply / render_frame / digest
   ├── max_core   GameState, apply_command, setup::generate_map, crc
   ├── max_net    HorizonClient, SessionHandle, LobbyPacket, BarrierTracker
   ├── max_assets ResArchive, WrlMap, SpriteSheet/ShadowSheet
   └── max_render RgbaBuffer, Viewport, render_map_into, SpriteRenderer
max_app (bin)  ── CLI + an SDL3 window (the `sdl` feature, in default — `sdl-from-source` and `sound`)
```

## Library

```rust
use max_app::{App, AppConfig, AppMode, NewGameConfig};

let mut app = App::new(AppConfig::default().with_save("origins/max-original/SAVE1.CAM"));
app.init_assets()?;            // MAX.RES, PATCHES.RES, COLOR.PAL, SNOW_1.WRL, sprites
app.load_game()?;              // V70 → GameState (the SaveLoad_LoadFormatV70 normalizations)
for _ in 0..5 { app.tick(); }  // GameManager_ProcessTick
let digest = app.digest();     // snapshot CRC + packet-45 CRC + replay CRC
println!("{digest}");

let frame = app.render_frame();  // RgbaBuffer without SDL
println!("{}x{}", frame.width(), frame.height());
```

| Method | What it does |
|---|---|
| `App::new(AppConfig)` | an application without game files (assets are loaded explicitly) |
| `init_assets()` | `ResArchive` for `MAX.RES`/`PATCHES.RES`, `COLOR.PAL`, the planet `.WRL` (`SNOW_1`…`DESERT_6`), `SpriteSheet`/`ShadowSheet` for all 93 types of `assets::UNIT_SPRITES` (+ `D_*` for the turret) |
| `load_game()` / `load_save(path)` / `load_save_bytes(&[u8])` | a V70 save → `GameState::from_save`; the tick counters are reset |
| `new_game(&NewGameConfig)` | `setup::generate_map` + `GameState::with_setup` on the planet map |
| `new_game_on_surface(&cfg, &SurfaceMap)` | the same on a ready surface (tests without game files) |
| `tick()` | one simulation tick |
| `apply(Command)` / `enqueue(Command)` | a command immediately in call order / into the `GameState` queue |
| `render_frame()` / `render_frame_with_stats()` | an `RgbaBuffer` frame + statistics (cells, sprites, markers) |
| `write_ppm(path, &frame)` | the frame into a binary PPM (`P6`) without codecs |
| `digest()` | `AppDigest { state_digest, state_checksum, replay_crc, snapshot_len, … }` |
| `run_demo(save, turns)` | the whole `--demo` headless scenario |

`AppDigest` prints as a single line:

```text
ticks=5 turn=1 state=InGame units=312 state_digest=0xC354 state_checksum=0x408A replay_crc=0x5561 snapshot=788026B
```

The `SAVE1.CAM + 5 ticks` benchmark is pinned in `tests/app.rs`
(`SAVE1_FIVE_TICK_*`): a change in save loading or the simulation breaks the test
explicitly instead of "silently" changing the digest.

## CLI

```sh
# from game-client/; the default paths are relative to the repository root
# without flags (or with --ui) — GUI: menus, create/pick a game, a game session.
# SDL3 is in default (the sdl-from-source feature) and sound too (the sound
# feature) — SDL3 is built from source through CMake, no system SDL3/vcpkg is needed.
cargo run -p max_app

# headless: a V70 save → N ticks → digest (SDL is not pulled in at all)
cargo run -p max_app --no-default-features -- --demo ../origins/max-original/SAVE1.CAM --turns 5

# a local game: the planet map + resource/derelict generation + a frame into PPM
cargo run -p max_app --no-default-features -- --new-game --world 12 --seed 42 --out frame.ppm

# help
cargo run -p max_app --no-default-features -- --help
```

Modes:

| Flag | Behavior |
|---|---|
| *(no flags)* | GUI by default: an interactive menu in an SDL3 window — create a game / pick a game from the lobby / a session. The `sdl` feature is in `default = ["sdl-from-source", "sound"]`, so `cargo run -p max_app` opens the game right away |
| `--demo <save> [--turns N]` | headless: load a V70 save, spin N ticks (default 5), print the digest |
| `--new-game` | `setup::generate_map` per the P2 parameters (`--seed`, `--raw/--fuel/--gold/--derelicts`, `--world`), printing the report and the frame size; `--out` writes a PPM |
| `--connect <host[:port]> --join <game> [--sdl]` | Horizon gRPC (default `127.0.0.1:8082`) → ENet → lobby → the game loop; without `--sdl` — headless, with `--sdl` — a window |
| `--ui` | a compatible alias for the default GUI mode |
| `--record <file.qa>` | recording a manual game into a `.qa` scenario for `qa_run` (works in GUI; an existing file is not overwritten — the `-1` suffix) |
| `--uat` | UAT/debug run: one `save<turn>.dta` per completed turn in `<user-dir>/qa-uat/saves` (slot 10 is not touched) and a panic backtrace in `logs/maxgame.log`; in `--demo`, `--turns` counts completed rounds |
| `--autosave-every-turn` | the per-turn saves alone, without the panic backtrace |
| `--uat-save-dir DIR` | directory of the per-turn saves; requires `--uat` or `--autosave-every-turn` (`../../../docs/development/uat-debugging.md`) |
| `--player/--team/--clan/--password` | lobby parameters |
| `--reconnect-attempts N` | the M6.1 scaffold: how many times to reconnect on an ENet drop (default 3; `0` — off) |
| `--reconnect-timeout S` | the timeout of one reconnect attempt (ENet connect + `TP 00`) in seconds, default 10 |
| `--turn-wait N` | the input window inside a session turn, seconds: `0`/none — headless, the turn closes right after the tick (that is how live-smoke/tests run); `N > 0` in GUI/with `--sdl` — the turn stays open until **End Turn** or `N` seconds, so the player can issue orders |
| `--data-dir`, `--assets-dir`, `--world-dir`, `--max-res`, `--patches`, `--palette` | where to look for the game data |
| `--user-dir DIR` (alias `--save-dir`) | the player-data root: `saves/`, `missions/`, `preferences.ini` and `qa-uat/`; default — the install folder (the detected catalog root, otherwise the working folder), never the original game data directory |

By default `MAX.RES`/`COLOR.PAL` come from `origins/max-original/`, `PATCHES.RES` —
from `assets/`; when launched from `game-client/`, the CLI finds the repository
root itself (the directory containing `game-client/` and `origins/max-original/`).

### UAT debugging (`--uat`)

A UAT run keeps every completed turn: `save<turn>.dta` under
`<user-dir>/qa-uat/saves`, written at the same end-of-round hook as the ordinary
autosave and without touching slot 10. A panic is appended with a backtrace to
`logs/maxgame.log` (`RUST_BACKTRACE=full`). The headless check:

```sh
cargo run -p max_app --no-default-features -- --demo ../qa-uat/save5.dta --turns 5 --uat
```

The directory and the log path are printed at launch; the full instruction is
[`docs/development/uat-debugging.md`](../../../docs/development/uat-debugging.md).

### The SDL3 window

**GUI is the default mode**: `max_app` is built with
`default = ["sdl-from-source", "sound"]`, i.e. `cargo run -p max_app` (and an
ordinary `cargo build`) opens the game with sound: SDL 3.5.0 comes from the
vendored `vendor/SDL` and is built by CMake from source (the `sdl3-src` package
version is 3.4.20 for `sdl3-sys` compatibility) — neither system SDL3 nor vcpkg
is needed.
Only a C compiler and `cmake` are required (on Windows — MSVC + CMake from
Visual Studio, more convenient from the Developer PowerShell).

```sh
# GUI: SDL3 from source (default)
cargo run -p max_app

# without sound (the `sound` feature is default: it pulls rodio/cpal → ALSA/WASAPI)
cargo run -p max_app --no-default-features --features sdl-from-source

# headless: the SDL features are needed neither at build time nor at runtime
cargo run -p max_app --no-default-features -- --demo ../origins/max-original/SAVE1.CAM --turns 5
```

Other ways to get SDL3 (explicit features = `--no-default-features`, otherwise
the default features (`sdl-from-source`, `sound`) are added to them):

```sh
# system SDL3 (Linux: libsdl3-dev; Windows: vcpkg)
cargo run -p max_app --no-default-features --features sdl -- \
  --connect 127.0.0.1:8082 --join <game_id> --sdl

# SDL3 from vcpkg (Windows)
cargo run -p max_app --no-default-features --features sdl-vcpkg -- \
  --connect 127.0.0.1:8082 --join <game_id> --sdl
```

Controls in the window: Esc or closing the window — a clean session shutdown.
The library draws the frames (`render_frame`), the window only outputs the `RgbaBuffer`
through `max_render::SdlWindow`.

#### Windows: no console window

The GUI builds (`sdl` — the same SDL route as the default `sdl-from-source`, `sdl-vcpkg`;
all include `sdl`) are built with
`#![cfg_attr(feature = "sdl", windows_subsystem = "windows")]` in `src/main.rs`:
`maxgame.exe` has the **windows** subsystem (PE Subsystem=2), so a double click
opens only the SDL3 window — no cmd window appears. The flip side: this
build has no stdout in a terminal, `--help`/`--demo` print only with
redirection (`maxgame.exe --help > help.txt`).

The console client build (`--no-default-features`, **without** `sdl`) stays **console**
(Subsystem=3): `--demo`, `--new-game`, `--connect` print to the terminal and CI
as before. That is how `cicd/scripts/build-windows-console.ps1`
(native MSVC), CI and the QA runs are built.
The examples (`qa_run`, `qa_golden_check`) are separate console binaries and are not
affected by the client's subsystem; in CI they run with `--no-default-features`.

## UI (M4.1): menu, game list, session

A launch without flags (or with `--ui`) opens the interactive client: the main
menu → game creation or the Horizon game list → a session. All the transition logic is in `max_app::ui`
(`Screen`, `InputEvent`, `MenuClient`), the SDL loop — only in `main.rs`.
The menu needs no game data; if `MAX.RES`/`COLOR.PAL` are not found, the map
is drawn simplified and asset loading prints a warning.

```sh
# GUI (default: SDL3 from source)
cargo run -p max_app

# a headless run against Horizon (SDL not needed)
cargo run -p max_app --no-default-features -- \
    --connect 127.0.0.1:8082 --player rust --team 0
```

Horizon is set with `--connect <host[:port]>` (default `127.0.0.1:8082`),
the other flags (`--player`, `--team`, `--clan`, `--turns`, `--data-dir`,
`--assets-dir`, `--width/--height`, `--handshake-patches`) work as in
`--connect`.

### A networked game in a window: `--turn-wait`

By default the network loop closes the turn itself (`06 + 52` right after the tick) — this is
the right mode for headless and live-smoke, but in a window a turn lasts one frame
(~16 ms) and the player has no time to act. For interactive play:

```sh
maxgame --turn-wait 60          # the turn waits for End Turn or 60 seconds
maxgame --turn-wait 0           # the previous behavior (default)
```

In the PLAY phase with a window and `--turn-wait N > 0` the loop spins ticks and frames, clicks
collect orders (`38` movement, `08` attack, `18` chat), and the turn is closed
by the **End Turn** button or after the `N`-second timeout. Verified with two clients
(team 0/1) against Horizon + the C++ headless: 6 turns, the `38` orders reach the
server, the `18` chat is delivered to the peer, the `06/52/45/54` barriers — no timeouts and
no desync.

The network works **without workaround flags** (M-NET refinements):

* `data_hash` negotiates itself: without an explicit `--handshake-patches` the client
  tries the full hash (`MAX.RES` + `assets/PATCHES.RES`), and after
  `TP 03 reason=GameData` reconnects once with the `MAX.RES`-only hash
  (that is how the server, whose `game_data` has no `PATCHES.RES`, computes it; the ticket is the same). If
  both variants are rejected — an error with a hint about `--handshake-patches`.
* `Create game` enters the session right away: the first `SessionHandle::start`
  is retried with the backoff `1,2,3,5,8,11` s (a ~30 s window, the status
  «Session warming up — attempt N/M»), because a `max-port` session
  takes 10–15 s to start. The parameters — `--join-retry-attempts` (6) and
  `--join-retry-timeout` (4 s per attempt); `--reconnect-*` stay for
  a drop of an already running session.
* `--handshake-patches` still works as an explicit override (exactly one
  hash variant, no fallback) — only needed for a non-standard stand.

### Recording a QA scenario: `--record`

`--record <file.qa>` records a manual game into a layer-2 script (see
`qa/drivers/README.md`, the "Recording scenarios manually" section):

```sh
# from game-client/; GUI (default): SDL3 from source or system SDL3
cargo run -p max_app -- \
  --record ../qa/scripts/my-run.qa
```

The recording starts at the main menu and is flushed on exit. The file gets
`click`/`rclick` in 640×480 frame pixels (the window scale is converted
back), `key`, an aggregated `type` for text input in a session and
`wait N` — pauses in frames with a cap of 120. An existing file is not overwritten:
`my-run-1.qa` appears next to it. A finished script runs immediately under
`qa_run`; a QA engineer adds `assert`/`shot` manually after the recording.

Without SDL the recorder is available as an API (`max_app::qa::{Recorder, RecordContext}`):
the caller provides an `InputEvent` and `begin_frame()` once per frame, and
`finish()` appends the tail. The limitations (mouse movement, `Key::Other`, Backspace
inside `type`, network sessions) — in `drivers/README.md`.

Screens and controls:

| Screen | What it does | Keys/mouse |
|---|---|---|
| **MainMenu** | New game (M-SP) / Multiplayer / Quit | Up/Down/Tab + Enter; click; `C`/`J`/`Q`; Esc — exit |
| **MultiplayerMenu** | `menu_multiplayer_menu_loop`: Host / Join / Hot Seat / Hot Seat Scenarios / Load Hot Seat / Cancel | click; `H`/`J`/`O`/`T`/`L`/`C` (the original's Shift hotkeys); Esc — back |
| **LocalSetup** | M-SP / M-HS 1:1: Options (`OPTNFRM`) → Planet (`PLANETSE`) → Players (`CHOSPLYR`) | clicking radio buttons/slots/buttons; entering the name and the victory limit; Enter — next; Esc — back |
| **CreateForm** | a network game: name, planet (`0..=23`), timers, the opponent count, password (opened by `C` in the game list) | Tab/Up/Down — field; input; Left/Right — numbers; Enter — create; Esc — back |
| **JoinList** | the game list from `ListGames`; selection and entry | Up/Down + Enter; clicking a row; `R` — refresh; `C` — create a game; Esc — back |
| **InSession** | the map (`map_render`) + HUD (M4.2); in a local game — AI turns, the timer, the turn-transition window (M-HS) | LMB — select a unit, RMB — a movement order, clicking an enemy — attack, End Turn/Menu, `P` — pause, `S` — Save Game, `L` — Load Game, clicking the minimap — camera, Esc — cancel/exit (in the transition window — confirmation) |
| **SaveLoad** (the P3 modal) | `Save Game`/`Load Game` 1:1 per `saveloadmenu.cpp`: 10 slots with previews, pages, name input | clicking a slot/buttons; Up/Down/Left/Right; PageUp/PageDown; name input; Enter — Save/Load; Esc — Cancel |
| **GameOver** | the 1:1 victory/defeat screen (`ENDGAME*`, `ENDARM`, `ENDOK`) | Enter/Esc/clicking OK — to the menu |

### M-SP: single-player against the AI

"New Game" in the main menu opens the local game setup — three screens
1:1 with the C++ port (`max_app/src/setup.rs`):

1. **Options** (`OPTNFRM`): AI difficulty, the turn and end-of-turn timers, the game
   mode, starting credits, resource levels, the victory condition + the name field;
2. **Planet** (`PLANETSE`): 3×2 mini-maps of the current planet group (from the `.WRL`),
   group arrows, name/description, Random/Cancel/?/Done;
3. **Players** (`CHOSPLYR`): four Human/Computer/None slots, team flags with the
   clan emblem; Done checks "at least two players" and starts the game.

The local loop (`max_app/src/local.rs`, a port of `GameManager_TeamTurnTurnBased`):
`manage_economy` → `Ai_BeginTurn` for computers → ticks until
`end_turn_retry_counter > 120` → packet `06` → the next team → after
the last team `GameState::finish_turn` (victory conditions, `turn_counter+1`).
End Turn and the turn timer close the human turn, `P` — pause. Victory/defeat —
the `max_app/src/winloss.rs` screen (`menu_draw_game_over_screen` 1:1).

Saving (P3): the game is written as a **real V70 save**
(`GameState::to_save()` → `max_core::save_write`, `App::save_v70_to`): the
`Save Game`/`Load Game` window (keys `S`/`L`) — 10 slots per page, files
`save<slot>.<ext>` per category, an autosave at the end of a round into slot **10**
(`save10.dta`, `App::autosave`). Loading a V70 into a local game —
`App::start_local_game_from_save` / `App::load_v70_path`. In the network the window does not
open: on save the original broadcasts packet 16, which our
protocol does not have. The former `MXLS` container (`App::local_save_bytes` /
`write_local_save` / `read_local_save`: settings + phase + `snapshot_bytes` +
CRC) is kept for fast QA snapshots.

Witness frames:

```sh
cargo run -p max_app --no-default-features --example sp_frames -- ../origins/max-original ../build
# → build/sp-{options,planets,players,game,victory,defeat}.ppm
```

Tests: `cargo test -p max_app --test local_sp` (12).

### M-HS: hot-seat (2–4 humans on one PC)

Entry — **Multiplayer Game** → **Hot Seat Game** (`menu_multiplayer_menu_loop`).
In C++ this is not a separate simulation mode: `GameManager_UpdateHumanPlayerCount`
with `> 1` humans force-enables turn-based, and
`GameManager_UpdateGuiControl` on a human-team switch shows a
modal `DialogMenu` with the text `_(c2eb)` = `"%s:\nBegin turn."` and the team
name (`Red Team`, `Green Team`, …). The setup screen is the same, but
`ChoosePlayerMenu` works with `is_single_player = false`: the header
`Hot Seat Menu` (`_(55c8)`), "Human" on another slot does not carry the flag,
`Done` requires two humans (`_(06ec)`).

The transition window (`max_app/src/hotseat.rs`) — 1:1 `DialogMenu`: the `HELPFRAM` background
301×231 at (253,126) (the center of the map area), the text in `GNW_TEXT_FONT_5` with the
`GNW_TEXT_OUTLINE | 0xFF` color at (20,14) 265×175, the `HELPOK_U/D` button 65×24 at
(120,193) with the `OK` label; it closes by clicking `OK`, Enter or Esc. While the window
is open, `local_update` does not tick and does not spin the turn timer (in C++ the loop stands in
`DialogMenu::Run()`), and input only accepts the confirmation.

Input: `state.player_team` switches to the active human, the selection
is reset on a turn handoff, a foreign unit is neither selected nor receives
orders; during a computer turn orders are blocked. `End Turn` and the timer
apply to every human team.

Frames: `build/hs-{players,turn,turn2,game,ai}.png`; tests —
`cargo test -p max_app --test hot_seat` (13).

The **Create** button calls `CreateGame`; on success the screen immediately switches to
**InSession**, and `main.rs` starts the existing network path
(`run_network_with_sink`). **Join** enters the selected game (a password of
a protected game can be set in the creation form; for an existing game the password
is not yet prompted). Horizon errors are shown in a status line, the screen
stays the same.

The UI tests need no network and no SDL: `MenuClient` is replaced with a mock client in
`max_app/src/ui.rs` (transitions, list selection, drawing all screens).
The SDL part is checked by compilation:

```sh
# the default features include sdl-from-source and sound — checked by compilation;
# the console client build (without SDL) — separately:
cargo check -p max_app
cargo check -p max_app --no-default-features
```

## HUD (M4.2) and mouse orders (M4.3)

Inside a session the HUD is drawn over the map (`max_app::hud`), and the mouse issues
orders into the session. Everything is pure functions of the state, so the HUD is drawn and
tested without a window.

| Element | Contents |
|---|---|
| minimap | the `SurfaceMap` 112×112, sampled into the panel; the camera frame and own-team units |
| unit panel | name/type, HP, ammo, order/state, cell (without a selection — a hint) |
| journal | the `MessageLog` ring buffer (8 lines): selection, orders, replies |
| resource bar | team gold + complex totals (`TeamUnits`): material, fuel, energy, workers |
| buttons | **End Turn** and **Menu** |

Controls:

| Action | Result |
|---|---|
| **LMB on an own unit** | selection (the unit panel, a large dot on the minimap) |
| **RMB on a free cell** | `Paths_RequestPath` → a line path preview → packet **38** (`Command::Move` with `GroundPath`) |
| **LMB on an enemy** | an attack order — packet **08**, the `P3` processor (`ORDER_MOVE_TO_ATTACK` + `enemy_unit`) |
| **RMB on a unit / Esc** | cancel the selection and the preview (a second Esc — exit to the menu) |
| **End Turn** | the same path as the timer: packet **06** + closing the turn (`52`/`finish_turn`) |
| **Menu** | exit to the main menu |
| minimap click | the camera to the chosen cell |

How orders go to the network: `ui::handle_session_input` builds a `Command`
through `hud::build_move_order`/`hud::build_attack_order` and puts it into
`App::hud().pending`; the game loop (`net::flush_hud_orders`) applies the command
locally (`events::apply_command` — like `Remote_ReceiveNetPacket_*` for its own
team) and sends a `Packet::Command` into the `SessionHandle` (the
`max_net::wire::command` encoders: 38 — a step path, 08 — `P3`). In the demo mode
(`online = false`, headless tests) the orders are applied immediately through
`App::flush_orders` — without the network.

The selection, the journal and the preview live in `App` (`hud::HudState`) and **do not
go into** `GameState::snapshot_bytes`/`AppDigest`: the tick determinism and
the CRC barrier 45 do not depend on them.

## Reconnect (the M6.1 scaffold)

`SessionEvent::Disconnected` no longer ends a network run silently: the client
starts the `ReconnectPolicy` from `max_app::net` — it redoes **ENet connect +
`TP 00`** with a per-attempt timeout and a pause between attempts.

```sh
# 5 attempts of 5 seconds each; 0 attempts — disable the automatic reconnect
cargo run -p max_app -- --connect 127.0.0.1:8082 --join <game_id> \
    --reconnect-attempts 5 --reconnect-timeout 5
```

In the logs:

```
WARN ... reconnect: сервер разорвал ENet-сессию                (quoted log, RU: "reconnect: the server dropped the ENet session")
WARN ... reconnect: retrying — попытка 1/5 (таймаут 5s)        (quoted log, RU: "retrying — attempt 1/5 (timeout 5s)")
...
INFO ... reconnect: ENet+TP00 восстановлены (попытка 2/5)      (quoted log, RU: "ENet+TP00 restored (attempt 2/5)")
WARN ... reconnect: транспорт восстановлен ..., но восстановление состояния партии — M6.1-финал  (quoted log, RU: "transport restored ..., but game-state recovery — the M6.1 final")
```

What the scaffold does **not** do (that is the M6.1 final): entering a running game and
state recovery. The protocol has no SNAP/session re-entry
(`docs/protocol.md` §9); packet **54** is the state sync of *one's own team*
on a CRC check, not a snapshot request. So after a successful transport
reconnect the run ends, and the `NetworkReport` carries
`reconnects`/`reconnect_attempts`/`reconnect_pending_state = true` (they are printed by
`--connect`). A lobby drop also tries to restore the transport, but the
lobby re-entry is not performed.

The retry-logic tests need no network: `ReconnectTracker` + `reconnect_with`
run with a mock connector (`net::tests::disconnect_retry_*`,
`reconnect_zero_attempts_is_disabled_without_connecting`,
`reconnect_attempt_timeout_is_reported`); separately it is checked that
`Disconnected` in the event handler does not panic and ends the loop cleanly.

## Tests

```sh
# from game-client/; default = GUI + sound (SDL3 from source through CMake) — for Docker
# the X11/Wayland/ALSA/GL dev headers are needed, see docs/development/release-checklist.md §2.3;
# libSDL3.so.0 is placed into target/debug, the tests need LD_LIBRARY_PATH.
docker run --rm -v "D:/dev/max-port-debug:/src" -w /src/game-client \
  rust:1.94.0-bookworm bash -c \
  "apt-get update -qq && apt-get install -y -qq gcc g++ cmake pkg-config \
   libasound2-dev libx11-dev libxext-dev libxrender-dev libxcursor-dev libxi-dev \
   libxrandr-dev libxinerama-dev libxss-dev libxtst-dev libxfixes-dev \
   libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev wayland-protocols \
   libdecor-0-dev libegl-dev libgles-dev libgl-dev libgbm-dev libdrm-dev \
   libdbus-1-dev libudev-dev >/dev/null && \
   export LD_LIBRARY_PATH=/src/game-client/target/debug && \
   cargo check && cargo test"

# only the app; the console client build (without SDL) — --no-default-features
cargo test -p max_app
cargo check -p max_app --no-default-features
```

`tests/app.rs`:

1. **`demo_save1_five_ticks_matches_reference_digest`** — `tests/data/save1_v70.cam`
   (a copy of the `max_core` fixture) → 5 ticks → the digest matches the benchmark
   constants and is stable on a repeated request.
2. **`demo_is_bit_identical_across_two_runs`** — two independent `App`s produce
   the same `AppDigest` and the same `snapshot_bytes`.
3. **`new_game_with_p2_parameters_is_deterministic_and_renders`** — the input
   of the P2 benchmark vector `p00_l111_d0_s0` (`tools/map_vectors/vectors.txt`):
   the `derive_surface_map(tile_ids, pass_table)` surface, the resource generation
   is CRC-checked against the vector's `resources`; `report`/digest are deterministic,
   `render_frame` produces a buffer of the right size and does not panic. Separately
   derelict level 2 is checked (a non-empty placement).
4. **`move_command_replays_through_app`** — a move command from the `max_core` tests
   (`command_move_linear`, packet 38) is applied through `App::apply`, sets
   the path, and three ticks give the same digest in two runs.
5. **`assets_integration_smoke`** — if `origins/max-original/MAX.RES` is nearby,
   it loads the real `MAX.RES`/`PATCHES.RES`/`COLOR.PAL`/`SNOW_1.WRL`, draws
   a frame with a real sprite; without game data the test prints a "skip" and
   finishes successfully.

The manual-game recording is checked separately: `qa/recorder.rs` — the command lines
(`click`/`rclick`/`key`/`type`/`wait`, the pause cap, the `-1` suffix), and
`tests/qa_driver.rs::recorded_manual_session_round_trips_through_qa_run` drives
the `InputEvent` → `.qa` → `qa_run` flow and compares the `AppDigest` with the original.

The tests **need no network and no SDL**; `max_net` is checked by its own module
tests (mock gRPC + byte vectors), the `max_app` network loop — by compilation and
configuration unit tests.

## Live smoke with Horizon + headless (optional)

A full run is **not required** for R2.4 and was not performed here; the steps come from
`docs/dedicated-server-plan.md` (§9) and `max_net/README.md`:

1. Build the headless server of the original port (`MAX_HEADLESS`, `--server`) per
   `build/make-server-run.ps1` / `build/docker-build-linux-server.sh`; it is
   the arbiter and does not play a team itself.
2. Start Horizon (`max-brh-server`) with the `[max]` section in `config.toml`
   (the path to the headless binary, `template_dir`, the UDP port range) and a gRPC
   listener (default `0.0.0.0:8082`, `docs/protocol-grpc.md` §4.4).
3. Make sure the session is visible in the lobby (`ListGames`), or create it
   (`CreateGame`); get the `game_id`.
4. Check that the client's `MAX.RES`/`PATCHES.RES` match the server's
   byte-for-byte (otherwise `TP 03` reason 3) — `DataHash::from_files` is computed
   automatically.
5. Start the client:
   ```sh
   cargo run -p max_app --no-default-features -- --connect 127.0.0.1:8082 --join <game_id> \
       --player rust --team 0 --turns 3
   ```
   Without `--sdl` the client is headless: it goes through `28→44→29→30→36→35→32→05→34`,
   applies the server commands, ticks, closes turns with the `00/01/52` barriers and
   prints `network: …` + the digest.
6. Success markers: `handshake=true lobby=true`, growing `ticks`, `turns=N`,
   no `barrier_timeouts`; in the headless session logs
   (`sessions/<uuid>/ai_log.txt`) — the client's entry, `Main game loop`, the absence of
   `Desync check failed`/`desync-*.txt`.

## R2.4 limitations

* **Alien derelicts do not deploy** in `GameState`: `GameState::spawn_unit`
  for `TeamId::ALIEN` indexes the `max_core` heat-map layer, whose length is
  `PLAYER_TEAM_COUNT == 4`, and panics. `new_game` returns the placement count
  from `setup::generate_map` (`NewGameReport::aliens`), and the state stays without
  units. This is a core limitation, not an app one; the map/resource render and
  the demo run on saves do not depend on it.
* Sprites are loaded for all 93 types of `assets::UNIT_SPRITES` (a port of `SC_UNITS`):
  buildings, ground vehicles, infantry, navy, air, aliens, mines, explosions and
  projectiles — hull + the `S_*` shadow + the separate `D_*` turret where
  `TURRET_SPRITE`/`SPINNING_TURRET` exist. Only `MASTER` remains a team marker:
  there is no `MASTER` resource in `MAX.RES`/`PATCHES.RES` (the original draws nothing
  for it either); `SUBMARNE` lacks the `S_SUBMAR` shadow declared in `SC_UNITS`
  — the submarine is drawn without a shadow, as in C++.
* The network client implements the client half of the protocol: the lobby, command
  application, barriers and turn closing. The full reconnect/SNAP (`protocol.md` §9) and
  the "server → the other clients" retransmission (§12.1) stay outside R2.4.
* DMO/WRL maps are read from a separate `.WRL` file next to `MAX.RES`;
  the fallback path is a `MAX.RES` resource (if a build packs maps into the archive).
* The HUD issues movement orders only to ground/naval units
  (`hud::unit_can_move`): the path is computed as the ground `find_ground_path`, air units
  need `Paths_GetAirPath` with pixel geometry — that is the next step.
* In a network session the **End Turn** button only records the intent
  (`HudState::end_turn_requested`) and logs it: the turn is closed by the game loop
  the same way (`06` + `52`) as the timer, so there is no separate HUD send; in the demo
  mode `App::end_turn` goes through this path locally.
