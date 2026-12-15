# M.A.X. Rust client release checklist

> **The current version — pre-alpha `0.1.28a`** (the version reset
> 2026-11-28; the Cargo version `0.1.28-alpha`, do not raise it to `1.0` —
> owner decision). The sections below describe the past `1.1.0`/`1.0.0`
> slices and remain history.
>
> **The `0.1.28a` release is produced by the pipeline**
> `.github/workflows/release.yml` (stage 5): CHANGELOG bump → the `v0.1.28a`
> tag → the workflow builds and publishes the Windows NSIS, Linux
> tar.xz/AppImage and `SHA256SUMS`. The current procedure and the G5.1/G5.2
> gates — in the "0.1.28a — the release pipeline" section below.

Historical slice: **1.1.0** · slice date: **2026-11-16** · tag: **v1.1.0**
(not created — created by the release manager; the command is prepared in
§v1.1.0 below).

The document is an executable sequence: each item is either a command with the
expected result, or a manual check with a place for the evidence. The release
counts as shipped when **all** items of sections 1–9 are checked and the
section 10 artifacts are published.

> **The historical part.** Sections 0–10 and appendices A–D describe the
> **1.0.0** release (2026-11-15) and remain as evidence of the previous slice.
> For **1.1.0** the "v1.1.0 — final checklist" section (below) and the
> `bin/release/max_app-1.1.0-*` artifacts are current.

## 0.1.28a — the release pipeline (stage 5)

The release is built and published by one workflow
[`.github/workflows/release.yml`](../../.github/workflows/release.yml) on a
`v*` tag (a manual trigger — `workflow_dispatch` with the tag name); the
packages need not be built locally. The plan and the job composition —
`development/distro-installers.md` §F (stage 5). Sections 0–10 and appendices
A–D below are the history of the 1.0.0/1.1.0 slices; they are not executed in
this release.

| Job | What it does | Gate |
|---|---|---|
| `inventory` | `asset_inventory` over the oracle union twice → `data-inventory.json`; the tag/tree/version checks | G1 + G5.2 |
| `windows` | MSVC + vcpkg SDL3 (`build-windows-ui.ps1`) → `stage.ps1` (the client package) → `makensis` (`build-installer.ps1`) → `MAXGAME-0.1.28a-setup.exe` | G3 (`test-g3.ps1`) |
| `linux` | Docker (`linux/Dockerfile`, `build-distro.sh`) → `maxgame-0.1.28a-linux.tar.xz` + `MAXGAME-0.1.28a-x86_64.AppImage` | G4 (`gate-g4.sh`) |
| `publish` | a single `SHA256SUMS`, release notes from `CHANGELOG [0.1.28a]`, the GitHub Release, the published-asset checks | G5.1 |

The Windows package carries the client and the project assets only (no original
game data, no HD remaster): it is installed into a subfolder of the player's
original M.A.X. folder (`development/distro-installers.md` §D, owner decision
2026-12-12). The mandatory remaster (`target/remaster`) is not stored in git —
the Linux job builds it: `qa/tools/remaster-encode` (`sample` + `encode
--verify`, the `--locked` pin).

### Release order (bump CHANGELOG → tag → workflow)

- [ ] The version is unified: `game-client/Cargo.toml` — `0.1.28-alpha`;
      `max_app::version::DISPLAY_VERSION` — `0.1.28a`;
      `installer/scripts/build-installer.ps1` — `$Version = '0.1.28a'`;
      `CHANGELOG.md` — the `## [0.1.28a]` section with the date and contents.
      `Cargo.lock` is updated (`cargo check`) and committed.
- [ ] The client regression is green on the tagged commit (the link to G5.2):
      `bash cicd/ci.sh` (Docker, stages 1–5) and
      `.github/workflows/ci.yml` —
      `gh run list --commit <sha> --workflow ci.yml`.
- [ ] The oracles are untouched:
      `git status --short origins/max-original origins/max-cpp-port origins/max-original-dasm` — empty.
- [ ] The tree is clean: `git status --short` — empty (**G5.2**).
- [ ] The annotated tag and the publication:
      ```sh
      git tag -a v0.1.28a -m "M.A.X.: Beyond Rust Horizon 0.1.28a"
      git push origin v0.1.28a      # triggers release.yml
      gh run list --workflow release.yml --limit 1
      gh run watch <run-id>         # inventory → windows/linux → publish
      ```
- [ ] All jobs green: `inventory` (G1), `windows` (G3), `linux` (G4),
      `publish` (G5.1).
- [ ] The wiki gate is green (G5.3): the Snapshot is current, every link is
      live, every tombstone is accounted for.
- [ ] The release is published and verified:
      `gh release view v0.1.28a --json tagName,isPrerelease,assets`;
      `isPrerelease: true`, the assets include `MAXGAME-0.1.28a-setup.exe`,
      `max_app-*-windows-x86_64-ui.zip`, `maxgame-0.1.28a-linux.tar.xz`,
      `MAXGAME-0.1.28a-x86_64.AppImage`, `SHA256SUMS` and the gate reports.
- [ ] The signature is **not** enabled — a TODO stub (owner decision D4,
      `development/distro-installers.md` §E).

### Gate G5.1 — the full run on the tag

`publish` runs only after successful `inventory`/`windows`/`linux` (`needs`),
i.e. G1/G3/G4 are already green. Then:

- [ ] a single `SHA256SUMS` is built over the four distributions and verified
      with `sha256sum -c --strict` (exactly one `setup.exe`, one Windows zip,
      one Linux tar archive, one AppImage);
- [ ] the release notes are taken from `CHANGELOG [0.1.28a]` and attached to
      the release;
- [ ] the GitHub Release is created from the tag (`prerelease`), the assets
      and `SHA256SUMS` are actually published: `gh release view` + comparing
      the downloaded `SHA256SUMS` with the local one;
- [ ] the evidence is attached to the release: `inventory-report.json` (G1),
      `g3-result.json` (G3), `g4-summary.json` + `g4.log` (G4),
      `build-info.json`, `linux-staging-report.json`.

### Gate G5.2 — a tag only on a clean tree and a green regression

- [x] The workflow check is implemented: in `inventory` — the tag is annotated
  (`git cat-file -t` = `tag`), `git status --porcelain` is empty,
  `v<DISPLAY_VERSION>` matches the tag name, `build-installer.ps1` carries the
  same version; in `publish` the same tag/tree/version checks are repeated
  before publishing. On violation — the job fails before the build/publish.
- [ ] The regression after client changes (the link is fixed): before the
  tag, `ci.yml` (GitHub Actions) **and** `cicd/ci.sh` (the same run in
  Docker locally) are green on the tagged commit; `ci.yml`/`ci.sh` remain the
  only source of truth for the client's tests — `release.yml` does not
  duplicate them.
- [ ] The oracles are untouched (checked in `inventory` and in G3,
  `test-g3.ps1`).

### Gate G5.3 — the wiki gate

Runs **for a release**, not before every merge (`development/wiki-design.md`
§7.4, `development/wiki-design-migration.md` §7.3); routine merges run only
the automated checks of the weekly gate. Owner-roles — Release Engineer and
Technical Writer; the sign-off is recorded here.

- [ ] The Snapshot block on `Home`, `Dev-QA-and-CI`, `Dev-Release` and
      `Ref-Changelog` (decision AR-10; the implemented `SNAPSHOT_PAGES`)
      carries the released version and date and links the current `PLAN.md`
      sections.
- [ ] Every canon and wiki link is live: the `wiki-gate` job in `ci.yml` is
      green on the wiki commit the release points at, and the wiki default
      branch equals the pinned submodule commit.
- [ ] The tombstones are reviewed: every tombstone that outlived its
      one-release lifetime and whose inbound links are gone is deleted; every
      remaining one carries a date.

### Artifacts 0.1.28a

| File | Source | Gate |
|---|---|---|
| `MAXGAME-0.1.28a-setup.exe` | `build-installer.ps1` (NSIS 3.x, stock MUI2 pages; the client package, no original data/remaster) | G3 |
| `max_app-0.1.28-alpha-windows-x86_64-ui.zip` | `build-windows-ui.ps1` (the name — Cargo semver; the installer — the display version) | — |
| `maxgame-0.1.28a-linux.tar.xz` | `build-distro.sh` (the smaller of tar.gz/tar.xz) | G4 |
| `MAXGAME-0.1.28a-x86_64.AppImage` | `build-distro.sh` (appimagetool 1.9.1) | G4 |
| `SHA256SUMS` | `publish` (all four files) | G5.1 |

### Stage 5 limitations

- Signature/secrets are not enabled — a TODO stub (D4); integrity —
  `SHA256SUMS`.
- The duplicate version constants (`stage.ps1` in the report, `test-g3.ps1` in
  the default path, the image tag in `build-linux-distro.ps1`) must be updated
  manually on the next bump; the workflow checks only `DISPLAY_VERSION` and
  `build-installer.ps1` and passes the setup/reports by explicit paths.
- The Windows zip is the client directory without the installer; the full
  delivery — `setup.exe`.

## v1.1.0 — the final checklist (2026-11-16)

