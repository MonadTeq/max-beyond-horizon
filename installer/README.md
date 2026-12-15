# installer — the installers and distributions

The portable deliveries of **M.A.X.: Beyond Rust Horizon 0.1.28a**: the Windows installer
(NSIS, stage 3) and the Linux distributions (tar.gz + AppImage, stage 4).
The plan and the requirements: `docs/development/distro-installers.md` §B and §D.

## Windows: what is installed

Since the owner decision 2026-12-12 the Windows package carries the client and the
project's own assets only: **the original game data and the HD remaster are not
packaged**. The game is installed into a subfolder of the player's original M.A.X.
folder (the subfolder name is chosen during the installation) and the client reads the
original in place:

```
<original M.A.X. folder>/                  the licensed data: MAX.RES, COLOR.PAL, *.WRL,
                                           *.SPW, *.FLC, *.MSC, *.MVE, missions
  BRH/                                     the install folder; any name, chosen at install
    game.exe, SDL3.dll                     the client (renamed from maxgame.exe)
    PATCHES.RES                            the project's mission descriptors/tables; the
                                           client cannot start without it
    maxint.json                            the intro subtitles (project asset)
    play.cmd                               the launcher: working folder + --patches + --user-dir
    settings.jsonc                         a template; an existing file is untouched
    saves/                                 the player saves (created by the game)
    missions/                              the category saves (campaign/training/scenarios)
    preferences.ini                        the in-game preferences (created by the game)
    logs/                                  written by the client at launch
    LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md
    uninstall.exe
```

The payload is about 18 MB on disk (the setup is about 5.3 MB): the client 14.1 MB,
SDL3 2.4 MB, `PATCHES.RES` 0.8 MB, `maxint.json` 29 KB and the documentation.

**Not in the package:** the original game data (MAX.RES, COLOR.PAL, the maps, sounds,
portraits, music, videos and missions) and the HD remaster (`target/remaster`,
`game-assets/hd`). HD is not shipped with the Windows installer; the client starts
pixel-perfect (`display.scale: 1`).

## How the client finds the original

The client resolves its catalog from the **launch working folder**
(`max_app::layout::detect`, `distro-installers.md` §B): from the working folder it finds
`MAX.RES` in the *parent* folder. All three launch paths set the working folder to the
install folder:

* the desktop shortcut ("Start in" is the install folder);
* `play.cmd` (`cd /d "%~dp0"`);
* the "Launch the game" box on the finished page (`SetOutPath` sets the working folder
  before `Exec`).

The installer enforces the layout: the folder page refuses a folder whose parent has no
`MAX.RES`, and a silent install into such a folder exits with code 2 and installs
nothing. The default install folder is probed from the GOG installer record
(`GOG.com\Games\1207663773`), the folder the setup runs from and the usual install
locations; when nothing is found, pick `<original>\<name>` on the folder page.

The shortcut and `play.cmd` pass `--patches "<install>\PATCHES.RES"` and
`--user-dir "<install>"`, so the packaged tables are used and the client's player data
has an explicit root. Launching `game.exe` from Explorer also works: Explorer sets the
working folder to the executable's folder, and `layout::detect` makes that folder (the
install folder inside the original) the player-data root — no save ever goes next to the
original `MAX.RES`.

`--data-dir` is deliberately not passed: an explicit data path would pin the data
directory, and the parent-folder discovery already finds the original in place.

### Where the player data goes

The client has two roots (`AppConfig::user_dir`/`game_root` vs `data_dir`):

* **the data directory** — the original M.A.X. folder: `MAX.RES`, `COLOR.PAL`, the maps,
  the media. The client only reads it;
* **the player-data root** — the install folder, passed as `--user-dir` by the shortcut
  and `play.cmd` (and resolved from the launch folder when `game.exe` is started
  directly): `saves/` (V70 saves and autosaves), `missions/` (the category saves:
  campaign, training, scenarios), `preferences.ini` (the in-game preferences) and
  `qa-uat/` (the UAT autosaves).

Keeping the player data in the install folder means the original folder is not polluted
with the port's save files (the original game keeps its own `save*.dta`/`.cam`/... there)
and the saves survive an update of the original game. The uninstaller removes only the
client's own files: `saves/`, `missions/` and `preferences.ini` stay, so the install
folder remains with the player's data and has to be deleted by hand when it is no longer
wanted.

`maxint.json` is the one file the installer writes outside the install folder: the
client reads the subtitles next to `MAXINT.MVE`, so the file is copied into the original
folder on the first install (an existing file is never overwritten) and it stays after an
uninstall — the next install reuses it.

## The wizard

Stock MUI2 screens only: no custom bitmaps, banners, header art or skin. Only the
texts are project-specific. The setup and the uninstaller carry the project icon
(`installer/game-icon.ico`) as their executable icon; the pages themselves stay
MUI's own screens.

