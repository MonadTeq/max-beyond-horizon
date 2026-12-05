# max-brh-installer — the installers and distributions

The portable deliveries of **M.A.X.: Beyond Rust Horizon 0.1.28a**: the Windows installer
(NSIS, stage 3) and the Linux distributions (tar.gz + AppImage, stage 4).
The requirements: `max-brh-docs/development/distro-installers.md` §D.

## What is installed

Everything — into the chosen directory; the ARP registry and the system directories are not used:

```
<install-dir>/
  game.exe, SDL3.dll
  data/                 509 files from max-original + max-cpp-port/assets
                        (MAX.RES, PATCHES.RES, COLOR.PAL, maps, sounds,
                         portraits, music, videos, maxint.json)
  remaster/             the mandatory HD remaster (*.ktx2 + the manifest)
  saves/, missions/     created empty; the game writes here
  settings.jsonc        a template (an existing file is untouched on an update)
  LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md
  uninstall.exe
```

## The build

```powershell
# everything: UI-BMP -> staging (the sha256 check) -> makensis
powershell -ExecutionPolicy Bypass -File max-brh-installer\scripts\build-installer.ps1

# a re-build without rebuilding the staging
powershell -ExecutionPolicy Bypass -File max-brh-installer\scripts\build-installer.ps1 -SkipStage
```

The result: `max-brh-installer/dist/MAX-BRH-0.1.28a-setup.exe` (+ `build-info.json`).

The intermediate artifacts are outside git: `.tmp/max-brh-installer/{stage,ui}`.
NSIS 3.x is required (`C:\Program Files (x86)\NSIS\makensis.exe`), PowerShell 5.1+.

## The skin

The custom UI is built on MUI2 + `nsDialogs` and fully paints the window's client
area:

| Graphics | Use |
|---|---|
| `resources/installer_ui_main_frame.png` | the background of all pages (a dimmed frame with the MAX logo) |
| `resources/install_in_progress_ui.png` | the install page's panel; the progress bar is embedded into its slot |
| `resources/installer_ui_progress_bar.png` | the bar's live fill: `bar-fill.bmp` is clipped by the percentage in `BrhProgress` |
| `resources/installer_ui_banner.png` | a cinematic strip on the "Finished" page |
| `resources/game-icon.ico` | the installer/uninstaller/shortcut icon |

