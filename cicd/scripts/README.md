# cicd/scripts — release and verification scripts

Windows builds are **native MSVC builds** done by PowerShell scripts on a
Windows host (no Docker, no mingw): `build-windows-console.ps1` (the console
client build) and `build-windows-ui.ps1` (the game build: an SDL3 window +
sound). The Linux part (`live-smoke*.sh`, `release.sh`, `ci.sh`) still goes
through Docker (`rust:1.94.0-bookworm`); on Windows run them from **Git Bash**
(not `cmd`/PowerShell): `cygpath` and `MSYS_NO_PATHCONV` are needed to pass
paths into Docker correctly.

| Script | What it does | Requirements |
|---|---|---|
| `build-windows-console.ps1` | **native MSVC build** of `game-client` — the console client build (`--no-default-features`, no SDL3/sound) + packaging of `bin/release/max_app-<ver>-windows-x86_64.zip` + a native `--help`/`--demo` run | Windows, VS with the «Desktop development with C++» workload (MSVC + Windows SDK), Rust 1.94.0 (`x86_64-pc-windows-msvc`), the game data for `--demo` |
| `build-windows-ui.ps1` | **native MSVC build** of `game-client` — the game build (SDL3 window + sound) + packaging of `bin/release/max_app-<ver>-windows-x86_64-ui.zip` | Windows, VS with the «Desktop development with C++» workload (MSVC, Windows SDK, CMake), Rust 1.94.0, vcpkg with `sdl3:x64-windows` |
| `build-uat.ps1` | **UAT build**: the game build with `panic=abort` and debug info, staged into `qa-uat/<version>-<yyyymmdd-hhmmss>/` with `VERSION.txt` and `run-uat.cmd`; refreshes `qa-uat/README.md` and appends to `qa-uat/MANIFEST.json`; `-DebugBuild` also stages the dev profile | Windows, VS with the C++ workload, Rust 1.94.0, vcpkg with `sdl3:x64-windows` |
| `ui-test-prefs.ps1` | a live run of the Preferences/Setup dialog: `Setup` in the menu (`SETUPPIC`), `Cancel`, the `Preferences` panel button (`PREFSPIC`), `Animate Effects`/`FX Disabled` → `effects=0`/`sound=0` in the `MAX_DEBUG_INPUT` trace, `Done`; frames in `build/ui-test-prefs/` | Windows with an **interactive desktop** (screenshot via `CopyFromScreen`) and a built game build |
| `ui-test-resolution.ps1` | a live run of the resolution switch from the `Setup` dialog: `Resolution → 1280x960` recreates the window (the HWND changes, the client is `1280x960` — a frame without the menu bar), `Antialiasing → FXAA` does not reopen the window, then `640x480` returns the window to `640x480`; the `hd-2x`/`pixel-perfect`/`fxaa` log lines, the `Setup` title and the main menu on the frames in `build/ui-test-resolution/` are checked | Windows with an **interactive desktop** (screenshot via `CopyFromScreen`) and a built game build |
| `pe-subsystem.ps1` | reads `Subsystem` from the PE header (2=GUI, 3=Console) without `dumpbin`; used by the build scripts as a check | Windows PowerShell 5.1 |
| ~~`live-smoke.sh`~~ | live smoke of the Horizon circuit + C++ headless; **removed together with the server** (owner decision 2026-12-05) | — |
| ~~`live-smoke-3.sh`~~ | P5 smoke of 3 clients; **removed together with the server** (2026-12-05) | — |
| ~~`live-smoke-mixed.sh`~~ | P5 Rust×2 + C++ server; **removed together with the server** (2026-12-05) | — |
| `host-smoke.sh` | **native host-mode smoke** (`PLAN-host-mode.md` §5 H5): spawns N headless `game-client` on 127.0.0.1 (1 `--host` + N−1 `--connect`), `--turns`, checks `desyncs=0`, `barrier_timeouts=0`, equal `shared:` digests at all clients, absence of `desync-turn*.txt`; no Horizon/Docker/live-smoke | Git Bash/Linux, a built `game-client` (`--no-default-features`), the game data in `origins/max-original/` |
| `host-smoke.ps1` | the same on Windows (PowerShell 5.1, `Start-Process`); the same cases and asserts | Windows, Rust 1.94.0, game data |
| `nightly.sh` | **the nightly depth channel**: `nextest --profile nightly --run-ignored all` (heavy AI grids), doctests, `art-bank` and `remaster-encode`; soak repros are excluded until the `QA-SOAK-CLOSE-HANG` fix | Rust 1.94.0, cargo-nextest; the `origins/max-original/` and `origins/max-cpp-port` data for the data gates (without them — a visible skip, the run stays green) |
| `check_wiki.py` | **the wiki gate**: Canon blocks, canon-URL resolution against `git ls-files` (no network), the generated `_Sidebar.md`, encoding, drifting facts outside Snapshot blocks, Snapshot scope, `[[...]]` targets, flat page names, the 60–200 non-empty line page size (WD-1.12) and the submodule reconciliation warning; `--self-test`, `--write-sidebar`, `--json` | Python 3.10+, the `wiki` submodule |