| # | Item | Command/evidence | Result |
|---|---|---|---|
| 1 | The workspace version | `grep -n 'version = "1.1.0"' game-client/Cargo.toml`; `Cargo.lock` updated by `cargo check` | done: `[workspace.package] version = "1.1.0"`, all 5 crates 1.1.0 |
| 2 | CHANGELOG | `CHANGELOG.md` | done: `[1.1.0] — 2026-11-16` + the contents since v1.0.0 (modes, visuals, production, saves, network, QA, rename, GUI-default) |
| 3 | Full CI | `bash cicd/ci.sh --smoke --smoke3 --turns 10` (Docker, stages 1–4) | done: P8 — `CI OK за 566 с` (`build/ci-p8.log`): tests 0 failed, QA/golden/soak PASS |
| 4 | game-client tests | stage 1/4 (`cargo check && cargo test`; `--features sound`; `--no-default-features`) | done: **0 failed**; added in P8: `researchmenu` 10, `helpmenu` 9, `ui` +3, `qa_driver` +1 (264 lib tests `max_app`, 14 `qa_driver`, 220 `max_core`, 86 `max_net`, 79 `max_render`) |
| 5 | QA scenarios | `qa_run`: sp-full, hs-2, visual-screens, victory, production, save-load, **upgrade**, **research**, edge-cases, **cargo-full**, **research-help** | done: all PASS; golden drift 0 |
| 6 | Golden of the new screens | `golden/cargo/`, `golden/upgrade/`, `golden/research/`, `golden/research-help/` (9: Help windows + `research-menu`) | done: 0 differing pixels |
| 7 | Soak/memory | `soak-100.qa` + `soak_headless --turns 120` (`MAX_TICK_PROFILE=1`) | done: PASS; the 60 Hz budget, RSS within the 64 MiB threshold |
| 8 | Live smoke 2×10 | `cicd/scripts/live-smoke.sh 10` | done: PASS — `turns=10`, `barrier_timeouts=0`, `data_hash=dd24703e(64)`, `state_checksum=0x7035` on both A/B |
| 9 | Live smoke 3×10 | `cicd/scripts/live-smoke-3.sh 10` | done: PASS, `пиров=2`, `barrier_timeouts=0`, CRC `0x34D5` on the three clients |
| 10 | The Windows game build | `powershell -File cicd\scripts\build-windows-ui.ps1` | done: `bin/release/max_app-1.1.0-windows-x86_64-ui/` (2026-11-19, X-FER + storages): `max-brh.exe` 6 612 480 B, sha256 `3a7994d531a2d469f2de6b89e26a89ce5e3250b3ae0eae81144bd4fa8e96bce9`; the zip sha256 `d4cc8be4ddb2b4b1cef6cf0744ef8630aeae87742b8498f6a23c2f74858abcb3`; PE Subsystem=2 (GUI), MSVC + vcpkg SDL3 3.4.20, sound; `--help` OK |
| 11 | The Windows console client build | `powershell -File cicd\scripts\build-windows-console.ps1` (native MSVC) | done: `bin/release/max_app-1.1.0-windows-x86_64/` (2026-11-21, rebuilt natively): `max-brh.exe` 4 433 408 B, sha256 `2a36cd6e13e5e590778a98bea77015722ea9e62d7d6b6e6aa27112dc10a9807d`; the zip 1 807 530 B, sha256 `f5388c39c52c6d2a069f4bfdc6087cba8efa323e3e98d96207305542069f06f1`; PE Subsystem=3 (console); `--help` and `--demo SAVE1.CAM --turns 1` (`state_digest=0x733D`) — natively, without wine |
| 12 | Linux | `bash release.sh` (rust:1.94.0-bookworm, `sdl-from-source,sound`) | partially done: the Windows builds (UI and headless) were rebuilt; the 1.1.0 Linux bundle stays the previous one (X-FER/storages are not in it) |
| 13 | SHA256SUMS | `release/*/SHA256SUMS`, `*.zip.sha256`, `*.tar.gz.sha256` | done: the Windows builds (UI and headless) were rebuilt (sha256 in rows 10–11); Linux — the previous `*.tar.gz.sha256` |
| 14 | Documentation | `README.md`, `game-client/README.md`, `docs/development/build.md`, `docs/analysis/visual-1to1-status.md` §29–30, `qa/suite/README.md` | done: version 1.1.0, X-FER (`TransferMenu`/`ProcessOrderTransfer`) and the complex storages, the QA matrix: 193 done / 16 deferred |
| 15 | The oracles are untouched | `git status --short origins/max-cpp-port origins/max-original origins/max-original-dasm` | checked: empty (the C++ port and the original unchanged) |
| 16 | The tag | `git tag -l 'v1.1.0'` | checked: empty — **not created** per instruction; the command: `bash release.sh --tag` (a clean tree) |

**Residual 1.1.0 limitations** (do not block the release, reflected in QA as
`not planned` with the "deferred" status): spectator (needs server support for
`TEAM_TYPE_SPECTATOR`), a full Rust+C++ mixed session (the headless `src/`
supports only `--server`), auto-scaling on non-100 % DPI and 4K (item 1.4.2:
the code and gates exist, live checks — `analysis/render-modern-systems.md`),
end-to-end combat/defeat in QA (no damage command), MXLS loading (the full
path — V70), packet 09 (team gold) over the network — upgrades go via packet
10.

**P7 (the pre-landing `CargoMenu`)** added the full mobilization screen:
`I_*` icons in the lists, the gold bar and the cargo slider, the full purchase
list (15 types), the upgrade mode (62 types by default, filters, upgrades of
up to 8 attributes), the `tools/cargo_vectors` C++ vectors (0 discrepancies),
the `cargo-full.qa` QA scenario and the `golden/cargo/` golden set. Finished:
the `P_*` portrait 300×240 1:1 (big image, the window palette, the 280×240
window), unit descriptions (`GetDescription()` → `SC_UNITS` + `language.json`,
93 entries in `data/cargo_unit_data.json`), the `UnitStats_DrawStats` table
with the `I_*` pip grid, the upgrade delta and red lines; the second
tower/gun frame of the icons (`D_*` → `angle_offsets[2] >> divisor`) and its
separate frame on the map/HUD/in the upgrades menu. Residual CargoMenu
differences: 24 service types have no description in the original either
(unreachable in `CargoMenu`); `Help` opens the `CARGO_SETUP` (`HELPFRAM`)
window, like the other `?`/`Help` buttons (P8).

**P8 (ResearchMenu + Help screens)** closed the last visual gaps:
`ResearchMenu` (`RSRCHPIC`, 8 topics, center distribution, `R`) and the
`HELPFRAM` window for `OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP`/
`CARGO_SETUP` (+`RESEARCH_SETUP`/`UPGRADES_SETUP`/`GAME_SCREEN_SETUP`+`Keys`);
the texts — `data/help.json` (32 sections, 661 entries). QA `research-help.qa`,
9 golden `golden/research-help/`, the `research …`/`help …` commands and the
`research-menu`/`research-alloc`/`help-section`/`help-row` checks. Difference:
the window shows the whole section text, not the paragraph under the cursor
(the C++ help mode); packet 09 is not sent, sounds are not played.

---


Legend:

- `[ ]` — unchecked; `[x]` — checked; `[!]` — a deliberate exception with a
  reason (write it next to it).
- `$ROOT` — the repository root (the directory with `game-client/`, `assets/`,
  `origins/max-original/`).

## 0. Prerequisites and data

- [ ] Docker with Linux containers (`docker info`), the image
      `rust:1.94.0-bookworm` is available (or `RUST_IMAGE` points to it).
- [ ] The original game's data in place: `origins/max-original/MAX.RES`,
      `origins/max-original/COLOR.PAL`, `assets/PATCHES.RES`, the sounds
      `origins/max-original/*.SPW`, the maps `*.WRL` (or `--world-dir`).
- [ ] ~~For live-smoke: the built `max-brh-server/target/release/horizon` and
      the C++ headless `bin/linux-server-template/max-port`.~~ N/A: the
      dedicated server is suspended (owner decision 2026-12-05), the
      live-smoke scripts are removed from the tree.
- [ ] For the Windows builds (§6 and §6.1): a **Windows host** with VS (the
      "Desktop development with C++" workload: MSVC + Windows SDK + CMake) and
      Rust 1.94.0 (`x86_64-pc-windows-msvc`) — the headless and UI builds are
      made by the native MSVC build; Docker/mingw for Windows are not needed.
      On the current host all of this is already installed (see the table in
      §6.1); MSVC is installed only by the VS installer and requires
      administrator rights.
- [ ] For the UI build (§6.1) additionally: vcpkg with `sdl3:x64-windows`.
- [ ] ~~For the human scenario: a Linux host with SDL3 and an audio device, or
      a Windows host (see §6.1), plus a running Horizon + headless.~~ N/A: the
      server is suspended; a local match runs without a server (see §4).
- [ ] No uncommitted changes in the oracles: `origins/max-cpp-port/`, `origins/max-original/`,
      `origins/max-original-dasm/` (a release does not change them).

## 1. Version freeze

- [ ] `git status --short` — the working tree is clean (except `release/`, it
      is in `.gitignore`).
