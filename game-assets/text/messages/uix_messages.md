# M.A.X. — UI text message inventory (EN)

Inventory of the original game's UI **messages** (notice/message-box lines, status
lines, dialogs, prompts, errors and tips). Source of truth for the string body:

- **Oracle** `origins/max-cpp-port/assets/language.json` — the `language` object, keyed by
  4-hex message ids (`acbe`, `fd20`, …). The C++ refers to them with the `_(id)` macro
  (`_(fd20)` → `"%s under attack!"`). The strings are **not** `.cpp` literals — the
  `.cpp`/`.hpp` files only carry the `_(id)` references; the actual text lives in
  `language.json` (en-US/fr-FR/de-DE/it-IT/es-ES/ru-RU).
- **Port** `game-client/crates/max_app/src` — a subset is already re-implemented in
  `sounds.rs`, `sfx.rs`, `panels.rs` and `panels/status.rs` (the `✓` in the last column).
  See also the extracted `game-assets/text/credits.json` and `game-assets/text/help.json`.

## Table legend

| Column | Meaning |
|---|---|
| **ID** | Sequential `MSG.NNNNNN` assigned here (6 digits, from `000001`). |
| **Message** | The `en-US` text verbatim. A source line break `\n` is rendered as a space; placeholders `%s`/`%i`/`%u`/`%d`/`%.2f` are kept exactly as in the original. |
| **Class** | `INFO` = normal/built/success; `WARN` = warning/shortage/spotted/auto-allocation/failed attempt; `ERR` = negative/victim/destroyed/captured/disabled/broken. |
| **Use case** | When the message is shown. `_(abcd)` = the original `language.json` id(s). |
| **Ported** | `✓` = the same string is already registered in the Rust port (app layer). |

Several original ids share one `en-US` text (grammar/gender variants for other
languages); they are merged into one row and all ids listed.

---

