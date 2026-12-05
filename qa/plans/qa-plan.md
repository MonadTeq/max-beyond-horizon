# The M.A.X. client QA strategy (playbook)

The goal: the build is checked **automatically as playable** before every release.
The problem: a manual mouse UI test (Windows) is slow and irreproducible; the build
"is far from playable" — regression barriers are needed at every level.

**Status:** layers 1–4 and the scenario recording (2.5) are implemented, layer 5 —
manual/semi-automatic (Windows). The evidence and commands:
`max-brh-qa/scripts/README.md`, `build/qa-*.log`.

## The test layers (the pyramid)

| Layer | What it checks | Where | Frequency | Status |
|---|---|---|---|---|
| 1. Unit/integration (780+ tests) | the core/net/render/assets logic + the QA parser/driver | cargo test | every commit | **done** |
| 2. **The scripted UI driver (in-process)** | the full player path: menu → setup → a game → orders → turns → victory, state asserts | `qa_run` without SDL | every commit | **done** (`max_app/src/qa/`, 18 scenarios) |
| 2.5. **The manual-game recording (recorder)** | a window → a `.qa` scenario for layer 2 (`click/rclick/key/type/wait`) | `max-brh --record` | on a manual run | **done** (`max_app/src/qa/recorder.rs`) |
| 3. **Golden screen frames** | the 1:1 visuals (pixel drift) | a qa script + diff | every commit | **done** (`qa_golden_check`, 87 benchmarks: visual 15 + production 27 + upgrade 3 + research 2 + cargo 5 + move-input 6 + research-help 9 + unit-menu 4 + allocate 5 + preferences 4 + xfer 4 + ai-turn 3) |
| 4. A live network smoke | 2 clients × 10 turns CRC (and 3 clients) | live-smoke.sh / live-smoke-3.sh | a release gate | **done** (P5: 2×10, 3×10 PASS) |
| 5. A real windowed mouse run (Windows) | SDL/input/sound on the live binary | ui-test-sp.ps1 and the like | a release gate, manually/semi-auto | per the plan |

The key idea of layer 2: the max_app screens and the game loop are **pure functions of
InputEvent** (ui.rs/setup.rs/panels.rs/local.rs need no SDL). So the whole player
path is reproducible without a window: an action script → the same handlers as the mouse's →
PNG frames + asserts (turn_counter, active_team, units, digest, victory).

## The scripted driver (layer 2)

- The example: `cargo run -p max_app --no-default-features --example qa_run -- <script.qa> <out_dir>`
  (`--data-dir`, `--assets-dir`, `--frame-limit` — the options).
- The implementation: `max_app/src/qa/` — `script.rs` (the parser), `runner.rs`
  (execution through the same `Screen::handle_input` / `handle_session_input` /
  `App::local_update` as in `main.rs`), `png.rs` (the PNG codec and the comparator without
  external crates).
- The script language (line by line), the coordinates — 640×480 frame pixels:
  - `click X Y` / `rclick X Y` / `key ENTER|ESC|T|...` / `type "text"` — like real input;
  - `wait N` (up to N frames until the game is ready for input), `tick N` (exactly N frames);
  - `shot name` — a frame PNG (640×480);
  - `assert turn=N` / `team=N` / `units>=N` / `digest=HEX` / `screen=InGame` /
    `phase=PlayerTurn` / `notice=RED` / `victory` / `defeat` / `selected`;
  - `save file` (`MXLS`) / `load file` (V70 `*.CAM`) / `exit`;
  - the high-level ones: `menu new_game|multiplayer|hot_seat|join`,
    `setup done|cancel|random`, `players <slot> human|computer|none`,
    `select X Y` / `select unit N`, `move X Y` / `move grid X Y` / `move near`,
    `end_turn`.
