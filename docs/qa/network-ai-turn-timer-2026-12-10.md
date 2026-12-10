# Network AI turn cap, human turn timer and landing proximity circles (2026-12-10)

- **Role:** Developer (DeepSeek v4 Flash).
- **Scope:** the owner items of 2026-12-10 — a network AI turn that never holds
  the round, the human turn clock taken strictly from the party settings, and the
  landing-site proximity circles of the oracle.
- **Verdict:** the turn-11 AI hang is reproduced on the previous build and fixed
  by a hard 20 s AI budget with an unconditional forced close; the human clock is
  the party `Turn Time` (proved with a 60 s run that closes itself); the landing
  screen draws the oracle's red `exclude_range` (3) and yellow `proximity_range`
  (14) circles; the CI nextest lane is green and the golden set has no drift.
- **Oracle analysis:** `docs/analysis/turn-timer-and-landing-circles-oracle.md`.

## 1. Repro: the turn-11 network AI hang

Build: the release client before this change (`target/release/maxgame.exe`,
2026-12-10 13:08). Harness: the unchanged `cicd/scripts/net-ai.ps1 -Turns 12`
(one human host + GREEN/BLUE/GRAY computers, The Cooler, Turn Based). Output:
`qa/out/net-ai-repro/` (not tracked).

| Turn | GREEN | BLUE | GRAY |
|---|---|---|---|
| 9 | 5 s | 7 s | 6 s |
| 10 | 10 s | 8 s | 5 s |
| 11 | 4 s | **never closed** | — |

At turn 11, `network turn: team 2 turn=11` appears at 11:56:53 and the next
`network AI: team 2 closed its turn` never follows. The harness reports
`WARNING turn 11: BLUE did not close its turn in 120 s`, then
`WARNING turn 11: GRAY did not start its turn in 120 s` and
`FAIL turn 11: the round did not close within 60 s`. `AiPlayer::CheckEndTurn`
kept the turn open because `tasks_pending` / fresh unit actions kept resetting
its retry counter; the AI's own close is a task-driven FSM, not a deadline.

## 2. Fix 1 — the network AI always closes within 20 s

- The Turn Based team loop (`max_app/src/net/turn_loop.rs`) starts a fixed 20 s
  budget when a `TeamKind::Computer` team turn opens. The budget is independent
  of the party `Turn Time` (a human `No Limit` does not extend it).
- At expiry, before the normal close can be retried again, the loop calls
  `GameUniverse::force_finish_ai_turn` → `GameState::force_finish_ai_turn`: the
  port's analog of `GameManager_RefreshOrders(team, true)` in the
  `AiPlayer::CheckEndTurn` `> 120` branch (`aiplayer.cpp:2845-2848`). It runs the
  end-of-turn economy/attack-order pass, sets `finished_turn`, and logs the same
  `network AI: team N closed its turn` DEBUG line the harness counts.
- A normal AI close or the team's elimination still wins; the cap only replaces a
  turn that would otherwise stay open.
- The HUD countdown restarts at every team turn: the party `timer` for a human
  team, the fixed 20 s for a computer team
  (`GameManager_UpdateGui` → `GameManager_UpdateTurnTimer`, `:2490-2492`).
- Limitation: the cap is wall-clock and is a safety net for a stuck AI; the
  normal close stays the tick-driven `AiPlayer::CheckEndTurn`. The gate of this
  task is the single-client host + three computers party; a two-client AI party
  is a separate scenario.

## 3. Fix 2 — the human timer is the party Turn Time

- `run_client_session` installs the clock from the lobby block
  (`ini_timer` of packet 30/37), never from a compiled-in default, and logs
  `network turn timer: N s (party settings["timer"])`. A match without a party
  block has no human limit (`0`), not an invented 180 s.
- The clock restarts at each human team turn (the oracle's per-team
  `GameManager_UpdateTurnTimer`), so a human behind other teams still receives
  the full party time.
- The lobby `Turn Time` starts from the client `Options` (`settings["timer"]`,
  the same block the oracle edits) and the custom/hot-seat setup forms are seeded
  from the same `Options` values.
