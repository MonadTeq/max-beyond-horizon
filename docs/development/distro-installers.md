# Distributions and graphical installers — plan

Version 0.4 (Release Engineer) · 2026-12-13. Stage 5 — the release pipeline (`.github/workflows/release.yml`). Two distribution models: **Linux** ships the game data and the HD remaster inside the package (standalone); **Windows** ships the client only and is installed into a subfolder of the player's original M.A.X. folder, which the client reads in place (owner decision 2026-12-12, §D). The 2026-12-13 owner decisions add the project icon to the setup.exe/uninstaller and move the optional shortcut from the Start Menu to the Desktop (§D).

**The installer project root: `installer/`** (owner decision 2026-11-28) — the NSIS script, the packaging scripts and the gate scripts live there; the Windows wizard uses the stock MUI2 screens and only the project icon as a resource of its own (owner decisions 2026-12-12 and 2026-12-13).

## Part A. Inventory of runtime dependencies (based on the loaders' code)

**Mandatory minimum:** `MAX.RES` (1828 records, 17 MB; part of the network `data_hash`), `PATCHES.RES` (mission descriptors/`SC_UNITS`), `COLOR.PAL`, `.WRL` maps (24, 28 MB).

**Conditionally mandatory:** sounds `*.SPW` (272, 24.5 MB), portraits `*.FLC` (71, 9.5 MB), video `*.MVE` (3, 95.5 MB), music `*.MSC` (13/16, 181.7 MB; `BKG7/8/9` are absent from the GOG copy — skipped as designed), campaign missions (~11 MB), `maxint.json` (subtitles).

**Installer warning manifest:** `installer/original-files-manifest.json` is the check list used by the Windows installer. Every group is **required**: `MAX.RES`, `COLOR.PAL`, the maps (`*.WRL`), missions (`SAVE*`/`DESCR*` and `WIN9.CAM`), videos (`*.MVE`), music (`*.MSC`), portraits (`*.FLC`) and sounds (`*.SPW`); there is no recommended category. The installer still does not hard-block when files are missing, but the checker reports any missing or invalid file as an error (exit code 1). The checker `installer/scripts/check-original-files.ps1` validates an original folder against the manifest, and the Windows installer warns about missing files (§D). The project assets `PATCHES.RES` and `maxint.json` are not in the manifest: the installer supplies them.

**Baked into the binary:** the FONT1/2/5 fonts, language/help/credits/unit tables.

**Not read (exclude):** DOS files, DOSBOX, `*.gog`, `MAX.INI`, MANUAL.PDF, SETUP.EXE and the like (~12 MB of junk out of 378).

## Part B. Layouts — Linux portable, Windows next to the original (owner decisions 2026-11-28 and 2026-12-12)

**Rule for both platforms: the installers do NOT place anything into system directories (%APPDATA%/$XDG/Program Files/usr are not used).**

**Linux — a portable catalog** (unchanged): a single game directory chosen by the user;
EVERYTHING is taken from there and saved there.

```
<install-dir>/                        ← the chosen directory, written into
  maxgame, lib/libSDL3.so*
  data/   MAX.RES, PATCHES.RES, COLOR.PAL, *.WRL, *.SPW, *.FLC, *.MSC, *.MVE,
          missions, maxint.json
  remaster/  *.ktx2 + remaster-manifest.json   ← MANDATORY part (the key point of the project)
  saves/  missions/  preferences.ini  settings.jsonc      ← the game data RIGHT HERE
  LICENSE, THIRD_PARTY_LICENSES.*, README.txt, CHANGELOG.md
```

**Windows — the client in a subfolder of the original** (owner decision 2026-12-12): the
original game data and the HD remaster are NOT packaged; the game is installed into a
subfolder of the player's original M.A.X. folder (the subfolder name is chosen during the
installation) and reads the original in place.

```
<original M.A.X. folder>/              ← the licensed data: MAX.RES, COLOR.PAL, *.WRL,
                                         *.SPW, *.FLC, *.MSC, *.MVE, missions
  <chosen name>/                       ← the install folder (default "MAX - Beyond Rust Horizon")
    game.exe, SDL3.dll
    PATCHES.RES, maxint.json           the project's own assets (the client needs PATCHES.RES)
    play.cmd                           launcher: the working folder, --patches and --user-dir
    settings.jsonc                     a template (an existing file is untouched on an update)
    saves/, missions/, preferences.ini the player data: created by the client (--user-dir)
    logs/                              written by the client at launch
    LICENSE, THIRD_PARTY_LICENSES.*, README.txt, CHANGELOG.md
    uninstall.exe
```

