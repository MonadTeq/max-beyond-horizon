# max-resources-viewer

Viewing and classifying the `MAX.RES` (M.A.X.) resources + batch image export
to PNG. A standalone Cargo project (its own `Cargo.lock`), with path
dependencies on `max_assets` and `max_render`; not part of the `game-client`
workspace.

![Editor: MAX.RES, the resource list, the frame-strip preview and metadata](screenshot.png)

*A screenshot of a real SDL3 window on Windows: `SPLYTRCK` selected, 8 frames.*

## Features

* **Classifier**: for all 1828 `MAX.RES` entries — `kind`
  (`simple`/`big`/`sprite`/`shadow`/`cursor`/`non-image`), class
  (`ui/panels`/`ui/controls`/`units/sprites`/`effects/sprites`/`units/portraits`/`misc`),
  offset/size, dimensions, frame count, palette,
  hot spot, first bytes.
* **Batch export** `--export`: PNGs by class + `manifest.csv` + a report.
  Works without SDL.
* **UI**: a list with filter and scrolling, frame/frame-strip preview with zoom
  and pan, metadata; for non-images — the type, the reference and the hex of
  the first bytes.
* **Start without arguments**: `MAX.RES` search next to the exe / in the CWD /
  up the tree, then a native dialog with the `*.RES` filter; `COLOR.PAL` —
  next to the archive or a stub palette with a warning.
* **Export of 1069 PNGs** from the real `MAX.RES` ≈ 10.1 MB (see
  [`game-assets/README.md`](../../../game-assets/README.md)).
* **No console window**: the `.exe` always builds with the Windows (GUI)
  subsystem, a double click opens only the editor window. Headless modes
  duplicate the output into files — see «Headless-mode logs».
* **Tests** on the real archive: 1828/1828, known tags, PNG sizes, idempotency.

## Build

### Headless (without SDL) — always

```sh
cd qa/tools/max-resources-viewer
cargo build --release
cargo run --release -- --export \
  ../../../origins/max-original/MAX.RES ../../../origins/max-original/COLOR.PAL ../../../game-assets
```

### Windows + SDL3 via vcpkg (like `max_app`)

```powershell
vcpkg install sdl3:x64-windows
$env:VCPKG_ROOT = "C:\path\to\vcpkg"
cargo build --release --features sdl-vcpkg
# or in one command (MSVC + vcpkg, the DLL next to the exe, the package in dist\):
powershell -ExecutionPolicy Bypass -File build.ps1
```

`SDL3.dll` must be next to the `.exe` or in `PATH`. After the build `build.ps1`
checks the PE header: Subsystem=2 (GUI), otherwise a double click would open a
console (`cicd/scripts/pe-subsystem.ps1`).

### Windows + a ready SDL3 (the no-vcpkg variant)

Download `SDL3-devel-<ver>-VC.zip` from github.com/libsdl-org/SDL, unpack it
and point the linker at the `lib\x64` directory:

```powershell
$sdl = "D:\dev\max-port-debug\bin\sdl3-3.4.20\SDL3-3.4.20"
$env:PATH = "$sdl\lib\x64;$env:PATH"
$env:RUSTFLAGS = "-L native=$sdl\lib\x64"
cargo build --release --features sdl
```

This is exactly how the screenshot above was built (SDL3 3.4.20; `build/` is
not in git).

### Linux

```sh
sudo apt install libsdl3-dev
cargo build --release --features sdl
```

`--features sdl-from-source` builds SDL3 from source (cmake needed).

## Run

At UI startup `MAX.RES` is searched in this order:

1. the command-line argument — `--res PATH` or the positional `max-resources-viewer PATH`;
2. default paths:
   * next to the `.exe` — `<exe_dir>/MAX.RES`, `<exe_dir>/origins/max-original/MAX.RES`;
   * up the tree from the `.exe` directory — `<ancestor>/origins/max-original/MAX.RES`
     (so a run from `target/release` finds the repository root);
   * in the current directory — `./MAX.RES`, `./origins/max-original/MAX.RES`;
   * up the tree from the current directory — `<ancestor>/origins/max-original/MAX.RES`;
