# Differential testing of the C++-headless: reconnaissance

**Version 0.1 (Developer) · 2026-11-25.**

Subject: `bin/linux-server-template/max-port` — C++-headless (Linux x64 ELF, MAX_HEADLESS),
57 994 768 B, sha256 `31ad63198585e635ff9f987705d1f63c82640e1dffeeffaa91b7c16a0c4bb3ec0`,
BuildID `38b44c3086000c210e6d46a9e1fc8168a3f9867f`, with debug information
(build path — `/src/src/server.cpp`).

Reconnaissance environment: Docker Desktop 29.4.1, images `ubuntu:24.04` and
`max-port-build:latest`, WSL Ubuntu 22.04, the native console client build of Rust
`bin/target-headless/release/maxgame.exe`.

The task is reconnaissance only: no scenario corpus was built, no code files or oracles were
modified.

> **Source limitation.** The sources of the fork with `--server` are absent from the current
> checkout: the `src/` directory was deleted by commit `4a25dc8 Cleanup`; `origins/max-cpp-port/` is
> the pure Klei Oracle (`711b3de`). The same `src/` is recoverable from history (`4478caa`,
> `23d8fce`) and matches the binary in strings and symbols; DWARF references
> `/src/src/server.cpp`. Therefore the interface was studied from the binary (symbols
> `Server_Main`, the disassembler of `main`, strings) and from the sources in history;
> references to "src/… (4478caa)" mean the file from that commit.

## Quick answers

| No. | Question | Answer | Key evidence |
|---|---|---|---|
| 1 | Does the headless accept `load <save> + N ticks`? | **No.** The only recognized argument is `--server`; neither a save nor a tick count is accepted, the configuration is `settings.json` | `main()` (4478caa) iterates over `argv` and compares only against `--server`; extra arguments are ignored (runs below) |
| 2 | Is it deterministic (two runs → the same digest)? | **In that formulation — no.** There is no save loading, no tick counter, no digest dump; the seed = the host's `time(nullptr)` (packet 13), so two independent launches are different matches. With the same seed, map generation is reproduced bit-for-bit | `networkmenu.cpp` (4478caa):197-201 and `game_manager.cpp`:3098-3103; `randomizer.cpp`:34-54; experiments with `faketime`: RNG checkpoints matched in three runs with the same time and diverged with another |
| 3 | Does the C++ digest match Rust on a deployed scenario? | **Digest — no:** the C++-headless does not emit `state_digest`/`replay_digest` (`hex_digest` in the binary is the SHA256 of the game data). **CRC — yes:** packet 45 (`GameManager_GetUnitListChecksum` = Rust `state_checksum`) is verified by the arbiter every turn; on a live scenario 2×Rust + C++ CRC matched over 5 and 50 turns, no desync | `game_manager.cpp` (4478caa):2442–2530; `crc.rs`:174–198; runs of `live-smoke-mixed.sh` 5/50 |
| 4 | If it does not match — what is the divergence, is it localized? | Localization exists by turn number and unit snapshot (`desync-turn{N}.txt`, all CRC fields + `order`/`order_state`) and by RNG checkpoints of the map generation phases. The economy and the AI's internal state are not part of the CRC — only indirectly, through the unit state | `game_manager.cpp` (4478caa):2387–2440; `randomizer.cpp`:52–58; `remote.cpp` (4478caa):2207–2231 |

## 1. Question 1 — the headless interface

### 1.1. How the object is launched in the project

`cicd/scripts/live-smoke.sh` does not launch `max-port` itself: it brings up Horizon
with `max-brh-server/smoke_config.toml`, and in the `[max]` section of this config it specifies
`executable = "/src/bin/linux-server-template/max-port"`, `template_dir`, `session_root`,
`game_data` and the UDP port range. Horizon, via the `max_session` crate, creates a separate
session directory for each game and launches the process as follows
(`max-brh-server/crates/max_session/src/manager.rs:273-301`):

```text
Command::new(<session_dir>/max-port)
    .arg("--server")
    .current_dir(<session_dir>)
    .env("LD_LIBRARY_PATH", <session_dir>)
```