`scripts/prepare-ui.ps1` converts the PNGs into 24-bit BMPs (NSIS does not load PNGs into
static controls), generates the dark content card and `bar-fill.bmp`.
`scripts/build-installer.ps1` generates `data-groups.nsh` — the whole `File` list
(the base files, `data`, `remaster`); after every ~8 MB of copied bytes
`BrhProgress` widens the fill and shows the percentage equal to the share of the
already copied payload bytes. The generator's last step is 99%: 100%
is set only after the installation actually finishes (the uninstaller,
the shortcut), then the install page moves itself to the "Finished" screen. The Next button on
the progress page is hidden — the page needs no click. The native NSIS bar
is hidden. The MUI header and the branding are hidden; the bottom strip's background with the buttons
is painted through `SetCtlColors $HWNDPARENT`. The checkbox text stays
readable on the dark card thanks to `UXTHEME::SetWindowTheme` (the NSIS
#443 bug workaround, as in MUI2). On the "Finished" screen the "Launch the game" row is placed by
the measured text height, so RU and EN are aligned at any path length.

The pages: the language choice (RU/EN, an MUI dialog) → the disclaimer → the directory →
the components/shortcut → the installation → finished. The uninstaller: the greeting →
the save-removal options → the removal → finished.

## The behavior

* A silent install: `MAX-BRH-0.1.28a-setup.exe /S /D=<directory>`.
* The auto-advance: the progress screen does not wait for a press — as soon as all the files
  are copied, the uninstaller is written and the shortcut (if chosen) is created, the bar reaches
  100% and the wizard opens the "Finished" screen itself.
* A Start-menu shortcut — only with the checkbox on or the `/SHORTCUT` flag;
  a silent install without the flag creates no shortcut.
* An "over-the-top" update: the game/data/remaster files are overwritten,
  `saves/`, `missions/`, `settings.jsonc`, `preferences.ini` are untouched.
* The removal: the saves stay by default; the "Also remove the saves" checkbox
  (or `/SAVES` in the silent mode) removes `saves/`. The settings files are removed
  with the installation; the directory itself is removed if no saves remain in it.
* No registry entries, except the optional shortcut in the user's
  Start menu.

## The G3 tests

```powershell
powershell -ExecutionPolicy Bypass -File max-brh-installer\scripts\test-g3.ps1
```

Checked: a silent install into the chosen directory, the 509 data files per
the inventory, the remaster, a `game.exe --new-game` run from a foreign CWD,
a `game.exe --demo` on a save from `saves/`, the shortcut only with `/SHORTCUT`,
an upgrade with the saves/settings kept, a removal with the saves kept,
`/SAVES`, the absence of ARP entries and the unchanged oracles.

## Linux: the portable tar.gz + AppImage (stage 4)

Both deliveries are portable: no system install, the data, the mandatory
remaster and the player data live in one directory.

**The archive** (`max-brh-0.1.28a-linux.tar.xz`, ~247 MiB) unpacks into the game
directory:

```
max-brh-0.1.28a-linux/
  max-brh                    the client (rpath $ORIGIN/lib)
  lib/libSDL3.so.0           SDL3 bundled
  run.sh                     a launch with LD_LIBRARY_PATH (an equivalent)
  data/                      509 files, the sha256 checked against data-inventory.json
  remaster/                  the mandatory HD remaster (*.ktx2 + the manifest)
  saves/, missions/          empty; the game writes here
  settings.jsonc             the window/resolution template
  LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md
  SHA256SUMS                 the hashes of all 526 package files
```

**The AppImage** (`MAX-BRH-0.1.28a-x86_64.AppImage`, ~291 MiB) — one file, a
double click:

```
AppDir/
  AppRun, max-brh.desktop, max-brh.png (+ .DirIcon)
  data/, remaster/           the same data and remaster inside the image
  usr/bin/max-brh            rpath $ORIGIN/../lib
  usr/lib/libSDL3.so.0
  LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md, settings.jsonc
```

The image is mounted read-only, so **the game directory is the `.AppImage`
file's own directory**: `layout::detect` honors the `APPIMAGE` variable and sets
`game_root` there, `AppRun` creates `saves/`/`missions/` next to it, places the
`settings.jsonc` template (if it is not there yet) and passes `--remaster-dir` inside the image.
The saves, the missions, `preferences.ini` and `settings.jsonc` do not leave the player's directory.

### The build

```powershell
# the Docker image (Ubuntu 22.04 + Rust 1.94.0 + appimagetool 1.9.1) + the packaging + the gate:
powershell -ExecutionPolicy Bypass -File max-brh-installer\scripts\build-linux-distro.ps1

# reuse the built Linux binary (.tmp/linux-dist/target)
powershell ... -SkipBuild

# only the G4 gate on the ready artifacts
powershell ... -GateOnly
```

The artifacts — `max-brh-installer/dist/linux/` (outside git): the archive, the AppImage,
`SHA256SUMS`, `staging-report.json`, `g4-summary.json`, `g4.log`. The intermediate
files — `.tmp/linux-dist/`. Inside the container run `linux/build-distro.sh`
(the build + packaging) and `linux/gate-g4.sh` (the gate), the sources `linux/AppRun` and
`linux/max-brh.desktop`; `linux/Dockerfile` — the image.

### The G4 gate

`build-distro.sh` compares every `data/` file with `data-inventory.json` (the size +
sha256), builds a deterministic archive (fixed mtime/owner/order) and
compares the `tar.gz` and `tar.xz` sizes, keeping the smaller one (now `.tar.xz`,
48 MiB smaller).

`gate-g4.sh` in a clean container directory checks: the artifact hashes →
the unpacking (509 files/385 718 310 bytes + the remaster) → `sha256sum -c SHA256SUMS`
→ `ldd` without `not found` and SDL3 from `lib/` → a headless `--new-game`/`--demo` from
a foreign CWD (1828 MAX.RES entries, 84 PATCHES.RES, 0 missing files) →
the GUI under Xvfb (a window, `preferences.ini` read from the game directory) →
`--appimage-extract` → an AppImage run under Xvfb with `APPIMAGE_EXTRACT_AND_RUN=1`
(no FUSE in the container): a window, `saves/`/`missions/`/`settings.jsonc` next to
the file, `preferences.ini` read from the `.AppImage` directory → the oracles untouched.

A known cosmetic message on launch: `assets/PATCHES.RES не найден;
PATCHES.RES грузится из fallback data/PATCHES.RES` (quoted log, RU: "assets/PATCHES.RES not found; PATCHES.RES is loaded from the fallback data/PATCHES.RES") — the portable layout's
standard fallback (the file is found next to MAX.RES); the `data_hash` does not change.
