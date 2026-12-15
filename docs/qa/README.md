# QA

The quality-assurance hub is the **`qa/`** directory (all the QA material lives there):

## QA process rules

1. **Goals are not closed without a human confirmation.** A goal's status
   ("done") is set in the documentation only after a human has
   explicitly confirmed that the found defects are fixed and the goal really can
   be closed. Automated runs (tests, QA scenarios, golden, smoke) are
   a necessary but **not sufficient** condition: the deciding word belongs to manual
   testing and the human's explicit agreement.
2. **Defects from manual testing are recorded separately** and stay open
   until the fix is confirmed.

| Section | Where |
|---|---|
| The QA strategy and the .qa-script format | `qa/plans/qa-plan.md` |
| Test cases (205 TC across 11 areas) | `qa/suite/` |
| .qa scenarios | `qa/scripts/` |
| Golden frames (the drift gate) | `qa/golden/` |
| Drivers (qa_run, qa_golden_check, manual recording) | `qa/drivers/README.md` |

Quick start:

```sh
bash cicd/ci.sh                         # all tests + HTML report + QA scenarios + golden

cd game-client                             # the examples live in the game-client workspace
# (a scenario, an output directory); the benchmarks — ../qa/golden
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual ../qa/golden
```

`--no-default-features` — `max_app`'s default features include the GUI and sound
(`sdl-from-source`, `sound`; SDL3 through CMake); the QA driver works without SDL,
so it is built without them.

Recording a scenario manually: `maxgame.exe --record my.qa` — the GUI opens without
flags, the actions are written into the script (see `qa/drivers/README.md`).

The release checklist: `docs/development/release-checklist.md`.