That is, **the only argument is `--server`**, and the whole configuration lives in
`settings.json` of the session directory. Direct launches in the repository:
`cicd/scripts/verify-linux-template.sh` and
`cicd/scripts/run-linux-server-with-data.sh` — both execute
`timeout ... env LD_LIBRARY_PATH=. ./max-port --server`.

### 1.2. Command-line argument parsing

`main()` of the fork (4478caa) works as follows: it iterates over `argv[1..]`, does `strcmp`
against `--server`, on a match — `Server_Main()`, otherwise — the regular GUI path. There is no
help, there are no other keys. The binary disassembly confirms: the only argument string in the
binary is `--server`, `Server_Main()` is a separate symbol at address `0x38b89b`.

Verified by runs (Docker, `ubuntu:24.04`, `origins/max-original` data):

| Command | Result |
|---|---|
| `./max-port` | the GUI path; in a container without a display — exit 1, `crashes/` is created |
| `./max-port --help` | the same (GUI); no help text is printed |
| `./max-port --load /src/origins/max-original/SAVE1.CAM --turns 5` | the same (GUI), the arguments are not recognized |
| `./max-port --server --load /src/origins/max-original/SAVE1.CAM --turns 5` | the server; the output is identical to `--server` without extra arguments |
| `./max-port --server` | `SERVER: entry`, `SERVER: initializing resources`, `SERVER: resources ready`, then waiting |

The verified "load + ticks" command (the extra keys are not recognized):

```bash
cd /tmp/max-server && LD_LIBRARY_PATH=. ./max-port --server \
  --load /src/origins/max-original/SAVE1.CAM --turns 50
# the output is identical to `./max-port --server`; neither the save nor the 50 ticks are applied
```

`Server_Main()` (4478caa:39-92): sets `SDL_VIDEODRIVER=dummy` and
`SDL_AUDIODRIVER=dummy`, initializes resources, the transport, calls
`Remote_Lobby(true)`, then `GameManager_GameLoop()`. The console (stdin) is not read:
the server has no command interface at all.

**Answer: no, the headless does not accept `load <save> + N ticks`.** Neither `--load`, nor a
positional save argument, nor `--turns`; extra arguments are silently ignored.

### 1.3. Configuration instead of arguments

`settings.json` (in the session directory; the template is
`bin/linux-server-template/settings.json`):

| Section | Key | Meaning |
|---|---|---|
| `SETUP` | `game_data` | the `MAX.RES` directory |
| `OPTIONS` | `world` | planet 0..23 |
| | `timer`, `endturn` | turn/end-turn timers, s |
| | `play_mode` | turn-based/real-time mode |
| | `start_gold`, `victory_type`, `victory_limit` | economy and victory condition |
| | `raw_resource`, `fuel_resource`, `gold_resource`, `alien_derelicts` | resource levels |
| `TEAMS` | `*_team_player` | team type: 0 NONE, 1 PLAYER, 2 COMPUTER, 3 REMOTE |
| `NETWORK_SETTINGS` | `host_address`, `host_port`, `server_session_ticket` | ENet address and session ticket |
| `DEBUG` | `server_mode` | enables server mode (`remote.cpp`:794) |
| | `server_min_players` | how many slots to wait for before the start (default 2, `settings.cpp`:46) |
| | `server_desync_test` | artificial desync test hook (default 0, `settings.cpp`:47) |
| | `auto_save` | autosave of slot 10 on every team turn |

`max_session` rewrites `settings.json` for the specific session
(`max-brh-server/crates/max_session/src/settings.rs`): the first `min_players` slots are
open (`team_player=0`, after a client joins they become `REMOTE=3`), the rest are
`COMPUTER=2`.

### 1.4. Exact launch commands

Direct launch with the game data (the recommended reconnaissance method; the template is
copied to `/tmp`, `game_data` is patched to `origins/max-original`):

```bash
docker run --rm \
  -v "D:/dev/max-port-debug:/src:ro" \
  -v "D:/dev/max-port-debug/bin/linux-server-template:/srv:ro" \
  ubuntu:24.04 bash /src/cicd/scripts/run-linux-server-with-data.sh /srv
```

