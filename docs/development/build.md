# Build, running, tools and libraries

## Terms (build and artifacts)

The canonical glossary (including the repository layout: the `game-client/` directory and the `maxgame` binary) is in
[`docs/glossary.md`](../glossary.md); a brief summary follows here.
The documentation uses a single set of terms; `headless`, `UI` and `Console` are not translated.

| Term | Meaning |
|---|---|
| **console client build** | the artifact `max_app-<ver>-windows-x86_64` (+ `.zip`, `.zip.sha256`): the client without a window and sound (`--no-default-features`, no `sdl*`/`sound` features), PE **Subsystem=3** (Console); modes `--demo`, `--new-game`, `--connect` |
| **game build** | the artifact `max_app-<ver>-windows-x86_64-ui` (+ `.zip`, `.zip.sha256`): the client with an SDL3 window and sound (`sdl-vcpkg,sound` features), PE **Subsystem=2** (Windows GUI) |
| **native MSVC build** | the build on a Windows host with the MSVC toolchain (`vswhere` → `vcvars64`), target `x86_64-pc-windows-msvc`; Docker, mingw-w64 and wine are not involved |
| **cross build** | a build for a foreign platform; not used in the current instructions — only in historical records (`x86_64-pc-windows-gnu`, mingw) and for Linux/Docker builds |
| **binary** | the `maxgame.exe` file (`maxgame` on Linux); a directory and an archive — "build"/"artifact", the process — "build" |
| **GUI mode** | the client's default behavior (`default = ["sdl-from-source", "sound"]`): an SDL3 window with sound; not to be confused with a "UI build" — that is an artifact for Windows with `SDL3.dll` |
| **Subsystem=3 / 2** | the PE `Subsystem` field: 3 = Console (stdout to the terminal), 2 = Windows GUI (no console, `--help` is visible only when redirected) |

## Required tools

### Development (host, Windows)
| Tool | Version | Purpose |
|---|---|---|
| Rust (rustup) | 1.94.0 | building game-client |
| MSVC (VS Build Tools 2022+/VS 2026) + Windows SDK + CMake | — | the Windows build of SDL3 (default `sdl-from-source`: `cargo run -p max_app` builds SDL3 from source via CMake) |
| vcpkg + `sdl3:x64-windows` | SDL3 3.4.20 (vcpkg package) | optional: a window on Windows without a CMake build of SDL3 (`--features sdl-vcpkg --no-default-features`); required for `build-windows-ui.ps1` |
| Docker (Desktop) | — | Linux builds, CI |
| Python 3 | — | reference parsers/utilities |
| Git | — | the repository |

### Docker images
| Image | Purpose |
|---|---|
| `rust:1.94.0-bookworm` | build/tests of game-client |
| `ubuntu:24.04` | radare2, auxiliary |
| `max-port-build:latest` | build of the C++ headless (Linux) |
| `max-ghidra`, `max-dosbox` | RE (as needed) |

## Build

### Rust client (all crates + tests)
```sh
# in Docker (without a local toolchain): default max_app = ["sdl-from-source", "sound"],
# so install the SDL3 dev headers (X11/Wayland/ALSA/GL) and build SDL3 from
# source via CMake; libSDL3.so.0 lands in target/debug, the tests need
# LD_LIBRARY_PATH.
docker run --rm -v "D:/dev/max-port-debug:/src" -w /src/game-client rust:1.94.0-bookworm \
  bash -c "apt-get update -qq && apt-get install -y -qq gcc g++ cmake pkg-config \
    libasound2-dev libx11-dev libxext-dev libxrender-dev libxcursor-dev libxi-dev \
    libxrandr-dev libxinerama-dev libxss-dev libxtst-dev libxfixes-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev wayland-protocols \
    libdecor-0-dev libegl-dev libgles-dev libgl-dev libgbm-dev libdrm-dev \
    libdbus-1-dev libudev-dev >/dev/null && \
    export LD_LIBRARY_PATH=/src/game-client/target/debug && \
    cargo check && cargo test"

# on the host (Windows, MSVC + CMake in PATH — easiest from the VS Developer
# PowerShell; see §"Running without flags" below):
cd game-client
cargo build --release -p max_app              # GUI: SDL3 from source + sound (default)
cargo build --release -p max_app --no-default-features --features sdl-from-source
                                              # GUI without sound
cargo build --release -p max_app --features sdl-vcpkg,sound --no-default-features
                                             # Windows: SDL3 from vcpkg instead of a build
cargo build --release -p max_app --no-default-features       # headless
```

### Windows game build (standard scenario)
```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1
# artifact: bin\release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe (+SDL3.dll)
```

