# QA drivers and utilities

## Drivers (executable examples in `max-brh/crates/max_app/examples/`)

| Driver | Purpose | Run |
|---|---|---|
| `qa_run.rs` | .qa-script execution through the real input handlers (without SDL) | `cargo run -p max_app --no-default-features --example qa_run -- <script.qa> <out_dir>` |
| `qa_golden_check.rs` | comparing frames with the benchmarks, `--update` — regeneration | `cargo run -p max_app --no-default-features --example qa_golden_check -- <shots_dir> <golden_dir> [--update]` |
| `sp_frames.rs` | generating benchmark screen frames | `cargo run -p max_app --no-default-features --example sp_frames -- <data_dir> <out_dir>` |

## Windowed runs (Windows, the real binary + the mouse)

| Driver | Purpose |
|---|---|
| `max-brh-cicd/scripts/ui-test-sp.ps1` | mouse clicks through user32: menu→setup→game→screenshots |
| `max-brh-cicd/scripts/live-smoke.sh` | the network smoke: Horizon + headless + 2 clients × N turns |

## Utilities

| Utility | Purpose |
|---|---|
| `max-brh/tools/rng_vectors/` | the C++ generator of the benchmark RNG vectors |
| `max-brh/tools/map_vectors/` | the C++ generator of the map-generation benchmarks |
| `max-brh/tools/sim_vectors/` | the C++ mini-replay for the digest parity |
| `max-brh/tools/lobby_vectors/`, `barrier_vectors/`, `font_vectors/` | the byte benchmarks of packets/fonts |
| `max-original-dasm/tools/*_parser.py` | the benchmark Python format parsers |

## The .qa-script format (briefly)

```
# a comment
menu new_game|multiplayer|hot_seat|join
setup done|cancel|random
players <slot> human|computer|none
select X Y | select unit N
move X Y | move grid X Y | move near
end_turn
click X Y | rclick X Y
key ENTER|ESC|T|...
type "text"
wait N          # up to N frames until ready (or ms?)
tick N
shot <name>     # a frame PNG
assert turn>=3 | assert team=0 | assert units>=14 | assert screen=InGame | assert victory | assert defeat
save <name>     # MXLS
load <file>     # a V70 .CAM
exit
```

The full format and examples — in `plans/qa-plan.md` and the `../scripts/` scripts.

## Recording scenarios manually (`--record`)

Layer 2.5: you play in a window as usual (the GUI opens without flags; `--ui` —
a compatible alias), and the client writes your actions into a ready `.qa` scenario for
`qa_run`. The recording starts at launch (the main menu) and is flushed on
exit.

```sh
# from max-brh/; GUI — default: SDL3 3.4.20 is built from source (cmake)
cargo run -p max_app -- \
  --record ../max-brh-qa/scripts/my-run.qa

# system SDL3 instead of the source build (explicit features + --no-default-features)
cargo run -p max_app --no-default-features --features sdl -- \
  --record ../max-brh-qa/scripts/my-run.qa
```

On start the actual path is printed (`RECORD: …`), on exit —
`RECORD: сохранено …` (quoted log, RU: "RECORD: saved …"). An existing file is **not overwritten**: `my-run.qa` →
`my-run-1.qa` → `my-run-2.qa` (the suffix is picked automatically).

### What and how is written

The file starts with comments: "recorded manually", the date (UTC), the build, the frame
size, the replay command. Then — the ordinary `.qa` language commands:

| Player action | Line | Why so |
|---|---|---|
| LMB | `click X Y` | the coordinates are already in the 640×480 frame: `SdlWindow::poll_input` converts the window scale back (`--scale 2/3/…`) |
| RMB | `rclick X Y` | selection/context; mode cancellation (not a movement order) |
| Enter/Esc/Tab/Backspace/arrows | `key ENTER`, `key ESC`, … | the special keys |
| a letter outside text input | `key A` / `key t` | exactly the press (the case is kept) |
| printable characters in an open text input | one `type "…"` | in a session the input is opened by **T** or **Enter**, closed by **Enter** (send) or **Esc** (cancel) |
| a pause between events | `wait N` | `N` — the number of app frames; `N = 0` is not written, long pauses are cut to **120** frames (~2 s at 60 FPS) so the replay does not drag |