Minimal equivalent inside the container (after copying the template to the working directory
and editing `SETUP.game_data`):

```bash
cd /tmp/max-server && LD_LIBRARY_PATH=. ./max-port --server
```

Via Horizon (the production session path; this is how live-smoke launches):

```bash
docker run -d --name horizon-live -v "D:/dev/max-port-debug:/src" -w /src/max-brh-server \
  -p 8082:8082 -p 8080:8080 ubuntu:24.04 bash -c \
  "apt-get update -qq && apt-get install -y -qq libssl3t64 libgcc-s1 libstdc++6 >/dev/null && \
   ./target/release/horizon --config smoke_config.toml"
```

After that, `max_session` itself launches `max-port --server` in the directory
`/tmp/horizon-sessions/<game_id>/`.

### 1.5. What the server can do without clients

If `server_min_players: 0` is set in `settings.json` and all teams are made
`COMPUTER` (`*_team_player: 2`), the server starts a match **by itself**, without a single
client: AI turns run, `ai_log.txt` is written, and on every team turn — an autosave of slot 10
(`game_manager.cpp` (4478caa):522-546). Verified: `ai_log.txt` (hundreds of KB of the AI trace)
and `save10.mlt` (about 790 KB) appear in the directory. Stopping such a match externally is
possible only by a signal or the `victory_limit` victory condition
(`menu.cpp`:582, Klei Oracle); there is no tick counter. Campaign missions and arbitrary saves
are unavailable in this mode: the server always creates a new match from `settings.json` and
the lobby, so "mission 1 + 50 ticks" does not run on it.

### 1.6. Saves: what C++ writes and what it reads

The fork writes **V71**: `saveload.cpp:371-500` — `uint32 version = LATEST (71)`, then
the category, the compressed mission script, the name/world/team strings, the types, clans,
difficulty, `rng_seed`. Rust reads **only V70** (`game-client/crates/max_core/src/save.rs:1534-1560`);
this is already recorded in `save-load.md` §"Important". Practical check (quoted log line, RU):

```text
maxgame.exe --demo build\headless-probe\det\same-s2.mlt --turns 0
  → demo: ... не удалось разобрать сейв: unsupported save version 71
```

Consequence: the C++-headless autosave cannot be loaded into Rust to compare digests, and
the C++ server has no save loading interface (the only automatic loading is
a restart from the slot 10 autosave on a desync, `game_manager.cpp` (4478caa):2498-2509).

## 2. Question 2 — determinism

### 2.1. The formulation "the same save + N ticks → the same digest" is not supported

None of the elements of this formulation exists in the C++-headless:

- there is no save loading argument/command (see §1);
- there is no tick/turn counter (stopping — only `victory_limit`, a signal or the end of the match);
- there is no output of `state_digest`/`replay_digest` (see §3): the only "digest" in the binary —
  `hex_digest` — is the SHA256 of the data files (`resource_manager.cpp`:1594-1620, `world.cpp`:846),
  not of the state.

### 2.2. The seed is the host's system time, propagated through the lobby

The seed source is the system time, but in a network game it is passed to the peers through the
lobby:

- `randomizer.cpp` (4478caa):34-54 — `Randomizer_Init()` seeds
  `Xoshiro128** (SplitMix64(time(nullptr))())`; `Randomizer_SetSeed(seed)`
  reinitializes the generator, resets the draw counter/hash and prints `DBG rng cp`.
- `networkmenu.cpp` (4478caa):197-201 — after leaving the lobby the host (`is_host_mode`,
  including `--server`) does `Remote_RngSeed = time(nullptr)` and broadcasts
  packet 13; the client accepts the value in `remote.cpp`:2769 (`packet >> Remote_RngSeed`).
- `game_manager.cpp` (4478caa):3098-3103 — if the game is networked or `Remote_RngSeed != 0`,
  the seed = `Remote_RngSeed`; otherwise (a local match) `Remote_RngSeed = time(nullptr)`.
- `game_manager.cpp` (4478caa):3199-3203 — the generation of the map and the start armies seeds
  with the same `Remote_RngSeed`, so all peers have the same map.