| Page | Notes |
|---|---|
| language | RU / EN, MUI's dialog; nothing is written to the registry |
| welcome | the disclaimer and the install model (text) |
| folder | the install folder, defaulted to `<original>\BRH`; on leave the original-files checker warns about missing files (see "Original-files manifest and check") |
| components | "Game (required)" + "Desktop shortcut" (opt-in) |
| install | the stock progress page |
| finish | the stock page + the "Launch the game" checkbox |

The uninstaller: greeting → confirmation → removal → finished.

* Silent install: `MAXGAME-0.1.28a-setup.exe /S /D=<original>\<name>` (`/D` must be the
  last argument and must not be quoted).
* `/SHORTCUT` — the desktop shortcut for an unattended install; without it a silent
  install creates no shortcut. An existing shortcut is preselected on the components page.
* An "over-the-top" update replaces the client files and keeps `settings.jsonc`.
* Removal: the client files, the shipped assets, `logs/`, `settings.jsonc`, `uninstall.exe`
  and the optional desktop shortcut. The player data in the install folder (`saves/`,
  `missions/`, `preferences.ini`) is kept, so the folder remains and is deleted by hand.
* No registry entries and no Start Menu entries: the only item outside the install
  folder is the optional desktop shortcut.

## Original-files manifest and check

The installer carries two files in its own resources (they are not part of the
installed payload):

* `installer/original-files-manifest.json` — the manifest of the original game
  files the remake reads in place. Every group is `required`; there is no
  recommended category. The manifest also carries the name patterns, the
  explicit file names and, for the key files, the size and SHA-256. The list is
  the loader-derived `installer/data-inventory.json` without the project assets
  `PATCHES.RES` and `maxint.json`, which the installer supplies itself.
* `installer/scripts/check-original-files.ps1` — the checker.

| Severity | Groups | Files |
|---|---|---|
| required | core | `MAX.RES`, `COLOR.PAL` |
| required | worlds | 24 `*.WRL` planet maps |
| required | missions | 122 files: `SAVE*` saves, `DESCR*` briefings and `WIN9.CAM` |
| required | video | `MAXINT.MVE`, `MAXMVE1.MVE` and `MAXMVE2.MVE` |
| required | music | 13 `*.MSC` tracks |
| required | portraits | 71 `*.FLC` animations |
| required | sound | 272 `*.SPW` sound effects |

The 507 original files are the ones the loaders read. The `.FON` fonts are
**not** checked because the client embeds `FONT1.FON`, `FONT2.FON` and
`FONT5.FON`; `INTRO1.CAM` is cutscene data the remake does not read. The
manifest records these exclusions under `not_required`.

All 507 files are required. `MAX.RES` and `COLOR.PAL` are the startup minimum;
without the planet maps the surface is unavailable (the client also tries a
map resource inside `MAX.RES`), without the missions the mission list is empty
or incomplete, and without the videos, music, portraits and sounds the named
feature is skipped or falls back to a limited mode. The installer still warns
instead of blocking: the warning is not a refusal, but any missing or invalid
file is reported as an error.

The checker:

```powershell
powershell -ExecutionPolicy Bypass -File installer\scripts\check-original-files.ps1 -OriginalDir C:\MAX
```

* matches file names case-insensitively (the retail set mixes upper-case and
  lower-case names);
* verifies the size and SHA-256 of entries that carry them (the two key files)
  and treats a mismatch as invalid;
* prints every manifest file as present, missing or invalid, and the totals per
  group;
* exits with `0` when every file is present, `1` when any manifest file is
  missing or invalid, and `3` for a usage or manifest error (there is no
  separate recommended-only code);
* accepts `-Compact` (only the missing files, limited by `-MaxList`, default 8)
  and `-Manifest <path>`.

`-Compact` is the form the installer shows. In the wizard, `BrhValidateInstallDir`
still refuses a folder whose parent has no `MAX.RES` (the client cannot resolve
its catalog without it); after that check it runs the checker on the parent
folder (`$INSTDIR\..`). A result of 1 opens a warning message box with the
missing-file report and the installation continues: missing files never block
the installation. The script and the manifest are embedded in the setup,
extracted to `$PLUGINSDIR` and run with Windows PowerShell; they are not
installed.

Silent installs skip the folder page. The `/CHECKORIGINAL` diagnostic switch
checks the folder named with `/D` as the original game folder, installs nothing
and returns the checker exit code:

```powershell
MAXGAME-0.1.28a-setup.exe /S /CHECKORIGINAL /D=C:\MAX
```

Without `/S` the report is shown in a message box. Exit code `3` means the
check could not run (for example, PowerShell is unavailable).

## The build

```powershell
# everything: staging (the sha256 check of PATCHES.RES/maxint.json) -> makensis
powershell -ExecutionPolicy Bypass -File installer\scripts\build-installer.ps1

# a re-build without rebuilding the staging
powershell -ExecutionPolicy Bypass -File installer\scripts\build-installer.ps1 -SkipStage
```

