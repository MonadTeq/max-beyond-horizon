# Distributions and graphical installers — plan

Version 0.2 (Architect) · 2026-11-28. Stage 5 — the release pipeline (`.github/workflows/release.yml`). The idea: the remake is installed WITHOUT the original game (standalone), the resources in HD.

**The installer project root: `max-brh-installer/`** (owner decision 2026-11-28) — the installer's resources (icons, banners, UI frames) and the NSIS/packaging scripts live there.

## Part A. Inventory of runtime dependencies (based on the loaders' code)

**Mandatory minimum:** `MAX.RES` (1828 records, 17 MB; part of the network `data_hash`), `PATCHES.RES` (mission descriptors/`SC_UNITS`), `COLOR.PAL`, `.WRL` maps (24, 28 MB).

**Conditionally mandatory:** sounds `*.SPW` (272, 24.5 MB), portraits `*.FLC` (71, 9.5 MB), video `*.MVE` (3, 95.5 MB), music `*.MSC` (13/16, 181.7 MB; `BKG7/8/9` are absent from the GOG copy — skipped as designed), campaign missions (~11 MB), `maxint.json` (subtitles).

**Baked into the binary:** the FONT1/2/5 fonts, language/help/credits/unit tables.

**Not read (exclude):** DOS files, DOSBOX, `*.gog`, `MAX.INI`, MANUAL.PDF, SETUP.EXE and the like (~12 MB of junk out of 378).

## Part B. Layout — PORTABLE (owner decision 2026-11-28)

**A single game directory chosen by the user; EVERYTHING is taken from there and saved there. The installers do NOT place anything into system directories (%APPDATA%/$XDG/Program Files/usr are not used).**

```
<install-dir>/                        ← the chosen directory, written into
  game.exe, SDL3.dll                 (Windows; the binary is renamed from max-brh.exe)
  max-brh, lib/libSDL3.so*           (Linux)
  data/   MAX.RES, PATCHES.RES, COLOR.PAL, *.WRL, *.SPW, *.FLC, *.MSC, *.MVE,
          missions, maxint.json
  remaster/  *.ktx2 + remaster-manifest.json   ← MANDATORY part (the key point of the project)
  saves/  missions/  preferences.ini  settings.jsonc      ← the game data RIGHT HERE
  LICENSE, THIRD_PARTY_LICENSES.*, README.txt, CHANGELOG.md
  uninstall.exe (Windows)
```

- The current code already saves "next to MAX.RES" (the parent of the data directory) — for the portable layout it works as is; the code changes of stage 2 are minimal: the data marker `["max-original","data"]` and the `settings.jsonc` priority (CLI → the game directory → the built-in default). Per-user defaults (B4) are NOT needed.

## Part D. Installers (portable, without a system installation)

### Windows installer requirements (NSIS) — collected with the owner on 2026-11-28

| # | Requirement | Decision |
|---|---|---|
| 1 | Wizard design | **a custom UI based on the graphics in `max-brh-installer/resources/`** (window frame, progress bar, install page, banner) |
| 2 | Components | **a single "Game" component** (the binary + data + the mandatory remaster) + a "Start menu shortcut" checkbox; music/video — included |
| 3 | Saves on uninstall | **keep + a "also delete the saves" checkbox** (default: keep) |
| 4 | Wizard languages | **RU + EN** |
| 5 | Upgrade over | **yes** — the game/data files are updated, the saves/settings are left untouched |
| 6 | Disclaimer | **a short page**: a free non-commercial fan remake, the assets © Interplay 1996, the project is not connected with the rights holder |

Baseline (recorded earlier): NSIS 3.x; portability (everything inside the chosen directory, without the ARP registry/system directories); `game.exe`; the remaster is mandatory; `uninstall.exe` inside the directory; the silent mode `/S /D=<install-dir>`; version `0.1.28a`; the project root — `max-brh-installer/`.