There is no "seed" parameter either in the CLI or in `settings.json`. Two independent launches
in different seconds get different seeds and, consequently, different matches; in one live
session all peers get one seed through packet 13, so the CRC comparison between them is correct.

### 2.3. Experiment: the same seed → the same RNG checkpoints

The fork prints RNG checkpoints to stdout/stderr via `SDL_Log` (`randomizer.cpp`:52-58):
`DBG rng cp <phase> draws=<N> hash=<16 hex>`. The printing is not disabled by `NDEBUG` — this is
fork diagnostics that also lands in the release build. In the experiment the time was fixed with
the `faketime` utility (the `faketime` package from Ubuntu, substitution via `LD_PRELOAD`; the
monotonic time was not substituted so that the turn timers would run):

```bash
FAKETIME_DONT_FAKE_MONOTONIC=1 timeout -k 5 20 \
  faketime '2026-01-01 00:00:00' env LD_LIBRARY_PATH=. ./max-port --server
```

Results (4 runs, identical `settings.json`; r1/r2/r4 — the same fake time,
r3 — another one):

| Run | Fake time | `after-strategies` | `after-supplies` |
|---|---|---|---|
| r1 | 2026-01-01 | `draws=61 hash=2C0C50C84E432D8C` | `draws=19253 hash=A7356ACCA2B2AA21` |
| r2 | 2026-01-01 | `draws=61 hash=2C0C50C84E432D8C` | `draws=19253 hash=A7356ACCA2B2AA21` |
| r4 | 2026-01-01 | `draws=61 hash=2C0C50C84E432D8C` | `draws=19253 hash=A7356ACCA2B2AA21` |
| r3 | 2027-01-01 | `draws=52 hash=4AF5C8CF081C608C` | `draws=19232 hash=40B1DAD137094B09` |

r1 = r2 = r4 byte-for-byte, r1 ≠ r3. Hence, **with the same seed the map generation pipeline is
deterministic**; the difference between ordinary launches is produced precisely by `time(nullptr)`.

### 2.4. What this means for differential testing

- Repeating "save + N ticks" on the C++-headless is impossible: there is no input (save) and no
  output (digest).
- State comparison is possible only in a live session: the arbiter computes the packet 45 CRC
  every turn and compares it with the clients' CRC; when they are equal, the unit state matches
  (within the CRC fields, §4).
- The live run of `live-smoke-mixed.sh` (2 Rust clients + a C++ arbiter server, planet 0,
  `min_players=2`, 2 AI teams) passed 5 and 50 turns: `barrier_timeouts=0`,
  `desyncs=0`, there is no `Desync check failed` in the server's `ai_log.txt`; CRC 45 is the
  same for both clients (`0x7035`) on all turns.
- The fork's autosave is written on every team turn and is bound to a real-time moment; it has
  no external "tick number", so it cannot be used as a reference "after N ticks" without
  modifications. An additional experiment (`victory_limit=2`, the same fake seed, 300 s): the RNG
  checkpoints of the two runs are identical, but the autosaves are different
  (782 831 and 784 343 B) — in the same real time the runs ended up on different team turns.
  This does not prove non-determinism, but it shows that the autosave cannot be used as an
  "after N ticks" slice without a turn number.

**Answer: in the formulation "load save + N ticks → the same digest" — it cannot be verified,
there is no interface. Simulation determinism with a fixed seed is confirmed indirectly
(RNG checkpoints and the CRC barrier), but two default launches are not reproducible, since
the seed is the system time.**

## 3. Question 3 — the C++ digest versus Rust

### 3.1. What Rust emits

`maxgame.exe --demo <save> --turns N` (`game-client/crates/max_app/src/main.rs:576-608`)
prints the digest line. Examples (the native console client build, `origins/max-original`):

| Run | units | `state_digest` | `state_checksum` | `replay_crc` |
|---|---|---|---|---|
| `SAVE1.CAM --turns 5` | 312 | `0xDBD0` | `0x408A` | `0x5561` |
| `SAVE1.CAM --turns 50` | 312 | `0x3797` | `0x408A` | `0x5561` |
| `SAVE3.CAM --turns 50` | 75 | `0xB681` | `0x6A23` | `0x50DC` |
| `SAVE5.CAM --turns 50` | 362 | `0xF7E2` | `0xE3EE` | `0x3D32` |