### Windows console client build (MSVC, natively)
```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1
# artifact: bin\release\max_app-0.1.28-alpha-windows-x86_64\maxgame.exe
```
A native MSVC build (`x86_64-pc-windows-msvc`), without Docker and mingw. The script
sets up `vcvars64`, runs
`cargo build --release --locked -p max_app --no-default-features`, checks the
PE (Subsystem=3, Console) and runs `--help`/`--demo SAVE1.CAM --turns 1`
natively, then packages the directory + `.zip` + `.zip.sha256`.

### Linux build + archive
```sh
bash release.sh          # bin/release/max_app-0.1.28-alpha-linux-x86_64.tar.gz
```

### Horizon (server) — suspended
> The dedicated server is suspended (owner decision 2026-12-05: focus on the
> client). The code, the Dockerfile and the compose files are removed from the
> tree; the history is in git. gRPC schemas — `game-client/proto/`, documents —
> `docs/architecture/server/` (historical). There are no build commands
> for the server any more.

### C++ headless (our fork, Linux)
```sh
docker run --rm -v "D:/dev/max-port-debug:/src" -w /src max-port-build:latest \
  bash /src/cicd/scripts/docker-build-linux-server.sh
# binary: bin/linux-server-template/max-port
```

## Running (game sequence)

### Single player / hot-seat (window)
```sh
# from source: default features — GUI with sound, SDL3 is built from source (cmake)
cd game-client
cargo run -p max_app
# GUI without sound:
cargo run -p max_app --no-default-features --features sdl-from-source
```
`cargo run -p max_app` **without flags** opens the game window: menu → New Game /
Multiplayer Game → Hot Seat. `--ui` is a compatible alias. For the window to
build, CMake and a C compiler are required (on Windows — the MSVC/Windows SDK
included in VS «Desktop development with C++»; preferably run from the
Developer PowerShell, where `cl.exe`/`cmake` are already in PATH, or add cmake
to PATH):

```powershell
# 1. Developer PowerShell for VS — cmake/cl.exe are already in PATH. Or in a
#    regular PowerShell, add cmake from the Visual Studio installation:
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" `
    -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -property installationPath
$env:Path = "$vs\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;$env:Path"