## Wiki gate (`check_wiki.py`)

The wiki is a submodule. Its root `*.md` pages are checked by
`cicd/scripts/check_wiki.py` against `docs/development/wiki-design-migration.md`
§7.2. Run it from the wiki repository:

```sh
cd wiki
python ../cicd/scripts/check_wiki.py              # blocking gate
python ../cicd/scripts/check_wiki.py --self-test  # built-in fixtures
python ../cicd/scripts/check_wiki.py --write-sidebar
python ../cicd/scripts/check_wiki.py --json build/wiki-check.json
```

Checks: the Canon block and its canon URLs (each
`https://github.com/MonadTeq/max-beyond-horizon/blob/master/<path>` must be a
tracked file per `git ls-files`; local, no network), the generated
`_Sidebar.md` (prefix sections, 45-line cap), UTF-8/BOM/mojibake (delegated to
`check_utf8_bom.py`), drifting facts outside the Snapshot blocks, the Snapshot
scope, `[[...]]` targets, flat page names, the page size (a live page is
60–200 **non-empty** lines per WD-1.12; blank lines do not count, tombstones and
`_Sidebar`/`_Footer` are out of scope; below 60 or above 200 fails), and a
submodule reconciliation warning. The scheduled gate is
`.github/workflows/wiki-gate.yml` (weekly, `workflow_dispatch`, `v*` tags,
`submodules: recursive`); a failure blocks the job. `--write-sidebar` rewrites
only `_Sidebar.md`.

## Nightly channel

PR-CI runs only the CI-fast set (`.github/workflows/ci.yml`, the `ci` profile);
the heavy AI grids, the full `.qa` scenario bank, the HD bank/VRAM/soak and the
external projects — the nightly channel (`qa/plans/test-optimization.md`
§5.2/§6.2):

```sh
bash cicd/scripts/nightly.sh
# the same in parts, from game-client/:
cd game-client
cargo nextest run --profile nightly --run-ignored all -E 'not binary(soak)'
cargo test --doc
```

In GitHub Actions — `.github/workflows/nightly.yml` (a 03:00 UTC schedule and
manual `workflow_dispatch`); the licensed `origins/max-original/` data is restored from
the Actions cache, an empty cache is an explicit preflight failure. The
`max_app::soak` soak-repro tests are quarantined (`QA-SOAK-CLOSE-HANG`) and are
not part of the nightly channel; the release soak gate is stage 4/4 of `ci.sh`.

## Test report and test-infrastructure locks

The Ar-series (`docs/qa/test-infrastructure-design.md`) adds one report tool and
three locks; all are stdlib-only Python (the `check_*.py` style) plus a bash
wrapper:

| Script | What it does |
|---|---|
| `test-report.sh` | Ar5: renders the JUnit XML of a nextest run into a self-contained `index.html` (the CI `test-report` artifact). Takes an output directory first (a directory argument is also scanned for `*.xml`) or a single XML file (the report lands next to it). Wraps `junit_to_html.py`. |
| `junit_to_html.py` | the stdlib-only converter: per-suite pass/fail/skip/flaky counts and wall time, the failure table with the output tail, the skipped table with the `#[ignore]` reasons, links to the raw XML (inline CSS, no JS). |
| `check_property_ids.py` | Ar6/Ar7: every `PR-<area>-NNN` in the test code is a `docs/qa/property-registry.md` row, and every non-`planned` row is referenced from the test code; `--self-test` proves both directions. |
| `check_test_placement.py` | Ar7: the `src/` integration-test lock (unchanged) plus the `tests/` category lock — a known category directory and a matching `//! Category: <cat>` header; `--self-test`. |
| `check_file_sizes.py` | Ar8: the 800-line rule now also applies to test files as a **raw** count (`TEST_GRANDFATHERED`, may only shrink; `--list-test-over` prints the list); `--self-test`. |
| `check_saves_manifest.py` | the `qa/saves/` V70 fixture bank: schema v1, the field set, category/extension pairs, the `sha256:` digest format, unique file names, every non-script file in `qa/saves/` declared, every `bound_tests` entry existing as a test function and naming its fixture, and the reverse direction (a test that names a fixture is bound to it); `--self-test`, `--compare-baseline` (used by the regeneration step). |
| `regenerate.sh` / `regenerate.ps1` | the fixture bank pipeline: copies the committed manifest, runs `save_v70 --recipe` through `qa/saves/recipes/<stem>.qa` for every entry (the driver rewrites the manifest with the recomputed digests) and compares them with the baseline — a moved digest is red (HR-3.2). Needs the licensed `origins/max-original/` data and `PATCHES.RES`; `--recipe` regenerates one entry. |

The fixture bank contract (categories, the digest definition, how to add a fixture)
lives in `qa/saves/README.md`; the structural lock is stage 0 of `ci.sh` and of the
`ci.yml` repo-gates step, the regeneration run is a local/QA step because it needs
the licensed data.

```sh
bash cicd/scripts/regenerate.sh            # re-run every recipe and compare the digests
python cicd/scripts/check_saves_manifest.py --self-test
```

```sh
cd game-client && cargo nextest run --profile report
bash ../cicd/scripts/test-report.sh target/nextest/report/junit-report.xml
# -> target/nextest/report/index.html
```

## P5 smoke: 3 clients and Rust+C++ — historical

> The `live-smoke-3.sh`/`live-smoke-mixed.sh` scripts were removed together
> with the dedicated server (2026-12-05); the section is kept as history. The
> current network smoke is `host-smoke.sh`/`host-smoke.ps1` (§ below).

```sh
# historical (files removed): require the Horizon circuit and C++ headless
# bash cicd/scripts/live-smoke-3.sh 5
# bash cicd/scripts/live-smoke-mixed.sh 5
```

`live-smoke-3.sh` builds `game-client` and `horizon_probe` itself
(`--no-default-features`) and launches clients from `target/debug` — three
parallel `cargo run`s do not compete for the lock. No ports are published
outward: the probe and the clients live in the Horizon container's network
namespace, so the host-occupied 8080/8082 do not interfere.
`MAX_LOG=max_app=debug` enables the debug lines of the 52/54/45 pass-through
and the relay; `tracing-subscriber` here is without `env-filter`, so a bare
`RUST_LOG` is not enough.

`live-smoke-mixed.sh` honestly separates the proven and the unproven:

- **proven:** two Rust clients in one session, the CRC matches, the C++ server
  (the reference `GameManager_CheckDesync`) does not print `Desync check failed` —
  the Rust state matched the C++ simulation bit-for-bit;