Line format:

```text
ticks=50 turn=1 state=InGame units=312 state_digest=0x3797 \
  state_checksum=0x408A replay_crc=0x5561 snapshot=788740B
```

`state_digest` — CRC16 of the canonical snapshot, `replay_crc` — CRC of the canonical
replay digest, `state_checksum` — CRC of packet 45 (`game-client/crates/max_core/src/crc.rs:174-242`).

### 3.2. What the C++-headless emits

Nothing of the above. The fork has neither a snapshot digest, nor a replay digest, nor a
state dump: a search over `src/` (4478caa) and over the binary strings yields only
`hex_digest` — the SHA256 of `MAX.RES`/`PATCHES.RES` (`resource_manager.cpp`:1594-1620) for
the handshake. The only state quantity is the packet 45 CRC, and it is **not logged on
success**: the server computes it, waits for the CRC of all REMOTE teams and compares
(`remote.cpp` (4478caa):2207-2231). The arbiter prints its own value only on a
mismatch:

```text
Desync check failed on the server, local <CRC>, peers: team <i> <CRC>, ...
```

### 3.3. What is comparable

| Quantity | C++-headless | Rust | Directly comparable |
|---|---|---|---|
| `state_digest` (snapshot CRC) | no | yes | no |
| `replay_digest_crc` | no | yes | no |
| packet 45 CRC | `GameManager_GetUnitListChecksum` | `crc::state_checksum` | **yes** — the same algorithm, fields and order |

The packet 45 CRC covers the units of four lists (ground cover, mobile land/sea, stationary,
mobile air) of all teams: `team, unit_type, unit_id, grid_x, grid_y, hits, [speed if not
stationary], shots, [storage with cargo type], ammo` (`game_manager.cpp` (4478caa):2358-2385;
`crc.rs`:130-198). The starting value is `0xFFFF`.

### 3.4. Live comparison on a deployed scenario

Scenario: a new network match (planet 0), 2 Rust clients (`--turns 5` and `--turns 50`)
and a C++ arbiter server that simulates the same 2 AI teams. Command:

```bash
bash cicd/scripts/live-smoke-mixed.sh 50
```

Results (logs `build/smoke-logs/mixed-a.log`, `mixed-b.log`, `mixed-ai_log.txt`):

| Run | turns | CRC 45 (both clients) | client A / B `state_digest` | desync |
|---|---|---|---|---|
| 5 turns | 5 | `0x7035` | `0x49D1` / `0xD78E` | no |
| 50 turns | 50 | `0x7035` | `0x3998` / `0x1707` | no |

Over 50 turns the server did not record a single `Desync check failed` and did not create
`desync-turn*.txt`; both clients have `barrier_timeouts=0`, `desyncs=0`. That is,
**the CRC equivalence of C++ and Rust on this scenario is confirmed**, while there is no means
to verify the "digest" equivalence.

Note: the `state_digest` of two clients of the same match **differs** (`0x49D1` versus
`0xD78E`), although CRC 45 and the snapshot size match. The snapshot includes local fields
(at least `player_team`), so `state_digest` is a per-client quantity, not an
inter-client/inter-implementation metric; only CRC 45 is suitable for the C++↔Rust comparison.

The weak point of the scenario: 14 units, CRC 45 did not change over 50 turns (the units of the
two "human" teams idle, the AI teams in this scenario do not change the tracked fields). This is
a check of the transport/barriers/CRC pipeline, but not of a combat or economic divergence. For a
saturated scenario, orders from the clients (a QA scenario) or loading a save with combat are
needed — the latter runs into the absence of an interface (§1) and the V71 format (§1.6).

**Answer: the C++ digest cannot be compared with Rust — the C++-headless does not have one.
What can be compared is the packet 45 CRC; on the live scenario it matched over 5 and 50 turns.**

## 4. Question 4 — the divergence and its localization

### 4.1. CRC granularity

CRC 45 is computed at the end-of-turn barrier over all teams and four unit lists, in a
fixed order (first by lists, within — by teams red..alien). Not included:

- the team's gold/economy, research, production counters;
- the AI's internal state (tasks, goals, weights);
- the order of orders beyond the `order`/`order_state` fields (they are not in the CRC);
- particles/missiles (the `ParticleUnits` list);
- fog of war and local views (that is why the CRC is the same for the clients, while the digest
  is not).

### 4.2. What is written on a divergence

1. **Server log:** `Desync check failed on the server, local <CRC>, peers: team <i> <CRC>, ...`
   (`remote.cpp` (4478caa):2227) — localizes the turn and which client team diverged;
   on the client — `Desync check failed, unit checksums: ...` (same place:2296).
2. **Unit snapshot** `desync-turn<N>.txt` (`game_manager.cpp` (4478caa):2387-2440):
   every peer writes it at the same barrier; comparing snapshots of different players
   shows which units diverged. Format:

```text
turn <N>, player team <T>, checksum <XXXX>

[<list>]
team type unit_id id grid_x grid_y hits speed shots storage ammo order order_state
...
```

   The lists: `ground cover`, `mobile land and sea`, `stationary`, `mobile air`; the fields are the same
   as in the CRC, plus `order`/`order_state` for context.
3. **`save.dbg`** — a debug save that is written at the completion of the desync audit
   (`remote.cpp` (4478caa):1717).
4. **The arbiter's policy:** packet 51 "restart" and loading the slot 10 autosave
   (`game_manager.cpp` (4478caa):2498-2509) — the match continues from the last
   team turn, not from the save it was started from.

### 4.3. Artificial desync as a localization check

