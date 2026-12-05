# 08 — Victory/defeat (TC-08xx)

The end conditions and the Game Over screen.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0801 | Generic: elimination | destroy all enemy units | victory (rank 1) | ✅ UNIT victory; end-to-end QA — not planned (a damage command is needed) |
| TC-0802 | Generic: Duration | the turn limit | victory on the limit, the screen | ✅ QA victory.qa |
| TC-0803 | Generic: Score | reach the points limit | victory on points | ✅ UNIT |
| TC-0804 | Tie-breaks | equal points | the base cost → the lower team index | ✅ UNIT |
| TC-0805 | Mission conditions (33 scripts) | mission games | the 8 predicate classes per C++ | ✅ UNIT p7 (mission 18, Campaign 1) |
| TC-0806 | The 1:1 victory screen | finish a game | ENDGAME1..9, "Game Over", places/statistics, ENDARM+ENDOK, OK → the menu | ✅ golden; QA victory.qa |
| TC-0807 | The defeat screen | lose | the same window with places (the human is not 1st) | ⏭ not planned: UNIT winloss draws the defeat/places; an end-to-end scenario needs a damage command (TC-0309) |
| TC-0808 | Exit from Game Over | OK/Esc | back to the main menu | ✅ |
| TC-0809 | The game continues after a threat removal | lose the base, then win it back | the conditions are recomputed (no premature end) | ⏭ not planned: `check_end_game_conditions` is recomputed every turn (UNIT), but the "lose and win back the base" scenario needs scripted damage |

Total: 9 TC, ✅ 7, 🟡 0, ⏭ 2.