- **Two roots** (the same split on both platforms): the **data directory** is read-only
  for the client (`MAX.RES`, `COLOR.PAL`, the maps and the media); the **player data**
  (`saves/`, `missions/`, `preferences.ini`, `qa-uat/`) lives in the player-data root —
  `--user-dir DIR` (alias `--save-dir`), `AppConfig::user_dir`.
- The data marker search (`max_app::layout::detect`) resolves the catalog from the launch
  working folder; the parent of the working folder is the folder with `MAX.RES`. The
  installer's shortcut, `play.cmd` and the finish-page launch all set the working folder
  to the install folder and pass `--user-dir "<install>"`, so the client reads the
  original in place and writes **into the install folder**. Without the flag the launch
  folder inside the original is the player-data root by detection, so
  `game.exe` started from Explorer keeps the same layout. The uninstaller never removes
  `saves/`, `missions/` or `preferences.ini`.
- The launcher passes no `--data-dir`: the parent-folder discovery already finds the
  original in place. An explicit `--data-dir`/`--max-res`/`--palette` (QA, a hand-made
  launch) keeps its data paths, and the player data then defaults to the working folder —
  never to the original folder, whose `save*.dta`/`.cam` names would collide with the
  original game's own files.
- The data paths are the defaults of stage 2: the data marker `["origins/max-original","data"]`
  and the `settings.jsonc` priority (CLI → the game directory → the built-in default). Per-user
  defaults (B4) are NOT needed.

## Part D. Installers (portable, without a system installation)

### Windows installer requirements (NSIS) — owner decisions 2026-11-28 and 2026-12-12

| # | Requirement | Decision |
|---|---|---|
| 1 | Wizard design | **stock MUI2 screens only** — no custom bitmaps, banners, header art or skin (owner decision 2026-12-12, replaces the 2026-11-28 custom skin); the setup.exe and the uninstaller use the project icon `installer/game-icon.ico` as their executable icon (owner decision 2026-12-13) |
| 2 | Components | **a single "Game (required)" component** (the binary + `PATCHES.RES` + `maxint.json` + the docs) + a "Desktop shortcut" component (opt-in; owner decision 2026-12-13, replaces the Start Menu shortcut) |
| 3 | Saves on uninstall | **kept** — the player data lives in the install folder (`--user-dir`), so the uninstaller removes only the client files, `settings.jsonc`, `logs/` and the optional shortcut; `saves/`, `missions/` and `preferences.ini` stay and the folder remains (replaces the 2026-11-28 "also delete the saves" checkbox and the earlier "next to the original" placement) |
| 4 | Wizard languages | **RU + EN** |
| 5 | Upgrade over | **yes** — the client files are updated, `settings.jsonc` is left untouched |
| 6 | Disclaimer | **welcome page text**: a free non-commercial fan remake, the assets © Interplay 1996, the project is not connected with the rights holder; the same text names the install model |
| 7 | Package contents (2026-12-12) | the client and the project assets only: `game.exe`, `SDL3.dll`, `PATCHES.RES`, `maxint.json`, `play.cmd`, `settings.jsonc`, the docs; **no original game data, no HD remaster** (`target/remaster`, `game-assets/hd`) — about 18 MB on disk, about 5.3 MB compressed |
| 8 | Original-files check | on the folder page the installer runs `installer/scripts/check-original-files.ps1` against `installer/original-files-manifest.json` on the original folder (the parent of the install folder) and warns with the missing-file list; **not blocking**: only a missing parent `MAX.RES` still refuses the installation. All 507 files are required: `MAX.RES`, `COLOR.PAL`, maps, missions, videos, music, portraits and sounds; there is no recommended category. `/CHECKORIGINAL` is the diagnostic mode for an unattended check |

Baseline (recorded earlier): NSIS 3.x; portability (nothing outside the install folder and the optional desktop shortcut, without the ARP registry/system directories); `game.exe`; `uninstall.exe` inside the directory; the silent mode `/S /D=<original>\<subfolder>`; version `0.1.28a`; the project root — `installer/`.