- **blocker:** the headless `src/` builds only as `--server`
  (`src/main.cpp`: `MAX_HEADLESS` → `Server_Main`), there is no
  `--client`/`--connect` branch; the GUI client requires X11 and manual menu
  traversal. A full mixed session requires changing `src/` (a headless client
  mode) or Xvfb+automation — see `docs/architecture/client/protocol.md`
  §9/§12.

Logs and exit codes: `build/smoke-logs/live3-*.log`, `live3-ai_log.txt`,
`mixed-*.log`, `mixed-ai_log.txt`. `ai_log.txt` is copied selectively (not the
whole `session_root` — a 58-MB `max-port` lies there).

## host-smoke.sh / host-smoke.ps1: native host-mode smoke (H5)

Gate (e) of `PLAN-host-mode.md` §5 H5 **without Horizon and Docker**: one
native star of headless `game-client` on 127.0.0.1 (`--host` + direct `--connect`
guests), a `--turns` game. The script checks at **all** clients `desyncs=0`,
`barrier_timeouts=0`, the equal `shared:` digest and the absence of the desync
audit report (`desync-turn*.txt`) and the audit line.

```sh
# 2 and 3 clients × 10 turns (default; can be explicit)
bash cicd/scripts/host-smoke.sh all 10
bash cicd/scripts/host-smoke.sh 2 10
bash cicd/scripts/host-smoke.sh 3 10

# Windows, the same cases
powershell -ExecutionPolicy Bypass -File cicd\scripts\host-smoke.ps1 -Clients all -Turns 10
```

The script builds `game-client` itself (`--no-default-features`, the `debug`
profile; `HOST_SMOKE_PROFILE=release` — release) **from the `game-client/`
directory**, so that `game-client/.cargo/config.toml` with the 8-MB main-thread
stack on Windows applies. The game data comes from `origins/max-original/`
(`HOST_SMOKE_DATA`), the logs and `desync-turn*.txt` — into
`build/host-smoke/<N>c-<T>turns/<client>/` (`HOST_SMOKE_LOGS`). A ready binary
can be passed via `HOST_SMOKE_BIN`. The default port is random; if it is busy,
the host restarts on another one.

## build-windows-console.ps1

Native MSVC build of the **headless** variant (no SDL3 window, no sound). The
former cross-build `build-windows.sh` (Docker + mingw-w64, target
`x86_64-pc-windows-gnu`) is removed: the native MSVC build gives the usual MSVC
runtime instead of mingw, without Docker and wine.

```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1
# build and check only, no packaging:
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1 -NoPackage
# don't run the exe (--help/--demo) — on a host without game data:
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1 -SkipSmoke
```

What it does: finds VS via `vswhere`
(`-requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64`), writes
`build\msvc-console-build.bat` (there `call vcvars64.bat`, `PATH` +
`~\.cargo\bin`, `CARGO_TARGET_DIR=<repo>\bin\target-console`) and builds:

```sh
cargo build --release --locked -p max_app --no-default-features
```

The target is the Windows-rustup default `x86_64-pc-windows-msvc` (native, no
`--target`). `--no-default-features` = headless: the `max_app` default features
(`sdl-from-source` → SDL 3.5.0 via CMake; `sound`) are off, so the SDL3 window and
`sound` (rodio/cpal → WASAPI) are not included, and **vcpkg/SDL3 are not needed
at all**. The vendored ENet 1.3.18 (`max_net/build.rs`) is compiled by `cc`
through `cl.exe` from vcvars.

Artifacts (`-Out` = `bin\release` by default):

```
bin/release/max_app-<ver>-windows-x86_64/            maxgame.exe, README.txt,
                                                 LICENSE, CHANGELOG.md, SHA256SUMS
bin/release/max_app-<ver>-windows-x86_64.zip         the directory archive
bin/release/max_app-<ver>-windows-x86_64.zip.sha256  the archive's sha256
```

Checks inside the script (all — **natively** on the host, no wine):

