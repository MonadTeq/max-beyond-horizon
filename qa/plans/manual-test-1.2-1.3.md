# The 1.2/1.3 manual-run checklist (pre-alpha)

The goal: play games manually and collect defects. The launch — `maxgame.exe` (GUI,
an SDL3 window) from `game-client/target/release/`. The game data — `--data-dir origins/max-original`
(by default it picks up `MAX.RES`/`PATCHES.RES`).

## Launch

```
maxgame.exe                          # GUI: the menu → a game
maxgame.exe --data-dir D:\dev\max-port-debug\origins/max-original
maxgame.exe --scale 2                # a larger window (to taste)
maxgame.exe --fps                    # the frame budget in the title
```

## 1.2 Single-player against the AI (1–3 AIs)

For each composition (1 AI, 2 AIs, 3 AIs) and two planets (Snow/Red+Green):

1. **New Game → Options** (planet, AI difficulty, victory conditions) → **Players**
   (a RED human, GREEN/BLUE/GRAY computers).
2. **Mobilization**: buy units, Done. **Landing**: the point, Done.
3. **A game** to victory/defeat:
   - the human turn: building, production, movement, combat, attack;
   - the AI turn: the AI builds a base, produces an army, attacks, reconnoiters, researches;
   - End Turn: a correct switch, the "Begin turn" window.
4. **The criterion**: a game to the victory/defeat screen without panics/hangs/desyncs.

## 1.2.1 The AI behavior (what to check)

- the AI **builds** (a mine/warehouse/factory/generator/radar) per the strategy;
- the AI **produces** an army/fleet (not only the starting units);
- the AI **attacks** (accumulates a reserve, storms when visible);
- the AI **researches**/upgrades (spends gold);
- the AI **reconnoiters** (TaskExplore, scouts).

## 1.3 Hot Seat (2–4 humans)

1. **New Game → Hot Seat** → 2–4 human teams.
2. Turn alternation: the "Begin turn" window for each team, a correct
   switch, the turn timer.
3. A full game to victory/defeat.

## 1.3.1 Hot Seat + AI (a mix)

- 2–4 teams: some human, some AI.
- Human ↔ AI alternation: input blocking on an AI turn, the team names.

## What to report (a defect)

- **The reproduction steps** (menu → action → what you saw);
- **Expected vs actual** (what should be per M.A.X., what happened);
- panics/hangs/desyncs/visual bugs — with the screen description;
- on a crash — the `--fps` log and (if present) the `qa-out`/`build` artifacts.

## The readiness status (before the run)

- The engine is covered by auto-tests (phases 1–5), the `GameUniverse` facade; the AI is ported from C++;
- the network (dedicated + P2P host) and SDL/UI (the facade + the 1.4.2 render) — green;
- golden 132/132, the native host smoke green, ~1600 tests.
