# Network match against three computers — 12 turns on The Cooler (2026-12-09)

- **Role:** Developer (DeepSeek v4 Flash).
- **Scope:** the owner scenario "network game with AI": one human host plus three
  computer seats, The Cooler (world 3, `SNOW_4`), `Turn Based`.
- **Verdict:** the host screen fills the free team jars with computers, `Start`
  enters the ordinary lockstep match, and the builtin AI of GREEN/BLUE/GRAY runs
  inside the network round. The harness played **12 turns** with **36 computer
  turn closes** (3 per round), **0 turn-close timeouts**, and **0 freezes**
  (47 captured frames; consecutive frames differ).
- **Artifacts (not tracked):** `qa/out/net-ai/` — 47 PNG frames, `run.log`, the
  full `host/maxgame.log`; harness `cicd/scripts/net-ai.ps1`.

## 1. Recipe

### 1.1 From the real UI

1. Main Menu → **Multiplayer Game** → **Host Network Game**.
2. **Maps** three times: the party starts on `Snowcrab` (world 0) and each click
   advances one world — three clicks select **The Cooler** (world 3, `SNOW_4`).
   The party settings window shows `Map: The Cooler`.
3. Click the three **free team jars** (the host already holds jar 1): each click
   turns a free jar into a **Computer** seat (`CH_CMP_D` art, name `Computer`),
   a second click empties it again. The `Players:` block lists all four seats.
4. **Start**. `IsAllowedToStartGame` accepts the host plus three computer seats;
   a computer jar has no client to send READY, so the host starts without a
   guest. `32` and `34` follow at once.
5. `CargoMenu`: the free loadout is Constructor, Engineer and Surveyor (three
   support units, no attack power). Buy combat units before `Done` — the
   playtest buys four **Tanks** (48 of the 150 credits) — otherwise the passive
   human is declared `Lost` by `survival_status` as soon as the Constructor dies
   (see §5.1).
6. Confirm the landing site with `Enter`. The world is generated from the
   packet-30 settings plus the packet-12 supplies; both the human and the three
   computers land on The Cooler.
7. Play the turns: `End Turn` closes the human round; the three computer teams
   act and close their turns inside the same concurrent network round.