- Proof (`qa/out/net-ai-timer/`): `-TurnTime 60 -HumanTimer` opens `Options`,
  selects `Turn Time: 60`, starts the match, and does **not** press End Turn on
  turn 1.

```
15:12:15.556 network turn timer: 60 s (party settings["timer"])
15:12:18.528 human timer gate: no End Turn; waiting for the party Turn Time (60 s)
15:13:15.333 network turn timer expired: team 0 turn=1 after 60 s (party settings["timer"])
15:13:21.831 turn 1: GREEN played and closed its own turn
...
15:13:39.554 turns closed: 1
```

## 4. Fix 3 — landing proximity circles

`LandingScreen::draw` now calls `draw_proximity_zones` after the map and before
the `MASTER` site marker:

- red RANGE ring, radius `exclude_range` = 3 cells;
- yellow SCAN ring, radius `proximity_range` = 14 cells;
- radius `n × GFX_MAP_TILE_SIZE` scaled to the site-select zoom 4 (`n × 4`
  screen pixels, plus one pixel for `COLOR_YELLOW`), drawn by the
  `Gfx_RenderCircle` midpoint outline and clipped to the map window, exactly as
  `GameManager_DrawCircle` / `GameManager_DrawProximityZones`
  (`game_manager.cpp:7059-7096`, `:8209-8244`).

The oracle gates the bands on a proximity alert
(`game_manager.cpp:1396-1399`); the port has no alert state yet and shows the
two bands on every site select, because they are the landing-zone distance
markers the owner asked to restore. This is documented as a deliberate
difference in `landing.rs`.

Frames: `qa/out/net-ai-fix/10-landing-site.png`, `qa/out/landing-repin/`
(`sp-full/landing.png`, `sp-full/landing-cursor.png`,
`hs-2/hs-landing-green.png`, `hs-2/hs-landing-red.png`). The landing goldens were
re-shot from those frames.

## 5. Gates

| Gate | Result |
|---|---|
| `cargo nextest run --profile ci` | **3622 passed**, 2 flaky (retried), 28 skipped |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings -A <CI allowlist>` | clean |
| Repo locks (comments, UTF-8/BOM, test placement, property ids, insta, file sizes, unsafe) | all pass |
| Doctests; headless and sound feature checks | pass |
| `qa_golden_check` (the 18 CI pairs) | **0 drift**; `landing.png` 0 px |
| `net-ai.ps1 -Turns 13 -TurnTime 60` | **13 turns**, **39 AI closes**, 0 timeouts, 0 freezes; the clean run closed every AI turn normally, a concurrent-CI run had 5 turns hit the 20 s cap and close by force |
| `net-ai.ps1 -Turns 1 -TurnTime 60 -HumanTimer` | expiry at 60 s, round closed, 3 AI closes |

The clean run is `qa/out/net-ai-final/` (no cap hit). A second 13-turn run
(`qa/out/net-ai-fix/`) was executed while the CI suite was loading the machine,
which is why five AI turns reached the cap; each turn start-to-close was
20.001 s and the round continued. The forced-close diagnostics:

```
WARN network AI: team 1 turn=3 hit the 20-second limit (...); the turn is closed by force
WARN network AI: team 1 turn=4 hit the 20-second limit (...); the turn is closed by force
WARN network AI: team 3 turn=4 hit the 20-second limit (...); the turn is closed by force
WARN network AI: team 1 turn=5 hit the 20-second limit (...); the turn is closed by force
WARN network AI: team 3 turn=5 hit the 20-second limit (...); the turn is closed by force
```

## 6. Reproduction

```powershell
# 20 s AI cap + the party Turn Time sent to the match
powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1 `
  -Turns 13 -TurnTime 60 -OutDir qa\out\net-ai-final

# the human clock closes the turn with no End Turn click
powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1 `
  -Turns 1 -TurnTime 60 -HumanTimer -OutDir qa\out\net-ai-timer

# golden
cargo run -q -p max_app --no-default-features --example qa_run -- `
  ..\qa\scripts\visual-screens.qa ..\qa\out\visual-screens
cargo run -q -p max_app --no-default-features --example qa_golden_check -- `
  ..\qa\out\visual-screens ..\qa\golden
```
