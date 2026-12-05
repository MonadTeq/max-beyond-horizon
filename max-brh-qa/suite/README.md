# The M.A.X. client test-case catalog

Automation markers:
- `QA:<script>` — a .qa script in `max-brh-qa/scripts/`;
- `UNIT` — unit/integration tests (`cargo test`);
- `SMOKE` — a live network smoke (`max-brh-cicd/scripts/live-smoke.sh`);
- `WINDOW` — a windowed run on the real binary (`max-brh-qa/drivers/`);
- `MANUAL` — a manual scenario.

Statuses: ✅ covered and green; 🟡 partially covered/with a caveat (none remain after P6); ⏭ not planned — consciously not closed now, the reason is given in the case; ⬜ not covered/planned; ❌ known broken.

In P6 (2026-11-16) all 🟡/❌ were moved to ✅ or ⏭: `upgrade.qa` (purchasable upgrades) and `research.qa` (Research Center power → topic level) were added, golden frames `golden/upgrade`/`golden/research`; the keyboard navigation, Esc, Name, chat, invalid order were closed; MXLS/desync/spectator/FLIC were marked `not planned` with a reason.

In P7 (2026-11-16) the full `CargoMenu` was closed: TC-0324…0328 (images/indicators, the full purchase list, the upgrade mode, upgrade before landing, cargo) and TC-0927; QA `cargo-full.qa`, golden `golden/cargo`, C++ vectors `tools/cargo_vectors`.

In P8 (2026-11-17) `ResearchMenu` (`RSRCHPIC`) and the Help screens were closed: TC-0220, TC-0329/0330, TC-0929/0930; QA `research-help.qa`, golden `golden/research-help`, the texts — `data/help.json` (32 sections, 661 entries from `help.json` + `language.json`).

In P9 (2026-11-19) the `Preferences`/`Setup` dialog (C++ `OptionsMenu`) was closed: TC-0108 (Setup is no longer a stub — only `Load Game` remains) and TC-0935; QA `preferences.qa`, golden `golden/preferences`, `effects`/`disable_fx`/`auto_save` really take effect, `IniPreferences` are written into V70 (`max-brh-docs/analysis/visual-1to1-status.md` §27).

## Areas and files

| # | Area | File | TC |
|---|---|---|---|
| 01 | Common and menus | [suite/01-common-and-menus.md](suite/01-common-and-menus.md) | TC-01xx |
| 02 | Game setup | [suite/02-game-setup.md](suite/02-game-setup.md) | TC-02xx |
| 03 | Single-player | [suite/03-single-player.md](suite/03-single-player.md) | TC-03xx |
| 04 | Hot-seat | [suite/04-hot-seat.md](suite/04-hot-seat.md) | TC-04xx |
| 05 | Network game | [suite/05-network.md](suite/05-network.md) | TC-05xx |
| 06 | In-game input | [suite/06-in-game-input.md](suite/06-in-game-input.md) | TC-06xx |
| 07 | Save/load | [suite/07-save-load.md](suite/07-save-load.md) | TC-07xx |
| 08 | Victory/defeat | [suite/08-victory-defeat.md](suite/08-victory-defeat.md) | TC-08xx |
| 09 | 1:1 visuals | [suite/09-visual-1to1.md](suite/09-visual-1to1.md) | TC-09xx |
| 10 | Determinism and network | [suite/10-determinism-and-net.md](suite/10-determinism-and-net.md) | TC-10xx |
| 11 | Edge cases and stability | [suite/11-edge-cases.md](suite/11-edge-cases.md) | TC-11xx |

## The coverage summary matrix

| Area | Total TC | ✅ | 🟡 | ⏭ | ⬜/❌ |
|---|---|---|---|---|---|
| 01 Menus | 14 | 12 | 1 | 1 | 0 |
| 02 Setup | 20 | 20 | 0 | 0 | 0 |
| 03 Single-player | 30 | 28 | 0 | 2 | 0 |
| 04 Hot-seat | 13 | 11 | 0 | 2 | 0 |
| 05 Network | 15 | 12 | 0 | 3 | 0 |
| 06 Input | 35 | 34 | 0 | 1 | 0 |
| 07 Saves | 12 | 11 | 0 | 1 | 0 |
| 08 Victory | 9 | 7 | 0 | 2 | 0 |
| 09 Visuals | 34 | 33 | 0 | 1 | 0 |
| 10 Determinism | 14 | 12 | 0 | 2 | 0 |
| 11 Edge | 14 | 13 | 0 | 1 | 0 |
| **Total** | **210** | **193** | **1** | **16** | **0** |

`⏭ not planned` (16): TC-0108 (the Load Game menu — a stub; Setup/Introduction/Credits are ported, see 🟡),
TC-0114 (auto-scale — WINDOW), TC-0309/TC-0314 (end-to-end combat/defeat —
a QA damage command is needed), TC-0411/TC-0412 (hot-seat to the end / Load Hot Seat),
TC-0511 (the desync hook), TC-0514 (the spectator — a server blocker), TC-0515 (a live
session exit), TC-0611 (part of the display filters), TC-0706 (MXLS loading),
TC-0807/TC-0809 (end-to-end defeat/threat removal), TC-0918 (a manual comparison
with a C++ frame), TC-1012 (the desync hook), TC-1014
(the mixed session — a C++ headless client blocker), TC-1107 (a live alt-tab).
The reasons — in the corresponding rows.
