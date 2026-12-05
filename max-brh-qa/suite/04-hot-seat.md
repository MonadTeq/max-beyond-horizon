# 04 — Hot-seat (TC-04xx)

2–4 humans on one computer.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0401 | Entry | Multiplayer → Hot Seat Game | the Hot Seat Menu (the "Hot Seat Menu" header) | ✅ QA hs-2.qa |
| TC-0402 | Hot-seat setup | Players: 2+ Human | the Hot Seat header, the flags do not move, Done requires 2 humans | ✅ UNIT hot_seat |
| TC-0403 | The turn-transition window | a 2-human game start | the "Red Team:\nBegin turn." modal (HELPFRAM+HELPOK 1:1); closing by click/Enter | ✅ QA hs-2.qa; golden |
| TC-0404 | Team alternation | 2 humans, several rounds | RED→GREEN→RED…; player_team switches | ✅ QA hs-2 (3 rounds) |
| TC-0405 | 4 humans | 4 Human | RED→GREEN→BLUE→GRAY in a circle | ✅ UNIT |
| TC-0406 | AI between humans | Human, Computer, Human | the AI moves by itself, the transition window before each human | ✅ UNIT |
| TC-0407 | Team isolation | on RED's turn click a GREEN unit | a foreign unit is not selected, no orders are issued | ✅ UNIT |
| TC-0408 | Selection reset | a turn handoff | the selection/preview are reset | ✅ UNIT |
| TC-0409 | A per-human timer | the turn timer | a separate countdown for each human | ✅ UNIT |
| TC-0410 | Hot-seat is always turn-based | set Simultaneous | forced turn-based at >1 humans (as in C++) | ✅ UNIT |
| TC-0411 | Hot-seat victory | play to the end | the victory screen with all humans' places | ⏭ not planned: the generic victory (TC-0313) and human places are covered by UNIT winloss; an end-to-end hot-seat to the end — a long scenario, outside P6 |
| TC-0412 | Load Hot Seat Game / Hot Seat Scenarios | click | functionality or an honest status stub | ⏭ not planned: the menu items are stubs with a status (`ui.rs:941`); the scenarios/Load Hot Seat are not ported (outside the production-ready cycle) |
| TC-0413 | The start phases per human | Players Done with 2 humans | mobilization and point selection go GRAY→RED (ours GREEN→RED) in turn, each with their own credits/cargo/point | ✅ QA hs-2 (the hs-mobilize-*, hs-landing-* frames); UNIT start_phases |

Total: 13 TC, ✅ 11, 🟡 0, ⏭ 2.