- [ ] The `game-client` workspace version = `1.0.0`:

      grep -n 'version = "1.0.0"' game-client/Cargo.toml
      grep -rn 'version.workspace = true' game-client/crates/*/Cargo.toml

  Expected: `[workspace.package] version = "1.0.0"`; all five crates
  (`max_core`, `max_net`, `max_assets`, `max_render`, `max_app`) inherit it
  and do not override `version`.
- [ ] `game-client/Cargo.lock` is updated (`cargo check` changes the local package
      versions to 1.0.0); committed together with the release.
- [ ] `CHANGELOG.md` contains the `[1.0.0]` section with the date and the
      limitations.
- [ ] `LICENSE` (GPL-3.0-or-later) is in place; license references exist in
      `CHANGELOG.md` and `release/…/README.txt`.

## 2. Automatic checks

All commands — via Docker, so as not to depend on the host toolchain:

```sh
# 2.1 The base game-client tests. default max_app = ["sdl-from-source", "sound"]:
# SDL 3.5.0 builds from source via CMake, so the X11/Wayland/ALSA/GL/KMSDRM/dbus/udev dev
# headers are needed, and the tests need LD_LIBRARY_PATH pointing at
# target/debug (where sdl3-sys puts libSDL3.so.0).
docker run --rm -v "$ROOT:/src" -w /src/game-client rust:1.94.0-bookworm \
  bash -c 'apt-get update -qq && apt-get install -y -qq gcc g++ cmake pkg-config libasound2-dev libx11-dev libxext-dev libxrender-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxss-dev libxtst-dev libxfixes-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev wayland-protocols libdecor-0-dev libegl-dev libgles-dev libgl-dev libgbm-dev libdrm-dev libdbus-1-dev libudev-dev >/dev/null && export LD_LIBRARY_PATH=/src/game-client/target/debug && cargo check && cargo test'

# 2.2 Sound: the WAV decoder + rodio behind the sound feature (libasound2-dev
# needed; the default GUI features stay on)
docker run --rm -v "$ROOT:/src" -w /src/game-client rust:1.94.0-bookworm \
  bash -c 'apt-get update -qq && apt-get install -y -qq gcc g++ cmake pkg-config libasound2-dev libx11-dev libxext-dev libxrender-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxss-dev libxtst-dev libxfixes-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev wayland-protocols libdecor-0-dev libegl-dev libgles-dev libgl-dev libgbm-dev libdrm-dev libdbus-1-dev libudev-dev >/dev/null && export LD_LIBRARY_PATH=/src/game-client/target/debug && cargo check --features sound && cargo test --features sound'

# 2.3 The headless path (--no-default-features): SDL is not pulled in either
# at build or at runtime — this is how the Windows console client build, QA
# and server artifacts are built; this run also checks the cfg branches of
# main.rs without the sdl feature.
docker run --rm -v "$ROOT:/src" -w /src/game-client rust:1.94.0-bookworm \
  bash -c 'apt-get update -qq && apt-get install -y -qq gcc g++ cmake pkg-config >/dev/null && cargo test --no-default-features'

# 2.4 Horizon — suspended (owner decision 2026-12-05); the code and the
#     Dockerfile are removed from the tree, the step is not performed
#     (historical, the history — in git).

# 2.5 The full local CI (2.1 + QA scenarios/references; with --smoke adds §3)
bash cicd/ci.sh

# 2.6 QA layers 2–3 manually (the same as ci.sh stage 3/3; details —
#     qa/scripts/README.md)
#     the examples run with --no-default-features: the QA driver does not
#     need a window; the scenarios/references live in ../qa/ (the
#     working directory — /src/game-client)
docker run --rm -v "$ROOT:/src" -w /src/game-client rust:1.94.0-bookworm bash -c '
  set -e
  apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null
  rm -rf ../qa/out
  cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp-full
  cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/hs-2.qa ../qa/out/hs-2
  cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/visual-screens.qa ../qa/out/visual-screens
  cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/victory.qa ../qa/out/victory
  cargo run -q -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden'
```

- [ ] 2.1 `cargo check` and `cargo test` — green, 0 failed (the default
  features = GUI + sound: SDL 3.5.0 builds from source via CMake; the tests run
  with `LD_LIBRARY_PATH=target/debug`).
  Evidence (the previous run, when SDL was not default): **705 tests,
  0 failed**, `cargo check` — 0 errors and 0 warnings (2026-11-15,
  `rust:1.94.0-bookworm`); M-SP 14 in `tests/local_sp.rs`, start phases 10 in
  `tests/start_phases.rs`, M-HS 13 in `tests/hot_seat.rs`, M-NET 7 in
  `net.rs`. The rerun with the default features: ____________________________
- [ ] 2.2 `--features sound` — `check` and `test` are green. The test
      `max_assets::wav::tests::parses_real_kbuy0_spw` passes on the real
      `KBUY0.SPW`; `all_real_spw_files_are_pcm16_22050_mono` checks all 272
      files (`cargo test -p max_assets wav::`).
  Evidence: ______________________
- [x] 2.3 The headless path (`--no-default-features`) — green `cargo test`
  (the build with SDL, now default, is checked in 2.1, the window — §4).
  Evidence: SDL3 3.4.20 (the `sdl3-src` package version at the time) builds
  from source without system SDL3 and vcpkg —
  0 errors (Linux, the full X11/ALSA dev set, 2026-11-15, `max_app` with
  `frame_scale`/`SdlWindow::new_scaled`/`window_to_frame`); the log
  `build/cargo-docker-ef-sdl-final.log` (at the time
  `--features sdl-from-source` was checked — now both `sdl-from-source` and
  `sound` are default).
- [ ] 2.4 ~~Horizon: `cargo test --workspace` — green~~ N/A: the server is
      suspended (2026-12-05), the code is removed from the tree.
  Evidence: ______________________
- [ ] 2.5 `bash cicd/ci.sh` — `CI OK` in reasonable time.
  Evidence: ______________________
- [x] 2.6 QA layers 2–3 (`qa/scripts/`): the `sp-full`, `hs-2`,
      `visual-screens`, `victory` scenarios — PASS, golden frames without
      drift (threshold: 1 % of pixels with Δ>30). Evidence: 2026-11-15,
      `rust:1.94.0-bookworm`; `qa/out/*/log.txt` (`RESULT: PASS`),
      `qa_golden_check: сверено 10 кадров (980 КиБ эталонов)` — 0 drift; a
      rerun of `visual-screens.qa` gives 0 differing pixels;
      `cargo test -p max_app --test qa_driver` — 11 tests, 0 failed (P4: the
      `mem` command, the `soak-100.qa` structure, the `edge-cases.qa` run).
- [x] 2.7 The golden references are visually verified (each `diff-*.png`
      after a deliberate render change is explained and committed together
      with it).
  Evidence: 2026-11-15 — updated `players.png` (the clan emblems now with
  anchor 41,40 — checked against a frame of the C++ port), `game.png` (the AI
  picks the point itself → the resource markers are placed differently;
  148 px, 0.05 %) and `winloss.png` (32 px, 0.01 % — the match's small
  statistics), added `mobilize.png` and `landing.png` (new start-phase
  screens).
- [x] 2.8 M-SP start phases: `sp-full.qa` goes through mobilization and
      landing-point selection; `hs-2.qa` — the phases for GREEN and RED in
      turn (the C++ GRAY→RED order); `cargo test -p max_app --test
      start_phases` — 10 tests (point → base, purchases → composition/
      credits, AI points, the old path without phases).
  Evidence: 2026-11-15, `rust:1.94.0-bookworm`; the
  `qa/out/*/mobilize.png`, `landing.png` frames; golden `players.png`
  updated after the clan-emblems fix (anchor 41,40), the `?` mark checked
  against a frame of the C++ port itself (Alt+C) — a match.
- [x] 2.9 **Soak and P4 performance** (the nightly/release gate): `ci.sh`
      stage 4/4 — `soak-100.qa` (100 turns human+AI, `MAX_TICK_PROFILE=1`) and
      `soak_headless --turns 120` (AI×AI); stage 3/4 additionally runs
      `edge-cases.qa` (repeated clicks/unicode/restart). Criteria: the match
      reaches the end, memory without linear growth, the frame fits the 60 Hz
      budget (16.67 ms).
  Evidence: 2026-11-16, `rust:1.94.0-bookworm`, the debug CI build:
  * `soak-100.qa` — **PASS**, 100 turns, 12 208 frames, the V70 save
    157 921 B; RSS 54 696 → 60 944 KiB (**+6.1 MiB**, a plateau after the
    20th turn — allocator warm-up, not linear growth); `PROFILE`: the average
    frame **289 µs**, max **15.69 ms**, frames longer than 16.67 ms — **0**;
    `finish_turn` on turn 100 **23.7 µs** (avg 23.6 µs, max 56.6 µs, turn 48).
  * `soak_headless` (debug) — **PASS**, 120/120 turns, 362 502 frames, 21.8 s,
    avg turn 181.7 ms; RSS 53 548 → 53 708 KiB (**+160 KiB**, peak 53 884);
    the average frame 59.9 µs; one scheduling spike of 121.9 ms (1 frame out
    of 362 502 — not computation).
  * `soak_headless` **`--release`** — **PASS**, 120/120 turns, 362 502 frames,
    2.47 s, avg turn 20.6 ms; RSS 51 544 → 51 824 KiB (**+280 KiB**); the
    average frame **6.76 µs**, max 5.21 ms, frames longer than the 60 Hz
    budget — **0**; `finish_turn` avg 58 µs, max 5.19 ms (turn 24), on the
    120th 9.4 µs.
  * `edge-cases.qa` — **PASS**, 125 frames, 8 snapshots, no panics.
  * Logs: `qa/out/soak-100/log.txt`,
    `qa/out/soak-headless/soak.txt`,
    `qa/out/edge-cases/log.txt`.
  The rerun before the tag (after the last code changes): __________.
- [ ] 2.10 **UI smoke — the local `ui` profile**: `cargo nextest run --profile
      ui` (the `max_app` UI modules plus the `tests/ui` category; the profile is
      local-only, its content already runs in CI's `report` lane —
      `docs/qa/test-infrastructure-design.md` §5.3.4/D5).
  Criteria: green on a workstation with SDL3 and the local asset data; the
  `tests/ui` ignored gate (`local_ui_loop_is_the_ui_nextest_profile`) is listed
  as skipped with its reason.
  Evidence: ______________________

## 3. Smoke on the real bench: 2 clients × 10 turns — historical

> The section is the historical record of the 2026-11-15 run. The dedicated
> server is suspended (owner decision 2026-12-05), `live-smoke.sh` and the
> Horizon rig are removed from the tree; the active network smoke is
> `host-smoke.sh`/`.ps1` (`cicd/scripts/README.md`).

~~The script: `cicd/scripts/live-smoke.sh` (Docker: Horizon + the C++
headless + two Rust clients in a shared network namespace).~~

```sh
# historical (the script was removed together with the server):
# MSYS_NO_PATHCONV=1 bash cicd/scripts/live-smoke.sh 10
# bash cicd/ci.sh --smoke --turns 10
```

The script does **not** pass `--handshake-patches`: the client itself tries
the full `data_hash`, receives `TP 03 GameData` and reconnects with the
`MAX.RES`-only hash, and the script checks `data_hash=<hex>(64)` and the
absence of `Session failed` in the logs.

- [x] Horizon came up (`horizon-live` healthy), `horizon_probe` created the
      game, `GAME_ID` is non-empty. _(2026-11-15:
      `83621ef3-6153-4da7-9b0b-ca05320ee2c5`)_
- [x] Both clients (`client-a`, `client-b`) finished with exit 0, the logs
      `build/smoke-logs/a.log` and `b.log` contain no panics/timeouts.
      _(2026-11-15)_
- [x] Both clients' logs show the same CRC barriers (`45`) on every turn;
      there are no divergences (desyncs). _(2026-11-15: `state_checksum=0x7035`
      on both, `barrier_timeouts=0`)_
- [x] ≥ 10 turns are played; `turns_finished`/`ticks` in the report match the
      expectation. _(2026-11-15: `turns=10`, `ticks=10`, `join_attempts=1`,
      `data_hash=dd24703e(64)` on A and B — the fallback worked)_
- [x] The script is reproducible: a rerun gives the same result (not
      necessarily the same CRC across different seeds, but no desync within a
      match). _(2026-11-15: two runs — `83621ef3-…` and `87b1c4dc-…`; both
      10 turns, `data_hash=dd24703e(64)`, `barrier_timeouts=0`)_

Evidence (date, GAME_ID, log tails): 2026-11-15,
`GAME_ID=87b1c4dc-9e71-4256-b4b0-39b475c7c44e` (rerun: `83621ef3-…`),
`build/live-smoke-mnet-final.log` (+ `build/live-smoke-mnet.log`),
`build/smoke-logs/a.log`/`b.log`; both clients
`handshake=true lobby=true turns=10 barrier_timeouts=0`, the fallback
data_hash confirmed (`live-smoke: fallback data_hash (MAX.RES-only)
подтверждён`).

### 3.1 P5: three clients and Rust+C++

```sh
bash cicd/scripts/live-smoke-3.sh 5
bash cicd/scripts/live-smoke-mixed.sh 5
```

- [x] `live-smoke-3.sh`: 3 Rust clients (RED/GREEN/BLUE), `--min-players 3`;
      `пиров=2`, relay 00 from the two others to each team, 00/52/54/45
      passed, `barrier_timeouts=0`, `state_checksum` matched on all.
      _(2026-11-16: 3×10 — PASS, `0x34D5` on all three; the logs
      `build/smoke-logs/live3-*.log`)_
- [x] `live-smoke-mixed.sh`: Rust×2 ×10, CRC `0x7035`, the C++ server without
      `Desync check failed`. _(2026-11-16: PARTIAL PASS)_
- [ ] A full Rust-client + C++-client mixed session: **blocker** — the
      headless `src/` supports only `--server`, the GUI client needs X11 and
      manual input (`src/main.cpp`). See
      `docs/architecture/client/protocol.md` §9/§12.
- [x] The reconnect state: an in-process 3-client mock test (B offline →
      resume-54 → CRC/turn converge); the real pause/proxy smoke is not
      automated. The limits — `protocol.md` §9.2.

## 4. The human scenario M4 (SDL, mouse)

Runs on a machine with SDL3 and (for sound) an audio device. The network
steps required the dedicated server (see `docs/architecture/server/`,
historical): the server is suspended 2026-12-05, its files are removed from
the tree. A local match (hot-seat) runs without a server.

```sh
# the client from source: GUI — default (SDL3 from source, cmake needed)
cargo run -p max_app -- --turn-wait 60
# with sound:
cargo run -p max_app --features sound -- --turn-wait 60
```

`--turn-wait 60` is mandatory for interactive play: without it the network
loop closes the turn right after the tick (~16 ms) and clicks do not make it
into the match — that mode is for headless/live-smoke. **No workaround flags
are needed (the M-NET refinements):** if the headless server's data directory
has no `PATCHES.RES`, the client itself reconnects after `TP 03 GameData`
with the `MAX.RES`-only hash; while the session initializes for 10–15 s,
`SessionHandle::start` retries with backoff (the status
`Session warming up — attempt N/M`), so `Create game` leads straight into the
match. `--handshake-patches <file>` stays an explicit override (one hash
variant, no fallback) — needed only for a non-standard bench. Details —
`max_app/README.md`, the "Network match in a window" section.

Steps (all mouse-only, except entering the game name):

- [ ] The main menu: the original buttons `New Game`, `Load Game`,
      `Multiplayer Game`, `Setup`, `Introduction`, `Credits`, `Exit` are
      visible on the `MAINPIC` background (`BLANK_*`/`SBLNK_*` buttons, GNW
      `FONT1` labels); clicking `New Game`/`Multiplayer Game`/`Exit` works
      (with sound — the `KBUY0` click is audible if built with `sound`); the
      other buttons print the "screen is not ported yet" status.
- [ ] Create game: the form on `PLANETSE`, the large picture of the selected
      planet (26,98), the **8×3 planet grid** (the `SNOW_PIC + world/6`
      picture + the name under it; the numeric World field stays a fallback),
      the 3×2 fields, the `Random`/`Cancel`/`?`/`Done` buttons (`MNUBTN4/5/6`)
      at y=438; Enter/`Done` creates the game.
- [ ] Window scaling: with `--scale 2` the window is 1280×960, the picture is
      integer-upscaled (each pixel 2×2, no blur), clicking `New Game` in the
      window opens the form (reverse coordinate mapping); the window is
      resizable, on a non-multiple size — black margins.
- [ ] The game is created in Horizon (the log `Created "<name>" (<id>)`), the
      client entered the session; the map, HUD, minimap, resources are
      visible.
- [ ] The minimap: the **resource markers** are visible
      (`RAWMSK*`/`FUELMK*`/`GOLDMK*`, not dots), the **FOV mask** (unexplored
      cells are darker), the red **camera frame**, the unit dots; the `2x`
      button enlarges the area around the center, `TNT` leaves only the
      firing units; a minimap click centers the camera (in 1x and 2x).
- [ ] The mouse cursor: over the menu/panel — `HANDPTR`, over the map without
      a selection — `MAP_PTR`, over an own unit — `FRND_PTR`, over an enemy —
      `ENMY_PTR`, when ordering — `UNIT_GO`/`UNIT_NGO` (SDL; the window is
      enabled in the default build).
- [ ] LMB on an own unit — selection, the unit panel fills in.
- [ ] LMB on an enemy with an own unit selected — the attack order (packet
      08), the log shows `Attack: …`.
- [ ] RMB on a free cell — the route preview and the move order (packet 38),
      the unit moves; RMB on a unit/Esc — cancel.
- [ ] End Turn finishes the turn (06+52/45), the next one begins; the turn
      timer works.
- [ ] Chat: Enter/T, typing, Enter — the message is sent (packet 18) and
      visible in the log; Esc — cancel.
- [ ] A match against the AI runs until the victory/defeat screen; the HUD
      shows the result, the game does not exit abnormally.
- [ ] Menu → exit the session → the main menu; re-entering the game works.
- [ ] Closing the window/Esc — a correct process exit (exit 0).

Evidence (screenshots/log, date, OS): ______________________

### 4.1. Hot-seat (M-HS) interactively, without the network

A local match, no server needed (`cargo run -p max_app` — GUI by default,
`--ui` — an alias).

- [ ] Main menu → `Multiplayer Game` → the `Multiplayer Menu` screen (the
      `MAINPIC` background, the title (236,145), five large `BLANK_*` buttons
      and `Cancel` `SBLNK_*`); the `Hot Seat Game` button opens the setup.
- [ ] The team screen is titled `Hot Seat Menu`; by default RED — `Human`,
      GREEN — `Human`, BLUE/GRAY — `None`; clicking `Human` on BLUE adds a
      third human (RED's flag is **not** cleared).
- [ ] `Done` with one human — the message `There must be at least two human
      players to begin a hot seat game.`; with two or more — the match
      starts.
- [ ] The first frame of the match — over the map the modal `HELPFRAM` window
      with the text `Red Team:` / `Begin turn.` and the `OK` button (position
      (253,126), the button (373,319)); clicks on the map/panels are ignored,
      the turn timer is stopped.
- [ ] Enter / Esc / a click on `OK` closes the window; the turn timer starts.
- [ ] Input works only for the active team: a click on another team's unit
      does not select it, an order to another team is not sent; `End Turn`
      passes the turn to the next human and shows the window again
      (`Green Team:` etc.).
- [ ] If the mix contains a computer, its turn plays itself (without the
      window), after which the window is shown to the next human.
- [ ] The `Turn Limit` timer applies to each human team separately and closes
      the turn by itself.
- [ ] The match reaches the victory/defeat screen without abnormal exits.

Evidence: `build/hs-players.png`, `build/hs-turn.png`, `build/hs-game.png`,
`build/hs-ai.png`; date/OS: ______________________

## 5. The Linux build

`release.sh` builds the **interactive** build in Docker with
`--no-default-features --features sdl-from-source,sound` (the decision is
fixed here: the release Linux client — with a window and sound; the
explicitly listed features plus `--no-default-features`, so the default set
is not added; the console client build for servers —
`bash release.sh --features ''`, i.e.
`cargo build --release -p max_app --no-default-features`). The script puts
everything into `bin/release/max_app-<version>-linux-x86_64/` and `.tar.gz`.

```sh
bash release.sh --dry-run     # what will be built and where, without starting Docker
bash release.sh               # the real build + packaging
# then (after checking the artifacts):
bash release.sh --tag         # the build + the annotated tag v1.0.0
```

- [ ] `bash release.sh --dry-run` exits 0 and prints the build command, the
      file list and the `release/…` path.
- [ ] `bash release.sh` exits 0; `release/` contains the directory and the
      `.tar.gz`.
- [ ] In the directory: `maxgame`, `run.sh`, `README.txt`, `CHANGELOG.md`,
      `LICENSE`, `SHA256SUMS` and `lib/` (if SDL3 is not static).
- [ ] `ldd release/…/maxgame` with `LD_LIBRARY_PATH=release/…/lib` contains
      no `not found`; `libSDL3.so.0` is in `lib/` (or linked statically).
- [ ] `release/…/maxgame --help` via `run.sh` runs on a clean Linux host (or
      in `ubuntu:24.04` with `libasound2`) and prints the help: the raw
      `maxgame` requires `LD_LIBRARY_PATH=…/lib`, which `run.sh` sets.
- [ ] `release/…/run.sh --demo origins/max-original/SAVE1.CAM --turns 1` prints the
      digest (`ticks=1 … units=312`), exit 0 — the real binary's headless
      path.
- [ ] `release/…/run.sh` (no flags) opens the window and handles clicks (on a
      host with a display and sound); without a display — a clear SDL error,
      not a panic. `run.sh --ui` is a compatible alias.
- [ ] `sha256sum -c release/…/SHA256SUMS` — all files `OK`.
- [ ] `tar -tzf bin/release/max_app-1.0.0-linux-x86_64.tar.gz` contains the
      same set of files (no extraneous files/`target`).

Evidence (size, sha256, date): ______________________

### 5.1. Runtime dependencies of the Linux artifact

- `libasound2` (ALSA) — for the `sound` feature; without it the client will
  not start, so sound is enabled in the release deliberately. For headless
  builds sound is not enabled.
- `libSDL3.so.0` — from `lib/` next to the binary (`run.sh` adds
  `LD_LIBRARY_PATH`); system SDL3 is not required.
- X11/Wayland — for the window; the headless modes (`--demo`, `--new-game`,
  `--connect` without `--sdl`) work without a display.

## 6. Windows x64: the headless and UI builds by the native MSVC build

Both Windows builds are made **on a Windows host with the MSVC toolchain**;
Docker, mingw-w64 and wine are no longer used for Windows (the
`x86_64-pc-windows-gnu` cross-build in the container was removed together
with `cicd/scripts/build-windows.sh`). The console client build —
this section, the script `cicd/scripts/build-windows-console.ps1`
(the description — `cicd/scripts/README.md`); the game build — §6.1
(`build-windows-ui.ps1`).

The terms (console client build, game build, native MSVC build) — in
`docs/development/build.md`, the "Terms (build and artifacts)"
section.

The **headless** variant is built (`--no-default-features`: no `sdl*`, no
`sound`) — it covers `--demo`, `--new-game` and `--connect` (the Horizon gRPC
+ ENet headless loop). The SDL3 window and sound are not in this binary: they
are built as the separate §6.1 artifact (vcpkg + the `sound` feature).

```powershell
# the Windows host: VS (MSVC + Windows SDK) and Rust 1.94.0 are already installed
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1
# only build and check, without packaging:
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1 -NoPackage
# without the game data (skip --help/--demo):
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1 -SkipSmoke
```

The script finds VS via `vswhere`, sets up the `vcvars64.bat` environment,
sets `CARGO_TARGET_DIR=<repo>\bin\target-console` and runs (the default
target is the native `x86_64-pc-windows-msvc`, without `--target`):

```sh
cargo build --release --locked -p max_app --no-default-features
```

Artifacts:

```
bin/release/max_app-<ver>-windows-x86_64/            maxgame.exe, README.txt (the native
                                                 MSVC build, dependencies), LICENSE,
                                                 CHANGELOG.md, SHA256SUMS
bin/release/max_app-<ver>-windows-x86_64.zip         the directory archive
bin/release/max_app-<ver>-windows-x86_64.zip.sha256  the archive's sha256
```

- [x] **The native MSVC build (2026-11-21)**: `build-windows-console.ps1` →
      `bin/release/max_app-1.1.0-windows-x86_64/`; `max-brh.exe`
      **4 433 408 B**, sha256
      `2a36cd6e13e5e590778a98bea77015722ea9e62d7d6b6e6aa27112dc10a9807d`;
      the zip **1 807 530 B**, sha256
      `f5388c39c52c6d2a069f4bfdc6087cba8efa323e3e98d96207305542069f06f1`;
      Docker/mingw/wine were not used.
- [x] The PE header: `PE32+ x64`, the first bytes `MZ`; the build passed
      without code edits — `max_net/build.rs` already selects the platform
      ENet file by `CARGO_CFG_TARGET_OS`, `tonic` is wired without
      `default-features` (`router,transport,codegen`; TLS is the opt-in `tls`
      feature). _(2026-11-21)_
- [x] The PE subsystem — **Console (Subsystem=3)**; the check is built into
      `cicd/scripts/build-windows-console.ps1` (the console client
      build must not be GUI, otherwise `--help`/`--demo` lose stdout in the
      terminal/CI). _(2026-11-21)_
- [x] Imports (`dumpbin /dependents`, `build/msvc-console/imports.txt`):
      `KERNEL32`, `ws2_32`, `WINMM`, `ntdll`, `bcryptprimitives`,
      `api-ms-win-core-synch-l1-2-0`, `api-ms-win-crt-*`, `VCRUNTIME140.dll` —
      no mingw runtime (`libgcc_s_seh-1.dll`/`libwinpthread-1.dll`) and no
      `SDL3.dll`. The only non-system dependency is `vcruntime140.dll`
      (Visual C++ Redistributable 2015-2022 x64), which is stated in the
      archive's `README.txt`. _(2026-11-21)_
- [x] `max-brh.exe --help` and `max-brh.exe --demo origins\max-original\SAVE1.CAM
      --turns 1` — **natively on the host** (not wine): the help prints
      (`ИСПОЛЬЗОВАНИЕ`, rc=0), the demo gives
      `ticks=1 … units=312 state_digest=0x733D state_checksum=0x408A`, rc=0;
      the log — `build/smoke-logs/windows-msvc-console-smoke.log`.
      _(2026-11-21)_
- [x] `bin/release/max_app-1.1.0-windows-x86_64/` contains `max-brh.exe`,
      `README.txt`, `LICENSE`, `CHANGELOG.md`, `SHA256SUMS`; next to it the
      `.zip` + `.zip.sha256`; the hashes in `SHA256SUMS` match the files.
      _(2026-11-21; the exe sha256 depends on the PE link timestamp, and the
      zip — on the file mtimes: on a rebuild they change; the `SHA256SUMS`
      and the `.zip.sha256` inside the archive itself are verified)_
- [ ] `--connect HOST:8082 --join GAME_ID` with this exe against a running
      Horizon (the gRPC+ENet headless loop in the Windows binary).
- [ ] `--new-game` with this exe (a frame in PPM) — a visual check on the
      Windows host.

> **History (before 2026-11-21).** Windows headless was built by the
> `x86_64-pc-windows-gnu` (mingw-w64) cross-compilation in the
> `rust:1.94.0-bookworm` container, the checks ran under wine 8.0 (it lacks
> `bcryptprimitives.dll`, so a test `ProcessPrng` shim was provided). The
> evidence of those runs — in `CHANGELOG.md` and
> `docs/analysis/visual-1to1-status.md`; the script
> `cicd/scripts/build-windows.sh` is removed, the artifacts rebuilt
> natively.

### 6.1. The game build: the SDL3 window and sound (Windows host)

The script: `cicd/scripts/build-windows-ui.ps1` (PowerShell 5.1+, no
admin rights). It finds VS itself via `vswhere`, vcpkg with
`sdl3:x64-windows`, sets up the `vcvars64` environment and builds

```sh
cargo build --release --locked -p max_app --no-default-features --features sdl-vcpkg,sound
```

```powershell
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1
# only build, without packaging:
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1 -NoPackage
```

Artifacts: `bin/release/max_app-1.0.0-windows-x86_64-ui/` (`max-brh.exe`,
`SDL3.dll`, `README.txt`, `LICENSE`, `CHANGELOG.md`, `SHA256SUMS`) and
`bin/release/max_app-1.0.0-windows-x86_64-ui.zip` + `.zip.sha256`. The build
runs in `bin/target/` (`CARGO_TARGET_DIR`) so as not to mix with the
`game-client/target/` Linux/Docker artifacts; the §6 console client build uses
`bin/target-console/`.

> Note: since default `sdl-from-source` appeared, the script and the manual
> command build with `--no-default-features` — otherwise the CMake SDL3 build
> would be added to `sdl-vcpkg`. The records below are historical (at the
> time SDL was not in default); the artifact results do not change: the
> archive gets `SDL3.dll` from vcpkg.

The toolchain on this host is **already installed** (everything except VS
installs without admin rights):

| Component | Where | How verified |
|---|---|---|
| Visual Studio Community 2026 (MSVC 14.51, Windows SDK 10.0.26100, CMake) | `D:\Program Files\Microsoft Visual Studio\18\Community`, SDK `D:\Windows Kits\10` | `vswhere -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64` → the path; `cl.exe`, `link.exe`, `vcvars64.bat`, `kernel32.lib` in place |
| Rust 1.94.0 + the `x86_64-pc-windows-msvc` target | `%USERPROFILE%\.cargo\bin` (rustup, `--no-modify-path`) | `rustc -vV` → host `x86_64-pc-windows-msvc` |
| vcpkg + `sdl3:x64-windows` 3.4.20 | `D:\dev\toolchain\vcpkg` | `installed\x64-windows\lib\SDL3.lib`, `bin\SDL3.dll` |

Reinstallation when needed:

```powershell
# Rust (user-level, no admin)
Invoke-WebRequest https://win.rustup.rs/x86_64 -OutFile $env:TEMP\rustup-init.exe
& $env:TEMP\rustup-init.exe -y --default-toolchain 1.94.0 --profile minimal

# SDL3 (vcpkg is user-level too)
git clone --depth 1 https://github.com/microsoft/vcpkg D:\dev\toolchain\vcpkg
D:\dev\toolchain\vcpkg\bootstrap-vcpkg.bat -disableMetrics
D:\dev\toolchain\vcpkg\vcpkg.exe install sdl3:x64-windows

# MSVC + Windows SDK: only via the Visual Studio installer
# (the "Desktop development with C++" workload) — requires admin rights
```

Two quirks that break the `cargo build` command in cmd (handled by the
script):

- `set VAR=value && …` in cmd writes a **space** into the value before `&&`
  (`CARGO_TARGET_DIR=…\bin\target ` → "The system cannot find the path");
  `set "VAR=value"` is needed.
- `link.exe` does not find `SDL3.lib`: `sdl3-sys` with vcpkg links `SDL3.lib`
  but does not add the search path, so `<vcpkg>\installed\x64-windows\lib` is
  appended to `LIB`. Plus `SDL3.dll` must lie next to the exe (the script
  copies it).

- [x] `cargo build --release -p max_app --features sdl-vcpkg,sound` —
      successful (MSVC; `max-brh.exe` 5 423 616 bytes, sha256
      `279e472dcc41e1747548a7e38d9c1b98738e861db913b9f1d1228ac858ff23c9` —
      the build with menu E on `MAINPIC`/`PLANETSE`/`MULTGAME`, scaling F
      (`FrameScale`, resize, `--scale`), 1:1 panels, GNW fonts, C/D markers
      and cursors). _(2026-11-15)_
- [x] `SDL3.dll` lies next to `max-brh.exe`; `max-brh.exe --help` works
      (rc=0, the help is read via `cmd` redirecting `>` into a file — the UI
      build has no console), the help contains `--scale N`. _(2026-11-15)_
- [x] The PE subsystem — **Windows GUI (Subsystem=2)**:
      `Start-Process max-brh.exe` opens the SDL3 window without a console
      window; the check is built into `build-windows-ui.ps1`
      (`cicd/scripts/pe-subsystem.ps1 -Expected 2`). This build's
      `--help`/`--demo` are visible only via redirection — for the
      terminal/CI there is the Console build
      `max_app-1.0.0-windows-x86_64.zip`. _(2026-11-15)_
- [x] `--ui` opens the window: with `--scale 1` the client is 640×480, with
      `--scale 2` — 1280×960 (the frame is integer-upscaled, each pixel 2×2);
      clicking `New Game` in the 2× window opens the form (reverse coordinate
      mapping). Live frames: `build/frame-ef-main-windows.png`,
      `build/frame-ef-create-windows.png`, `build/frame-ef-main-windows-2x.png`,
      `build/frame-ef-create-windows-2x.png`; the script
      `build/capture-ef.ps1`. _(2026-11-15)_
- [x] `--ui` opens the window: the process stays active, `MainWindowTitle` =
      `M.A.X. — Rust client (M4.2 HUD)`, the log
      `UI: окно 512x384; меню — …`. Sound — `backend=rodio/cpal` (WASAPI, no
      separate DLLs needed), 272 `*.SPW` files, 607 references. _(2026-11-15)_
- [x] The window text reads left to right. On the first run it was
      **mirrored** ('N' → 'И', 'e' → 'ǝ', 't' → 'ʇ'):
      `max_render/src/text.rs` read the glyph bits MSB-first while the
      font8x8 table is LSB-first (bit 0 = the left pixel). Fixed
      (`0x01 << column`), the test `text::tests::glyph_bits_are_lsb_first`
      added; verified visually from a window screenshot: `NEW GAME ?
      settings`, `Name: …`, `World: 23`, `Back`/`Create`, `Configure the game
      and press Enter`. _(2026-11-15)_
- [x] **1:1 panels and GNW fonts (items A/B of
      `docs/visual-1to1-status.md`)**: `FILES_OF/ON`, `PREF_OFF/ON`,
      `ENDTRN_U`, `TURNS`, `TIMER`, `XYPOS`, `UNITNAME`, 9 `*_OFF/ON`
      toggles, `ZOOMPNL1`/`ZOOMPTR`, the portrait (the sprite frame ×2), the
      minimap from `.WRL`, the minimap `2x`/`TNT`; the text — the original
      `FONT1/2/5.FON`, verified byte-for-byte against the C++ port's FreeType
      path for ASCII. The frame: `build/frame-panels.png`; the artifact build
      renders the same frame (`build/frame-windows-artifact.png`).
      _(2026-11-15)_
- [x] **Mouse coordinates (risk 4)**: with the chrome a click is mapped from
      the window into the map area (`panels::screen_to_map`, −180/−18), the
      448×448 map camera is shared by render and input (`App::map_viewport`);
      panel clicks are handled before the map, End Turn does not fall through
      to the map. Tests:
      `chrome_click_on_the_map_centre_selects_the_unit_under_it`,
      `chrome_end_turn_click_is_a_button_not_a_map_click`,
      `chrome_toggle_and_zoom_clicks_work_on_the_panels`. _(2026-11-15)_
- [x] The binary and the DLL are archived into
      `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` (3 065 885 B, sha256
      `d7415687a5d70381d30bf7ccd1bb2f67dc8afcabea993775fe22aca22b91f0d0`,
      `.zip.sha256`) — separately from the §6 headless zip. _(2026-11-15)_
- [x] **M-HS: the Windows UI rebuild with hot-seat** (the `DialogMenu` window
      on `HELPFRAM`, `Hot Seat Menu`, `Multiplayer Menu`):
      `cargo build --release -p max_app --features sdl-vcpkg,sound` —
      `max-brh.exe` 5 572 096 B, sha256
      `7af62ac1175886ee775b77e0417736b51acaa36f3ca60ae8703e7467ef11bc42`;
      the zip `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` sha256
      `9ce01c0a03eeb49557055882baca8e27b49129bb1c4c92844dd2ac362a6a2c0e`
      (it changes with the packaging mtime; the exe hash is stable);
      `max-brh.exe --help` — rc=0; the binary contains the strings
      `Hot Seat Game`, `Hot Seat Menu`, `Begin turn.`, `HELPFRAM`,
      `HELPOK_U` (the `build/exe_hs_probe.py` check). The log
      `build/win-ui-hotseat-final.log`. _(2026-11-15)_
- [x] **M-NET: the Windows UI rebuild with the first-connect retry and the
      fallback `data_hash`**:
      `cargo build --release -p max_app --features sdl-vcpkg,sound`
      (`cicd\scripts\build-windows-ui.ps1`) — `max-brh.exe`
      5 540 864 B, sha256
      `136ff7743019702d94c3c7ad364138d1f97e640b3c1342d5e3ee9e6855e8c3c3`;
      the zip `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` sha256
      `40d644ff4d4ab00a972a03845de4ebe570467a7efa30a5f7419dea974b6b71ca`
      (it changes with the packaging mtime); `max-brh.exe --help` — rc=0, the
      help has `--join-retry-attempts`/`--join-retry-timeout` and the optional
      `--handshake-patches`. The log `build/win-ui-mnet-final.log`.
      _(2026-11-15)_
- [x] **A 2-player network match in the window** (`--ui --turn-wait 45`,
      `docker compose up -d --build` + the game created by `horizon_probe`):
      two clients, team 0/1, `local_team` and
      `team_types=[Player, Remote, None, None]`; **6 turns** in lockstep
      (`turn_counter=1…6` match on both), move orders `38` reach the server
      (`ai_log.txt`), chat `18` is delivered to the peer (`RED: hi bob` in
      bob's log), `End Turn` → `06 + 52`, the barriers `45/53/54` without
      timeouts, `barrier_timeouts=0`, desyncs (`CRC 45 … десинк`) — 0.
      Noted: `--turn-wait` was added exactly as a result of this run —
      without it the turn closed in one frame (~16 ms). _(2026-11-15)_
- [x] **The M-NET refinements: both workaround paths are removed from the
      client** _(2026-11-15)_: (1) `Create game` no longer fails with
      `connect timed out after 10s`: the first `SessionHandle::start` retries
      with a 1,2,3,5,8,11 s backoff (a 30 s window, the status
      `Session warming up — attempt N/M`), `CreateForm` leads straight into
      `InSession`; (2) without `--handshake-patches` the client itself tries
      the full `data_hash`, after `TP 03 GameData` reconnects once with the
      `MAX.RES`-only hash (the same ticket), on a repeated refusal — an error
      with a hint. Tests: 7 unit ones in `net.rs` (the time-controlled retry,
      the fallback, the refusal of another `TP 03`) + the UI
      `create_form_creates_a_game_and_enters_the_session_with_mock_client`;
      `max_app/README.md` updated.
- [x] A windowed match without workaround flags: `Create game` → the session
      immediately (the retry/warm-up in the client) and the default
      `data_hash` matching the server. Evidence: the UI Create→InSession
      transition (a test), the real 2×10 smoke without `--handshake-patches`
      (§3), the previous 2-client windowed run (6 turns). _(2026-11-15)_
- [ ] The full §4 scenario (menu → create → combat/chat/End Turn until
      victory) on a running server, without manual compatibility flags.

## 7. Documentation and licenses

- [ ] `README.md` (root): the Rust-client section references
      `docs/release-checklist.md`, `release.sh` and sound.
- [ ] `game-client/README.md`: version 1.0.0, the `sound` feature, a link to the
      checklist.
- [ ] `CHANGELOG.md`: 1.0.0, the list of capabilities and limitations, a link
      to `LICENSE`.
- [ ] `docs/release-checklist.md` (this file) is current: the
      commands and paths match `release.sh`/`ci.sh`/
      `cicd/scripts/build-windows-console.ps1`.
- [ ] `cicd/scripts/README.md` describes the release scripts
      (`build-windows-console.ps1` — the native Windows build on MSVC,
      `build-windows-ui.ps1`, `live-smoke.sh`) and the overcome blockers
      (the ENet platform in `build.rs`, the `tonic` TLS feature).
- [ ] `LICENSE` (GPL-3.0-or-later) is present in the root and in the release
      archive; the archive's `README.txt` — the Interplay copyright on the
      game data.

## 8. Git tag v1.0.0

> For `0.1.28a` the tag is created per the "0.1.28a — the release pipeline"
> section above: the `v0.1.28a` tag triggers `release.yml`, which itself
> builds, checks (`G1`/`G3`/`G4`) and publishes the artifacts (`G5.1`). The
> section below is the historical manual 1.0.0 order.

The tag is created only after green §2–§5 (and §6, if the Windows builds are
in the release). `release.sh --tag` does it automatically; manually:

```sh
git status --short                  # empty
git tag -l 'v1.0.0'                 # empty — the tag is not created yet
git tag -a v1.0.0 -m "M.A.X. Rust client 1.0.0"
git show --stat v1.0.0
git push origin v1.0.0              # the tag publication (per the release manager's decision)
```

- [ ] The `v1.0.0` tag is annotated and points at the release commit.
- [ ] `git push origin v1.0.0` is done (or the release is ready to push).
- [ ] The GitHub Release is created from the tag; attached to it are
      `max_app-1.0.0-linux-x86_64.tar.gz`,
      `max_app-1.0.0-windows-x86_64.zip` (+ `.sha256`) and, if built on a
      Windows host, `…-windows-x86_64-ui.zip`.

## 9. Artifact archive

- [ ] `bin/release/max_app-1.0.0-linux-x86_64.tar.gz` + `SHA256SUMS` are
      saved.
- [ ] `bin/release/max_app-1.0.0-windows-x86_64.zip` + `.zip.sha256` are
      saved (the product of `cicd/scripts/build-windows-console.ps1`);
      the headless directory `bin/release/max_app-1.0.0-windows-x86_64/` also
      carries its own `SHA256SUMS`.
- [ ] `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` + `.zip.sha256` are
      saved (the product of `cicd/scripts/build-windows-ui.ps1`; the
      archive has `max-brh.exe` + `SDL3.dll`).
- [ ] The gate logs: `game-client/target/cargo-test.log` (if it was written),
      `build/smoke-logs/*.log`,
      `build/smoke-logs/windows-msvc-console-smoke.log`, the M4 screenshots —
      attached to the release record.
- [ ] The artifacts are **not** committed to git (`release/` is in
      `.gitignore`).

## 10. After the release

- [ ] Update the unified plan `../PLAN.md` §3–§4 (milestones and backlog)
      after the release.
- [ ] Open an issue for the limitations from `CHANGELOG.md`
      §"Limitations 1.0.0".
- [ ] Check that `main` after the tag builds with `bash cicd/ci.sh`.
- [ ] The post-release fix that went into the Windows UI build and **not
      yet** into the Linux artifact: `max_render/src/text.rs` — bit 0 = the
      left pixel (the text was mirrored across the whole UI). Needed: a
      `CHANGELOG.md` entry for 1.0.1 and a rebuild of
      `bin/release/max_app-1.0.0-linux-x86_64.tar.gz` (`bash release.sh`) —
      the current Linux archive still has mirrored text. The headless
      (Windows) builds draw no text, they need no rebuild.

---

## Appendix A. Quick run (the minimal release gate)

```sh
bash cicd/ci.sh                             # 2.1 + 2.4
bash cicd/scripts/live-smoke.sh 10         # §3
powershell -ExecutionPolicy Bypass -File cicd\scripts\build-windows-console.ps1  # §6, the Windows console client build: a build run + --help/--demo + zip
bash release.sh --dry-run                   # §5, the plan check
bash release.sh                             # §5, the artifacts
```

## Appendix B. Evidence

| Gate | Date | Command/bench | Result | Reference |
|---|---|---|---|---|
| game-client tests | 2026-11-15 | `docker run --rm -v "$ROOT:/src" -w /src/game-client rust:1.94.0-bookworm bash -c "apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null && cargo check && cargo test"`; plus `cargo check -p max_app --features sdl-from-source` (the full X11/ALSA dev set) | **622 tests, 0 failed**; `cargo check` — 0 errors and 0 warnings; the SDL build — 0 errors | `build/cargo-docker-mnet-final.log`, `build/cargo-docker-ef-sdl-final.log` |
| M-HS (hot-seat) | 2026-11-15 | the same Docker command; `cargo test -p max_app --test hot_seat`; `cargo run -p max_app --example sp_frames -- ../origins/max-original ../build`; `cicd\scripts\build-windows-ui.ps1` | 13 hot-seat tests (2 and 4 humans, AI between humans, the `DialogMenu` window 1:1, the timer until confirmation, only own units); 5 frames; the Windows UI exe 5 572 096 B sha256 `7af62ac1…` | `build/hs-{players,turn,turn2,game,ai}.png`, `build/cargo-docker-hotseat-final.log`, `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` |
| The M-NET refinements (the retry + data_hash fallback) | 2026-11-15 | `docker run … rust:1.94.0-bookworm … cargo check && cargo test`; `MSYS_NO_PATHCONV=1 bash cicd/scripts/live-smoke.sh 10`; `cicd\scripts\build-windows-ui.ps1` | **622 tests, 0 failed** (+7: the time-controlled retry, the MAX-only fallback, the `Version` refusal without fallback, the hash variants, the status, the backoff; UI Create→InSession); the 2×10 smoke without `--handshake-patches`: `data_hash=dd24703e(64)`, `barrier_timeouts=0`, the fallback confirmed; the Windows UI exe 5 540 864 B sha256 `136ff774…`, zip `40d644ff…` | `build/cargo-docker-mnet-final.log`, `build/live-smoke-mnet-final.log`, `build/smoke-logs/a.log`/`b.log`, `build/win-ui-mnet-final.log` |
| Horizon tests | | | | |
| Live smoke 2×10 | 2026-11-15 | `MSYS_NO_PATHCONV=1 bash cicd/scripts/live-smoke.sh 10` without `--handshake-patches`, two runs | `GAME_ID=87b1c4dc-…` (rerun `83621ef3-…`); A/B: `turns=10`, `barrier_timeouts=0`, `data_hash=dd24703e(64)`, the fallback confirmed | `build/live-smoke-mnet-final.log`, `build/live-smoke-mnet.log`, `build/smoke-logs/a.log`/`b.log` |
| M4 manually | | | | |
| The Linux build | | | | |
| The Windows console client build (MSVC) | 2026-11-21 | `powershell -File cicd\scripts\build-windows-console.ps1` (MSVC 14.x + Windows SDK, Rust 1.94.0 `x86_64-pc-windows-msvc`, without Docker/mingw/wine) | PE32+ x64, 4 433 408 B, sha256 `2a36cd6e…`; `--help` and `--demo SAVE1.CAM --turns 1` natively — rc=0, `ticks=1 … state_digest=0x733D`; the zip 1 807 530 B + `.zip.sha256` | `bin/release/max_app-1.1.0-windows-x86_64.zip`, `build/smoke-logs/windows-msvc-console-smoke.log` |
| The Windows console client build (the mingw cross-build — history) | 2026-11-15 | `bash cicd/scripts/build-windows.sh` (Docker, `rust:1.94.0-bookworm`, mingw-w64 + wine 8.0; the script removed 2026-11-21) | PE32+ x86-64, 8 908 438 B, sha256 `15cd9fa2…`; `--help`/`--demo` under wine 8.0 — exit 0; the zip 3 255 566 B + `.zip.sha256` | `bin/release/max_app-1.0.0-windows-x86_64.zip`, `build/smoke-logs/windows-wine-smoke.log` |
| The Windows game build (SDL3 + sound, native MSVC) | 2026-11-15 | `powershell -File cicd\scripts\build-windows-ui.ps1` (MSVC 14.51 + Windows SDK 10.0.26100, SDL3 3.4.20 from vcpkg) | `max-brh.exe` 5 423 616 B, sha256 `279e472d…`; the window opens, `--scale 1/2` = 640×480/1280×960, the 2× click works, sound `backend=rodio/cpal`; the zip 3 065 885 B, sha256 `d7415687…` + `.zip.sha256`; `--new-game --width 640 --height 480` worked | `bin/release/max_app-1.0.0-windows-x86_64-ui.zip`, `build/frame-ef-create-windows-2x.png` |
| Visuals: menu E and scaling F | 2026-11-15 | `cargo run -p max_app --example visual_ef -- ../build/frame-ef`; `max-brh.exe --ui --scale 1/2` + `build/capture-ef.ps1`; `cargo test -p max_app -p max_render -p max_assets` | the main menu `MAINPIC` + `BLANK_*`, the `PLANETSE` form + `MNUBTN4/5/6` + the 8×3 grid, the `MULTGAME` list + `BTNHIDE`; `FrameScale` 2× — each pixel as a 2×2 block, a click in the 1280×960 window lands in the same map cell (56,55); the `SNOW_PIC` decoder fixed (planet 0..5 no longer black); +17 tests (576 total) | `build/frame-ef-main.png`, `build/frame-ef-create.png`, `build/frame-ef-join.png`, `build/frame-ef-main-2x.png`, `build/frame-ef-*-windows*.png` |
| Visuals: the 1:1 window (FRAMEPIC) | 2026-11-15 | `max-brh.exe --new-game --width 640 --height 480 --out frame.ppm`; a real `--ui` session against Horizon+headless | FRAMEPIC (640×480, its own palette, RLE with per-row chunks) + the C++ port's layout: the map (180,18) 448×448, the minimap (15,356), the End Turn/Files/Prefs buttons; in the session the procedural HUD is not drawn | `build/frame-chrome2.png`, `build/ui-chrome-session-final.png`, `build/ui-framepic.png` |
| Visuals: panels and the GNW font (A/B) | 2026-11-15 | `max-brh.exe --new-game --width 640 --height 480 --out build/frame-windows-artifact.ppm`; `cargo run -p max_app --example panel_frame -- ../build/frame-panels.ppm`; `tools/font_vectors/run.sh` | the top buttons/counters, the portrait (the sprite ×2), 4 statistics lines, 9 toggles, the zoom, the coordinates/description, the minimap from `.WRL`; `FONT1/2/5.FON` match the C++ port's FreeType path byte-for-byte for ASCII; the Windows and Linux frames are identical | `build/frame-newgame-panels.png`, `build/frame-panels.png`, `build/frame-panels-left.png`, `build/frame-windows-artifact.png`, `game-client/tools/font_vectors/render.txt` |
| Visuals: tiles and buildings | 2026-11-15 | `cargo run -p max_render --example terrain -- ../origins/max-original/SNOW_1.WRL out`; `max-brh.exe --new-game --out frame.ppm` | 337 tiles/12 544 SNOW_1 cells render with the `.WRL` palette (the `build/wrl-snow-*.png` snapshots), 43 sprites load (buildings and alien debris visible instead of markers) | `build/wrl-snow-map.png`, `build/frame-original-terrain.png` |
| Visuals: the minimap/icons/cursors/planets (C/D) | 2026-11-15 | `cargo run -p max_app --example visual_cd -- ../build/frame-cd`; `cargo test -p max_assets -p max_app --lib` | 30/30 cursors decoded (sizes/hotspot/frames checked against C++), 99 resource markers, the minimap with the FOV mask/camera frame/unit dots/2x/TNT, the 24-planet grid `SNOW_PIC + world/6` with the numeric fallback; +20 tests (576 total) | `build/frame-cd-game.png`, `build/frame-cd-game-2x.png`, `build/frame-cd-game-minimap-4x.png`, `build/frame-cd-planets.png`, `build/frame-cd-cursors.png` |
| A 2×UI network match | 2026-11-15 | 2× `max-brh.exe --ui --turn-wait 45` (the MSVC build) + Horizon + the C++ headless (`docker compose up -d --build`) | 6 lockstep turns, orders `38` and chat `18` reach the server and the peer, `End Turn` → `06+52`, timeouts/desyncs 0 | `build/ui-alice.log`, `build/ui-bob.log`, `build/final-a.png` |
| The Windows game build (SDL3 + sound) | | | | |
| The v1.0.0 tag | | | | |

## Appendix C. M-SP (a local match against the AI)

| Gate | Command | Result | Reference |
|---|---|---|---|
| 1:1 setup | `cargo run -p max_app --example sp_frames` | the `OPTNFRM`/`PLANETSE`/`CHOSPLYR` frames | `build/sp-*.png` |
| The local loop | `cargo test -p max_app --test local_sp` | 12 tests | — |
| Windows UI | `cicd\scripts\build-windows-ui.ps1` | zip + sha256 | `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` |
| The big image decoder | `cargo test -p max_assets` | RLE of 776 | — |

## Appendix D. M-HS (hot-seat, 2–4 humans on one PC)

The oracle: `GameManager_UpdateHumanPlayerCount` (`game_manager.cpp:3267`) —
with `> 1` humans the game is forcibly turn-based; `GameManager_UpdateGui`
(`:2437`) on a human-team change shows the modal `DialogMenu`
(`GameManager_UpdateGuiControl`, `:2262`): the text `_(c2eb)` =
`"%s:\nBegin turn."` with the team name `_(f394)`…, the `HELPFRAM` background
(301×231, centered on `WINDOW_MAIN_MAP` → (253,126)), the `GNW_TEXT_FONT_5`
font, the `GNW_TEXT_OUTLINE | 0xFF` color, the `HELPOK_U/D` button 65×24 at
(120,193) with the `OK` label; closing — a click on `OK`, Enter or Esc.
**The original has no other transition screen.**

| Gate | Command | Result | Reference |
|---|---|---|---|
| The 1:1 transition window | `cargo test -p max_app --test hot_seat` | 13 tests: the `Hot Seat Menu` form, `_(06ec)`, the window for the first player and on every handover, the timer stopped until confirmation | `build/cargo-docker-hotseat-final.log` |
| 2-human turns | same place (`two_humans_alternate_with_the_begin_turn_dialog`) | RED → GREEN, `turn_counter` 1 → 2, `player_team` switches | — |
| 4-human turns | same place (`four_humans_all_play_in_team_order`) | RED → GREEN → BLUE → GRAY | — |
| AI between humans | same place (`ai_plays_between_two_humans`, `input_is_ignored_during_the_ai_turn`) | the computer's turn plays itself, without the window; the input is blocked | — |
| Control of one's own team only | same place (`only_the_active_human_controls_their_units`) | another team's unit is not selected, another team's orders do not change, the selection resets on the turn handover | — |
| Frames | `cargo run -p max_app --example sp_frames -- ../origins/max-original ../build` | `Hot Seat Menu`, the "Red Team: Begin turn." window, the GREEN window, the GREEN turn, the RED window after the AI turn | `build/hs-players.png`, `build/hs-turn.png`, `build/hs-turn2.png`, `build/hs-game.png`, `build/hs-ai.png` |
| Windows UI | `cicd\scripts\build-windows-ui.ps1` | zip + sha256 | `bin/release/max_app-1.0.0-windows-x86_64-ui.zip` |
| Mode entry | `Screen::MultiplayerMenu` (`menu.cpp:2361`) | "Multiplayer Game" → `Hot Seat Game` → Options → Planet → Players | `build/hs-players.png` |

M-HS limitations: `Hot Seat Scenarios` is ported (2026-12-10; the
`Multiplayer Menu` item opens the scenario list in the hot-seat mode and the
mission starts with the menu's team types); `Load Hot Seat Game` is not ported
yet (the button prints the status); clans are chosen on the
`ClanSelectMenu` screen (8 cards, the bonuses apply to the starting units),
under the cards the archetype description (`SC_CLANS description.en-US`) and
the per-unit bonus table are shown (`CLAN_TRADEOFFS`,
`ClanSelectMenu::DrawClanUpgrades`); there is no V70 save (a shared M-SP
item), the `MXLS` container — version 3 (the `hot_seat` flag +
`team_clans`).

## Appendix E. The HD remaster (R7: the `--hd` mode, HD-golden, the VRAM gate)

The remaster is **presentation only** (`development/remaster-hd.md` §R7): the
simulation, the network, `snapshot_bytes`/`state_digest`/CRC and the 1:1
golden do not change by a single byte. **The default mode is pixel-perfect 1:1**
(`S=1`, the `640×480` frame, the window auto-sized to the desktop; owner
decision 2026-12-10 — HD is opt-in). HD (`S=2`, the `1280×960` frame) is explicit
(`--hd`, `--hd-scale 2`, a standard HD target, the `Setup` dialog) and the
byte-for-byte 1:1 golden reference is the default; the QA driver sets `S=1`
explicitly.

```sh
# The HD layer: client flags (GUI)
maxgame.exe --ui                     # 1:1 (S=1, 640x480) — the default mode
maxgame.exe --ui --hd                 # HD ×2 (S=2, 1280x960)
maxgame.exe --ui --hd-scale 1        # pixel-perfect S=1 (the 1:1 reference)
maxgame.exe --ui --hd --hd-scale 4    # S=4 (the CPU renderer: ~12 fps in R0)
maxgame.exe --ui --hd --remaster-dir D:\hd   # a custom asset/manifest directory
# by default remaster-dir = game-client/target/remaster; without assets — per-asset fallback
```

| Gate | Command | Result (what should be) | Reference |
|---|---|---|---|
| Live launch | `maxgame.exe --ui --hd` | the `1280×960` window of points/pixels, the log `UI: HD-режим hd-2x (кадр 1280x960 …), remaster=… — тайлы=… VRAM … MiB`, the client lives in the loop; without assets — tiles/sprites/chrome/fonts = 0 and VRAM 0 MiB | `build/hd-live-smoke.log` |
| `PixelPerfect` byte-for-byte | `cargo nextest run -p max_app --no-default-features --test presentation_gate` | 10/10; the HD profile (`Hd2`/`Hd4`) gives the same `snapshot_bytes`/`state_digest` as 1:1 | — |
| HD golden "from sources" | `cargo nextest run -p max_app --no-default-features --test hd_presentation` | 6/6: without assets the HD frame = the nearest-`×S` 1:1 frame; asset upscales — the same byte-for-byte frame; HD sprites = `×S` of the 1:1 sprite; the frame is deterministic and independent of the window | — |
| The 1:1 golden is untouched | `qa_run` + `qa_golden_check` (`build/run_qa.ps1`) | all scenarios exit 0, the references within the regular threshold | `build/qa-*.log`, `build/golden-*.log` |
| The VRAM quota | `cargo run -p max_app --no-default-features --release --example hd_frame_bench -- --scale 2 --frames 30` | `HD-BENCH VRAM … ok` and `mib` ≤ the R0 quota (105 MiB at `S=2`, 420 MiB at `S=4`) | the bench stdout |
| Frame time | the same bench with `--scale 2/4` | the median frame; `fps` — for the report: R0 measured the CPU renderer `S=2` ~21 ms (47 fps), `S=4` ~83 ms (12 fps) on the reference machine, the GPU path — after R7 | the bench stdout |
| Soak | `cargo nextest run -p max_app --no-default-features -E 'test(hd_soak)'` | the HD frames run, the state does not change, the recolor cache is bounded | — |
| Host-smoke is untouched | `powershell -ExecutionPolicy Bypass -File cicd\scripts\host-smoke.ps1 -Clients all -Turns 3` | `HOST-SMOKE PASS` for 2 and 3 clients: HD is presentation, the headless path does not change | `build/host-smoke/**` |

R7 limitations: the interface (panels, menus, dialogs) stays 640×480 and
enters the HD frame via nearest upscaling (a per-frame HD UI and the raw GPU
backend are a separate phase); the "60 fps" live check depends on the machine
and the GPU phase. The measurement on the R0 machine (the release build)
gives `S=2` ≈21 ms per frame (47 fps), `S=4` ≈83 ms (12 fps) — therefore
`S=4` on the CPU path is unplayable and stays an option for
screenshots/golden.