3. if nothing is found — the native dialog **«Укажите файл MAX.RES»** (quoted UI, RU)
   with the `*.RES` filter (SDL3). The editor window opens only after the
   choice: the application waits for the user's decision.

Cancelling the dialog is not an emergency, but there is nothing to work with: a
message is written to `max-resources-viewer-error.txt` in the current directory
(there is no console with the GUI subsystem), the process exits with code **1**:

```
error: выбор MAX.RES отменён — редактор не открыт. (quoted log, RU)
       Укажите файл аргументом: max-resources-viewer --res <MAX.RES> (quoted log, RU)
```

`COLOR.PAL` is searched next to the chosen `MAX.RES`. If the file is absent (or
an explicit `--pal PATH` is unreadable and there is no neighbor either), the
editor **keeps working**: a warning appears in stderr and in the window status
line, and the preview is drawn with a stub palette (256 gray shades). This
allows opening a single `MAX.RES` from any directory without copying the
palette.

```sh
# UI from the repository root: MAX.RES is found at ./origins/max-original/MAX.RES
./qa/tools/max-resources-viewer/target/release/max-resources-viewer

# explicit paths + the initial selection
cargo run --release --features sdl -- --res ../../../origins/max-original/MAX.RES \
                    --pal ../../../origins/max-original/COLOR.PAL \
                    --select TANK

# the same with the positional argument
cargo run --release --features sdl -- ../../../origins/max-original/MAX.RES --select TANK

# save a UI frame and exit (a headless render check)
cargo run --features sdl -- --res ../../../origins/max-original/MAX.RES \
  --pal ../../../origins/max-original/COLOR.PAL --shot out.png --select FRAMEPIC
```

The headless commands (`--export`, `--report`) work as before: no dialog, paths
are passed as arguments, `COLOR.PAL` is mandatory for `--export`. The result of
these commands is additionally written to a file — see below.

Without `--features sdl` the binary still builds and knows `--export`/
`--report`; an attempt to open the UI ends with a clear error.

### Headless-mode logs (the GUI subsystem)

The binary always builds with the Windows (GUI) subsystem, so a double click
opens no console; the `.exe` has no stdout/stderr in the terminal. So that the
`--export`/`--report` result is not lost, it is duplicated into a file:

| Mode | Result file |
|---|---|
| `--export <RES> <PAL> <OUT_ROOT>` | `<OUT_ROOT>/export-log.txt` — next to the class directories and `manifest.csv`; the full per-entry report — `<OUT_ROOT>/EXPORT-REPORT.txt` |
| `--report <RES> [PAL]` | `./report.txt` — in the current directory |
| any error (including the UI and the dialog cancel) | `./max-resources-viewer-error.txt` — in the current directory |

`--export`/`--report` errors go both to their log (`export-log.txt`/`report.txt`)
and to `max-resources-viewer-error.txt`. If `OUT_ROOT` is not passed (not
enough arguments), `export-log.txt` is written to the current directory. The
stdout output is kept: under `cargo run` or with redirection it is visible as
before.

```powershell
# the help and the report result are available via a file/redirection:
max-resources-viewer.exe --help > help.txt
max-resources-viewer.exe --report ../../../origins/max-original/MAX.RES
Get-Content .\report.txt
```

### Manual dialog check

The search order, the cancel branch (a dialog mock) and the dialog-path build
are checked automatically; the native dialog itself is convenient to check by
hand:

1. copy `max-resources-viewer.exe` and `SDL3.dll` into an empty directory
   (without `MAX.RES`/`origins/max-original`, and outside the repository);