- **Windows — NSIS 3.x (MUI2, stock pages)**: the wizard "welcome → install folder → components → install → finish"; the install folder is a **subfolder of the original M.A.X. folder** and the installer refuses a folder whose parent has no `MAX.RES` (a silent install into such a folder exits with code 2 and installs nothing); **without** writing to the ARP registry; **the desktop shortcut is an optional component** (`/SHORTCUT` for silent installs); the setup and the uninstaller carry the project icon; `uninstall.exe` inside the directory; the silent mode `/S /D=<original>\<subfolder>` (`/D` last and unquoted). The binary in the package is **game.exe**. **Original-files check:** the setup embeds the checker and the manifest, runs them on the parent of the install folder when the folder page is left and shows a message box with the missing files (any missing or invalid file gives exit code 1); the installation continues. `/CHECKORIGINAL` with `/D=<original>` runs the same check without installing and returns the checker exit code (0/1, 3 when the check cannot run); the procedure and the manifest schema are in `installer/README.md`.
- **Linux — a portable tar.gz** (the whole directory: `maxgame` + `lib/libSDL3.so.0` with the rpath `$ORIGIN/lib` + `data/` (509 files, sha256 verified) + the mandatory `remaster/` + empty `saves/`/`missions/` + `settings.jsonc` + `LICENSE`/`THIRD_PARTY_LICENSES.txt`/`README.txt`/`CHANGELOG.md` + `SHA256SUMS`) **+ AppImage (needed in v1)**: a single file, inside it `AppRun` + `data/` + `remaster/` + `usr/bin/maxgame` (rpath `$ORIGIN/../lib`). The AppImage image is read-only, therefore **the game directory is the directory of the `.AppImage` itself**: `layout::detect` takes the `APPIMAGE` variable into account and sets `game_root` there, `AppRun` creates `saves/`/`missions/` next to it, lays down a `settings.jsonc` template and passes `--remaster-dir` into the image. Implementation: `installer/linux/` (`Dockerfile`, `build-distro.sh`, `gate-g4.sh`, `AppRun`, `maxgame.desktop`), the launch — `installer/scripts/build-linux-distro.ps1`; the artifacts — `installer/dist/linux/` (outside git).
- **The remaster is a mandatory part of the Linux packages** (not a separate optional package); the Windows package does not ship it (owner decision 2026-12-12).

## Part E. Licenses/distribution — owner decisions (2026-11-28)

- **D1**: a free non-commercial fan remake (the owner), without platforms; the Interplay asset risk is deliberate (recorded by the owner).
- **D7**: direct distribution only (our own site/links); Steam/GOG/etc. — no.

## Part F. Stages and gates (revised for the portable model)

| Stage | Content | Gate |
|---|---|---|
| 1 | `asset_inventory` → `data-inventory.json` (sha256) | G1: the manifest is exact, determinism, the oracles are clean |
| 2 | Portable structure (the `data` marker, the `settings.jsonc` priority) | G2: smoke — the game from the chosen directory reads/writes everything INSIDE it; a staging layout with 0 shortages |
| 3 | NSIS installer (the client package → a subfolder of the original, `uninstall.exe`) | G3: the original-files manifest and checker (exit codes, warning, `/CHECKORIGINAL`, non-blocking warning), a silent install into `<original>\<subfolder>`, the client runs on the original data in place, the player data (saves, missions, preferences.ini) is written into the install folder and never next to the original `MAX.RES`, the payload carries no data/remaster, an upgrade keeps the settings and the player data, the uninstall removes only the client and keeps the player data, a silent install outside the original folder is refused |
| 4 | Linux tar.gz (portable) + optionally AppImage | G4: unpacked → launched → the saves in the game directory; the AppImage launches |
| 5 | CI `release.yml` on a v* tag (Windows zip+NSIS, Linux tar.xz/AppImage, SHA256SUMS) | G5.1: a full run on the tag — G1/G3/G4 green, SHA256SUMS matches, the artifacts are published; G5.2: the tag only on a clean tree, the `ci.yml`/`ci.sh` regression green |

Stage 3 is implemented: the payload — `installer/scripts/stage.ps1` (the client + `PATCHES.RES`/`maxint.json`, sha256 verified against `data-inventory.json`), the installer — `installer/installer.nsi` (stock MUI2 pages, the original-files warning and `/CHECKORIGINAL`), the original-files manifest and checker — `installer/original-files-manifest.json` + `installer/scripts/check-original-files.ps1`, the build — `installer/scripts/build-installer.ps1`, the gate — `installer/scripts/test-g3.ps1` (the work root is `%TEMP%\maxgame-g3`, outside the repository). The description — `installer/README.md`, the "Windows" sections.

Stage 4 is implemented: the build and the packaging — `installer/linux/` (`Dockerfile` on Ubuntu 22.04 + Rust 1.94.0, `build-distro.sh`), the gate — `gate-g4.sh` in the same image, the launch — `installer/scripts/build-linux-distro.ps1`. The G4 gate runs over the finished artifacts in a clean container directory and writes `g4-summary.json`/`g4.log` next to them; the description of the checks — `installer/README.md`, the "Linux: portable tar.gz + AppImage" section.

