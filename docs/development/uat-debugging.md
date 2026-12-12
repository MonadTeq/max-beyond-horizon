# UAT debugging — per-turn autosaves and crash reports

> Status: implemented (`--uat`, `--autosave-every-turn`, `--uat-save-dir`).
> The feature is observation only: it writes diagnostic files and never changes
> the simulation, the RNG, `snapshot_bytes` or the CRC.

A UAT run keeps every completed turn on disk. When the game crashes on turn *N*,
the save of the turn before it is still there, so the crash can be reproduced
from a file instead of from memory. A panic additionally leaves a backtrace in
the game log, which matters for the windowed build: it has no console, so a
crash otherwise closes the window without any text.

## Quick start

```powershell
# interactive UAT session (the default GUI build):
maxgame.exe --uat

# headless reproduction from a save: play 5 rounds, one save each
maxgame.exe --demo qa-uat\save5.dta --turns 5 --uat
```

`--uat` enables both features and changes `--turns` in `--demo` from ticks to
completed rounds. `--autosave-every-turn` enables only the per-turn saves.

## Per-turn autosaves

At the end of every round — the same instant the original autosaves
(`GameManager_UpdateGui` of the round's first team, `game_manager.cpp:2500`;
the port's hook is `local_finish_round`) — the client writes a full V70 save:

| Property | Value |
|---|---|
| File | `save<turn>.dta` (`save3.dta`, `save4.dta`, …) |
| Directory | `<player-data root>/qa-uat/saves` (`--user-dir` sets the root, `--uat-save-dir DIR` overrides) |
| Turn number | the turn the state enters after `finish_turn` |
| Save name | `(UAT turn N)` |
| Overwrite | never: one file per turn, no `.bak`, no slot rotation |

In a development checkout the player-data root is the repository root, so the
files land in `qa-uat/saves/` next to the UAT staging area. The directory is
deliberately **not** next to `MAX.RES`: `origins/max-original/` is the read-only
Interplay Oracle (HR-3.1), and a diagnostic run must not write there.

Slot 10 is not used by this feature. The ordinary autosave
(`SETUP.auto_save` → `save10.dta` in the save directory) keeps working
independently, so a UAT session produces both: the rotating `save10.*` of the
match and the additive `save<turn>.dta` history.

A crash during turn 3 therefore leaves `save2.dta`/`save3.dta` (the state at the
start of turn 3, written when turn 2 completed) — the last save before the
crash. Load it with `--demo <file>` or through the in-game save window.

## Crash report

The panic hook is installed at launch. It writes the standard panic message plus
a backtrace to stderr **and** appends the same text to the game log:

| Property | Value |
|---|---|
| Log file | `logs/maxgame.log` (`MAXBRH_LOG_FILE` overrides) |
| Backtrace | forced by `--uat`; `RUST_BACKTRACE=full` is set when unset |
| Without `--uat` | the crash is still appended to the log, without a backtrace |
| Format | `=== maxgame panic ===`, thread, location, message, frames |

The log file is the same one the `tracing` sink writes, so the crash report sits
next to the game events that led to it. The hook does not swallow an unwind: a
panic still aborts the thread/process exactly as the default hook would.

## Flags

| Flag | Effect |
|---|---|
| `--uat` | per-turn saves + panic backtrace (`RUST_BACKTRACE=full` when unset) |
| `--autosave-every-turn` | per-turn saves only |
| `--uat-save-dir DIR` | directory of the per-turn saves; requires one of the two flags above |

The startup banner prints the resolved save directory and the panic log path, so
the operator does not have to guess where the artifacts are.

## Verification

* `cargo nextest run --profile ci` covers the CLI parsing
  (`main_tests::uat_*`) and the end-to-end hook
  (`max_app/tests/uat_debug.rs`).
* Headless gate:

  ```powershell
  cargo run -p max_app --no-default-features -- `
    --demo ..\qa-uat\save5.dta --turns 5 --uat
  ```

  The run prints `uat-demo: … dir=<…>`; the directory contains one
  `save<turn>.dta` per completed round.

## Limits

* Only the local match (`Single Player`, `Hot Seat`) saves; a lockstep network
  session has no V70 save path (packet 16 is not ported), so `--uat` writes
  nothing there.
* The per-turn save is a diagnostic and adds one file per turn; it is not part
  of a normal run and is never enabled implicitly.
* The panic hook reports the Rust panic path only. A hard fault (a native
  access violation, an SDL driver crash) does not unwind and produces no report;
  the per-turn saves are the fallback for that case.