The recorder only sees `InputEvent`, so it does not guess the high-level `menu`/`setup`/
`players`: the file will have `click`s on the same buttons. This is
equivalent — if you want, replace the clicks with high-level commands manually.

The "menu → setup → game" example looks like this after the recording:

```qa
click 485 189      # New Game
wait 2
click 516 440      # Options → Done
...
click 404 242      # select a unit
rclick 468 306     # a movement order
click 426 12       # End Turn
wait 96            # the computer turn (frames, not seconds)
```

A key in a session is written as a separate `key`, and the typed text — as one `type`:
`key ENTER`, `type "hello"`, `key ENTER` (open the chat → type → send).
If the input was closed with Esc: `key T`, `type "hello"`, `key ESC`.

### Limitations

* **Backspace inside `type` is not expressible.** The accumulated text is reset
  with a separate `type`, and a Backspace is written as `key BACKSPACE`: the input
  order is kept, but a mid-word deletion is a separate command, not an edit
  inside `type`.
* **Mouse movement is not written** (`MouseMove` does not change the game state, only
  the highlight) — otherwise the file would bloat to thousands of lines.
* **A click outside the frame** (the black margins on scaling) is dropped: the parser
  does not accept coordinates outside 640×480.
* **The recording targets the 640×480 frame** (the default). With
  `--width/--height` the coordinates stay in the actual frame's pixels, and
  `qa_run` understands only 640×480 — use `--record` with the standard
  frame.
* **`Key::Other`** (modifiers, F-keys) and **a space outside text input**
  are not expressible with the `key` command — skipped; inside `type` a space is written.
* **Network**: the GUI can create a network game, but `qa_run` does not start the network.
  Local games (New Game) are reproducible; a network recording can be kept as
  a reference artifact, but not as a regression script.
* **Exit with an open input**: the file will end with a `type` and no closing `key`.
  Add `key ENTER`/`key ESC` manually if you need a completed scenario.
* **`"` and `#` in the typed text**: `type "…"` keeps the quotes/hash
  inside the outer quotes, but the `"…#` combination may cut the line
  with a comment. For regression scenarios better avoid such messages.

### How to add asserts and shots after the recording

The recorder deliberately writes **only the actions**: what exactly to check — a
QA engineer decides. The typical points — right after a screen transition and before `End Turn`:

```qa
# at the top of the file, before the first click
shot main-menu
assert screen=MainMenu

# after the New Game click
assert screen=Options
shot options

# ... after Done on Players
assert screen=InGame
assert turn=1
assert team=RED
shot game-start

# before End Turn / after the AI turn
assert turn=2
shot game-turn2
```

1. Insert `shot NAME` (a 640×480 PNG into the output directory) and `assert …` at the needed
   places of the file; the check syntax — `plans/qa-plan.md`.
2. Run:
   ```sh
   cd max-brh
   cargo run -p max_app --no-default-features --example qa_run -- \
     ../max-brh-qa/scripts/my-run.qa ../max-brh-qa/out/my-run
   ```
   A failed `assert` prints the actual value and the line number (`log.txt`).
3. If the frame should become a benchmark — add the `shot` to `visual-screens.qa`
   (not to a new file) and regenerate `golden/` (see `scripts/README.md`).
4. The scenario in CI — add the run to `ci.sh` (stage 3/3) and
   `.github/workflows/ci.yml`.

The replay runs from the same starting state: the same planet/seed/settings
as at the recording time. The pauses are an approximation (`wait` stops when the game
is ready for input), so `wait` does not guarantee "as many frames", only
"not longer than N"; it does not affect the screen/assert determinism.

### The API without SDL

`--record` is available only in GUI (by default or with `--ui`), but the recorder itself is an ordinary library
module (without the `sdl` feature), so it can be used in your own
headless harnesses and tests:

```rust
use max_app::qa::{RecordContext, Recorder};
use max_app::ui::InputEvent;

let mut recorder = Recorder::new("run.qa")?;      // an existing file → run-1.qa
recorder.begin_frame();                            // once per app frame
recorder.record(
    InputEvent::MouseClick(485, 189),
    RecordContext { in_session: false, text_open: false },
);
let path = recorder.finish()?;                     // the trailing type/wait
```

`RecordContext::text_open` is `App::hud().chat.is_active()` **before** the event:
by it the recorder decides whether to aggregate the characters into a `type`.
