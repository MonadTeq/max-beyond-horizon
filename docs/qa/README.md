# QA

The quality-assurance hub is the **`max-brh-qa/`** directory (all the QA material lives there):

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
| The QA strategy and the .qa-script format | `max-brh-qa/plans/qa-plan.md` |
| Test cases (205 TC across 11 areas) | `max-brh-qa/suite/` |
| .qa scenarios | `max-brh-qa/scripts/` |
| Golden frames (the drift gate) | `max-brh-qa/golden/` |
| Drivers (qa_run, qa_golden_check, manual recording) | `max-brh-qa/drivers/README.md` |

Quick start:

```sh
bash ci.sh                              # all tests + QA scenarios + golden

cd max-brh                             # the examples live in the max-brh workspace
# (a scenario, an output directory); the benchmarks — ../max-brh-qa/golden
cargo run -p max_app --no-default-features --example qa_run -- ../max-brh-qa/scripts/sp-full.qa ../max-brh-qa/out/sp
cargo run -p max_app --no-default-features --example qa_golden_check -- ../max-brh-qa/out/visual ../max-brh-qa/golden
```

`--no-default-features` — `max_app`'s default features include GUI (`sdl-from-source`,
SDL3 through CMake); the QA driver works without SDL, so it is built without them.

Recording a scenario manually: `max-brh.exe --record my.qa` — the GUI opens without
flags, the actions are written into the script (see `max-brh-qa/drivers/README.md`).

The release checklist: `max-brh-docs/development/release-checklist.md`.