2. run the `.exe` without arguments from that directory;
3. make sure a dialog with the title «Укажите файл MAX.RES» (quoted UI, RU) and the
   `*.RES` filter opened, and the editor window did not;
4. choose `MAX.RES` — the editor must open; without a neighboring `COLOR.PAL`
   a warning and a gray preview appear;
5. repeat the run and press «Отмена» (quoted UI, RU) — the cancel message goes to
   `max-resources-viewer-error.txt` (current directory), exit code 1.

A Windows check without a manual click: the dialog can be closed with the ×
through `WM_CLOSE`; the process exits with code 1 and the same message in
`max-resources-viewer-error.txt` (this is how this scenario was verified).

## Hotkeys

| Key | Action |
|---|---|
| `Up` / `Down` | row selection |
| `PgUp` / `PgDn` | a page |
| `Home` / `End` | first/last |
| `+` / `-` | preview zoom (1×…8×) |
| `0` | reset zoom/pan |
| `F5` | fit the preview |
| `F3` | focus the search field |
| a printable character | append to the filter (search turns on by itself) |
| `Backspace` | delete a filter character |
| `Delete` | clear the filter |
| `Enter` | apply the filter (drop focus) |
| mouse wheel | preview scroll (or the list under the cursor) |
| LMB drag on the preview | pan |
| `F12` | save the frame to `max-resources-viewer-screenshot.png` |
| `Esc` | exit |

The filter is a case-insensitive name substring («tank» → `TANK`, `S_TANK`,
`TANK1`, …). A row click selects, a field click focuses the search.

## CLI

```
max-resources-viewer [--res PATH] [--pal PATH] [--select TAG] [--shot OUT.png]
max-resources-viewer [MAX.RES]
max-resources-viewer --export <MAX.RES> <COLOR.PAL> <OUT_ROOT>   # result: <OUT_ROOT>/export-log.txt
max-resources-viewer --report <MAX.RES> [COLOR.PAL]            # result: ./report.txt
max-resources-viewer --help
```

`--res` and the positional `MAX.RES` are equivalent; without a path the
search/dialog from the «Run» section works.

`--export` prints a summary (also saved into `<OUT_ROOT>/export-log.txt`):

```
entries: 1828  images: 1070 (ui/panels 165, ui/controls 401, units/sprites 144, units/portraits 105, effects/sprites 26, misc 229)
kinds: simple 649, big 152, sprite 162, shadow 78, cursor 29
non-images: 758
  wav-ref  607
  wrl-ref  24
  flc-ref  71
  msc-ref  16
  mve-ref  3
  script   3
  text     2
  data     32
written: 1069 PNG (10139355 bytes), duplicate paths skipped: 1; errors: 0
```

## How classification works

The order (details — `src/model.rs`):

1. **cursor** — only the `CURSOR_RESOURCES` tags and the exact size
   `8 + w*h*frames`. Otherwise `HANDPTR` is structurally indistinguishable from
   a simple image;
2. **shadow** — only `S_*`, `decode_shadow`;
3. **simple** — `SimpleImage` and the exact size `8 + w*h`;
4. **sprite** — `decode_sprite` (checks all frames/rows);
5. **big** — `BigImage` + a header check (`0 < w,h ≤ 1024`): the decoder is
   intentionally tolerant to short RLE, and without the check it «successfully»
   reads even `ATTRIBS`/`TIPS`;
6. fallback `shadow`/`cursor` for non-standard tags;
7. otherwise **non-image**: an ASCIIZ reference (`.spw`/`.wrl`/`.flc`/`.msc`/`.mve`),
   TTF (`FONT_*`/`FFTM`), text/script (`;`/`[`), binary `D_*`.

