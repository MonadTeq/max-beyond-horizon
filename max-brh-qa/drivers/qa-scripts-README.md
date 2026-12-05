# The M.A.X. client QA scripts (layers 2–4)

This directory is layer 2 (**the scripted UI driver**), layer 3 (**golden frames**) and
their CI harness from `max-brh-docs/qa-plan.md`. Everything runs **in-process, without SDL, a window
or the network**: the `max_app` screens and the game loop are pure functions of `InputEvent`,
so the script presses the same buttons a player would with the mouse and gets the same frames.

```
max-brh-qa/
├── scripts/sp-full.qa          # a single-player game: New Game → Options → Planet → Players → 3 turns with the AI
├── scripts/hs-2.qa             # two-player hot-seat: the "Begin turn" windows, 2+ rounds, team alternation
├── scripts/visual-screens.qa   # a walk over all screens; the frames = the golden/ benchmarks
├── scripts/victory.qa          # a game to the "victory" outcome + the victory screen
├── golden/*.png                # the visual-screens.qa benchmarks (20 frames, ~2.2 MiB)
└── scripts/README.md
```

The driver lives in the library (`max-brh/crates/max_app/src/qa/`), and the examples —
are thin CLI wrappers (the commands — from `max-brh/`, the paths to the scenarios/benchmarks — through
`../max-brh-qa/`):

```sh
cd max-brh

# layer 2: run a scenario (log.txt + PNGs into the output directory)
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/sp-full.qa ../max-brh-qa/out/sp-full

# layer 3: compare the frames with the benchmarks
cargo run -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual-screens ../max-brh-qa/golden
```

The `qa_run` exit code: **0** — all steps ran, **1** — an `assert` or
command failed (the text in stderr and `log.txt`), **2** — bad CLI arguments.

## The `.qa` script format

One line — one command. `#` starts a comment (inside `"…"` it does not),
empty lines are ignored, the command-name case does not matter.
**The coordinates are 640×480 frame pixels** (the original window), the same window the
`shot` frames draw, so the script works the same on Windows and in Docker.

### Low-level commands (exactly like the player's input)

| Command | What it does |
|---|---|
| `click X Y` | the left button in frame pixels → `InputEvent::MouseClick` |
| `rclick X Y` | the right button (selection/context; mode cancellation) |
| `key ENTER\|ESC\|TAB\|BACKSPACE\|UP\|DOWN\|LEFT\|RIGHT\|<char>` | a key |
| `type "text"` | printable characters one by one (the name field, chat, the victory limit) |
| `wait N` | up to N frames until the game is ready for input (the player turn, the transition window or the game end) |
| `tick N` | exactly N game-loop frames (`App::local_update`) |
| `shot NAME` | a 640×480 frame PNG into `<out_dir>/NAME.png` |
| `assert …` | a state check (the table below); a failure → exit 1 |
| `save NAME` | the local-game `MXLS` container (`App::write_local_save`) |
| `load NAME` | a new local game from a **V70** save (`*.CAM`) |
| `exit` | stop the script (success) |

### High-level commands (readable scenarios)

| Command | What it does |
|---|---|
| `menu new_game` | the main menu's `New Game` → the New Game submenu → `Custom Game` → the Options screen |
| `menu multiplayer` | `Multiplayer Game` → `Multiplayer Menu` |
| `menu hot_seat` | `Multiplayer Menu` → `Hot Seat Game` → the hot-seat setup |
| `menu join` | `Multiplayer Menu` → `Join Network Game` → the game list (the lobby client — a QA stub, 2 deterministic games) |
| `setup done` | the current setup screen's `Done` button (Options → Planet → Players → the game start) |
| `setup cancel` | the `Cancel` button |
| `setup random` | the `Random` button on the planet screen |
| `players SLOT human\|computer\|none` | a click on the team-type button in the slot `0..3` (RED/GREEN/BLUE/GRAY) |
| `select X Y` | a left click + a check that an **own**-team unit is selected |
| `select unit N` | a left click on the player's N-th **mobile** unit (the camera centers on it) |
| `move X Y` | a right click + a check that the movement order was accepted |
| `move grid X Y` | the same by a map cell (0..111), if it is visible in the map area |
| `move near` | an order to a neighboring free cell of the selected unit (the 8-direction sweep) |
| `end_turn` | a click on the `End Turn` button + spinning frames until the game returns to input (the AI turn/transition window) |