- **Windows — NSIS 3.x (MUI2 + a custom skin)**: the wizard "choose a directory → disclaimer → install"; EVERYTHING inside the directory; **without** writing to the ARP registry; **the Start menu shortcut is an optional checkbox**; uninstall.exe inside the directory; the silent mode `/S /D=<install-dir>`. The binary in the package is **game.exe**.
- **Linux — a portable tar.gz** (the whole directory: `max-brh` + `lib/libSDL3.so.0` with the rpath `$ORIGIN/lib` + `data/` (509 files, sha256 verified) + the mandatory `remaster/` + empty `saves/`/`missions/` + `settings.jsonc` + `LICENSE`/`THIRD_PARTY_LICENSES.txt`/`README.txt`/`CHANGELOG.md` + `SHA256SUMS`) **+ AppImage (needed in v1)**: a single file, inside it `AppRun` + `data/` + `remaster/` + `usr/bin/max-brh` (rpath `$ORIGIN/../lib`). The AppImage image is read-only, therefore **the game directory is the directory of the `.AppImage` itself**: `layout::detect` takes the `APPIMAGE` variable into account and sets `game_root` there, `AppRun` creates `saves/`/`missions/` next to it, lays down a `settings.jsonc` template and passes `--remaster-dir` into the image. Implementation: `max-brh-installer/linux/` (`Dockerfile`, `build-distro.sh`, `gate-g4.sh`, `AppRun`, `max-brh.desktop`), the launch — `max-brh-installer/scripts/build-linux-distro.ps1`; the artifacts — `max-brh-installer/dist/linux/` (outside git).
- **The remaster is a mandatory part of both packages** (not a separate optional package).

## Part E. Licenses/distribution — owner decisions (2026-11-28)

- **D1**: a free non-commercial fan remake (the owner), without platforms; the Interplay asset risk is deliberate (recorded by the owner).
- **D7**: direct distribution only (our own site/links); Steam/GOG/etc. — no.

## Part F. Stages and gates (revised for the portable model)

| Stage | Content | Gate |
|---|---|---|
| 1 | `asset_inventory` → `data-inventory.json` (sha256) | G1: the manifest is exact, determinism, the oracles are clean |
| 2 | Portable structure (the `data` marker, the `settings.jsonc` priority) | G2: smoke — the game from the chosen directory reads/writes everything INSIDE it; a staging layout with 0 shortages |
| 3 | NSIS portable installer (a directory → everything inside, uninstall.exe) | G3: a silent install into the chosen directory, the uninstall cleans ONLY the directory, the saves inside survive an upgrade |
| 4 | Linux tar.gz (portable) + optionally AppImage | G4: unpacked → launched → the saves in the game directory; the AppImage launches |
| 5 | CI `release.yml` on a v* tag (Windows zip+NSIS, Linux tar.xz/AppImage, SHA256SUMS) | G5.1: a full run on the tag — G1/G3/G4 green, SHA256SUMS matches, the artifacts are published; G5.2: the tag only on a clean tree, the `ci.yml`/`ci.sh` regression green |

Stage 4 is implemented: the build and the packaging — `max-brh-installer/linux/` (`Dockerfile` on Ubuntu 22.04 + Rust 1.94.0, `build-distro.sh`), the gate — `gate-g4.sh` in the same image, the launch — `max-brh-installer/scripts/build-linux-distro.ps1`. The G4 gate runs over the finished artifacts in a clean container directory and writes `g4-summary.json`/`g4.log` next to them; the description of the checks — `max-brh-installer/README.md`, the "Linux: portable tar.gz + AppImage" section.

Stage 5 is implemented: **`.github/workflows/release.yml`** — the only release pipeline; the event — the `v*` tag (a manual run — `workflow_dispatch` with the tag name). Jobs and gates:

| Job | What it does | Gate |
|---|---|---|
| `inventory` | `asset_inventory` over the union of the oracles (`max-original/` + `max-cpp-port/assets/`) twice → `data-inventory.json`; a check of the tag/tree/version | G1: 0 discrepancies with `max-brh-installer/data-inventory.json`, two byte-for-byte runs, the oracles are clean; G5.2 |
| `windows` | the native MSVC + vcpkg SDL3 (`build-windows-ui.ps1`) → `stage.ps1` → `makensis` (`build-installer.ps1`) → `MAX-BRH-0.1.28a-setup.exe` | G3: `test-g3.ps1` (silent install/uninstall, upgrade, the oracles) |
| `linux` | Docker (`linux/Dockerfile`, `build-distro.sh`) → `max-brh-0.1.28a-linux.tar.xz` + `MAX-BRH-0.1.28a-x86_64.AppImage` | G4: `gate-g4.sh` (unpacking, a launch from a foreign CWD, the AppImage under Xvfb) |
| `publish` | a single `SHA256SUMS` over all the artifacts, the release notes from `CHANGELOG [0.1.28a]`, the GitHub Release, a check of the published assets | G5.1: `sha256sum -c` matches, all the artifacts are published |

The mandatory HD remaster (`target/remaster`) is not stored in git, so both platform jobs build it with the `max-brh-qa-tools/remaster-encode` encoder (`sample` + `encode --verify`); the packages do not depend on the developer's local `target/`.

**How to roll out a release** (the full checklist — `release-checklist.md` §0.1.28a):

```sh
# 1. bump CHANGELOG.md: the ## [0.1.28a] section with the date and the content
# 2. the version: max-brh/Cargo.toml (0.1.28-alpha), max_app::version::DISPLAY_VERSION
#    (0.1.28a), max-brh-installer/scripts/build-installer.ps1 ($Version)
# 3. the regression is green: bash max-brh-cicd/ci.sh + .github/workflows/ci.yml
git status --short                 # empty (G5.2)
git tag -a v0.1.28a -m "M.A.X.: Beyond Rust Horizon 0.1.28a"
git push origin v0.1.28a           # triggers release.yml
gh run list --workflow release.yml --limit 1
gh run watch <run-id>              # G1 → G3/G4 → publish (G5.1)
gh release view v0.1.28a --json assets
```

**Gate G5.1** (in `publish`): the pipeline starts only on successful `inventory`/`windows`/`linux`; `SHA256SUMS` is assembled over the four distributions (`setup.exe`, the Windows zip, Linux tar.xz, AppImage) and verified with `sha256sum -c`; after the GitHub Release is created, it is verified that all the assets and `SHA256SUMS` are actually published (comparing the downloaded `SHA256SUMS` with the local one). The release is marked `prerelease` — the project is in pre-alpha.

**Gate G5.2**: the tag is created only on a clean tree. `release.yml` checks in `inventory` the tag (`git cat-file -t` = `tag`), `git status --porcelain`, `v<DISPLAY_VERSION>` and the version in `build-installer.ps1`; in `publish` the same checks of the tag/tree/version are repeated before publication. The link with the regression: before the tag, green `.github/workflows/ci.yml` (GitHub) and `max-brh-cicd/ci.sh` (local/Docker, stages 1–4) are mandatory on the tag commit — see `release-checklist.md` §0.1.28a (G5.2).

Signing and secrets are **not included**: in `publish` there is a stub with a TODO (owner decision D4, §E). Until decision D4 the release is published unsigned, and `SHA256SUMS` provides integrity.

## Guardrails

The oracles are read-only; the data in the package is byte-for-byte = the oracles; HD/remaster is strictly mandatory and additive; **everything written at runtime — only inside the game directory**; build determinism; **the version — pre-alpha `0.1.28a` (a single source: the workspace Cargo.toml; do not raise it to 1.0 — owner decision)**.

## Risks

1. The data license — recorded by the owner (a free fan remake, a deliberate risk). 2. The 277 MB media — an optional "Music/Videos" component is possible. 3. Portability: do not write absolute paths into the settings/saves.