- The scenario coverage (`max-brh-qa/scripts/*.qa`, all — PASS):
  1. `sp-full.qa` — New Game → Options → Planet → Players (a RED human,
     a GREEN computer) → mobilization (`mobilize buy` ×2 + Done) → the landing-point
     selection (`landing grid 30 22` + Done; the point differs from the starting
     quarter — the frame proves the selection was applied) → unit selection,
     a movement order,
     3 × End Turn with AI turns, `assert turn>=3`, `save` (MXLS);
  2. `hs-2.qa` — 2-human hot-seat: the start phases for GREEN and RED in turn
     (mobilization + landing), the "Begin turn" windows for RED and GREEN,
     3 rounds, `assert team` alternates, confirming the window with Enter;
  3. `visual-screens.qa` — a walk over ALL screens with `shot` (the golden benchmarks,
     including `mobilize.png` and `landing.png`);
  4. `victory.qa` — a game to victory (the 1-turn limit) + `assert victory`;
     eliminating the AI by a script is unreachable — pending, covered by a layer-1 test;
  5. `production.qa` — P2: a constructor → BuildMenu → TRAINHAL in 10 turns
     (`assert site=large` + `assert site=drawn` — the LRGTAPE/LRGCONES/LRGSLAB
     construction site on the map and every decal yields pixels;
     the slab-growth and constructor-cycle `anim` frames; `assert site=none`
     after completion) → a factory → INFANTRY in 2 turns;
  6. `save-load.qa` — P3: two turns → `save_v70` (a real V70) → the
     `Save Game` window (`key s`, the `save-menu` frame) → `load` in a fresh state →
     `assert turn=3`, `assert units=20` (after `ai A.3` the AI starts building on
     its turn: +6 site-decal units; the same 20 in the save and after the load) →
     `end_turn` after the load;
  7. `soak-100.qa` — P4: 100 human+AI turns, shots/`mem` every 20 turns,
     `assert turn=101`, a V70 save at the 100th turn;
  8. `edge-cases.qa` — P4 TC-1106/1111/1112: 50+50 clicks (menu/map),
     non-ASCII chat/name input, a repeated start;
  9. `upgrade.qa` / `research.qa` — P6: the upgrades screen and powering a Research
     Center to level 1;
  10. `cargo-full.qa` — P7: the full `CargoMenu` (15 purchase types, cargo,
      the 62-type modernization, upgrade before landing);
  11. `move-input.qa` — TC-0601/0603/0604 through the whole path **by clicks**:
      menu → mobilization → the `Enter` landing → a click on your own `Surveyor`
      (`assert selected`, `assert unit-pos=23,21`) → RMB (`assert preview`,
      `assert log=Move:`) → `End Turn` → a repeated click (`assert unit-pos=24,21`),
      then RMB on the selected unit (`assert log=Unit stats`, `assert
      unit-stats=open`) and `Esc`. The camera after landing — on the mine (the "the unit
      does not move" regression);
  12. `research-help.qa` — P8: `?` on Options/Planet/Players and the mobilization's `Help`
      (`OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP`/
      `CARGO_SETUP`, `PageDown`/`PageUp`/`Done`), `ResearchMenu` (`R`,
      `RSRCHPIC`), the screen's `Help` (`RESEARCH_SETUP`) and the panel's
      (`GAME_SCREEN_SETUP` + `Keys`), the Attack→Shots allocation and `Done`;
      in 16 turns Shots=1, Attack=0;
  13. `unit-menu.qa` — TC-0622–0626: the unit command menu (the C++
      `GameManager_PopupButtons`). Buying a tank and a builder → landing →
      `select type Tank` → `unit-menu open` (a repeated click on the selected
      unit) → the tank's items (`sentry`/`enter`/`Done` enabled, `attack` —
      disabled) → `unit-menu item sentry` (`assert unit-order=sentry`) →
      reopening (the item pressed) → `key 8` (deselect → `assert
      unit-order=await`) → `Esc` (`assert unit-menu=closed`,
      `assert screen=InGame`) → modality (a map click closes the menu, not
      changing the selection) → the builder's menu → `Build` opens `BuildMenu`;
  14. `allocate.qa` — TC-0627–0629: the mine-output allocation (the C++
      `AllocMenu`, the `ALLOCFRM` window). `select type MiningStation` → `unit-menu
      open` → `unit-menu item allocate` (`assert alloc=open`; the item is no longer
      gray) → the complex values (`alloc-raw`/`alloc-fuel`/`alloc-gold`/
      `alloc-free`) → `allocate set 4` / `row raw up|down` / `set fuel 2` /
      `set gold 1` → the 16-unit limit → modality (a map click) →
      `allocate done` (`ORDER_NEW_ALLOCATE`, 08/**P5**; a tick returns
      `POWER_ON`) → `end_turn` → `assert complex-raw>=4` (the share became the
      complex's mining) → a reopening remembers the values → `cancel`;
  15. `preferences.qa` — P9/TC-0935: the `Preferences`/`Setup` dialog (the C++
      `OptionsMenu`). `menu setup` → `SETUPPIC` (`setup-dialog`,
      `prefs-value disable_fx=0`) → toggle → `prefs-sound=off` → `cancel`
      (does not apply) → `menu setup`/toggle/`done` (`ApplyPreferences`); a game
      → the panel's `Preferences` button → `PREFSPIC` (`prefs-dialog`) →
      `prefs set quick_scroll 36` (35) → `prefs toggle effects` →
      `prefs-effects=off` → `anim 200` → `prefs-effects-off` → `done` →
      the value is remembered → `save_v70 prefs-ini`; `prefs-audio=off/on` (the flag
      reached `AudioPlayer`), `cancel` restores the snapshot, `help` →
      `help-section=preferences`; 4 golden frames.
- The driver writes `out/log.txt` (steps, actual values, the outcome) and `out/*.png`;
  an assert failure → exit 1 with the text (`строка N: assert …: фактически …` — quoted output, RU: "line N: assert …: actually …").
- The driver tests: `src/qa/script.rs` (all parser commands),
  `tests/qa_driver.rs` (a full `sp-full.qa` run, an assert failure → exit 1,
  a V70 `load`, the PNG/golden round-trip).

## Recording a scenario manually (layer 2.5)

The layer-2 problem: a manual scenario has to be written by coordinates from the frames.
The solution — a recorder in the client: a QA engineer plays in the window, and `main.rs` writes the
same `InputEvent` that goes into `Screen::handle_input`/`handle_session_input`.

```sh
cd max-brh
# GUI — default (SDL3 from source through CMake)
cargo run -p max_app -- \
  --ui --record ../max-brh-qa/scripts/my-run.qa
```

- The start — at launch (MainMenu), the finish — on exit; the file is written line by line
  and is not overwritten (`run.qa` → `run-1.qa`).
- The file gets `click X Y` / `rclick X Y` (**640×480 frame pixels** after
  converting the window scale back), `key …`, the aggregated `type "…"`
  (text input in a session: T/Enter → characters → Enter/Esc) and `wait N` —
  pauses in frames, capped at 120.
- Mouse movement, clicks outside the frame and `Key::Other` are not written; a Backspace inside
  `type` is expressed by a separate `key BACKSPACE` (see the limitations in
  `drivers/README.md`).
- No post-processing is needed: the file runs right away under `qa_run` from the same starting
  state. **The asserts and `shot` are added by a QA engineer manually** — typically
  after every screen (`assert screen=…`, `shot name`) and before `End Turn`.
- The tests: the recorder unit tests (the command lines, the pause cap, `type`/Backspace) and
  the `tests/qa_driver.rs` round-trip — a recorded `InputEvent` stream → `.qa` →
  `qa_run` → the same `AppDigest`.

## Golden frames (layer 3)

- The benchmark screen frames — in `max-brh-qa/golden/*.png` (13 frames, ~1.4 MiB;
  indexed PNG at ≤256 colors), generated from `visual-screens.qa`.
- The comparison: `cargo run -p max_app --no-default-features --example qa_golden_check -- <out> ../max-brh-qa/golden` —
  a per-pixel diff with the threshold: a pixel changed at `max|Δchannel| > 30`, a frame
  "drifted" at > 1 % of such pixels; an excess → exit 1, the file list and
  `diff-*.png` (a white background, the red — the divergences). `--update` rewrites
  the benchmarks after a deliberate visual change.
- The determinism is confirmed: two `visual-screens.qa` runs give 0 differing
  pixels.
- Comparing the game frames with the C++-port benchmarks (`build/run/dbg.png`,
  `build/smoke-window.png`) — a separate 1:1 landmark, not part of CI.

## CI integration (layer 4)

- `ci.sh`: the **3/4** stage after `cargo test` and the Horizon tests — a run of
  `sp-full.qa`, `hs-2.qa`, `visual-screens.qa`, `victory.qa`, `production.qa`,
  `save-load.qa`, `upgrade.qa`, `research.qa`, `edge-cases.qa`, `cargo-full.qa`,
  `move-input.qa`, `research-help.qa`, `unit-menu.qa`, `allocate.qa`,
  `preferences.qa`, `xfer.qa`, `ai-turn.qa` and the golden comparison (visual,
  production, upgrade, research, cargo, move-input, research-help, unit-menu,
  allocate, preferences, xfer, ai-turn); the **4/4** stage — soak (`soak-100.qa`
  with `MAX_TICK_PROFILE=1` + `soak_headless --turns 120`); `--smoke` additionally
  runs `live-smoke.sh`.
- `.github/workflows/ci.yml`: the `qa` job with the same commands and the `soak` job
  (`timeout-minutes: 45`); on a failure the logs and frames go as the
  `qa-artifacts` artifact.
- Docker (rust:1.94.0-bookworm + gcc/cmake) — everything headless, without SDL; the PNG codec
  is in-house, so no new crates and no network for the images are needed.

## The run playbook (for manual QA)

1. `bash ci.sh` — everything automatic (tests + QA scenarios + golden).
2. A manual windowed run: `powershell -File max-brh-cicd/scripts/ui-test-sp.ps1` (the real
   binary, the mouse, screenshots) — before a release.
3. A live smoke: `bash max-brh-cicd/scripts/live-smoke.sh 10`.
4. Analyzing a QA failure: `max-brh-qa/out/<scenario>/log.txt` + `diff-*.png`;
   the format and benchmark regeneration — `max-brh-qa/scripts/README.md`.

## The release-readiness metrics

- ci.sh green (layers 1–3) and the live smoke (layer 4);
- the `sp-full`, `hs-2`, `visual-screens`, `victory` QA scenarios — PASS, golden without
  drift;
- the windowed run (layer 5) shot and compared;
- `max-brh-docs/release-checklist.md` — all items with dates/evidence.