The high-level commands do not "bypass" the UI: each reduces to the same
`InputEvent` that `main.rs` sends, and then checks the result
(selection, order, screen switch) — a typo in the coordinates fails instead of
staying silent.

### The checks (`assert`)

| Check | Meaning |
|---|---|
| `assert turn=3`, `turn>=3`, `turn<=3`, `turn>3`, `turn<3` | `GameState::turn_counter` |
| `assert team=1` / `team=GREEN` | `state.active_turn_team` (0..3 or RED/GREEN/BLUE/GRAY) |
| `assert units>=4` | the unit count in the state |
| `assert screen=InGame` | the current screen: `MainMenu`, `JoinList`, `CreateForm`, `MultiplayerMenu`, `Options`, `Planet`, `Players`, `LocalSetup`, `GameOver`, `InGame` |
| `assert phase=PlayerTurn` | the local-game phase: `PlayerTurn`, `AiTurn`, `Advancing`, `Finished` |
| `assert notice=RED` / `notice=none` | the "Begin turn" window (M-HS) is open for the team |
| `assert victory` / `assert defeat` | the game outcome (`LocalOutcome`) |
| `assert selected` | the player's mobile unit is selected |
| `assert digest=0xBEEF` | the state snapshot's CRC16 (`App::digest`) |

On a failure `log.txt` gets the step line and the **actual** value
(`assert turn=3: фактически turn=1` — quoted log, RU: "actually turn=1"), the run stops, `qa_run` → exit 1.

## The scenarios and what they check

| Script | Coverage | Result |
|---|---|---|
| `sp-full.qa` | the main menu → Options (No Limit, Turn Based) → Planet → Players (`RED` human, `GREEN` computer) → a game: `select unit`, `move near`, 3 × `end_turn` with AI turns, `assert turn>=3`, an `MXLS` save | **PASS** (38 steps, 9 frames, ~380 loop frames) |
| `hs-2.qa` | `Hot Seat Game` → 2 humans → the "Begin turn" window for RED and GREEN, `assert team` alternates, 3 rounds, confirming the window with `key ENTER` | **PASS** (50 steps, 10 frames) |
| `visual-screens.qa` | 20 snapshots across all screens (main menu, the New Game submenu, the Tips window, the GameSetupMenu mission list, introduction, credits, options, planet, players, mobilize, landing, game, mine-selected, portrait, survey, winloss, multiplayer, the join list); the game honestly ends by the Duration=1 turn limit | **PASS** (451 frames, 20 frames = the benchmarks) |
| `victory.qa` | a game to the outcome: the 1-turn limit → `assert victory`, `assert phase=Finished`, the victory screen | **PASS** (26 steps, 3 frames) |
| `sp-tb.qa` | Turn Based SP: a RED human + GREEN/BLUE computers, `end_turn` three times, `assert turn`, `endturn-frames<3000`, an `MXLS` save | **PASS** (2719 frames, 3 frames) |
| `combat-tb.qa` | Turn Based combat: `spawn` a rocketeer and a tank, `click enemy` (attack), the `ROCKET` projectile, the explosion over the `image_index` frames, `assert unit-order`, `endturn-frames<2000` | **PASS** (193 frames, 8 frames; 12 000 before the fix) |

About `victory.qa` — a **deliberate pending** on elimination: the `.qa` language has no
"destroy a unit" command, and an honest fight with the AI takes many turns, so
the victory here is by the game condition (`Duration`), not by elimination. The
"eliminate the AI → victory" path is covered by the test
`crates/max_app/tests/local_sp.rs::eliminating_the_ai_wins_and_the_game_over_screen_renders`
(layer 1). Layer 2 will close it when the language gets a damage/destruction command.

## Golden frames (layer 3)

The benchmarks — `../max-brh-qa/golden/*.png`, exactly the frames that
`visual-screens.qa` shoots (the comparison by the file name: `golden/NAME.png` ↔
`<out>/NAME.png`). The drift threshold (as in `max-brh-docs/qa-plan.md`):

* a pixel "changed" if `max(|ΔR|, |ΔG|, |ΔB|) > 30`;
* a frame "drifted" if more than **1 %** of the pixels changed (3072 of 307 200);
* for every drifted frame `qa_golden_check` writes `diff-NAME.png`
  (a white background, the red — diverged pixels) and exits with code 1 and
  a file list.