## 1. Combat & sabotage

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000001 | %s under attack! | ERR | `_(fd20)` — the victim's own unit is under attack (off-screen voiced `V_M229`). | ✓ |
| MSG.000002 | %s has been destroyed! | ERR | `_(73cc)` — the victim's own unit was destroyed (off-screen voiced `V_M234`). | ✓ |
| MSG.000003 | %s has been captured! | ERR | `_(3206)` — the saboteur captured the unit (attacker's client, `V_M243`). | ✓ |
| MSG.000004 | %s has been disabled! | ERR | `_(20c3)` — the saboteur disabled the unit (attacker's client, `V_M249`). | ✓ |
| MSG.000005 | Enemy unit captured. | ERR | `_(8c00)` — the victim's client, its unit was captured (`V_M239`). | ✓ |
| MSG.000006 | Enemy unit disabled for 1 turn. | ERR | `_(ea13)` — the victim's client, disabled for one turn. | ✓ |
| MSG.000007 | Enemy unit disabled for %i turns. | ERR | `_(836d)` — the victim's client, disabled for N turns (`V_M244`). | ✓ |
| MSG.000008 | Attempt to capture %s! | WARN | `_(f900)` — the victim's client, a revealed capture attempt (`V_M012`). | ✓ |
| MSG.000009 | Attempt to disable %s! | WARN | `_(eb6c)` — the victim's client, a revealed disable attempt (`V_M012`). | ✓ |
| MSG.000010 | Unable to capture enemy unit. | WARN | `_(1141)`/`_(f876)` — the saboteur failed to capture (`V_M007`). | ✓ |
| MSG.000011 | Unable to disable enemy unit. | WARN | `_(1c5c)`/`_(a939)` — the saboteur failed to disable (`V_M007`). | ✓ |
| MSG.000012 | Enemy %s in radar range. | WARN | `_(a2a6)`/`_(7ccc)`/`_(1f7a)` — own radar spotted an enemy (`V_M070`). | ✓ |
| MSG.000013 | Enemy %s at [%i,%i] destroyed. | INFO | `_(e6d7)`/`_(2962)`/`_(01c2)` — you destroyed an enemy (1-based coordinates). | ✓ |
| MSG.000014 | %s at [%i,%i] has increased in experience. | INFO | `_(d6a7)` — a unit gained an experience level. | |
| MSG.000015 | %s at [%i,%i] reacting to enemy %s at [%i,%i]. | INFO | `_(1b93)`/`_(5a01)`/`_(eb57)` — own unit opened reaction fire. | |
| MSG.000016 | Infiltrator has already used his action this turn. Try again next turn. | WARN | `_(f37a)`/`_(3e56)` — a second infiltrator action in one turn. | |
| MSG.000017 | Tagged unit out of range. | WARN | `_(10eb)` — the F1 tag target is out of range/unknown. | |
| MSG.000018 | Cheater! | WARN | `_(f47b)` — a cheat was detected. | |
| MSG.000019 | Cheater! Prepare to pay the price. | WARN | `_(abd7)` — a cheat was detected (penalty applied). | |
| MSG.000020 | Press F1. | INFO | `_(c719)` — suffix appended to an event notice whose unit is still known. | ✓ |

## 2. Economy — resource names & auto-allocation

Resource names (substitute `%s` in other messages):

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000021 | fuel | INFO | `_(acbe)`/`_(ff10)`/`_(2162)`/`_(19b2)` — resource name. | |
| MSG.000022 | power | INFO | `_(07d7)`/`_(57f8)`/`_(5f24)`/`_(f814)`/`_(7a37)` — resource name. | |
| MSG.000023 | workers | INFO | `_(ed57)`/`_(0579)`/`_(73f7)` — resource name. | |
| MSG.000024 | raw material | INFO | `_(61e6)`/`_(9c91)`/`_(2acf)` — resource name. | |
| MSG.000025 | gold | INFO | `_(24d7)`/`_(f260)` — resource name. | |

Auto-allocation / factory automation:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000026 | More %s needed, %s turned off. | WARN | `_(b9d9)`/`_(7516)`/`_(9665)`/`_(ac9d)`/`_(b8fe)`/`_(b215)` — insufficient resource, a building was auto-turned off. | |
| MSG.000027 | Cannot turn %s on, %s needed. | WARN | `_(cdcc)`/`_(0aea)`/`_(d139)`/`_(87e8)`/`_(5f9a)`/`_(2ff7)`/`_(961d)` — cannot power on, resource missing. | |
| MSG.000028 | More %s needed, %s turned on. | WARN | `_(d25b)`/`_(0a4b)` — auto-allocation turned a building back on. | |
| MSG.000029 | Cannot turn %s off, other buildings need %s. | WARN | `_(cfb8)`/`_(5fd6)` — cannot power off, other buildings depend on it. | |
| MSG.000030 | Adjustments made: | INFO | `_(b441)`/`_(3226)` — header of the auto-allocation report. | |
| MSG.000031 | Raw material mining increased to %i. | INFO | `_(61fa)` — allocation raised raw-material mining. | |
| MSG.000032 | Raw material mining reduced to %i. | INFO | `_(3d58)` — allocation lowered raw-material mining. | |
| MSG.000033 | Fuel mining increased to %i. | INFO | `_(1dfe)` — allocation raised fuel mining. | |
| MSG.000034 | Fuel mining reduced to %i. | INFO | `_(f957)` — allocation lowered fuel mining. | |
| MSG.000035 | Gold mining increased to %i. | INFO | `_(17c7)` — allocation raised gold mining. | |
| MSG.000036 | Gold mining reduced to %i. | INFO | `_(1226)` — allocation lowered gold mining. | |
| MSG.000037 | Factories in complex %i re-started. | INFO | `_(a9fd)` — complex factories auto-restarted. | |
| MSG.000038 | %i raw material needed to upgrade. | WARN | `_(e3e0)`/`_(a0ee)` — insufficient material for an upgrade. | |
| MSG.000039 | %s upgraded to mark %s for %i raw material. | INFO | `_(d23e)`/`_(8967)` — a single unit was upgraded. | |
| MSG.000040 | %i %s upgraded to mark %s for %i raw material. | INFO | `_(2693)` — several units were upgraded. | |

## 3. Build & construction

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000041 | WARNING: insufficient material in storage to start construction. | WARN | `_(c529)` — not enough material to begin building. | |
| MSG.000042 | Position tape and click inside it to begin building. | INFO | `_(06cb)` — place the build-site tape, then click inside. | |
| MSG.000043 | At this point you might wish to click the 'End Turn' button several times, so the Engineer will finish building. | INFO | `_(6682)` — build-site tutorial hint. | |
| MSG.000044 | The %s is in an invalid square to build the selected unit. | WARN | `_(1031)`/`_(05fa)`/`_(ff73)` — builder is on an invalid square. | |
| MSG.000045 | %s %i will be available in %i turns. | INFO | `_(fa62)`/`_(9eb5)`/`_(01fa)` — build countdown (unit ready in N turns). | |
| MSG.000046 | %s %u will be available in %i turns. | INFO | `_(c4e7)`/`_(803c)`/`_(3346)`/`_(360a)`/`_(16f4)`/`_(7101)` — build countdown variant. | |
| MSG.000047 | Unable to activate unit at this site. | WARN | `_(eeb4)`/`_(a1f0)`/`_(c710)` — cannot activate the placed unit here. | |
| MSG.000048 | Select an open square to place unit. | INFO | `_(755b)`/`_(87e9)` — pick a free square for the produced unit. | |
| MSG.000049 | Finished building %s. To move the %s out of the factory, click on a square with a symbol in it. | INFO | `_(1200)`/`_(74d3)`/`_(8c62)` — factory finished a unit. | ✓ |
| MSG.000050 | Finished building %s. To move the %s out of the construction site, click on a square with a symbol in it. | INFO | `_(276c)`/`_(d82e)`/`_(01d0)` — constructor/engineer finished a building. | ✓ |
| MSG.000051 | a new %s | INFO | `_(c64e)`/`_(8d3e)`/`_(9df3)` — turn-announcement fragment (singular). | |
| MSG.000052 | %i new %s | INFO | `_(5e9c)`/`_(6fe5)`/`_(2488)` — turn-announcement fragment (plural). | |
| MSG.000053 | is available this turn. | INFO | `_(a8bd)`+`_(e3cd)` — announcement fragment ("… is available this turn."). | |
| MSG.000054 | are available this turn. | INFO | `_(2cd0)`+`_(9753)` — announcement fragment ("… are available this turn."). | |
| MSG.000055 | Need a location to put the power generator. | WARN | `_(5e0b)` — a transformer has no place to deploy the generator. | |
| MSG.000056 | Click inside tape to begin transformation. | INFO | `_(bb70)` — confirm the master-builder transformation site. | |
| MSG.000057 | %s %i has been loaded into air transport. | INFO | `_(c15c)` — unit loaded into an air transport. | |
| MSG.000058 | %s %i has been unloaded from air transport. | INFO | `_(60f3)` — unit unloaded from an air transport. | |
| MSG.000059 | Number of turns to clear site: %i. | INFO | `_(af4a)`/`_(138d)`/`_(b9b7)` — bulldozer clear time. | ✓ |
| MSG.000060 | Unable to clear at current location. | WARN | `_(a615)` — cannot clear rubble here. | |
| MSG.000061 | Was building %s, with %i turns to completion. | INFO | `_(cdf8)`/`_(abea)` — halted builder, remaining turns. | ✓ |
| MSG.000062 | Currently building: %s. Turns to completion: %i. | INFO | `_(ee24)`/`_(4262)` — active build progress. | ✓ |
| MSG.000063 | Turns to repair unit: %i. | INFO | `_(bda4)` — repair time of the selected unit. | |

Grammar fragments ` and ` `_(e3ee)` and `, ` `_(0a07)` join the turn-announcement
lists ("a new X, a new Y and a new Z").

## 4. Reload / repair / transfer

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000064 | Unable to reload disabled units. | WARN | `_(d984)` — cannot reload a disabled unit. | |
| MSG.000065 | Insufficient material in storage to reload unit. | WARN | `_(930a)` — not enough material to reload. | |
| MSG.000066 | Unit resupplied with ammunition. | INFO | `_(1fd7)` — unit was reloaded. | |
| MSG.000067 | Unable to repair disabled units. | WARN | `_(7c90)` — cannot repair a disabled unit. | |
| MSG.000068 | Insufficient material in storage to repair unit. | WARN | `_(c65e)` — not enough material to repair. | |
| MSG.000069 | Unit repaired. | INFO | `_(5ae3)` — unit was repaired. | |
| MSG.000070 | Unable to transfer to disabled units. | WARN | `_(42b7)` — cannot transfer cargo to a disabled unit. | |
| MSG.000071 | Total materials transferred: %i | INFO | `_(ea89)` — cargo transfer result (materials). | |
| MSG.000072 | Total fuel transferred: %i | INFO | `_(311d)` — cargo transfer result (fuel). | |
| MSG.000073 | Total gold transferred: %i | INFO | `_(9880)` — cargo transfer result (gold). | |
| MSG.000074 | Unable to load disabled units. | WARN | `_(9897)` — cannot load a disabled unit into transport. | |
| MSG.000075 | Unable to move unit into holding area. | WARN | `_(7c8d)` — holding area is full/unavailable. | |
| MSG.000076 | Minelayer is empty, fill it with materials from a supply truck or mining station. | WARN | `_(78a0)` — minelayer has no mines to lay. | |
| MSG.000077 | Minelayer is full, cannot pick up more mines. | WARN | `_(63d6)` — minelayer is at capacity. | |

## 5. Turn / phase / timer

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000078 | %s Computer Turn. | INFO | `_(2ab8)` — the computer team is taking its turn. | |
| MSG.000079 | Begin turn %i. | INFO | `_(9733)` — turn log header. | |
| MSG.000080 | %s: Begin turn. | INFO | `_(c2eb)` — begin-turn window caption for a team. | |
| MSG.000081 | Starting announcement phase... | INFO | `_(0d6b)` — the phase that announces new units. | |
| MSG.000082 | Waiting for remote End Turn. | INFO | `_(758a)` — waiting for the remote player to end turn. | |
| MSG.000083 | Waiting for computer to finish turn. | INFO | `_(c977)` — waiting for the AI turn. | |
| MSG.000084 | Auto-Saved turn %i | INFO | `_(263f)` — autosave log entry. | |
| MSG.000085 | Auto-save file not found. Unable to continue with this game. | ERR | `_(df36)` — resume failed, autosave missing. | |
| MSG.000086 | Waiting for the remote players to respond... | INFO | `_(f7a1)` — network wait dialog. | |
| MSG.000087 | Verifying game synchronization... | INFO | `_(f7a2)` — desync audit dialog. | |
| MSG.000088 | NOTICE: Turn timers have been changed. | WARN | `_(7be4)` — the host changed the turn timers. | |
| MSG.000089 | Notice: Game will end in 10 turns! | WARN | `_(4556)` — match is about to end (turn limit). | |

## 6. Landing / deployment

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000090 | %s: Begin cargo selection. | INFO | `_(df78)` — pick the starting cargo for a team. | |
| MSG.000091 | Select starting location. | INFO | `_(851c)`/`_(dfe1)` — choose the landing zone. | ✓ |
| MSG.000092 | Warning: Exclusion zones overlap! Select again. | WARN | `_(3a97)` — landing exclusion zones intersect. | |
| MSG.000093 | Notice: Proximity zones overlap! Select again or click inside red circle to remain at current location. | WARN | `_(5cb4)` — landing proximity zones intersect. | |
| MSG.000094 | Waiting for remote player to select starting location... | INFO | `_(6da5)` — waiting for a remote player's landing choice. | |

## 7. Save / load / exit

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000095 | OK to save file? %s "%s" | INFO | `_(e285)` — save confirmation dialog. | |
| MSG.000096 | OK to load file? %s "%s" | INFO | `_(470e)` — load confirmation dialog. | |
| MSG.000097 | Game saved. | INFO | `_(f640)`/`_(87d7)` — save completed (`V_M013`). | ✓ |
| MSG.000098 | Window position has been saved. | INFO | `_(7615)` — `ALT-F5…F8` saved a window position. | |
| MSG.000099 | OK to exit game? | INFO | `_(d2f1)`/`_(ecbd)` — exit confirmation dialog. | |
| MSG.000100 | Unable to load a saved game while remote play in progress. | WARN | `_(5504)`/`_(1fc6)` — load blocked during a network game. | |
| MSG.000101 | Wrong save version - Can't load. | ERR | `_(61ef)` — save file version mismatch. | |
| MSG.000102 | Cannot create saved game backup: '%s'. | ERR | `_(3889)` — failed to write the backup file. | |

## 8. Network / desync

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000103 | Unable to continue with next turn - remote players are no longer synchronized. Press Restart to load from last auto-saved file. Press Quit to exit this game. | ERR | `_(00d3)` — desync menu prompt. | |
| MSG.000104 | The host has selected a load file that is not compatible with the load file on your system. You will not be able to start this session until the host selects another load file or selects a new world map. | ERR | `_(cdfc)`/`_(4ba6)` — incompatible host load file. | |
| MSG.000105 | %s does not respond. Terminating Connection. | ERR | `_(62a6)` — remote peer timed out. | |
| MSG.000106 | %s has left the game. | WARN | `_(9a28)` — a remote player left. | |
| MSG.000107 | %s has ended turn. | INFO | `_(2abe)` — a remote player ended their turn. | |
| MSG.000108 | Peer unresponsive. Reconnecting now. | WARN | `_(17ee)` — network reconnect attempt. | |
| MSG.000109 | Unknown unit, id %i, referenced in remote packet. | ERR | `_(ef35)` — invalid unit id in a remote packet. | |

## 9. Victory / defeat / game-over

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000110 | Game Over | INFO | `_(71f1)` — game-over screen title. | |
| MSG.000111 | Points | INFO | `_(77de)` — score label. | |
| MSG.000112 | Mission Success | INFO | `_(bb4a)` — victory banner (`V_M283`). | ✓ |
| MSG.000113 | Mission Failed | ERR | `_(fc74)` — defeat banner (`V_M010`). | ✓ |
| MSG.000114 | Factories Built | INFO | `_(7564)` — game-over statistic. | |
| MSG.000115 | Mines Built | INFO | `_(c9c5)` — game-over statistic. | |
| MSG.000116 | Buildings Built | INFO | `_(7b17)` — game-over statistic. | |
| MSG.000117 | Lost | ERR | `_(51e1)`/`_(5c73)` — game-over lost-units statistic. | |
| MSG.000118 | Units Built | INFO | `_(3d2c)` — game-over statistic. | |
| MSG.000119 | Upgrades | INFO | `_(1b9b)` — game-over statistic. | |
| MSG.000120 | Gold | INFO | `_(6249)` — game-over statistic. | |
| MSG.000121 | Eliminated | ERR | `_(153d)` — a team was eliminated (ranking). | |
| MSG.000122 | 1st place | INFO | `_(6b25)` — ranking. | |
| MSG.000123 | 2nd place | INFO | `_(aaea)` — ranking. | |
| MSG.000124 | 3rd place | INFO | `_(bb8a)` — ranking. | |
| MSG.000125 | 4th place | INFO | `_(cdd0)` — ranking. | |
| MSG.000126 | Thanks for playing M.A.X.! | INFO | `_(1347)` — game-over closing line. | |
| MSG.000127 | Victory: %i %s | INFO | `_(961e)` — victory condition summary. | |
| MSG.000128 | Game ends at %i %s. | INFO | `_(e791)` — setup: game-end condition. | |
| MSG.000129 | %s: %i points, %i %s | INFO | `_(13b0)` — team score line. | |
| MSG.000130 | Casualties | ERR | `_(8787)` — report filter/statistic. | |
| MSG.000131 | Score | INFO | `_(38e5)` — report filter/statistic. | |
| MSG.000132 | Units | INFO | `_(9fb6)` — report filter/statistic. | |

## 10. Unit status / orders

Status line (corner portrait; `GameManager_GetUnitStatusMessage` → `ORDER_STATUS_MESSAGES`):

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000133 | Disabled 1 turn. | INFO | `_(54ba)` — disabled unit, one turn left. | ✓ |
| MSG.000134 | Disabled %i turns. | INFO | `_(45e4)` — disabled unit, N turns left. | ✓ |
| MSG.000135 | Surveying | INFO | `_(2a38)` — auto-survey override. | ✓ |
| MSG.000136 | Reaction Fire Off | INFO | `_(c35e)` — manual/reaction-fire-off override. | ✓ |
| MSG.000137 | Placing mines | INFO | `_(bd3a)` — mine-laying override. | ✓ |
| MSG.000138 | Removing mines | INFO | `_(361e)` — mine-removal override. | ✓ |
| MSG.000139 | Awaiting | INFO | `_(1f51)`/`_(6172)`/`_(7bcd)`/`_(5f83)`/`_(8115)`/`_(e843)` — order state. | ✓ |
| MSG.000140 | Transforming | INFO | `_(e96b)` — order state. | ✓ |
| MSG.000141 | Moving | INFO | `_(8dac)`/`_(d80d)` — order state. | ✓ |
| MSG.000142 | Firing | INFO | `_(1d99)` — order state. | ✓ |
| MSG.000143 | Building | INFO | `_(87c5)` — order state. | ✓ |
| MSG.000144 | Activate Order | INFO | `_(0010)` — order state. | ✓ |
| MSG.000145 | New Allocate Order | INFO | `_(2200)` — order state. | ✓ |
| MSG.000146 | Power On | INFO | `_(feff)` — order state. | ✓ |
| MSG.000147 | Power Off | INFO | `_(2c8d)` — order state. | ✓ |
| MSG.000148 | Exploding | INFO | `_(ce0f)` — order state. | ✓ |
| MSG.000149 | Unloading | INFO | `_(dfe7)` — order state. | ✓ |
| MSG.000150 | Clearing | INFO | `_(0664)` — order state. | ✓ |
| MSG.000151 | Sentry | INFO | `_(5ece)` — order state. | ✓ |
| MSG.000152 | Landing | INFO | `_(68b7)` — order state. | ✓ |
| MSG.000153 | Taking Off | INFO | `_(6553)` — order state. | ✓ |
| MSG.000154 | Loading | INFO | `_(dc38)` — order state. | ✓ |
| MSG.000155 | Idle | INFO | `_(ab01)` — order state. | ✓ |
| MSG.000156 | Repairing | INFO | `_(e2c5)`/`_(85f8)` — order state (also shown for `ORDER_UPGRADE`). | ✓ |
| MSG.000157 | Refueling | INFO | `_(1469)` — order state. | ✓ |
| MSG.000158 | Reloading | INFO | `_(a4b3)` — order state. | ✓ |
| MSG.000159 | Transferring | INFO | `_(5e16)`/`_(1925)` — order state (also shown for `ORDER_LAY_MINE`). | ✓ |
| MSG.000160 | Disabled | INFO | `_(7508)` — order state. | ✓ |
| MSG.000161 | Attacking | INFO | `_(bc06)` — order state. | ✓ |
| MSG.000162 | Building Halted | WARN | `_(c331)` — order state (halted build). | ✓ |
| MSG.000163 | %s powered on | INFO | `_(8576)`+`_(b8d3)` — power-on notice. | |
| MSG.000164 | %s powered off | INFO | `_(d599)`+`_(b4dc)` — power-off notice. | |

Experience ranks:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000165 | Rookie | INFO | `_(ea0b)` — experience rank. | |
| MSG.000166 | Average | INFO | `_(b38a)` — experience rank. | |
| MSG.000167 | Veteran | INFO | `_(abcf)` — experience rank. | |
| MSG.000168 | Crack | INFO | `_(13d9)` — experience rank. | |
| MSG.000169 | Elite | INFO | `_(1d69)` — experience rank. | |

Statistics row labels (`GameManager_DrawInfoDisplayRow`):

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000170 | Hits | INFO | `_(c02c)`/`_(5995)`/`_(891f)`/`_(07f9)`/`_(6e4e)` — stat row label. | ✓ |
| MSG.000171 | Ammo | INFO | `_(5027)`/`_(7429)`/`_(3347)`/`_(d510)` — stat row label. | ✓ |
| MSG.000172 | Cargo | INFO | `_(1274)`/`_(8688)`/`_(199c)`/`_(054b)` — stat row label. | ✓ |
| MSG.000173 | Speed | INFO | `_(c372)`/`_(50c9)`/`_(6136)` — stat row label. | ✓ |
| MSG.000174 | Shots | INFO | `_(2bce)`/`_(27e1)`/`_(5e40)` — stat row label. | ✓ |
| MSG.000175 | Usage | INFO | `_(8d59)`/`_(81c5)`/`_(3aea)`/`_(160c)`/`_(1e19)`/`_(5432)`/`_(e187)`/`_(b719)`/`_(1439)`/`_(d94e)` — stat row label. | ✓ |
| MSG.000176 | Power | INFO | `_(848e)`/`_(76a7)` — stat row label. | ✓ |
| MSG.000177 | Teams | INFO | `_(1e1a)`/`_(3b4a)` — stat row label. | ✓ |
| MSG.000178 | Total | INFO | `_(c9b3)`/`_(d4ca)`/`_(c6fe)`/`_(7be8)`/`_(5f25)`/`_(d28b)`/`_(4bde)`/`_(bda3)`/`_(f047)`/`_(7697)`/`_(efc4)`/`_(a4e4)` — stat row label. | ✓ |
| MSG.000179 | points | INFO | `_(c54a)`/`_(e878)`/`_(c394)`/`_(7015)` — stat row label (greenhouse). | ✓ |

Clan-select attribute labels (`clanselectmenu.cpp`):

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000180 | turns | INFO | `_(6976)`/`_(97c6)`/`_(b542)`/`_(a07a)` — attribute label. | |
| MSG.000181 | hits | INFO | `_(62f5)` — attribute label. | |
| MSG.000182 | armor | INFO | `_(d81e)` — attribute label. | |
| MSG.000183 | attack | INFO | `_(fca3)` — attribute label. | |
| MSG.000184 | reload | INFO | `_(4027)` — attribute label. | |
| MSG.000185 | speed | INFO | `_(bbcc)` — attribute label. | |
| MSG.000186 | range | INFO | `_(2269)` — attribute label. | |
| MSG.000187 | rounds | INFO | `_(206c)` — attribute label. | |
| MSG.000188 | scan | INFO | `_(59ad)` — attribute label. | |
| MSG.000189 | storage | INFO | `_(49a2)` — attribute label. | |
| MSG.000190 | ammo | INFO | `_(24d8)` — attribute label. | |
| MSG.000191 | area | INFO | `_(4a91)` — attribute label. | |
| MSG.000192 | disable | INFO | `_(e9d8)` — attribute label. | |

## 11. UI — menus & setup

Menu/screen titles:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000193 | Main Menu | INFO | `_(35f9)` — screen title. | |
| MSG.000194 | New Game Menu | INFO | `_(04b5)` — screen title. | |
| MSG.000195 | Custom Game Menu | INFO | `_(5512)` — screen title. | |
| MSG.000196 | Hot Seat Menu | INFO | `_(55c8)` — screen title. | |
| MSG.000197 | Multiplayer Menu | INFO | `_(f2b3)` — screen title. | |
| MSG.000198 | Planet Select Menu | INFO | `_(f7c8)` — screen title. | |
| MSG.000199 | Clan Select Menu | INFO | `_(897f)` — screen title. | |
| MSG.000200 | Options Menu | INFO | `_(8448)` — screen title. | |
| MSG.000201 | Construction Menu | INFO | `_(3a76)` — screen title. | |
| MSG.000202 | Factory Menu | INFO | `_(faaf)` — screen title. | |
| MSG.000203 | Upgrades Menu | INFO | `_(0b85)` — screen title. | |
| MSG.000204 | Purchase Menu | INFO | `_(eb71)` — screen title. | |
| MSG.000205 | Allocation Menu | INFO | `_(c771)` — screen title. | |
| MSG.000206 | Save/Load Menu | INFO | `_(5426)` — screen title. | |
| MSG.000207 | Load Menu | INFO | `_(63e7)` — screen title. | |
| MSG.000208 | Unit Status Screen | INFO | `_(94b7)` — screen title. | |

Main-menu items and mode selectors:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000209 | New Game | INFO | `_(28f9)` — menu item. | |
| MSG.000210 | Load Game | INFO | `_(dc41)` — menu item. | |
| MSG.000211 | Multiplayer Game | INFO | `_(8339)` — menu item. | |
| MSG.000212 | Setup | INFO | `_(7013)` — menu item. | |
| MSG.000213 | Introduction | INFO | `_(b605)` — menu item. | |
| MSG.000214 | Credits | INFO | `_(2a6b)` — menu item. | |
| MSG.000215 | Exit | INFO | `_(d17d)` — menu item. | |
| MSG.000216 | Training Missions | INFO | `_(9b46)`/`_(182b)` — game type. | |
| MSG.000217 | Stand Alone Missions | INFO | `_(5d49)`/`_(02c9)` — game type. | |
| MSG.000218 | Campaign Game | INFO | `_(385b)`/`_(878a)` — game type. | |
| MSG.000219 | Custom Game | INFO | `_(3d29)` — game type. | |
| MSG.000220 | Custom Scenarios | INFO | `_(884f)` — game type. | |
| MSG.000221 | Multiplayer Scenarios | INFO | `_(f27a)` — game type. | |
| MSG.000222 | Hot Seat Game | INFO | `_(f731)` — game type. | |
| MSG.000223 | Hot Seat Scenarios | INFO | `_(bf00)` — game type. | |
| MSG.000224 | Load Hot Seat Game | INFO | `_(847e)` — game type. | |
| MSG.000225 | Host Network Game | INFO | `_(c7a9)` — network action. | |
| MSG.000226 | Join Network Game | INFO | `_(7064)` — network action. | |
| MSG.000227 | Tips | INFO | `_(3838)` — menu item. | |

Game-setup fields:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000228 | Game Setup: | INFO | `_(a661)` — setup header. | |
| MSG.000229 | Map: %s | INFO | `_(b764)`/`_(c56b)` — setup field. | |
| MSG.000230 | File: %s | INFO | `_(6c04)`/`_(1c1d)` — setup field. | |
| MSG.000231 | Simultaneous | INFO | `_(3d0b)` — play mode. | |
| MSG.000232 | Turn Based | INFO | `_(ec45)`/`_(d0a7)` — play mode. | |
| MSG.000233 | Play Mode: %s | INFO | `_(af71)`/`_(f019)` — setup field. | |
| MSG.000234 | Turn Time: %s - End Turn: %s | INFO | `_(fc1c)` — setup field. | |
| MSG.000235 | Starting Credit: %i | INFO | `_(1c7d)` — setup field. | |
| MSG.000236 | Raw Resources: %s | INFO | `_(d895)` — setup field. | |
| MSG.000237 | Fuel Resources: %s | INFO | `_(85cd)` — setup field. | |
| MSG.000238 | Gold Resources: %s | INFO | `_(d46a)` — setup field. | |
| MSG.000239 | Alien Derelicts: %s | INFO | `_(dd95)` — setup field. | |
| MSG.000240 | Messages: | INFO | `_(6637)`/`_(90a9)` — messages screen header. | |
| MSG.000241 | No Name | INFO | `_(0cb7)` — unnamed player/team. | |
| MSG.000242 | Player Name: | INFO | `_(4869)`/`_(f11f)` — setup field. | |
| MSG.000243 | Computer Player(s): %s | INFO | `_(d5b2)` — setup field. | |
| MSG.000244 | There must be at least two players to begin a new game. | WARN | `_(bc94)` — setup validation. | |
| MSG.000245 | There must be at least two human players to begin a hot seat game. | WARN | `_(06ec)` — setup validation. | |
| MSG.000246 | No clan chosen - computer will choose a clan at random. | WARN | `_(7f53)` — setup validation. | |

Team / color names:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000247 | Red | INFO | `_(ba19)` — team color. | |
| MSG.000248 | Green | INFO | `_(d486)` — team color. | |
| MSG.000249 | Blue | INFO | `_(ec7d)` — team color. | |
| MSG.000250 | Gray | INFO | `_(0d5a)` — team color. | |
| MSG.000251 | Red Team | INFO | `_(3bda)`/`_(f394)`/`_(a18e)` — team name. | |
| MSG.000252 | Green Team | INFO | `_(3bb7)`/`_(a8a6)`/`_(f3cd)` — team name. | |
| MSG.000253 | Blue Team | INFO | `_(11a8)`/`_(a3ee)`/`_(2b0e)` — team name. | |
| MSG.000254 | Gray Team | INFO | `_(75a0)`/`_(319d)`/`_(7e3b)` — team name. | |
| MSG.000255 | Team | INFO | `_(5985)` — player-slot column. | |
| MSG.000256 | Human | INFO | `_(9ffa)` — player slot type. | |
| MSG.000257 | Computer | INFO | `_(76ed)` — player slot type. | |
| MSG.000258 | None | INFO | `_(dc93)` — empty player slot. | |
| MSG.000259 | Clan | INFO | `_(bda5)` — player slot type. | |

Computer-opponent difficulty:

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000260 | Clueless | INFO | `_(fde2)`/`_(a24d)` — difficulty level. | |
| MSG.000261 | Apprentice | INFO | `_(e644)`/`_(37b7)` — difficulty level. | |
| MSG.000262 | Average | INFO | `_(2d88)`/`_(bb85)` — difficulty level. | |
| MSG.000263 | Expert | INFO | `_(8b31)`/`_(b663)` — difficulty level. | |
| MSG.000264 | Master | INFO | `_(a2bb)`/`_(ab89)` — difficulty level. | |
| MSG.000265 | God | INFO | `_(9c54)`/`_(c7e3)` — difficulty level. | |
| MSG.000266 | Very easy opponent with no advanced tactics or strategies, and a 25% penalty to building. | INFO | `_(1dc3)` — difficulty description. | |
| MSG.000267 | Basic opponent with some advanced tactics, and no building penalty. | INFO | `_(eb1c)` — difficulty description. | |
| MSG.000268 | Fairly clever opponent with some advanced strategies and nastier tactics. | INFO | `_(0e00)` — difficulty description. | |
| MSG.000269 | Smartest opponent available, with no advantages. | INFO | `_(2de0)` — difficulty description. | |
| MSG.000270 | Smartest opponent with a small (25%) bonus to production. | INFO | `_(e22c)` — difficulty description. | |
| MSG.000271 | Merciless opponent with a 50% bonus to production. | INFO | `_(7cb8)` — difficulty description. | |

## 12. Startup / system messages

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000272 | No mouse driver found. | ERR | `_(c164)` — DOS startup error. | |
| MSG.000273 | Not enough memory for buffers. | ERR | `_(c116)` — DOS startup error. | |
| MSG.000274 | Sound card not found. | ERR | `_(9edb)` — DOS startup error. | |
| MSG.000275 | Screen Init failed. | ERR | `_(6bc6)` — DOS startup error. | |
| MSG.000276 | Unable to find game resource file. | ERR | `_(5ced)` — DOS startup error. | |
| MSG.000277 | Error reading resource file. | ERR | `_(3b69)` — DOS startup error. | |
| MSG.000278 | Invalid resource file ID. | ERR | `_(c499)` — DOS startup error. | |
| MSG.000279 | Invalid Directory name. | ERR | `_(4afd)` — DOS startup error. | |
| MSG.000280 | Invalid script file. | ERR | `_(bc1c)` — DOS startup error. | |
| MSG.000281 | Error reading script file. | ERR | `_(908e)` — DOS startup error. | |
| MSG.000282 | M.A.X. INI not found. | ERR | `_(b2b3)` — DOS startup error. | |
| MSG.000283 | Please insert the M.A.X. CD and try again. | ERR | `_(00a7)` — DOS startup error. | |
| MSG.000284 | To play M.A.X. type MAX | INFO | `_(eb11)` — DOS launch hint. | |
| MSG.000285 | This Version has Expired. | ERR | `_(3004)` — DOS startup error. | |
| MSG.000286 | Too many files open or .WRL file not found. | ERR | `_(07f8)` — DOS startup error. | |
| MSG.000287 | M.A.X. INI File not found.. Using Defaults... | WARN | `_(f3e3)` — INI missing, defaults used. | |
| MSG.000288 | Unable to Write File.. Disk Full? | ERR | `_(db0c)` — write failure. | |
| MSG.000289 | M.A.X. Error | ERR | `_(cf05)` — error dialog title. | |
| MSG.000290 | M.A.X. Warning | WARN | `_(b7f4)` — warning dialog title. | |
| MSG.000291 | Failed to obtain application base directory. | ERR | `_(2690)` — SDL-port error. | |
| MSG.000292 | Failed to obtain application user directory. | ERR | `_(416b)` — SDL-port error. | |
| MSG.000293 | Failed to obtain application data directory. | ERR | `_(0f72)` — SDL-port error. | |
| MSG.000294 | Failed to initialize SDL library. | ERR | `_(438a)` — SDL-port error. | |
| MSG.000295 | Not enough memory available to run M.A.X. Amount Needed: %i MiB, Amount found: %i MiB. | ERR | `_(d0a2)` — memory check failed. | |
| MSG.000296 | The Drive has less than %.2f MiB available space. You may have trouble saving games... | WARN | `_(efb0)` — low disk space. | |
| MSG.000297 | Failed to initialize audio library. | ERR | `_(37d9)` — SDL-port error. | |
| MSG.000298 | Failed to initialize font library. | ERR | `_(6a9c)` — SDL-port error. | |
| MSG.000299 | The selected folder does not contain the original game assets (MAX.RES). | ERR | `_(a005)` — asset path validation. | |
| MSG.000300 | Configure Game Settings | INFO | `_(a003)` — asset dialog title. | |
| MSG.000301 | Select location of original game assets. Please select the CD-ROM drive in case of an original M.A.X. CD-ROM, or the root folder of an existing M.A.X. full installation. | INFO | `_(a004)` — asset dialog prompt. | |
| MSG.000302 | Game Paused. Click OK to continue. | INFO | `_(f9bb)`/`_(1dc1)` — pause dialog. | |
| MSG.000303 | Scanning planet surface... | INFO | `_(df4f)` — loading screen. | |

## 13. Tips & help

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000304 | Keys | INFO | `_(f0d6)` — help "keys" button label. | |
| MSG.000305 | Enter: End Turn / F: Find Selected Unit … Press 0 for the Remove function. | INFO | `_(ceb6)` — hotkey reference (help mode; full text in the oracle). | |

Gameplay tips (`_(e81f)`, numbered 1–27):

| ID | Message | Class | Use case | Ported |
|---|---|---|---|---|
| MSG.000306 | Unless you're playing a short game, one of the first things you'll need to build is a second Mining Station. This will help feed materials to your hungry engineers and constructors. | INFO | Tip 1. | |
| MSG.000307 | Scouts can be surprisingly nasty early in the game. They can dart in, pick away at a constructor or engineer, and still be able to run back to safety before their movement is exhausted. | INFO | Tip 2. | |
| MSG.000308 | Every complex has a weak spot. Use stealth units like infiltrators and submarines to secretly find places that your enemy hasn't built gun turrets and anti aircraft, and strike there first. | INFO | Tip 3. | |
| MSG.000309 | Connect your gun turrets and other fixed defenses to your complex. If they're connected, they'll reload automatically, and be repaired when damaged. | INFO | Tip 4. | |
| MSG.000310 | Spread at least some of your mines out over a large area. Your enemy will move just as slowly if he thinks he's likely to run into a mine as he would if he knows he will run into a mine. | INFO | Tip 5. | |
| MSG.000311 | As your complex grows, you can use a mine layer to pick up previously laid mines and move them out to the new perimeter of your complex. | INFO | Tip 6. | |
| MSG.000312 | Rocket launchers are by far the best way to clear enemy minefields, because they affect a 9 square area. This also makes them useful in ferreting out enemy infiltrators. | INFO | Tip 7. | |
| MSG.000313 | Aircraft have a hard time with anti-aircraft. If you must attack with just planes, consider sacrificing empty air transports by moving them in first to draw fire. When the anti-aircraft has been exhausted for that turn, use your Ground Attack planes to take out the enemy defenses. | INFO | Tip 8. | |
| MSG.000314 | Mobile anti-aircraft are powerful once in place, but it's hard to attack with them. That is because if moved, they lose the ability to fire for that turn, and the target can then attack or escape unhindered. Use Fighters if you must attack your enemy's air force. | INFO | Tip 9. | |
| MSG.000315 | Bombarding your enemy's complex from the water can be an excellent tactic, especially if your enemy is not prepared. Ships are generally tougher and faster than land units. | INFO | Tip 10. | |
| MSG.000316 | Infiltrators can be devastating if they catch you unprepared. Infantry units on Sentry duty in and around your complex can help avoid much grief. | INFO | Tip 11. | |
| MSG.000317 | Use Air Transports to land Missile Crawlers or Anti-Aircraft in strategic spots for hit-and-run attacks. After they fire their shots, load the missile crawlers or anti-aircraft back into the transport and retreat to safety. | INFO | Tip 12. | |
| MSG.000318 | Study your Upgrade options carefully. Sometimes an inexpensive upgrade may provide a remarkable edge. | INFO | Tip 13. | |
| MSG.000319 | Always try to keep a reserve of refined gold (credits) for emergency upgrades. | INFO | Tip 14. | |
| MSG.000320 | When you spot an enemy unit, always remember to look at its statistics by right-clicking on the unit to display its attributes. It is very important to know the current strength and capabilities of your opposition. | INFO | Tip 15. | |
| MSG.000321 | If there is a spot over water where you wish you had a Radar or a Missile Crawler, remember that your Engineers can build islands out of water platforms on which you may then build any other structure or defense. | INFO | Tip 16. | |
| MSG.000322 | In battle, select your targets with care. Often, eliminating a Scanner, Radar or a Repair unit may have a more devastating effect on your enemy than loss of fighting units. Your enemy can't shoot at things he can't see. | INFO | Tip 17. | |
| MSG.000323 | Be aware that if you don't have a shipyard by the time your opponent has built submarines, he can make it very difficult for you to build your own sea units. One hit from these unseen opponents will severely damage a constructor and destroy an engineer outright. | INFO | Tip 18. | |
| MSG.000324 | Any Complex without anti-air defenses, especially in early stages of custom games, is likely to suffer a quick defeat. | INFO | Tip 19. | |
| MSG.000325 | When you are about to start a new head-to-head game, study the map carefully and decide on what your overall strategy is going to be before making your clan and initial landing force selections. | INFO | Tip 20. | |
| MSG.000326 | When you want to resupply a unit (transfer raw materials to it), it does NOT need to be right next to a mining station or storage bin. The unit only needs to be next to ANY structure that is ultimately connected to a mining station or storage bin. | INFO | Tip 21. | |
| MSG.000327 | Power stations are twice as efficient as power generators. Power Stations convert 1 unit of fuel into 1 unit of power, whereas Power Generators consume 2 fuel to generate 1 power. | INFO | Tip 22. | |
| MSG.000328 | When attacking an enemy complex, look for weak connecting spots, which if destroyed, will make multiple structures become detached from their power and/or material sources at once. You may be able to halt operation of numerous plants by simply destroying one or two connectors. | INFO | Tip 23. | |
| MSG.000329 | Do not assume a game is won or lost without considering this: When an Eco-Sphere is destroyed all points it accumulated during its existence are also removed from the current points total. | INFO | Tip 24. | |
| MSG.000330 | Disable an enemy unit before attempting to capture it. This will reduce the possibility of detection tremendously. | INFO | Tip 25. | |
| MSG.000331 | Always prefer to capture enemy units that are away from the pack. When a captured unit changes color it will come under immediate attack by its ex-teammates. | INFO | Tip 26. | |
| MSG.000332 | When a research assignment is completed, the resulting upgrade needs to be applied to any unit or units you wish to benefit. This is done in the same manner as upgrading existing units after an upgrade purchase. | INFO | Tip 27. | |

---

## Scope & exclusions

Not inventoried here (they are static UI chrome, unit nomenclature or reference text,
not runtime messages):

- **Button captions** (repeated `_(id)`s): `Done`, `Cancel`, `Delete`, `Build`, `Buy`,
  `Send`, `OK`, `Reload`, `Repair`, `Upgrade`, `Activate`, `Activate All`, `Reload All`,
  `Repair All`, `Upgrade All`, `Repeat`, `Path`, `Build X1/X2/X4`, `Credit`, `Available`,
  `Purchased`, `Buy Units`, `Upgrades`, `Mk`, `Restart`, `Quit`, `Return`, `Prev`, `Next`,
  `Manual`, `x-fer`, `enter`, `stop`, `place`, `remove`, `start`, `resrch`, `buy upg`,
  `allocate`, `Auto`, `attack`, `reload`, `upgrade`, `sentry` — unit-panel/button chrome.
- **HUD menu-bar labels**: `Files` `_(abc7)`, `Preferences` `_(6696)`, `Reports` `_(dacc)`,
  `Chat` `_(460b)`/`_(ea1a)`, `Survey` `_(211b)`, `Status` `_(920e)`, `Colors` `_(88c4)`,
  `Range` `_(5de7)`, `Scan` `_(ea1c)`, `Grid` `_(0d7d)`, `Names` `_(c3b2)`,
  `End Turn` `_(6af6)`, `Goal` `_(cdbf)`.
- **Credits** `_(0a6f)` … `_(7bd6)` — credits-screen roles and thanks (already extracted to
  `game-assets/text/credits.json`).
- **World/map descriptions and planet names** `_(1471)` … `_(f7c8)` — map selection text.
- **Unit/building encyclopedia descriptions and names** `_(9ed6)` … `_(0f27)` — the `?`-help
  descriptions of every unit/building and their plural/singular names (unit nomenclature
  lives in `docs/domain-map.md` / `docs/unit-properties.md`).
- **`assets/help.json`** — the screen-level `?`-help (separate file, not `language.json`).

## Sources

- `origins/max-cpp-port/assets/language.json` — all `_(id)` → `en-US` text.
- `origins/max-cpp-port/src/game_manager.cpp` (notify/status/dialog), `menu.cpp`,
  `buildmenu.cpp`, `allocmenu.cpp`, `desyncmenu.cpp`, `saveloadmenu.cpp`, `helpmenu.cpp`,
  `chooseplayermenu.cpp`, `clanselectmenu.cpp` — the `_(id)` call sites.
- `game-client/crates/max_app/src/{sounds,sfx,panels,panels/status}.rs` — the ported subset
  (`✓`).