Stage 5 is implemented: **`.github/workflows/release.yml`** — the only release pipeline; the event — the `v*` tag (a manual run — `workflow_dispatch` with the tag name). Jobs and gates:

| Job | What it does | Gate |
|---|---|---|
| `inventory` | `asset_inventory` over the union of the oracles (`origins/max-original/` + `origins/max-cpp-port/assets/`) twice → `data-inventory.json`; a check of the tag/tree/version | G1: 0 discrepancies with `installer/data-inventory.json`, two byte-for-byte runs, the oracles are clean; G5.2 |
| `windows` | the native MSVC + vcpkg SDL3 (`build-windows-ui.ps1`) → `stage.ps1` (the client package) → `makensis` (`build-installer.ps1`) → `MAXGAME-0.1.28a-setup.exe` | G3: `test-g3.ps1` (the original-files manifest and checker, the folder-page warning and `/CHECKORIGINAL`, silent install into a subfolder of the restored original, the client runs on the original data, upgrade, uninstall, a refused install outside the original, the oracles) |
| `linux` | Docker (`linux/Dockerfile`, `build-distro.sh`) → `maxgame-0.1.28a-linux.tar.xz` + `MAXGAME-0.1.28a-x86_64.AppImage` | G4: `gate-g4.sh` (unpacking, a launch from a foreign CWD, the AppImage under Xvfb) |
| `publish` | a single `SHA256SUMS` over all the artifacts, the release notes from `CHANGELOG [0.1.28a]`, the GitHub Release, a check of the published assets | G5.1: `sha256sum -c` matches, all the artifacts are published |

The mandatory HD remaster (`target/remaster`) is not stored in git, so the Linux job builds it with the `qa/tools/remaster-encode` encoder (`sample` + `encode --verify`); the packages do not depend on the developer's local `target/`. The Windows package does not carry the remaster and therefore does not build it.

**How to roll out a release** (the full checklist — `release-checklist.md` §0.1.28a):

```sh
# 1. bump CHANGELOG.md: the ## [0.1.28a] section with the date and the content
# 2. the version: game-client/Cargo.toml (0.1.28-alpha), max_app::version::DISPLAY_VERSION
#    (0.1.28a), installer/scripts/build-installer.ps1 ($Version)
# 3. the regression is green: bash cicd/ci.sh + .github/workflows/ci.yml
git status --short                 # empty (G5.2)
git tag -a v0.1.28a -m "M.A.X.: Beyond Rust Horizon 0.1.28a"
git push origin v0.1.28a           # triggers release.yml
gh run list --workflow release.yml --limit 1
gh run watch <run-id>              # G1 → G3/G4 → publish (G5.1)
gh release view v0.1.28a --json assets
```

**Gate G5.1** (in `publish`): the pipeline starts only on successful `inventory`/`windows`/`linux`; `SHA256SUMS` is assembled over the four distributions (`setup.exe`, the Windows zip, Linux tar.xz, AppImage) and verified with `sha256sum -c`; after the GitHub Release is created, it is verified that all the assets and `SHA256SUMS` are actually published (comparing the downloaded `SHA256SUMS` with the local one). The release is marked `prerelease` — the project is in pre-alpha.

**Gate G5.2**: the tag is created only on a clean tree. `release.yml` checks in `inventory` the tag (`git cat-file -t` = `tag`), `git status --porcelain`, `v<DISPLAY_VERSION>` and the version in `build-installer.ps1`; in `publish` the same checks of the tag/tree/version are repeated before publication. The link with the regression: before the tag, green `.github/workflows/ci.yml` (GitHub) and `cicd/ci.sh` (local/Docker, stages 1–5) are mandatory on the tag commit — see `release-checklist.md` §0.1.28a (G5.2).

Signing and secrets are **not included**: in `publish` there is a stub with a TODO (owner decision D4, §E). Until decision D4 the release is published unsigned, and `SHA256SUMS` provides integrity.

## Guardrails

The oracles are read-only; the data in the package is byte-for-byte = the oracles; HD/remaster is strictly mandatory and additive; **everything written at runtime — only inside the game directory**; build determinism; **the version — pre-alpha `0.1.28a` (a single source: the workspace Cargo.toml; do not raise it to 1.0 — owner decision)**.

## Risks

1. The data license — recorded by the owner (a free fan remake, a deliberate risk). 2. The 277 MB media — an optional "Music/Videos" component is possible. 3. Portability: do not write absolute paths into the settings/saves.