The storage format: the PNG that `qa::png` writes (an in-house codec without external
crates). The M.A.X. frames are 8-bit paletted graphics, so at ≤256 colors
an indexed PNG is written (1 byte/pixel + `PLTE`), otherwise truecolor.
The result: **8 benchmarks ≈ 865 KiB** (the raw frames would be ~7 MB), the largest —
`game.png` (~183 KiB, 257 colors: the chrome palette + the status text color).

### Benchmark regeneration (after a deliberate visual change)

```sh
cd max-brh

# 1. shoot the frames with the script
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/visual-screens.qa ../max-brh-qa/out/visual-screens

# 2. see what changed (without --update the benchmarks are untouched)
cargo run -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual-screens ../max-brh-qa/golden
#    → ДРЕЙФ name.png: N пикселей (M %), diff ../max-brh-qa/out/visual-screens/diff-name.png   (quoted output, RU: "DRIFT name.png: N pixels (M %), diff ...")

# 3. inspect the diff-*.png with your eyes: is the change expected?

# 4. fix the new benchmarks and commit them together with the change
cargo run -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual-screens ../max-brh-qa/golden --update
git add ../max-brh-qa/golden && git commit -m "..."
```

The rule: the benchmarks are **not** updated "to make CI green". First
the drift is explained (a bug or a deliberate change), then the benchmarks
are updated — in the same commit as the render change.

The `qa_golden_check` options: `--threshold N` (the per-channel threshold, default 30),
`--ratio R` (the pixel fraction, default 0.01), `--diff-dir DIR`, `--update`.

## CI (layer 4)

`ci.sh` (Docker `rust:1.94.0-bookworm`) and `.github/workflows/ci.yml` contain
the same **qa** stage (`3/3` in `ci.sh`):

```sh
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/sp-full.qa ../max-brh-qa/out/sp-full
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/hs-2.qa ../max-brh-qa/out/hs-2
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/visual-screens.qa ../max-brh-qa/out/visual-screens
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/victory.qa ../max-brh-qa/out/victory
cargo run -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual-screens ../max-brh-qa/golden
```

`set -e` + exit 1 of `qa_run`/`qa_golden_check` = red CI. The `max-brh-qa/out/`
directory (logs, frames, diffs, `*.mxs`) does not go into git. In GitHub Actions, on a stage
failure the logs and frames go as the `qa-artifacts` artifact.

## The driver tests (layer 1 for layer 2)

* `src/qa/script.rs` (unit) — the parser: all commands, operators, coordinates,
  errors with the line number;
* `src/qa/png.rs` (unit) — the PNG round-trip, the paletted and truecolor modes,
  CRC/Adler, the comparator;
* `src/qa/runner.rs` (unit) — the config, the lobby client, the screen/phase names;
* `tests/qa_driver.rs` (integration) — all parser commands, a full run of
  `../max-brh-qa/scripts/sp-full.qa`, an `assert` failure → `passed=false` (in the CLI → exit 1),
  a V70-save `load`, the PNG/golden round-trip.

```sh
cd max-brh && cargo test -p max_app --lib qa:: && cargo test -p max_app --test qa_driver
```

## Limitations

* **`load` understands only V70** (`*.CAM`): the `MXLS` container (the `save`
  command) has no state deserializer — see `max-brh-docs/plan-modes.md`; `save`
  is checked by the round-trip in `tests/local_sp.rs` and here is written as an artifact.
* **The network is not started**: `menu join` uses the lobby-client stub
  (`QaMenuClient`, 2 deterministic games) — layer 4 (`live-smoke.sh`)
  stays a separate release gate.
* **The PNG decoder** understands the `stored` and `fixed Huffman` deflate blocks — what
  `qa::png` writes. Dynamic Huffman (the `libpng`/`optipng` output) is rejected:
  the benchmarks are regenerated only through `qa_run`, not by third-party utilities.
* **Eliminating the AI** by a script is unreachable (no damage command) — `victory.qa`
  wins by the game condition, see above.
* The AI turns are spun through frame loops (`App::local_update(0.0)`), so
  the run is deterministic: two `visual-screens.qa` runs give 0 differing
  pixels (verified).

## How to add a scenario

1. Create `../max-brh-qa/scripts/NAME.qa` (the format above), take the coordinates from the frames
   (`shot` + viewing the PNG).
2. Run locally: `cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/NAME.qa ../max-brh-qa/out/NAME`.
3. If the scenario checks a screen that must be in golden — add
   the `shot` to `visual-screens.qa` (not to a new file), regenerate the benchmarks.
4. Add the run to `ci.sh` (stage 3/3) and `.github/workflows/ci.yml` (the `qa` job).