### 1.2 Automated harness

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1 -Turns 12
```

The harness drives one real window: it enters the host lobby, sets the world,
adds the three computers, starts, confirms the start phases, buys four tanks,
then per turn waits for the three `network AI: team N closed its turn` DEBUG
lines, captures the player base and one AI base, presses End Turn and waits for
the turn-close line. `--no-fow` is passed to the client: the match App is a
separate `App<NetworkDispatcher>` from the menu App, so `HostRunOptions::no_fow`
carries the debug flag into it (presentation only — the simulation and CRC do
not see it).

## 2. Why "Computer jars" did not exist

### 2.1 Oracle

The original `NetworkMenu` has exactly one jar action, `EventSetJar`
(`networkmenu.cpp:511-544`): it moves the local player's `player_node` into a
jar. There is no control that puts a computer into a jar, and
`Remote_SetupPlayers` maps every `team_nodes[i] <= 4` slot to
`TEAM_TYPE_NONE` (`remote.cpp:570-586`). The `CH_CMP_D` art in `DrawJars`
(`networkmenu.cpp:1150-1154`) is never reached by a lobby flow: only a node id
in `1..=4` would draw it, and no packet or menu path assigns those ids.
Consequently the original network game has no AI opponents; the computer slot
art is a leftover of the clientless node range.

### 2.2 Port gap before this change

The port already had the pieces of the idea and none of the wiring:

- `TeamSlotKind::Computer` and `slot_kind(1..=4, ...)` existed, and
  `NetworkMenuForm::is_allowed_to_start_game` already counted a computer jar as
  "in use", but nothing created such a jar;
- the live host screen refused every jar click ("the jars are fixed while
  hosting"), so the host could not fill the free jars;
- `Map` on a live host refused too ("the party settings are fixed while
  hosting"), so The Cooler was unreachable from the host screen;
- `team_kinds_from_nodes` mapped `1..=4` to `TeamKind::None`, so even a hand-made
  `[10, 2, 3, 4]` roster produced three empty teams;
- the network loop never ran the AI: `is_active_turn` was false for the computer
  teams in a `TurnBased` party, and `ai_check_end_turn` only looked at
  `active_turn_team` (the local human), so the computer teams never began,
  acted, or closed a turn.

## 3. What changed

| Area | Change |
|---|---|
| Host lobby | `HostLobby::toggle_computer(slot)` fills/empties a free jar with the reserved node `slot + 1` (`Computer`); `ready_players` counts the computer seats; `is_allowed_to_start` skips them in the READY check (`host/session.rs`) |
| Start | `HostLobby::request_start` sends `32` **and** `34` when no guest has to acknowledge (`pending_acks` empty), so host + computers starts in one call |
| Host screen | A click on a non-host jar toggles its computer seat; `Map` cycles the world and applies the new `LobbyGameSettings` to the live lobby (packet 37) instead of refusing (`ui/network.rs`, `host/live.rs`) |
| Match team types | `team_kinds_from_nodes` maps the reserved nodes `1..=4` to `TeamKind::Computer` (`net/run.rs`) |
| Start phases | Only `TeamKind::Remote` teams are awaited/rejected for packet 12; a computer has no client and lands the default AI loadout at its start (`net/landing.rs`) |
| AI arming | `initialize_game_with_supplies` calls `Ai_BeginTurn` for every computer team after the world install; `GameState::finish_turn` re-arms them at each network round close (`net/game.rs`, `game/turn.rs`) |
| AI turn processing | the install puts the simulation of a party with computer seats in `SimultaneousMoves` — the C++ `TeamTurnConcurrent` mode (`PLAY_MODE_SIMULTANEOUS_MOVES`, `game_manager.cpp:570`) — so `is_active_turn` and the order pass see every team; `AiPlayer::CheckEndTurn` closes a computer turn in a network match (the team has no packet 06) (`net/game.rs`, `ai/strategy/strategy_turn.rs`) |
| Debug observation | `HostRunOptions::no_fow` reaches the host match App (`run_host_game_with_sink`), because the match is not the menu App; the UI host lobby passes `ctx.preferences.no_fow` |
| Trace | `network AI: team N closed its turn` DEBUG line — the only turn-close evidence a computer team can produce (it has no packet 06) |

Tests: `host::tests::three_computer_seats_start_the_party_without_a_guest`,
`net::tests::team_kinds_take_the_reserved_nodes_as_computer_seats`,
`ui::tests::free_jars_of_the_live_host_become_computer_seats`,
`ui::tests::the_live_host_map_button_updates_the_party_world`,
`game::tests::is_active_turn_follows_the_play_mode`, and the new integration
`crates/max_app/tests/network_ai.rs` (The Cooler party; the three computer teams
act and close turn 1).

## 4. The run (2026-12-09 23:19–23:22 local, UTC+3)

| Item | Value |
|---|---|
| Planet | **The Cooler** (`world 3`, `SNOW_4`; `planet=TheCooler` in the log) |
| Party | RED host (human, node 10) + GREEN/BLUE/GRAY computers (nodes 2/3/4) |
| Play mode | `Turn Based` |
| Seed | `860596332` (fresh at lobby creation) |
| Start units | 62 (human 7: Constructor, Engineer, Surveyor, 4 Tank; three AI loadouts) |
| Turns | **12** closed (`turn_counter=1..12`; 12 `unit-positions` lines) |
| AI turn closes | **36** (3 per round; no round missed) |
| Turn-close timeouts | **0** (each End Turn closed in < 1 s; no 20 s timeout) |
| Freezes | **0** (47 frames; consecutive turn frames differ; process alive per turn) |
| Match end | not reached in 12 turns; the player survived with the four tanks |
| Wall time | 2 min 36 s for the whole UI run (menu, start phases, 12 turns) |

Frames (selection; all 47 in `qa/out/net-ai/`):

- `07-mobilize-cargomenu.png`, `08-mobilize-4-tanks.png` — the free loadout and
  the four purchased tanks;
- `09-landing-site.png` — the landing site on The Cooler;
- `12-turn-01-player-base.png` — the human base with the four tanks;
- `14-turn-01-ai-GREEN.png`, `16-turn-02-ai-BLUE.png`, `28-turn-06-ai-GRAY.png`
  — the computer bases at turns 1/2/6 (taped construction sites, builders at
  work);
- `40-turn-10-ai-GREEN.png` — GREEN at turn 10: a connector-linked base with
  power, storage, mines and a site under construction;
- `46-turn-12-ai-GRAY.png` — GRAY at turn 12: a large base with the tall
  radar/power tower and a building under construction;
- `45-turn-12-player-base.png` — the human base intact after 12 rounds.

## 5. What the run proves and what it does not

### 5.1 Human survival is a match rule, not a freeze

`survival_status` (`victory/status.rs`) declares a team `Lost` when it has no
attack power, no production infrastructure and no construction infrastructure.
A passive human with the free three-support loadout therefore loses the moment
the AI kills the Constructor: a control run without purchased tanks ended at
turn 4 (`match over: winner=1 local=0 rank=0 turn=4`). This is the oracle rule,
not a network defect. The playtest buys four Tanks (48 credits) so the human has
attack power; the 12-turn run above then completes with the human alive. A real
player would build and fight; the harness keeps the human passive to observe the
AI.

### 5.2 AI behaviour observed

- The three computer teams land on their own chosen cells and act on the first
  round; their `end_turn_retry_counter` reaches 121 and each logs the turn close.
- Their units move every round: the `unit-positions` line of consecutive turns
  shows changed cells for many computer units (for example GREEN `8218` at
  `(77,65)` on turn 0 and `(79,70)` on turn 1).
- They build: new construction-site unit pairs appear at the same cell from
  turn 0 (`8288/8289` for GREEN, `16483/16484` for BLUE,
  `24678/24679` for GRAY) and change again every round, and the later frames show the
  finished buildings and connector lines of the complexes
  (`40-turn-10-ai-GREEN.png`, `46-turn-12-ai-GRAY.png`).
- They scout and fight: the "Enemy Scout in radar range." message appears on the
  human frames, and the control run above lost the Constructor to an AI attack.

### 5.3 Limitations

1. **Single client.** The run is the host session only; the guest half of the
   network-vs-AI case (a human guest joining a host that has computer seats) is
   not exercised. The AI commands are generated locally on every client, so a
   guest would run the same deterministic AI; a two-window AI match is the next
   gate.
2. **CRC 45 is vacuous here.** With no `Remote` team, every barrier is
   trivially reached and the CRC has no peer to compare with. Desync detection
   for a computer team would need the guest scenario.
3. **`--no-fow` is presentation only.** The match frames were captured with the
   debug observation mode (every unit drawn, `GameManager_AllVisible`); it does
   not touch the simulation or the CRC.
4. **Seed is fresh per run.** `Remote_RngSeed = time(nullptr)` in the oracle and
   `fresh_match_seed` in the port; the map layout and AI landing sites differ
   between runs. The run log records the seed (`860596332`) for this one.

## 6. Reproduction

```powershell
# build (repository root; game-client)
cd game-client
cargo build --release -p max_app

# run the harness from the repository root
powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1 -Turns 12

# read the verdict
Get-Content qa\out\net-ai\run.log
```

Expected: `turns closed: 12`, `AI turn closes: 36`, `planet=TheCooler`, exit 0,
47 frames, no `WARNING turn ... only` rows.