The class (`src/model.rs`, `image_category`): `S_*` shadows and the 92
`UNIT_SPRITES` names → `units/sprites`, except the 20 effect `UnitType`s
(`AIREXPLD`, `ROCKET`, …) and their 6 shadows → `effects/sprites`; the `P_*`/`A_*`
portraits → `units/portraits`; cursors → `ui/controls`; `I_*`, `E_*`, markers,
planets, logos, `CH_CN*`/`CH_TM*` → `misc`; the other interface images →
`ui/controls` when the tag has a state sibling (`_U`/`_D`, `_ON`/`_OF`, …) or is
an arrow/slider/end-turn button, otherwise `ui/panels`. The widget set is computed
archive-wide (`control_tags`), because a widget is only recognisable by its
sibling state.

## Export

Sprite/shadow/cursor frames are laid out as a horizontal strip by the hot spot.
Transparency is real alpha (RGBA PNG); fully opaque frames are written as RGB
(palette PNG). The shadow — black with alpha 160. Names:
`TAG_WxH_Nf[_ownpal|_mask].png`.

The full field list — `manifest.csv` at the export root
(`index,name,offset_hex,size,kind,category,width,height,frames,palette,
transparent,non_image,ref,file`); the `file` column holds the class-relative path
(`ui/panels/…`, `units/sprites/…`).

## Tests

```sh
cargo test                 # 38 unit + 4 integration on the real MAX.RES/PATCHES.RES
cargo test --features sdl  # the same + the SDL layer and dialog build
```

Checks:

* `all_1828_max_res_entries_are_classified` — 1828 entries, 1070 images,
  758 non-images; every entry has a kind/class/subtype; the class counters
  (165 panels, 401 controls, 144 unit sprites, 26 effect sprites, 105 portraits,
  229 misc);
* `known_tags_have_expected_kind_and_category` — `FRAMEPIC`, `TANK`, `S_TANK`,
  `AIREXPLD`, `S_LRGRBL`, `BUILD_ON`, `HANDPTR`, `SNOW_PIC`, `PANELTOP`,
  `P_TANK`, `I_TANK`, `TANK1`, `SNOW_1`;
* `font_ttf_in_patches_is_non_image_ttf` — `FONT_1` from `assets/PATCHES.RES`;
* `export_of_selected_images_has_expected_dimensions_and_is_idempotent` —
  `TANK`/`FRAMEPIC`/`SNOW_PIC`: the strip/picture sizes and a byte-wise repeat;
* `startup::tests::*` — the `MAX.RES` search order (argument → exe → CWD →
  up the tree), the dialog cancel/error through a mock, the `COLOR.PAL` search
  next to the archive and the stub palette.

## Internals

| Module | Purpose |
|---|---|
| `model.rs` | the classifier, categories, statistics, non-image |
| `render.rs` | RGBA rasterization: palette, transparency, frame strip |
| `export.rs` | PNG writing + `manifest.csv` + the report |
| `png.rs` | a PNG codec (a copy of `max_app::qa::png`, RGBA added) |
| `ui.rs` | the pure state/frame rendering (no SDL), tested headless |
| `startup.rs` | the `MAX.RES`/`COLOR.PAL` search, the start order, the stub palette |
| `app.rs` | the SDL3 window, input, presentation (feature `sdl`) |
| `dialog.rs` | the native `MAX.RES` picker dialog via SDL3 FFI (feature `sdl`) |
| `main.rs` | CLI and the headless/UI choice; the `--export`/`--report` file logs |

`ui.rs` renders the same frame that goes to SDL; `--shot`/F12 save it without a
window. The real window screenshot was taken from a running `.exe` (Windows,
SDL3).

The dialog uses `SDL_ShowFileDialogWithProperties` from `sdl3-sys` directly: the
safe wrapper `sdl3::dialog::show_open_file_dialog` (crate 0.22.1) cannot set a
title, while `SDL3.dll` 3.4.20 exports the properties variant (verified with
`dumpbin /exports`). `unsafe` is isolated in the binary's `dialog.rs`; the
library still builds with `#![forbid(unsafe_code)]`.