The fork has a test hook: with `DEBUG.server_desync_test = 1` the arbiter once corrupts the `hits`
of the first mobile unit and prints
`Desync test hook: corrupted unit state on the arbiter (turn <N>)`
(`game_manager.cpp` (4478caa):2454-2472). This is the only way to see in the log
**the arbiter's own CRC** (`local`) next to the clients' CRC and to get
`desync-turn<N>.txt` on a live scenario. In the reconnaissance the hook was not run (it requires
editing the session template's `settings.json`); the path was verified against the source.
`max_session` does not currently expose this key — it can be set only in the `settings.json`
template.

### 4.4. RNG checkpoints — localization of map generation

`DBG rng cp <phase> draws=<N> hash=<16 hex>` is printed at the phases: `seed`,
`before-strategies`, `after-strategies`, `after-cargomaps`, `after-optimize`,
`after-resources`, `supplies-t0..t3`, `after-supplies` (`randomizer.cpp`:52-58;
the calls — `game_manager.cpp` (4478caa):3243-3285, 4911-4922). The matching of the hashes up
to the first diverging phase localizes the divergence of map/resource generation, while a
different number of `draws` shows at which step the branching diverged. Example from §2.3:
the same seed — `after-supplies draws=19253 hash=A7356ACCA2B2AA21`, another seed —
`draws=19232 hash=40B1DAD137094B09`.

### 4.5. What is not localized

- An economic divergence (income/gold/production), if it has not yet changed
  the unit fields from the CRC: it will be discovered later, when it manifests in
  `hits`/position/ammo; there is no economy in the CRC itself.
- An AI divergence that did not lead to a change in the tracked unit fields — invisible.
- A field-by-field state diff without `desync-turn` snapshots is impossible: there is no state
  dump.
- The order of orders/queues is checked only indirectly (through `order`/`order_state`
  in the snapshot and through the subsequent state).

**Answer: on a divergence, localization exists at the level of "turn + team + unit and its fields"
(CRC barrier + `desync-turn{N}.txt`), as well as "map generation phase" (RNG checkpoints).
The economy and the AI's internal state are not localized directly — only through the unit
changes they cause.**

## 5. Conclusions and recommendations

1. **A differential C++↔Rust test is possible only as a live session** (a C++ arbiter server
   + Rust clients) and only by the packet 45 CRC; "save + N ticks → digest" does not exist
   in the C++-headless. For a regular run, `live-smoke-mixed.sh` is suitable (5/50 turns
   pass, the CRC matches, there is no desync).
2. **The scenario needs to be strengthened with orders** (movement/combat/construction from
   Rust clients): the current run on 14 units does not change the CRC and does not exercise
   the combat/economic branches.
3. **A minimal diagnostic improvement** (not performed in the reconnaissance): in the fork
   add the output of CRC 45 at every barrier and/or of the canonical state digest to
   stdout/a file (one function + a `settings.json` key). This will give a direct C++↔Rust diff
   and remove the dependence on `server_desync_test`. The fork sources for the patch are taken
   from `4478caa` (`src/`); they are not in the current tree.
4. **For a file diff** either the V71 acceptance in Rust (`save.rs`) or writing V70
   from the headless is needed (currently `LATEST = 71` is written). Until then, the C++
   autosaves are not read by Rust, and the C++ server does not load a save through the interface.
5. **`server_desync_test=1`** — a ready way to check the localization branch
   (`desync-turn{N}.txt`, `local/peers` CRC, `save.dbg`, a restart from the autosave); the key
   should be passed through `max_session` so that it can be enabled without editing the template.

## Appendix A. Reconnaissance commands

```bash
# 1. Direct launch of the headless with the game data (25 s, then SIGKILL)
docker run --rm \
  -v "D:/dev/max-port-debug:/src:ro" \
  -v "D:/dev/max-port-debug/bin/linux-server-template:/srv:ro" \
  ubuntu:24.04 bash /src/cicd/scripts/run-linux-server-with-data.sh /srv

# 2. Argument check (GUI/server, extra keys)
docker run --rm \
  -v "D:/dev/max-port-debug:/src:ro" \
  -v "D:/dev/max-port-debug/bin/linux-server-template:/srv:ro" \
  ubuntu:24.04 bash /src/build/headless-probe/probe.sh

# 3. The same seed: RNG checkpoints
docker run --rm \
  -v "D:/dev/max-port-debug:/src:ro" \
  -v "D:/dev/max-port-debug/bin/linux-server-template:/srv:ro" \
  -v "D:/dev/max-port-debug/build/headless-probe/det:/out" \
  ubuntu:24.04 bash /src/build/headless-probe/probe7-seed.sh

# 4. Rust digest on the saves
bin\target-headless\release\maxgame.exe --demo origins\max-original\SAVE1.CAM --turns 50

# 5. Live mixed session (Rust×2 + C++ arbiter)
bash cicd/scripts/live-smoke-mixed.sh 50

# 6. Attempt to load the C++ autosave into Rust (V71 expected)
bin\target-headless\release\maxgame.exe --demo build\headless-probe\det\same-s2.mlt --turns 0
```

## Appendix B. Run artifacts

| Path | Contents |
|---|---|
| `build/smoke-logs/mixed-a.log`, `mixed-b.log` | Rust clients: `network: ... turns=50 ... desyncs=0`, `digest: ... state_digest=... state_checksum=0x7035` |
| `build/smoke-logs/mixed-ai_log.txt` | `ai_log.txt` of the C++ session (network, packets 45/54, without `Desync check failed`) |
| `build/smoke-logs/mixed-horizon.log` | Horizon: `session process started session=<uuid>` |
| `build/headless-probe/det/same-s2.mlt` | C++ autosave (V71), not readable by Rust |
| `build/headless-probe/det/seed-r*.txt` | RNG checkpoints of four runs (`DBG rng cp`) |
| `build/headless-probe/det/stdout-*.txt` | the server's stdout (markers, RNG checkpoints) |
| `build/headless-probe/probe11.log` | experiment `victory_limit=2`: RNG checkpoints and autosaves of two runs |

The temporary diagnostic reconnaissance scripts are in `build/headless-probe/` (outside
the tracked tree); they are not included in the commit.

## Conclusion (owner decision 2026-11-25)

A diff corpus through the headless "load save + N ticks + dump" is IMPOSSIBLE: the headless is
a server (--server), it does not load a save, there is no digest. The alternative and the current
release layer is **CRC-45 (state_checksum) in live multi-client runs** (Horizon-smoke,
0 desync); localization — desync-turn<N>.txt + RNG checkpoints. Coverage expansion — through
live runs with economy/combat, NOT through the headless load+ticks.