The result: `installer/dist/MAXGAME-0.1.28a-setup.exe` (+ `build-info.json`).
The intermediate artifacts are outside git: `.tmp/installer/stage` (the payload and
`staging-report.json`).

`scripts/stage.ps1` copies `game.exe`, `SDL3.dll`, `PATCHES.RES`, `maxint.json`,
`play.cmd`, `settings.jsonc` and the documentation, verifies `PATCHES.RES` and
`maxint.json` against `data-inventory.json` (size + sha256) and refuses to stage a
`data/` or `remaster/` folder.

NSIS 3.x is required (`C:\Program Files (x86)\NSIS\makensis.exe`), PowerShell 5.1+.
The NSIS icon is `installer/game-icon.ico` (the multi-size project icon); the same
artwork is the AppImage icon (`game-assets/game-icon.png`). `build-installer.ps1`
refuses to run when the icon is missing.

## The G3 tests

```powershell
powershell -ExecutionPolicy Bypass -File installer\scripts\test-g3.ps1
```

The work root is `%TEMP%\maxgame-g3` (outside the repository on purpose: the client
searches the executable's ancestors for a data marker, and a checkout above the work root
would shadow the fake original). The gate builds a stand-in for the player's original
installation (a copy of `origins/max-original`, which has no `PATCHES.RES` and no
`maxint.json`) and checks:

* the manifest lists exactly the 507 original files of the inventory (the project
  assets `PATCHES.RES` and `maxint.json` excluded), marks every group required
  (no recommended category), and carries the inventory size and SHA-256 of
  `MAX.RES` and `COLOR.PAL`;
* the checker exits 0 on the complete original, 1 when any group is missing or
  a key file is corrupted, and its compact report names the missing files;
* the setup's `/CHECKORIGINAL` mode returns the same codes for the same folders
  and installs nothing;
* a silent install into an original folder with missing original files still
  succeeds (the warning does not block the installation);
* the setup is small — no original data and no remaster in the package;
* a silent install into `<original>\BRH`, the installed payload,
  its hashes against the inventory and the absence of `data/` and `remaster/`;
* the companion `maxint.json` next to `MAXINT.MVE` and the untouched original `MAX.RES`;
* the client launched from the install folder: `--new-game` loads `MAX.RES`/the planet map
  from the original and `PATCHES.RES` from the package, `--demo` runs a save from the
  original, and the client writes `logs/` into the install folder;
* the player data in the install folder: a `--uat --demo` run writes the slot-10 autosave
  and the per-turn saves there, and nothing new appears next to the original `MAX.RES`;
* the desktop shortcut only with `/SHORTCUT` (target, working folder, `--patches`,
  `--user-dir`) and no Start Menu folder;
* an upgrade that keeps `settings.jsonc` and the player data;
* an uninstall that removes the client and leaves the original data, the player data
  (`saves/`, `missions/`, `preferences.ini`) and the companion `maxint.json` in place;
* a silent install outside the original folder being refused (exit code 2, nothing installed);
* the absence of ARP entries and the untouched oracles.

## Linux: the portable tar.gz + AppImage (stage 4)

**Unlike Windows**, both Linux deliveries still carry the game data and the mandatory HD
remaster: they are portable, with no system install, and the data, the remaster and the
player data live in one directory.

**The archive** (`maxgame-0.1.28a-linux.tar.xz`, ~247 MiB) unpacks into the game
directory:

```
maxgame-0.1.28a-linux/
  maxgame                    the client (rpath $ORIGIN/lib)
  lib/libSDL3.so.0           SDL3 bundled
  run.sh                     a launch with LD_LIBRARY_PATH (an equivalent)
  data/                      509 files, the sha256 checked against data-inventory.json
  remaster/                  the mandatory HD remaster (*.ktx2 + the manifest)
  saves/, missions/          empty; the game writes here
  settings.jsonc             the window/resolution template
  LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md
  SHA256SUMS                 the hashes of all 526 package files
```

**The AppImage** (`MAXGAME-0.1.28a-x86_64.AppImage`, ~291 MiB) — one file, a
double click:

```
AppDir/
  AppRun, maxgame.desktop, maxgame.png (+ .DirIcon)
  data/, remaster/           the same data and remaster inside the image
  usr/bin/maxgame            rpath $ORIGIN/../lib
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
powershell -ExecutionPolicy Bypass -File installer\scripts\build-linux-distro.ps1

# reuse the built Linux binary (.tmp/linux-dist/target)
powershell ... -SkipBuild

# only the G4 gate on the ready artifacts
powershell ... -GateOnly
```

The artifacts — `installer/dist/linux/` (outside git): the archive, the AppImage,
`SHA256SUMS`, `staging-report.json`, `g4-summary.json`, `g4.log`. The intermediate
files — `.tmp/linux-dist/`. Inside the container run `linux/build-distro.sh`
(the build + packaging) and `linux/gate-g4.sh` (the gate), the sources `linux/AppRun` and
`linux/maxgame.desktop`; `linux/Dockerfile` — the image.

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