- the PE header is read inline: `MZ`, the `PE\0\0` signature, the x64 machine, `PE32+`;
- the PE subsystem — **Console (Subsystem=3)**: the `windows` subsystem is
  enabled only by the `sdl` feature, and headless builds without it, so
  `--help` and `--demo` print to the terminal/CI (a mismatch is a build error);
- imports (`dumpbin /dependents`, log `build\msvc-console\imports.txt`):
  system DLLs + `VCRUNTIME140.dll`; there must be no mingw runtime
  (`libgcc_s_*`/`libwinpthread-1.dll`);
- `maxgame.exe --help` prints the help (it searches for `ИСПОЛЬЗОВАНИЕ` (quoted log/UI, RU), rc=0);
- `maxgame.exe --demo origins\max-original\SAVE1.CAM --turns 1` gives `ticks=1` and
  `state_digest=0x…`; the run log — `build\smoke-logs\windows-msvc-console-smoke.log`.

The exe output is captured through `cmd` with redirection to a file and read as
UTF-8: so the help check does not depend on the PowerShell console encoding.

### Build quirks that stayed in the code

- `max_net/build.rs` selects the platform ENet file by `CARGO_CFG_TARGET_OS`,
  not by `cfg!(target_os = "windows")`: in a build script `cfg!` expands for
  the **host**, so any Windows cross-build compiled `unix.c` (all of it under
  `#ifndef _WIN32` → an empty object) and linking failed with
  `undefined reference to enet_socket_create`. For the native MSVC build this
  does not matter, but the rule stayed — target compatibility.
- `tonic` (0.14) is wired with `default-features = false` and explicit
  `router,transport,codegen`: a future defaults change will not drag
  ring/aws-lc (C+asm) into the light headless build. For `https://` there is
  the opt-in `tls` feature (`max_net/tls` → `max_app/tls`, `tonic/tls-ring` +
  `tonic/tls-webpki-roots`); its dependencies sit in `Cargo.lock` as optional
  and are not built without the feature.

## build-windows-ui.ps1

Native MSVC build of the **UI** variant (SDL3 window + WASAPI sound).

```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1 -NoPackage   # build only
```

What it does: finds VS via `vswhere` (`-requires
Microsoft.VisualStudio.Component.VC.Tools.x86.x64`), looks for vcpkg with
`sdl3:x64-windows` (the `-VcpkgRoot` argument, `$env:VCPKG_ROOT`, then
`D:\dev\toolchain\vcpkg`, `C:\vcpkg`), generates `build/win-msvc-build.bat`
(the `vcvars64` environment + `CARGO_TARGET_DIR`), builds

```sh
cargo build --release --locked -p max_app --no-default-features --features sdl-vcpkg,sound
```

`--no-default-features` is mandatory: `max_app` by default builds with
`sdl-from-source` (SDL3 via CMake), and without this flag the from-source build
would be added on top of `sdl-vcpkg`.

It puts `SDL3.dll` next to the exe, checks the PE header (`pe-subsystem.ps1`,
Subsystem=2 = GUI) and `maxgame.exe --help`, then packages
`bin/release/max_app-<ver>-windows-x86_64-ui/` (exe + SDL3.dll + README.txt +
LICENSE + CHANGELOG.md + SHA256SUMS) and the `.zip` + `.zip.sha256`.

The help is checked through `cmd` with redirection into
`bin/target/maxgame-help.txt`: the UI build has no console, so
`& maxgame.exe --help | Out-String` in PowerShell does not wait for the process
and returns nothing, while `cmd` waits for the exit code, and the redirected
stdout is read from the file. The same trick works for manual runs:
`maxgame.exe --help > help.txt`.

Toolchain setup (Windows, no admin — except for VS itself):

```powershell
Invoke-WebRequest https://win.rustup.rs/x86_64 -OutFile $env:TEMP\rustup-init.exe
& $env:TEMP\rustup-init.exe -y --default-toolchain 1.94.0 --profile minimal
git clone --depth 1 https://github.com/microsoft/vcpkg D:\dev\toolchain\vcpkg
D:\dev\toolchain\vcpkg\bootstrap-vcpkg.bat -disableMetrics
D:\dev\toolchain\vcpkg\vcpkg.exe install sdl3:x64-windows
# MSVC + Windows SDK — only via the Visual Studio installer, the workload
# "Desktop development with C++" (admin rights needed)
```