# 2. Run (the SDL3 source build happens once, then it comes from the cache)
cd D:\dev\max-port-debug\game-client
cargo run -p max_app
```

```powershell
# a ready Windows artifact (SDL3 from vcpkg, sound), see build-windows-ui.ps1:
cd D:\dev\max-port-debug
bin\release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe
```
By default (without flags) the client opens the GUI; `--ui` is a compatible alias.
In the menu: **New Game** (single player: Options → Planet → Players, «Human/Computer» →
mobilization (purchase of the starting units) → choice of the landing point on
the map) or **Multiplayer Game → Hot Seat Game** (2–4 people on one PC; each
person goes through the same two phases in turn).
Controls: LMB — select a unit; RMB — a movement order (green preview);
a click on an enemy — attack; **T**+Enter — chat; **End Turn** — end of turn; a
click on the minimap — camera; **P** — pause; **S** — Save Game, **L** — Load Game;
**B** — BuildMenu; **U** — the purchased upgrades screen; **O** — unit power
(at a Research Center it starts research of the Attack topic).

### Saves (V70, P3)
A local match is written as a **real V70 save** (`GameState::to_save_bytes`,
`max_core::save_write`) — in the same format as `origins/max-original/SAVE1.CAM`:
- manual save/load — the `Save Game`/`Load Game` window (**S**/**L** keys),
  10 slots per page, files `save<slot>.<ext>`; the extension depends on the match
  category (custom `.dta`, hot-seat `.hot`, campaign `.cam`, network `.mlt`), like
  `SaveLoad_GetSaveFileName` in C++;
- autosave — the end of each round, slot **10** (`save10.dta`), the name "(Turn N)"
  (`SETUP.auto_save`); disabled by `AppConfig::with_autosave(false)`;
- directory — the player-data root: `--user-dir DIR`/`AppConfig::with_user_dir` (alias
  `--save-dir`), by default the install folder (the detected catalog root; the working
  folder when `--data-dir` pins the data and no catalog is known); the
  `saves/`/`missions/` subfolders and `preferences.ini` live there, never in the
  `MAX.RES` directory (`AppConfig::save_dir`/`with_save_dir` still name a save
  directory explicitly). QA writes saves to `qa/out/...`;
- in a network session the window does not open: when saving, the original
  broadcasts packet 16, which the project's protocol does not have (loading over
  the network is forbidden in the original as well).

### Network game
> The dedicated server (Horizon) is suspended (2026-12-05); the commands
> `docker compose up -d --build` and `live-smoke.sh` belong to the historical
> server setup and are removed from the tree. The native host mode (host client +
> clients via `--host`/`--connect`) — `cicd/scripts/host-smoke.sh`.
```sh
# clients (in the menu: Multiplayer Game → Host/Join Network Game):
bin\release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe
```

### Headless modes (no window)
The console client build is built **without** the default features — SDL3/ALSA are then
needed neither at build time nor at runtime:
```sh
cd game-client
cargo run -p max_app --no-default-features -- --demo ../origins/max-original/SAVE1.CAM --turns 5
cargo run -p max_app --no-default-features -- --new-game --world 12 --seed 42 --out frame.ppm
cargo run -p max_app --no-default-features -- --connect 127.0.0.1:8082 --join <GAME_ID> --turns 10
```
A ready console client build (Windows, MSVC): `bin\release\max_app-0.1.28-alpha-windows-x86_64\maxgame.exe`
(`--demo`, `--new-game`, `--connect`; it has no window).

In a debug build on Windows the main thread gets an 8 MiB stack via
`game-client/.cargo/config.toml` (`/STACK:8388608`): the default 1 MiB does not fit
loading a V70 save (`--demo`/`--new-game` would crash with `has overflowed its
stack`). Release builds and Linux worked without this.

### Game data
The original data is required: `origins/max-original/` (MAX.RES, COLOR.PAL, *.WRL, *.SPW, saves)
and `assets/PATCHES.RES`. The paths are set by `--data-dir/--assets-dir`; by default they are
looked up from the repository root.

## `max_app` features

| Feature | What it enables | By default |
|---|---|---|
| `sdl-from-source` | an SDL3 window; SDL 3.5.0 is built from the vendored `vendor/SDL` via CMake (the `sdl3-src` package version is 3.4.20 for `sdl3-sys` compatibility; a C compiler + cmake are required) | **yes** |
| `sdl` | a window with the system SDL3 (`libsdl3-dev` / vcpkg) — the base for the other sdl features | no (enabled by them) |
| `sdl-vcpkg` | a window with SDL3 from vcpkg | no |
| `sound` | sound (rodio/cpal → ALSA on Linux, WASAPI on Windows) | **yes** |
| `tls` | TLS for the LLM HTTPS provider (historically — Horizon) | no |

`default = ["sdl-from-source", "sound"]`, therefore `cargo run -p max_app` opens the game.
Explicit features are combined with `--no-default-features`
(`cargo run -p max_app --no-default-features --features sdl-vcpkg`), otherwise
the default features (`sdl-from-source`, `sound`) are added to them as well.
Headless builds — `--no-default-features`.

## Libraries (the stack)


| Layer | Stack |
|---|---|
| Language | Rust 1.94 (edition 2021) |
| Simulation (max_core) | no external dependencies (its own Xoshiro128** RNG, determinism) |
| Network (max_net) | tonic+prost (gRPC), vendored ENet 1.3.18 (UDP), sha2 |
| Assets (max_assets) | its own parsers (RES/WRL/sprites/WAV) |
| Render (max_render) | pure software rendering + SDL3 (`sdl`/`sdl-vcpkg`/`sdl-from-source` features; in `max_app` **default — `sdl-from-source` + `sound`**, i.e. SDL 3.5.0 is built from source via CMake), rodio/cpal (behind the `sound` feature, in default) |
| Horizon server (suspended) | historically: tokio, tonic, the Horizon stack; the code is removed from the tree (2026-12-05) |
| C++ headless | C++20 (MSVC/GCC), SDL3, ENet — from our `src/` |

## QA

`bash cicd/ci.sh` — tests + QA scenarios + golden. Details: `qa/README.md`.

### C++ vectors (formula references)

`game-client/tools/*_vectors` — standalone C++ programs that repeat the
oracle's formulas; they are compiled in the `max-port-build:latest` image (`g++`) and
write the committed `vectors.txt`, which the Rust tests compare bit-for-bit:

```sh
# upgrade/research costs (P6)
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/upgrade_vectors max-port-build:latest \
    bash -c 'g++ -O2 -std=c++17 main.cpp -o /tmp/v && /tmp/v > /src/game-client/tools/upgrade_vectors/vectors.txt'

# mobilization screen (P7): first the data from PATCHES.RES, then the vectors
python game-client/tools/gen_cargo_data.py
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/cargo_vectors max-port-build:latest \
    bash -c 'g++ -O2 -std=c++17 main.cpp -o /tmp/v && /tmp/v > /src/game-client/tools/cargo_vectors/vectors.txt'
```