Rakes the script avoids (verified on this host):

- **cmd `set VAR=value && …`** writes a space before `&&` into the value:
  `CARGO_TARGET_DIR=…\bin\target ` → `failed to create directory … target \release`.
  Therefore the bat uses only `set "VAR=value"`.
- **`SDL3.lib` is not found**: `sdl3-sys` with the `use-vcpkg` feature links
  `SDL3.lib`, but does not add the search path to `LIB` → `LNK1181: cannot
  open input file 'SDL3.lib'`. The script appends `<vcpkg>\installed\x64-windows\lib`
  to `LIB`.
- **`SDL3.dll`** must lie next to the exe (without it the exe does not start) —
  it is copied both into `bin/target/release/` and into the archive.
- **PowerShell 5.1 reads a .ps1 as ANSI** if there is no BOM: the file is saved
  in UTF-8 **with BOM**, otherwise Cyrillic strings break the parser.
- The build goes into `bin/target/`, not `game-client/target/`, so as not to mix
  MSVC artifacts with Linux/Docker builds.

## build-uat.ps1

Builds a UAT (user acceptance testing) build and stages it for the owner/QA:

```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1 -DebugBuild
```

What it does: builds `maxgame` with `sdl-vcpkg,sound,tls` and
`panic = "abort"` + `debug = 1` from the generated
`build\uat\cargo-profile.toml` (`--config` keeps the target rustflags of
`game-client\.cargo\config.toml`), then stages into
`qa-uat\<version>-<yyyymmdd-hhmmss>\`: `maxgame.exe`, `SDL3.dll`,
`maxgame.pdb`, `VERSION.txt`, `run-uat.cmd` (exports `RUST_BACKTRACE=1`) and
`logs\`. `-DebugBuild` adds the dev profile in `debug\`.

`qa-uat\README.md` (the runbook: how to run, how to attach `save10.dta` +
`logs\maxgame.log` to a crash) and `qa-uat\MANIFEST.json` (version, commit,
timestamp, command, sha256 of every artifact; the last 20 builds) are
refreshed on every run. `.gitignore` keeps only those two files tracked;
builds, saves and logs stay local.

`-SkipBuild` stages the binaries already in `-TargetDir`; `-SkipSmoke` skips
the `--help` run.

## pe-subsystem.ps1

PE subsystem check without `dumpbin`/`vcvars` (PowerShell 5.1):

```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\pe-subsystem.ps1 `
    -Path bin\release\max_app-1.0.0-windows-x86_64-ui\maxgame.exe -Expected 2
# PE: ...\maxgame.exe — PE32+ x64, Subsystem=2 (Windows GUI)
```

`Subsystem` lies in the Optional Header at offset `0x44` for both PE32 and
PE32+ (PE32+ has no `BaseOfData`, but `ImageBase` is wider — the offset does
not change); the absolute offset is `e_lfanew + 4 + 20 + 0x44 = e_lfanew + 0x5C`.
The script checks `MZ` and the `PE\0\0` signature, prints the machine and
`PE32(+)`, and with `-Expected 2|3` exits 1 on a mismatch. It is called by
`build-windows-ui.ps1` and `qa/tools/max-resources-viewer/build.ps1`
(expects 2 — GUI without a console).

## live-smoke.sh

See the script header; run details — `docs/development/release-checklist.md` §3.
The script does not pass `--handshake-patches`: the client itself switches to
the hash of `MAX.RES` only after `TP 03 GameData`, and the script checks
`data_hash=<hex>(64)` in the logs. On Git Bash run with `MSYS_NO_PATHCONV=1`
(otherwise `-w /src/...` turns into `C:/Program Files/Git/src/...`).
