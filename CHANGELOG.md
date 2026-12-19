## [0.1.28a] — 2026-11-28

### Changed

- **Version reset: the project is in deep pre-alpha `0.1.28a`.** The owner's
  decision: «we are in deep pre-alpha; the version is now 0.1.28a; I will tell
  you when we are ready for 1.0» (owner quote, translated). The `max-brh`
  workspace and all crates (`max_types`, `max_core`, `max_net`, `max_assets`,
  `max_render`, `max_app`) — Cargo version **0.1.28-alpha** (semver: cargo does
  not accept `0.1.28a`), the displayed one — **0.1.28a** (the window title and
  the startup log, `max_app::version`). The server and QA crates' versions are
  aligned to the same pre-alpha; `Cargo.lock` and the tools' lock files are
  updated. The `CHANGELOG` and the documentation — to the current version; the
  `1.1.0` and older entries stay history. **Do not bump the version before 1.0**
  (the owner's decision).

## [Unreleased]

### Added

- **AI attack logistics: cheapest delivery mode.** A land move across water now
  scores drive + bridge, air transport and sea transport by raw material cost
  plus travel turns (`docs/analysis/logistics-transports.md`), builds bridges
  through `TaskCreateBuilding(Bridge)`, plans the missing shipyard or air plant
  through the construction manager, uses `AIRTRANS` in the ferry flow and keeps
  a proactive `TaskAssistMove` transport pool (`AIRTRANS`/`APC`). Tests:
  `delivery_tests` (cost model, bridge orders) and `ai_logistics` (bridge,
  shipyard, air transport).
- **The driver AI defends by conjuncture and raises a threat alarm.** The
  defense-conjuncture layer (`docs/ai/defense-conjuncture-strategy.md`, phases 1–6
  complete) folds the visible-event journal into four per-type threat/suspicion
  channels (Naval, Air, Ground, Infiltration), projects the per-type ring pressure
  and the counter-absence weights, and feeds the summed weight into the goal
  arbiter's `Defense` urgency with the dominant type in the task reason; the
  proactive recon probes (searcher and the anchor → suspicion → frontier target
  selection) are pure data. Phase 6 wires the event-fold writer into `BtDriver::tick`
  before the strategic pass and adds the alarm: a sharp jump (two types at the
  per-type weight, an accumulated per-turn delta, or a sustained total) arms an
  evaluation inside the switch cooldown with the incumbent hysteresis `X` dropped to
  0 and `Defensive` biased by `CONJUNCTURE_DEFENSE_BIAS`; the level-2 total
  hard-forces `Defensive` and logs `Alarm: forced Defensive (total <n>)`. The alarm
  has its own rate limit (`ThreatConjuncture.alarm`) and never consumes the R3
  counter; the trigger is `StrategyTrigger::Alarm`, and the thresholds are parsed
  from the driver settings (`alarm_min_types`, `alarm_type_weight`,
  `alarm_turn_delta`, `alarm_total`, `alarm_force`, `alarm_cooldown_turns`,
  `defense_bias`). Tests: `conjuncture::alarm_tests`, the
  `conjuncture_tick` integration suite (fold writer, incremental `fold == rebuild`,
  resync repair, two-run tick) and `tests/ai/conjuncture_strategy.rs` (Force,
  Evaluate with cooldown bypass and bias, the alarm's own cooldown and the
  `driver_seed`/`DriverRng` two-run pin). No CRC or golden re-pin:
  `phase5_ai_determinism` and `p7` stay 16/16, and the QA `production.qa` frames
  decode pixel-identical to the pre-change run (the frames' pre-existing platform
  drift is unchanged); the built-in `AiPlayer` and the oracles are untouched.

- **The strategic layer scores with the match goal.** The goal-weight layer
  (`docs/ai/ai-goal-weight-architecture.md`, phases 1–6 complete) now feeds its
  `GoalProfile.strategy_bias` into the driver tick: the cadence scores call
  `score_strategies_for_goal`, the `MatchStart` baseline uses
  `starting_strategy_for_goal`, and the challenger uses
  `evaluate_strategy_for_goal`. The bias is additive, clamped to `PRESSURE_CAP`
  and difficulty-gated, while the goal-less `score_strategies`,
  `starting_strategy`, `evaluate_strategy`, the hysteresis/cooldown and
  `select_strategy`/`roll_strategy` are unchanged. The goal layer's event fold,
  task arbiter and read-only tree consumption are part of the same phase set
  (phases 1–5). Tests: `tests/ai/goal_strategy.rs` pins the bias in the tick
  table, the difficulty gate and the two-run determinism through
  `driver_seed`/`DriverRng`. No CRC or golden re-pin: `phase5_ai_determinism` and
  `p7` stay 16/16, the built-in `AiPlayer` and the oracles are untouched; the
  `max_drivers` `FILES.md` and the architecture document are updated.

- **The AI scouts resources and the enemy by the oracle.** The builtin core ports
  `EvaluateNeedForRadar`/`FindSiteForRadar`
  (`taskmanagebuildings.cpp:1664-1725,2627-2668`, `ai/tasks/build/radar.rs`): the
  radar assistant builds a RADAR only when an armed building (standing or under
  construction) is not covered by a radar, at the marked best site. The training
  driver remembers its scan and survey squares (`AiBlackboard`), finishes the
  unsurveyed edge of a known deposit, explores the nearest unscouted ring when no
  deposit is known (`bt/tree/economy.rs`), and buys the
  `CheckReconnaissanceNeeds` scan upgrade of a recon type out-ranged by a spotted
  enemy. Tests: the three radar-assistant scenarios in `phase5_ai_recon`, the
  scouting scenarios and the scan-upgrade pair in `max_drivers::bt_scouting`. The
  phase-5 `strategy`/`production`/`combat`/`research`/`recon` pins moved only their
  AI-state digest (the old unconditional RADAR plan leaves their task list);
  `SAVE1.CAM` moved `state_digest` `0xF576`→`0x5670` (789965→790035 bytes) because
  the need marking adds a RADAR plan for the armed buildings outside GREEN's three
  standing radars. QA: `research.qa` fields six Missile Crawlers from the landing
  and re-shoots `research-done.png`; `save-load.qa`'s post-turn roster floor is 28
  (the load still loses nothing); `sp-tb-turn4.png` is re-shot — the triage is in
  `qa/plans/golden-triage.md`.

- **The AI evaluates the return fire before an assault, and the live driver builds its base by strategy.**
  The builtin core now ports `AiAttack_EvaluateAssault`
  (`aiattack.cpp:852`, `ai/attack/attack_assault.rs`), the coordinated
  `TaskFrontalAttack::IssueOrders` loop (`ai/tasks/combat/frontal_attack.rs`) and the
  scan/reach/shot-accounted `CalculateProjectedDamage`/`GetProjectedDamage`
  (`aiplayer.cpp:4271,4331`); `TaskAttackReserve::Execute` runs the gate, retreats on
  an unprofitable exchange and hands a group assault to the frontal attack. The
  training driver raises the shared `LIGHTPLT` → `LANDPLT` bootstrap for every
  strategy and derives the expansion demand from the factory count
  (`bt/tree.rs::factory_branches`, `Condition::PlantExpansionBelow`). Tests:
  `projected_damage_accounts_for_reach_and_the_scan_cap`,
  `an_unprofitable_assault_retreats_instead_of_charging`,
  `frontal_attack_issue_orders_engages_a_target_in_range`,
  `a_six_factory_base_expands_the_light_plant_by_demand` and the updated plant
  bootstrap tests. The six phase-5 AI CRC pins are unchanged; the `SAVE1.CAM`
  five-tick demo moved only its AI-state digests (`0xB148/0xA4E5` →
  `0xF576/0x317D`, packet-45 checksum `0x408A` unchanged) because the reserve's
  first turn now runs the assault gate.

- **`maxgame.exe` carries the project icon in its PE resources.** `max_app/build.rs`
  embeds `game-assets/game-icon.ico` through `winres` — `rc.exe` on MSVC and `windres`
  on GNU — for Windows targets only, so the shared asset bank keeps the single icon
  copy and every other target builds unchanged. Explorer, the taskbar and Alt-Tab now
  show the M.A.X.: Beyond Rust Horizon icon. Verified on
  `cargo build --release -p max_app`: the PE resource directory has `RT_GROUP_ICON`
  with six `RT_ICON` images, and the shell extracts the 32×32 icon.

- **A network match ends with the victory/defeat screen, and the result is the same on
  both clients.** The lockstep loop stopped on `check_end_game_conditions` without
  delivering the round's last barrier packets (ENet flushes only while the loop pumps
  it), so the client that ended first left its peer at the `45` barrier until the 90 s
  host timeout: the match read as "won, then hung". The finished session now drains the
  transport for one second (`net/landing.rs::drain_transport`), and a windowed client
  paints the oracle's `menu_draw_game_over_screen` table
  (`FrameSink::session_over`, `winloss::draw_result`) — the same places, points and OK
  button a local match shows, with this client's own place (1st — a victory). Each
  client logs the result: `match over: winner=0 local=0 rank=1 turn=2 teams=2`. The
  headless drivers keep the old behaviour (the default hook draws nothing). Verified on
  the two-window playtest: green-first and red-first runs end at turn 2 with the same
  winner on both clients, host 1st place and guest 2nd place, both screens captured,
  0 lockstep position mismatches.

### Changed

- **The AI follows the five economy placement rules.** The reference tree
  implements the mine-placement value (own 2×2 footprint, favorable floor 10),
  the factory one-cell clearance ring (other structures stay flush-capable), the
  advance connector pass for construction sites, storage at 80% load, and the
  2-constructor + 3-engineer builder floor with reproduction. The built-in AI
  moves its storage threshold to 80% and raises the same builder floor before its
  weight-table roll (`ai/tasks/build/lifecycle.rs`, `demand.rs`). The owner's 80%
  and 2+3 are deliberate deviations from the oracle; the rules are recorded in
  `docs/analysis/economy-placement-rules.md`. Tests: the focused `bt_training`
  rule cases and the three `max_core` build tests. CRC: only the phase-5
  `factory` row is re-pinned (`0x47C1/0x5C3E` → `0x1919/0x6CD2`); the other five
  rows, `p7` and the goldens are unchanged. Observation: the repeated 100-turn
  run is in `docs/qa/ai-vs-ai-observation-2026-12-17.md` §9.

- **The reference AI driver runs on playact 0.5.** The hand-rolled behavior-tree
  engine in `max_drivers/src/bt/` is replaced by the type-safe playact engine
  (`docs/architecture/client/playact-adoption.md`, phases 0–6): reactive
  composites, the typed blackboard (`Key<CommandBuffer<Command>>` and the derived
  memory slots), typed event queues, `UtilitySelector` tactical ranking over the
  value function and the playact `Cooldown` strategy gate. The action/condition
  functions, heuristics, profile data, the strategic layer, `DriverRng` and the
  `PlayerView`/`Command` contracts stay; `DRIVER_API_VERSION` stays 1 and
  `BT_DRIVER_VERSION` moves 0.1.0 → 0.2.0. The built-in `AiPlayer` and the
  `phase5_ai_determinism`/`p7` CRC pins are untouched. `bt_tick_bench` measures a
  tick at 2.6 µs (reference tree) and 4.4 µs (training tree) on the i9-9900K,
  +0.3/+0.5 µs over the hand-rolled engine (`docs/development/profiling.md`); the
  driver scenario suites replay byte-for-byte on two runs.

- **The Windows setup and the uninstaller carry the project icon, and the optional
  shortcut lives on the Desktop.** Owner decision 2026-12-13:
  `installer/game-icon.ico` is the executable icon of the setup and the uninstaller
  (`MUI_ICON`/`MUI_UNICON`), while the wizard pages remain the stock MUI2 screens; the
  "Start Menu shortcut" component becomes "Desktop shortcut" (`CreateShortcut` into
  `$DESKTOP`, no Start Menu folder), with the RU/EN component texts, the uninstaller
  note, the `/SHORTCUT` preselection, `installer/scripts/test-g3.ps1` (the desktop
  path, a no-Start-Menu-folder check), `installer/scripts/build-installer.ps1` (the
  icon preflight), `installer/README.md` and `docs/development/distro-installers.md`
  §D aligned to it.

- **The Windows installer no longer packages the original game data or the HD
  remaster; it installs the client into the player's original M.A.X. folder.**
  Owner decision 2026-12-12: the package carries `game.exe`, `SDL3.dll`,
  `PATCHES.RES`, `maxint.json`, `play.cmd`, `settings.jsonc` and the documentation
  only — about 18 MB on disk, a 5.3 MB setup, instead of the 509 data files
  (385 718 310 bytes) and the `.ktx2` remaster. The wizard is the stock MUI2
  interface: the custom frame/panel/banner/progress bitmaps, the patched
  `nsDialogs` pages, the wizard's game icon and the skin logic are gone, together with
  `installer/resources/` and `installer/scripts/prepare-ui.ps1`. The install
  folder is a subfolder of the original game folder, its name chosen during the
  installation; the folder page and a silent install refuse a folder whose parent
  has no `MAX.RES` (exit code 2, nothing installed). The Start Menu shortcut,
  `play.cmd` and the finish-page launch set the working folder to the install
  folder and pass `--patches` and `--user-dir "<install>"`, so the client resolves
  the original `MAX.RES` in the parent folder, reads the data in place and writes
  the player data into the install folder. `installer/scripts/stage.ps1`
  stages the client payload and verifies `PATCHES.RES`/`maxint.json` against
  `installer/data-inventory.json` (and refuses to stage `data/` or `remaster/`);
  `installer/scripts/test-g3.ps1` was rebuilt for the new gate (payload and its
  hashes, no data/remaster, the client run on the original data, the shortcut, an
  upgrade, an uninstall, a refused install outside the original folder, ARP and
  the oracles). `installer/README.md` and
  `docs/development/distro-installers.md` §B/§D record the change; the Linux
  packages still carry the data and the mandatory remaster.

- **The player data has its own root: saves, missions and `preferences.ini` no
  longer land in the original game folder.** The client keeps the read-only data
  directory (`MAX.RES`, `COLOR.PAL`, the maps, the media) apart from the
  player-data root — `--user-dir DIR` (alias `--save-dir`, `AppConfig::user_dir`):
  `<root>/saves` (`FilePathGamePref`), `<root>/missions` (`FilePathGameData`),
  `<root>/preferences.ini` and `<root>/qa-uat/saves`. Without the flag the detected
  catalog root is the root — the install folder for the Windows package, whose
  launch folder now becomes the catalog root even though the data sits in the
  parent — and, when `--data-dir`/`--max-res` pin the data (QA, hand-made
  launches), the working folder. The historical `MAX.RES`-directory default stays
  only for a library/test configuration without a catalog or a user root, so the
  existing QA scripts keep their explicit paths. The save writer creates
  `saves/`/`missions/` on the first write (an installed folder starts empty), and
  the installer passes `--user-dir "<install>"` from the shortcut and `play.cmd`.
  Tests: `crates/max_app/tests/user_dir.rs` (a save/load round trip inside the user
  root, the install-folder discovery, the historical default) and the new layout
  and CLI unit tests; the oracles are untouched.

### Fixed

- **The network landing phase no longer blacks out the window after a site is
  confirmed.** With two players the first one to confirm a landing site saw a black
  window until the peer confirmed, and the other one went black the same way after its
  own confirmation (the owner's report: a black screen right after the click). The UI
  session sink cached the start-phase stage *after* the input of the frame had already
  advanced `PreGameFlow` to `Finished`, so the wait frame repainted `Finished` with the
  dark fallback fill (RGB 12, 14, 18) instead of the landing map the player had just
  confirmed, and every following wait frame repeated it. The confirmed screen is now the
  repaint source until the peers' packet 12 is in, and it carries the oracle's wait box
  over the map (`_(6da5)` in `Remote_SiteSelectMenu`, `remote.cpp:1677`: "Waiting for
  remote player / to select starting location..."), so the window shows the site the
  player picked plus what the phase is waiting for. The queued input of one frame can
  no longer activate the screen that replaced the one the frame started on (a duplicate
  press would otherwise confirm the landing site before it was drawn). The local screens
  were already drawn before the peer wait — the phase never held a player's own screen
  back for the peer's packet 12 (verified: the host's landing screen appeared while its
  log already held the guest's record). `cicd/scripts/net-ui.ps1` gains
  `-FirstChooser red|green` (the owner's repro is green-first), drives both clients to
  their own `CargoMenu` before anybody chooses, and gates every start screen — own
  `CargoMenu`, own landing map, the wait screen — by the bright-pixel count of the map
  viewport, so the dark fallback frame fails the run. Verified: green-first and
  red-first runs both land, 0 black start-phase frames, 3 turns with 0 lockstep
  position mismatches.

- **The network start phase no longer freezes the client on the landing site.** A
  client that had confirmed its own landing site waited for the peers' packet 12 in a
  second loop that neither drew a frame nor polled the transport: the window stood
  still on the landing map (no input, no redraw) until the other player confirmed, and
  a peer record that arrived earlier could only be read after the local screens had
  closed. The phase is now one loop (`net/landing.rs`): it polls the transport on every
  frame, accepts the peers' packet 12 while the local screens are still open, sends its
  own record the moment the local screens are confirmed, and keeps drawing the
  confirmed screen with a "waiting for the other players" status
  (`FrameSink::mission_setup_wait_frame`) plus one liveness line per second until every
  playing team's record is in. The two-window playtest now fails a run whose start
  phase stops drawing (`build/net-ui.ps1`, step 6) — the regression read as "the match
  hung at the landing site" — and the packet-12 exchange is pinned by
  `net::tests::mission_setup_sends_its_record_and_accepts_the_peers`. Verified: the
  playtest reports a drawing client on both windows (`phase liveness` PASS; the same
  step on the pre-fix client reports `no start-phase frame`, FAIL), both matches start,
  3 turns with 0 lockstep position mismatches.

- **Network start phases, animation clock and the first-turn End Turn gate.** Three
  regressions of the two-client match. (1) **Landing phase.** A network match skipped
  `GameManager_PlayerMissionSetup` entirely (`net/game.rs` started "without
  mobilization/landing phases"): both players landed on the default cell with the
  standard loadout. Each client now runs `CargoMenu` (pre-landing purchases) and the
  landing-site selection for its own team, exchanges the resulting packet 12 over the
  match transport (`net/landing.rs`), and every client builds the same
  `TeamDeployment` list, so the world generator, the resource pass and the landing are
  identical on both peers. A windowed client drives the real screens (the UI session
  sink renders them and accepts `Enter`); a headless one confirms the default screens.
  The shipped net-ui playtest presses through both phases and keeps the first-frame
  evidence. (2) **Animation clock.** The P1-4 palette lock put the palette phase on the
  turn but froze the palette for a whole turn, and the mine/factory blink and the
  water cycles are palette animation: the base read as "all animations stopped". The
  palette is now **anchored to the turn** (both clients start every turn from
  `ColorCycles::turn_steps`, which removes the cumulative drift) and keeps running on
  the local frame time between anchors; the sprite clocks (builder, `ANIMATED`,
  spinning turret, booms, hover/sea bob) were already frame-driven and a regression
  test now pins that a locked palette never freezes them. (3) **End Turn on turn 1.**
  The observer gate keyed on the local `active_turn_team`, which `initialize_game` arms
  to the local team, so every client painted its own released button on the first
  turn. `panels::end_turn_shown_team` now takes the first playing team in slot order
  whose `finished_turn` is not set: RED acts on turn 1 on both clients, so the host's
  button is released and the guest's is pressed with the RED caption; after RED's `06`
  the guest is released, after both the local team the last `06` left stays. Verified
  by `net-ui` (start phases on both windows, first-turn observer PASS, two frames
  250 ms apart differ, 0 position mismatches) and the new unit/frame tests.

- **Two stale planet-screen goldens re-pinned.** `qa/golden/production/planet.png` and
  `qa/golden/research-help/help-planet.png` still carried the dark planet minimaps of
  the pre-8e0ecf6c brightness bug (24.2 % / 13.3 % drift against the current frame),
  while the global `qa/golden/planet.png` had already been re-pinned after that fix.
  The two copies now match the current output, which is byte-identical to the verified
  global frame; every other golden is unchanged (`qa_golden_check` 0 px).

- **The two players of a network match now see the units in the same place.** The
  owner walked a unit while the other window drew it standing still — measured up to
  503 px (almost eight cells) apart — with 0 CRC-45 desyncs, because the CRC hashes
  the cell and never the pixel. Three causes, all in the network round: (1)
  `GameState::order_pass_team` froze every team but the local one in `TurnBased`, so
  a peer's `38` arrived (`orders = Move`, the path installed) and its unit never
  executed the order pass — the network round is the oracle's concurrent round
  (`GameManager_TeamTurnConcurrent`, which sets
  `GameManager_PlayMode = PLAY_MODE_SIMULTANEOUS_MOVES` so `GameManager_IsActiveTurn`
  is true for every team, `game_manager.cpp:570`, `:8296-8297`), and a local
  hot-seat match keeps the freeze; (2) the packet-54 apply wrote the synced grid and
  left the sprite pixel on the old cell, so even the per-round cell sync drew the
  unit where it was not (`apply_unit_state` now relocates the pixel with the grid,
  `UnitInfo::SetPosition`); (3) a peer's packet `06` was replayed on the next tick,
  so a client waiting at a barrier applied it in the **next** round, where the stale
  `finished_turn` stopped that peer's units and made the observer's End Turn button
  report the wrong team (`handle_incoming_packet` now applies `06` on receipt, after
  the queued commands, like `Remote_ProcessNetPackets` inside every barrier wait).
  Evidence: `net::game_loop::lockstep_tests::both_clients_draw_the_units_at_the_same_place`
  (a real two-client loopback match, both peers playing real `38` orders: 309 stale
  sprites and a 503 px gap on the pre-fix code, 0 and ≤ 1 cell after; 0 desyncs,
  equal cells on every closed round), and the re-run of `build\net-ui.ps1`
  (3 turns, 0 position mismatches between the two logged `unit-positions` lines).
  Analysis: `docs/analysis/network-screens-oracle.md` §10.

- **The End Turn button of an observer reports the acting team.** While the local
  turn is open the button is released with the usual light caption; once the local
  player has passed (packet `06`) it is pressed with the caption and the down image
  of the team that is **still playing**, as the oracle copies
  `R_ENDT_D + ActiveTurnTeam` and bakes the caption per team
  (`game_manager.cpp:3977-3983`, `:7860-7883`); when every team has passed the local
  state stays, like the `TEAM_TYPE_REMOTE` branch (`:2483-2487`).
  `panels::end_turn_shown_team` is the single source of the shown team for the panel
  and for `end_turn_shown_pressed`. Evidence:
  `panels::tests::a_foreign_turn_is_reported_after_the_local_turn_is_passed`,
  `network_end_turn.rs::the_observers_button_shows_the_playing_peers_colour` (a real
  1:1 frame with the RED down image and caption), and the new
  `build\net-ui.ps1` observer gate (the guest closes its turn first, then the host
  plays: the guest's caption is RED, `149 px`, own colour and released caption
  `0 px`, on every sampled turn). Analysis:
  `docs/analysis/network-screens-oracle.md` §11.

- **The turn now passes to the guest in a network match.** A `GREEN` guest kept
  the End Turn button pressed with the `RED` caption for the whole match, its unit
  menus refused its own units and its map cursor was the "no-go" one, so the host's
  End Turn looked like it never handed the turn over. Two causes: the End Turn fix
  (b88262cb) armed `active_turn_team` in `App::new_network`, i.e. on the empty
  pre-lobby world that the lobby's `initialize_game` → `install_world` replaces, so
  the guest fell back to the `RED` default — the install tail now arms the local
  team after the world is installed; and a **peer's** packet 06 latched the local
  button through the `GAME_STATE_9_END_TURN` phase, which
  `Remote_ReceiveNetPacket_06` never does in the oracle. The latch is the local
  team's `finished_turn` only, and the window cursor uses the same predicate.
  `initialize_game` is `pub` and the frame test builds its client through it, so the
  fixture cannot drift from the real install. Evidence:
  `network_end_turn.rs::the_world_install_arms_the_local_team_as_the_active_one`
  (fails on the pre-fix code: `TeamId(0)` vs `TeamId(1)`),
  `panels::tests::a_peers_finished_turn_does_not_press_the_local_button`, and the
  re-run of `build/net-ui.ps1` (host→guest→host, both peers wait for End Turn, 0
  desyncs). Analysis: `docs/analysis/network-screens-oracle.md` §8.5.

- **The network match no longer stutters.** The windowed lockstep loop paced itself
  with a fixed `tick_interval` (20 ms) sleep after every rendered frame and polled
  the transport on a 2 ms timer while a barrier waited (painting on a separate 20 ms
  timer), so a frame cost `render + 22 ms` (~40 fps) and changed cadence at every
  phase, while the barrier wait spun the CPU and sent packet 01 ~500 times per
  second. One 60 Hz `FrameClock` now paces the play loop and every barrier wait: the
  transport is awaited until the frame deadline (`next_io_event(deadline - now)`)
  and the frame is drawn when the deadline comes due, with no timer-driven sleep in
  the hot loop. Measured on a real two-client loopback match
  (`net::game_loop::pacing_tests`): median frame interval 24.01 → 16.81 ms, p90
  25.98 → 17.77 ms, 0 desyncs. `docs/analysis/network-screens-oracle.md` §9.

- **End Turn in a network match.** The button now keeps the pressed look while
  the local turn is passed (packet 06) and while a peer/computer team acts, and
  its label is drawn in the active team's colour, as
  `GameManager_MenuClickEndTurnButton` and `GameManager_UpdateGui` do. A
  `GREEN`/`BLUE`/`GRAY` guest no longer paints the `RED` default colour of a
  fresh world. The QA `assert endturn` uses the same predicate as the panel, and
  `max_app/tests/network_end_turn.rs` renders the released/pressed/released
  states; no golden frame changed.

- **The Multiplayer Setup Menu `Options` and the solo-start gate.** `Options`
  (control 19) now opens the party `GameConfigMenu` of the oracle
  (`NetworkMenu::EventOptions` → `menu_options_menu_loop`): the host edits the
  turn timers, the play mode, the starting credit, the resource levels and the
  victory condition, and `Done` applies the `LobbyGameSettings` block to the
  lobby (packet 37 for a live host); the computer-opponent panel stays hidden in a
  network party. `Start` now obeys `IsAllowedToStartGame` in both lobby phases: a
  solo host has no `Start` control until a second ready human or a computer seat
  is in the jars. The host's live lobby is created when the host screen opens
  (`Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`), so guests
  still join a solo host. The two host golden frames are re-pinned (the removed
  `Start` plate) and `network-menu-options.png` is new
  (`qa/plans/golden-triage.md`, 2026-12-09).

### Changed

- **Owner decision 2026-12-07:** 1:1 is no longer a strict rule; known
  original bugs may be fixed with documented justification + owner
  approval.

- **clippy is a blocking CI gate.** The `.github/workflows/ci.yml` step
  changed from `continue-on-error` to
  `cargo clippy --workspace --all-targets -- -D warnings -A <allowlist>`
  (7 lints, 138 sites; every reason is in the step comment). Before the flip
  the 6 deny-level hits were fixed: `absurd_extreme_comparisons` in the AI
  task census and a research test, `float_arithmetic` in a test-only geometry
  helper (a local `allow`, the simulation stays float-free), and `erasing_op`
  in the grid-color table and a lobby test. The warning debt was then
  triaged: `cargo clippy --fix` cleared 404 machine-applicable diagnostics
  across targets, 73 unique sites were fixed by hand, and the remaining 138
  are the documented allowlist (debt tracked by `CLIPPY-DEBT-1`,
  `docs/PLAN.md` §8). The norm and the allowlist rule are recorded in
  `conventions.md` §2.3/§6.3. No behavior change: the CRC/golden references
  are untouched and the gates stay green.

- **Repository layout: the directory reorganization (part A; part B —
  `game-assets` — is separate).** The top-level directories are renamed to the
  short layout: `max-brh/` → `game-client/`, `max-brh-cicd/` → `cicd/`,
  `max-brh-docs/` → `docs/`, `max-brh-installer/` → `installer/`,
  `max-brh-plugin/` → `game-dsh-plugin/`, `max-brh-qa/` → `qa/` (with
  `max-brh-qa-tools/` → `qa/tools/`), `max-brh-vendor/` → `vendor/` (the SDL
  submodule is now `vendor/SDL`), `max-brh-wiki/` → `wiki/`; the oracles move
  under `origins/` — `origins/max-cpp-port/`, `origins/max-cpp-port-docs/`,
  `origins/max-original/`, `origins/max-original-dasm/`. The client binary keeps
  the `max-brh` name (`[[bin]] name = "max-brh"`, `max-brh.exe`) and the Linux
  artifacts keep `max-brh-<ver>-linux.*`: only the repository paths are
  relinked. All code, script, CI, config (`.gitignore`, `.gitattributes`,
  `settings.jsonc`) and documentation references, plus the Wiki pages, point at
  the new layout; `qa/tools/*` relative paths gained one level. The oracles are
  moved only — never edited. The old entries below stay history and keep the
  paths of their time.

- **Repository layout, part B: the asset bank is `game-assets/`, split into
  classes.** `max-brh-assets/` → `game-assets/`; every reference follows — the
  two exporters, the `max-resources-viewer` classifier and its manifest/report
  paths, `art-bank` (`BANK_DIR`), the CI locks (UTF-8/BOM, comments), the Linux
  installer, `max_assets/tests/flic_assets.rs`, the docs and the Wiki. The
  exporter's default root points at the repository root again (it resolved to
  `qa/` after the part-A move). The reference export is split by class:
  `units/` (73 unit/building type directories + `sprites/` + `portraits/`),
  `effects/` (the 20 effect `UnitType`s — explosions, smoke,
  rockets/projectiles, debris — with the same layout), `ui/panels/` (165 static
  interface pictures), `ui/controls/` (372 widgets + 29 cursors = 401),
  `ui/fonts/` (a documented class with no bitmap export: the fonts are TrueType
  records and GNW rasters), `misc/` (229 icons, markers, planet pictures,
  logos); `text/` stays as the data class. A widget is recognised by its state
  sibling (`_U`/`_D`, `_ON`/`_OF`, the menu-button variants), so a static picture
  that merely ends in `D` stays a panel. Each class root carries its own
  `manifest.csv` and `README.md`; the viewer's `manifest.csv` and
  `EXPORT-REPORT.txt` moved to the `game-assets/` root. The `hd/` remaster bank
  is deliberately **flat by tag** — the class is already encoded in
  `unit_sprite_*`/`unit_shadow_*`/`chrome_*`/`terrain_tile_*`/`font_FONT*_*` and
  `unit_portrait_*`, and `art-bank`/`remaster-encode`/the loader address it by
  tag — so `sources_x2/` is not physically split and the taxonomy is documented
  in `game-assets/README.md`. The generated PNGs stay ignored; the `art-bank`
  freeze list re-verifies all 20742 files at the new path; the golden references
  are untouched.

- **Restructuring, phase 3.2 (insta policy):** the snapshots stay under the
  Ar5 rule and are now locked in CI (`conventions.md` §3.4). The two
  `max_assets` snapshots (`PATCHES.RES` mission-registry descriptor inventory)
  are kept: the golden bank holds rendered QA frames and CRC references and
  covers no `PATCHES.RES` descriptor, so the snapshot is new coverage rather
  than a duplicate (Ar5 "why not golden", now stated in the test module
  header). Moving them into `max-brh-qa/golden/` was rejected — golden
  references change only via `golden-triage.md` and an owner decision. The new
  lock `max-brh-cicd/scripts/check_insta_policy.py`, wired into `ci.yml` and
  `ci.sh` stage 0/4, rejects `*.snap.new`/`*.snap.pending`, an `insta`
  declaration outside the allowlist, a snapshot outside
  `crates/<crate>/tests/snapshots/`, and a snapshot test without the mark.
  0 `.snap.new` in the tree; the recreation command is documented and
  validated as a no-op (`INSTA_UPDATE=always cargo nextest run -p max_assets
  --test mission_registry` rewrites both snapshots byte-for-byte).

- **Restructuring, phase 3.1 (status only, no move):** the audit of the
  integration tests in `src/` is recorded as a cluster table — cluster /
  files / volume / touch when / lock
  (`max-brh-docs/development/test-organization.md`, "Integration tests in
  `src/` — cluster status"; `conventions.md` §3.1): 5 clusters, 31 test
  modules, 14805 lines, 398 tests, of which 26 modules (12521 lines, 331
  tests) are the audited integration-style set. **No cluster was moved** —
  the "on touch" policy (owner decision 9) stands, and both grandfathered
  locks (`check_test_placement.py`, `check_maxnet_boundary.sh`) are unchanged.

- **Restructuring, phase 1** (`max-brh-docs/restructuring-plan.md`; the owner's
  2026-12-05 decisions, `conventions.md`). Mechanical edits without behavior
  changes: all code/script comments — in English (544 violations in 60 files,
  `check_comments_language.py` — 0), the Cyrillic gate/phase markers
  converted to `G1/G2` and `F1/F2` (the first pass erroneously wrote `P1/P2`
  — fixed, the phase-marker letter is `F`); `.gitignore`/`.gitattributes` —
  UTF-8 without BOM and in EN;
  the `max-brh-server` leftovers, the nested `max_assets/crates/max_assets/`,
  `preferences.ini` and the second QA directory are removed (a single
  `max-brh-qa/out/`); the CI locks in `ci.yml`: `cargo fmt --check`, clippy
  (report), comments, UTF-8/BOM, the grep lock of integration tests in `src/`;
  `rust-toolchain.toml` (1.94.0); the outdated «server» doc lines are marked
  historical. Golden/CRC are not re-pinned.

- **The engineer/infiltrator did not move in Turn Based (jittering in place).**
  The root — `unit_order::unit_move`: on a **diagonal** step the raster pixel,
  when crossing the boundary, lands exactly on the shared corner of four cells,
  and the re-check of the entry cell occupancy via `x >> 6`/`y >> 6` took the
  **side** cell instead of the step target. A standing neighbor unit (at the
  base start — almost always) gave `BlockedOnPathRequest`: the route was reset,
  the pixel rolled back to the cell center — «the movement sound plays, the
  unit jitters and stays on the cell» (quoted symptom, translated). The oracle:
  `UnitInfo::Move` (`unitinfo.cpp:1730-1892`) — the cell changes with the
  movement, and the step is checked by `GroundPath::Execute`
  (`groundpath.cpp:264-319`) before the transition. Now the entry cell is the
  step target (`grid + DIRECTION_OFFSETS[angle]`). Behavior (AI positions):
  `save-load.qa` after the AI turn — `units=20` instead of `units=21` (the
  building completes one turn later), the triage —
  `max-brh-qa/plans/golden-triage.md` and `ai-port-status.md`.
  The regression test — `max_core/tests/diagonal_movement.rs` (the engineer and
  the infiltrator pass a diagonal route with an occupied corner cell).

- **Power-generator animation in HD (blinking/palette cycle).** The HD unit
  drawing path received an **already rotated** palette snapshot
  (`animated_palette`) and, on top, the palette-cycle frame, while
  `HdSpriteRenderer` rotates the ranges itself — a double rotation. The
  `POWGEN` lights sit on slot 22 of the range `21..=24` (A, B, C, B, period 2),
  so the double rotation gave the same color every time: the generators stood
  still in HD, while the mine beacons and the water moved. Now
  `draw_unit_sprites_with_animation_hd` starts from the **static** system
  palette (the oracle: `World::InitColorCycles`/`UpdateColorAnimations`,
  `world.cpp:190-239/542-557`), while the 1:1 path still gets the animated
  snapshot. The semantic gate — `hd_presentation.rs::
  hd_power_generator_lights_follow_the_palette_cycles` (HD = the ×S upscale of
  1:1 on the rotated palette; fails on the double rotation — verified by
  mutation). `dt = 0` gives the former bytes, the 1:1 references did not change.

- **Esc exit: an in-game-style confirmation window (the owner's spec).** `Esc`
  in a game opens a GNW window (`HELPFRAM` + `HELPOK`/`XFRCAN`, like
  `OKCancelMenu`) with the text **in English** «Are you sure you want to exit
  to the main menu?» (quoted UI, EN), the `Ok` and `Cancel` buttons; **the
  default — `Cancel`**, `Enter` = `Cancel`; `Cancel` returns to the game, `Ok`
  exits to the main menu (the oracle: `game_manager.cpp:5455-5480` —
  `OKCancelMenu_Menu(_(d2f1))`, the owner's text replaces `_(d2f1)`). While the
  window is open, the local game is paused (like `DialogMenu`/`OKCancelMenu` in
  C++). The new module `max_app::exit_dialog`; tests — `src/exit_dialog_tests.rs`
  and `tests/exit_dialog.rs` (Esc/Enter/Cancel/Ok/outside click/pause), the
  window frame — `scripts/edge-cases.qa` (`edge-exit-dialog`).

- **Custom Game: a crash on landing-site confirmation (stack overflow).** The
  cause is not game logic but the build: the PE default of the main thread is
  1 MiB. Cargo reads `.cargo/config.toml` with `/STACK:8388608` from the
  **launch directory**, so a release-GUI built from the repository root
  (`cargo build --release --manifest-path max-brh/Cargo.toml`) linked with
  1 MiB; the landing-cell click starts game creation (`GameManager_InitGame`:
  map and resource generation, army landing), and the process crashed with
  `STATUS_STACK_OVERFLOW` (0xC00000FD, WER `AppCrash_max-brh.exe`, `__chkstk`).
  `max_app/build.rs` now passes `/STACK:8388608` (MSVC) / `-Wl,--stack,8388608`
  (GNU) for Windows itself — regardless of the launch directory; the regression
  test `max_app/tests/main_thread_stack.rs` parses the PE `SizeOfStackReserve`
  (≥ 8 MiB). Verified live: the release client before the fix crashed on the
  landing click, after it — the game starts (`031-023`, turn 1).

- **A unit's persistent sounds — loops; the volume — by camera distance.**
  `SC_UNITS` `sfx_types`: `idle`/`drive`/`building` — `infinite_looping`
  (`loop_count = -1`, `sound_manager.cpp:468`), `stop` — once; the port played
  everything once. Now `idle`/`drive`/`building` go as `PlayMode::Loop` on one
  voice (`m_sfx`, `:783-789`), a view/selection change replaces or stops the
  loop (`App::unit_loop`). The clip volume — `volume/100 ×
  GetDistanceAttenuation` (the Chebyshev camera→unit distance in cells, down to
  zero at 112) `× GetZoomAttenuation` (half at the minimal zoom),
  `:483-484/853-870`; for a loop it is recomputed every frame
  (`UpdateSfxPosition`, `:496-539`), for combat ones — by the event cell
  (`UnitSound::grid`). Panning (`GetPanning`) is not modeled. Snapshot/CRC and
  the 1:1 golden are unaffected; tests — `unitsfx`, `sfx`,
  `tests/unit_sound_loop.rs`, `tests/unit_move_sounds.rs`.

- **GPU presentation load: Tracy zones of the passes and skipping identical
  frames.** The owner's complaint about the excessive GPU load (RTX 3080 Ti) is
  broken down by measurement (`max-brh-docs/development/profiling.md`, «GPU
  presentation load»), everything — presentation only:
  * **Zones.** `profile-tracy` is now forwarded into `max_render` too:
    `canvas.frame` / `canvas.upload` / `canvas.skip` / `canvas.blit` /
    `canvas.present` on the Canvas path, `gpu.frame` / `gpu.swapchain` /
    `gpu.upload` / `gpu.fxaa` / `gpu.smaa.{edge,blend,neighbor}` / `gpu.blit` /
    `gpu.submit` on the GPU path.
  * **Source.** ~90 % of the presentation GPU time is the frame upload
    (`SDL_UpdateTexture`: the staging texture + `CopySubresourceRegion` of the
    whole frame, ~1.6 ms/frame at `S=2`), not the blit and not AA (FXAA
    0.018 ms, SMAA 0.073 ms). Measured on the live client (the Windows `GPU
    Engine` counter, 3D): 10.90 % at 1280×960, 11.67 % at 2560×1440 fullscreen
    (`aa off`).
  * **Fix.** The Canvas path keeps two frame textures (ping-pong) and does not
    upload a frame byte-equal to the already uploaded one (`canvas.skip`); the
    GPU path likewise skips upload + AA for an identical frame. `clear`+`copy`+
    `present` run every frame, the picture does not change. After: 5.0–5.5 % at
    1280×960 (−50…−54 %), 6.9–7.1 % at 2560×1440 fullscreen (−39…−41 %), FXAA
    6.30 %, SMAA 6.69 %, a static menu 0.76–1.08 %. The changed-frame path did
    not slow down (10.62 % vs 10.90 % on a forced upload).

- **The 200 FPS limit, SMAA (phase 2) and the GPU-adapter choice.** Three
  owner items (2026-11-30), everything — presentation only:
  * **The 200 fps limit.** A `FrameLimiter` (pure, with fake-clock tests) is
    added to the main loop next to the 60-Hz pacer: two drawn frames cannot be
    closer than 5 ms. The simulation is untouched (`FixedStepClock`),
    `snapshot`/CRC do not depend on the limit. The `--fps` measurement:
    `fps=60.0 max_fps=81.2 over_200fps=0` (the first frame and the frame after
    returning focus from statistics are excluded — they have no real interval).
  * **SMAA.** Three passes at frame resolution (edge detection → blend weights
    → neighbor blending) + the official `AreaTex` 160×560 RG8 and `SearchTex`
    64×16 R8 LUTs, the reference SMAA 1x (preset HIGH) through the `smaa.hlsl`
    GLSL branch; the SPIR-V is built with `glslangValidator`, the `.spv` are
    compiled in. The cost (release, `gpu_aa --bench`): `S=2` FXAA 0.03 ms /
    SMAA 0.14 ms, `S=4` 0.04 / 0.16 ms — 0.8 % of the 60-Hz budget at `S=2`;
    the ≥50 fps threshold holds (the CPU frame `S=2` 18.95 ms/52.8 fps + SMAA ≈
    52.4 fps). The AA-target dump (`--dump`): flat blocks byte-for-byte, no
    shift, on the Intel adapter the frame differs by at most 1 level of an
    8-bit channel.
  * **The GPU-adapter choice.** SDL 3.5 gives no adapter index, only the class
    (`preferlowpower`), therefore: a probe of the two classes with names
    (`SDL_PROP_GPU_DEVICE_NAME_STRING` — added to the `sdl3` vendor fork), the
    `GPU adapter` line in `Setup` (`Auto` + names), `display.gpu_adapter` in
    `settings.jsonc`; the choice recreates the AA device on the next frame and
    **survives the restart** (the write keeps the file's comments); an unknown
    name — a visible fallback. On the reference machine: NVIDIA RTX 3080 Ti
    (high-performance) / Intel UHD 630 (low-power), choosing Intel really
    creates the device on Intel. The probe is lazy: `aa = Off` (including the
    1:1 golden `S = 1`) creates no GPU devices.
  * Gates: `cargo check --workspace` green; `nextest -p max_render -p max_app
    --no-default-features` — 1558 tests (was 1536: +FrameLimiter, SMAA, the
    adapter, the jsonc write, the `Setup` line); QA golden: visual-screens
    **0.000 %**, the preferences dialogs ≤0.73 % (the new `GPU adapter` line,
    threshold 1 %); `snapshot`/CRC untouched. Documentation: `gpu-aa-design.md`
    (SMAA, the adapter), `profiling.md` (the AA bench, the 200 limit),
    `remaster-hd.md` §R7, `shaders/README.md`, `settings.jsonc`.

- **Auto-S is capped at `×2`: the picture and the animations are smooth again
  (an adaptive-scale regression).** Defect 444b77d: on a window larger than
  `1280×960` (fullscreen `1920×1080`/`2560×1440`, a maximized window) the rule
  chose `S = 4` — the `2560×1920` CPU frame takes ~67 ms (**~15 fps**), and the
  frame with the animations jittered; before the edit the same window went on
  `S = 2` (~19 ms, **~53 fps**). The live log confirmed the choice:
  `адаптивный масштаб hd-2x -> hd-4x на лету (окно 2560x1440 пикселей, кадр
  2560x1920, контент 1920x1440)` (quoted log, RU). The fix:
  `ADAPTIVE_SCALES = [×2, ×1]`, `adaptive_scale`/`adaptive_scale_for_window`
  never return `Hd4`, the fallback for windows larger than the `×2` frame —
  `S = 2`; `S = 4` stays an explicit choice only (`--hd-scale 4`,
  `display.scale: 4`, the legacy `2560×1920` target). The `S` rule is still
  presentation-only: the 1:1 golden, `snapshot`/CRC and the simulation are
  unaffected. Measurements (release, `hd_frame_bench`): `S=1` 5.5 ms/183 fps,
  `S=2` 18.9 ms/52.8 fps, `S=4` 66.8 ms/15.0 fps; the animated water (index
  maps) adds ~0.06 ms to the `S=2` frame — not the cause. The palette-cycle
  tempo is cross-checked against the oracle (`World::UpdateColorAnimations`,
  real ms) — in a local/campaign game it is real-time, no divergence. Gates:
  `adaptive_scale_tests` (including the «auto is never S=4» sweep), `cargo
  check --workspace`, `nextest -p max_render -p max_app`, the 1:1 golden
  unchanged.

- **Campaign HD tiles: the terrain layer follows the mission map (`SAVE1.CAM`,
  campaign 1).** The defect: `HdPresenter` resolved once — from the starting
  planet's assets (`AppConfig::default()` → `SNOW_1`) — while the V70 load
  (`install_save_planet`, `saveload.cpp:796`) replaces the map with the mission
  planet (`GREEN_5`, world 16). The `terrain_tile_<WORLD>_<ID>` tag and the tile
  ids belong to another map, so at `S=2` each cell drew a foreign tile (231 of
  232 tiles were closer to another 1:1 tile than to their own), while the 1:1
  frame was correct. The fix: `HdPresenter::sync_terrain` re-resolves the HD
  terrain atlas when `Assets::world_name` or the tile count changes, and is
  called from `App::render_frame_hd` (the only HD-frame point);
  `HdPresenter::terrain_world` — for diagnostics; the `with_layers` presenters
  are not re-resolved (they have no remaster root). The cyclic-tile index maps
  and the palette come from the same map, so only the water animates. The 1:1
  golden byte-for-byte: 14 `sp-full` frames identical to HEAD (the pre-existing
  reference drift is described in `golden-triage.md`). `cargo check
  --workspace`, `nextest -p max_render -p max_app`, `art-bank check` — green.
  Regression tests (`hd_presentation`):
  `the_hd_terrain_follows_the_mission_map`,
  `the_hd_terrain_follows_a_planet_switch`,
  `the_animated_palette_recolors_only_the_water_tiles_of_the_mission`.

- **HD by default (the owner's 2026-11-30 decision): a launch without flags —
  HD ×2.** The presentation default is moved from `RenderScale::PixelPerfect`
  (`S=1`, a 640×480 frame stretched to a large window — the UI pixelated) to
  `settings::DEFAULT_RENDER_SCALE = RenderScale::Hd2` (`S=2`, a 1280×960 frame)
  with HD assets. `Settings::render_scale()` without `display.scale`/
  `resolution`, `resolve()` without flags and `VideoChoice::default()` (the
  Setup dialog) now give `Hd2`/`1280×960` — an exact ×2 frame without
  letterbox; the window still auto-fits the desktop (`window.scale = 0`). The
  `settings.jsonc` template: `display.scale = 2`. The explicit pixel-perfect is
  unchanged and remains the 1:1 golden reference: `--hd-scale 1`,
  `--resolution 640x480`, `display.scale = 1`; the legacy `--scale N` (`N>0`)
  also stays — that is a pixel-perfect window `640·N × 480·N` (S=1),
  `--scale 0` — auto at the current S. The QA driver (`QaRunner`) now
  **explicitly** sets `S=1` for headless runs, so the 1:1 golden
  (`preferences.qa`, `visual-screens.qa`) does not change; `presentation_gate`
  uses explicit profiles, host-smoke/headless do not read the presentation
  default. The Alt+Enter toggle (`sdl_window`) keeps the chosen resolution: the
  window remembers the point size before entering fullscreen and restores it on
  exit, `S`/target/logical frame do not change; unit tests of the switch both
  ways are added. Presentation only — `snapshot_bytes`/CRC/oracles untouched.

### Added

- **Water animation: the palette cycles apply to the terrain — in 1:1 and in
  HD.** The oracle: `World::UpdateColorAnimations` (`world.cpp:190`) rotates the
  system-palette slots 96–127 (water) and 9–31 (building beacons/indicators),
  and `effects` gates only `UnitInfo::Animate` (`game_manager.cpp:5161`), so
  disabled effects do not stop the water. The port rotated the sprite palette,
  but the terrain drew from the static `.WRL` palette — the water stood still.
  Added: `App::terrain_palette` returns an 8-bit snapshot of the map palette
  with the rotated ranges (`max_render::palette::rotate_palette_rgba`; the
  6-bit `rotate_palette` would darken the slots on the first animated frame);
  `TerrainAtlas::render_into_with_palette` and
  `render_tile_into{,_cpp}_with_palette` draw tiles through it. HD:
  `HdTile::from_texture_with_source` builds the HD-texel index map for the tiles
  whose source indices fall into the cyclic ranges (water 96–127), and
  `HdTerrainAtlas::render_into_with_palette`/`render_tile_into*_with_palette`
  repaint them from the snapshot; static tiles stay the pre-baked RGBA. `dt = 0`
  gives `None` (the static palette), the 1:1 golden byte-for-byte does not
  change; presentation only — `snapshot_bytes`/CRC untouched. The VRAM
  accounting (`HdStats`, `art-bank check`) includes the index maps: 104.3 MiB
  at ×2 and 401.0 MiB at ×4 on the heaviest world SNOW_5 (quotas 105/420).
  Tests: 7 new unit/integration ones (`palette_tests` — the 8-bit rotation and
  `is_cycled_index`, `terrain_tests` — 2, `hd_terrain_tests` — 1,
  `hd_presentation` — 2) and 3 `art-bank check` unit tests (the tile id from
  the tag, the index map in VRAM); the `effects` test pins that the palette
  keeps cycling with effects off; 5 building/construction frame tests compare
  the frame without visible animated water and the shadows over it.

- **UI and tile remaster (Phase 3): identity sprites + all interface
  pictures.** `unit_sprite_*` are returned to exact nearest `×S` (the original
  look of units and buildings; the xBRZ experiment is available as
  `art-bank extract --sprite-mode xbrz`). The `chrome_*` class is extended from
  3 to **536** `MAX.RES` entries (497 `SimpleImage`: buttons/fields/lists; 39
  `BigImage`: menu/dialog backgrounds, including
  `FRAMEPIC`/`PANELTOP`/`PANELBTM`) through the common classifier
  `max_assets::interface`: identity → xBRZ ×2/×4 → quantization into the
  picture's own palette with exact nearest coverage; the `chrome_<RES>_x<S>`
  tag. `max_render::hd_ui` substitutes these pictures in the panels and GNW
  menus by content-key with a per-asset fallback and a lazy cache (12/32 MiB),
  restoring the captions drawn on top; `PixelPerfect`/`S = 1` is unaffected.
  The bank: 1072 chrome tags, `sources_x2` 198.5 MiB, `sources_x4` 478.3 MiB;
  the ETC1S encode is deterministic.

- **Group selection by a rubber band and group movement
  (`access.cpp:2177-2253/1218-1289`).** The band: a press on the map — the
  anchor, the **16 px** threshold (`game_manager.cpp:4280-4303`), the yellow
  min/max band clipped by the map window
  (`GameManager_RenderMultiSelectIndicator`, `:997-1035`), the release —
  `Access_MultiSelect` (`:6513-6525`, cells `(ulx+16)/64…(lrx-16)/64`).
  Multi-selection: the anchor — an own mobile unit in `EXECUTING_ORDER`, not
  disabled, inside the band; the members — own mobile `EXECUTING`/`READY`, not
  disabled, **limit 10**; «only itself» → no group; the members get
  `ORDER_AWAIT`, `move_to = attack_site = their own cell`
  (`Access_UpdateMultiSelection`, `:2370-2388`). The group —
  `GameState::unit_group`/`groups` (the leader = the list head), Shift+click
  adds/removes (`game_manager.cpp:6303-6334`), selecting a member makes it the
  leader (`MoveToFrontInUnitList`, `:7242`). A group order goes to the leader
  only: `group_speed = min(speed)+1` (`:1195-1216`), a member's target
  `attack_site − leader.attack_site + leader.move_to` clamped
  (`:1252-1253`), everyone starts after all paths are ready
  (`Access_ProcessNewGroupOrder`, `:2321-2368`), a member's path failure — exit
  from the group, `ORDER_MOVE_TO_UNIT` — disbanding. Display: the full selector
  at the leader, a 1-px yellow frame at the members
  (`drawmap.cpp:674-690/813-833`). The selection input is synchronized by the
  port packet **57** (`Packet57GroupSelect`: band/Shift/leader change) — the
  oracle forms the group locally, the port needs the same CRC on all peers.
  CRC/snapshot did not change (the group is empty without a selection). Tests:
  17 unit (`access_tests`), 7 integration (`max_app/tests/group_select.rs`),
  the packet-57 round-trip; the QA matrix PASS, host-smoke PASS.

- **Campaign, stage 3b — intro/victory/defeat story screens
  (`menu.cpp:766-864`).** The `max_app::story` module: `StoryScreen` from the
  mission descriptor's `StoryBlock` — the text `GNW_TEXT_FONT_1` (600 px,
  (20,20) 600×400, `Fonts_BrightSilverColor`), the background
  `ENDGAME1…9`/the `story.background` resource, the video `DEMO2FLC` →
  `maxmve2.mve` (an ASCIIZ `MAX.RES` reference → a file next to it, the
  `IntroScreen`/MVE player), the music `WINR_MSC` through
  `MusicDirector::play_story` (a scene override until the screen closes),
  `ENDOK` 72×19 (293,458). The intro plays after the mission load and before
  the game, victory/defeat — after `GameOver` and before the campaign wrap-up;
  the stage-3a progression did not change. The presentation does not mutate
  `GameState` and is not part of `snapshot_bytes`/CRC; a missing
  background/video/music — a visible on-screen and in-log diagnostic, the
  mission starts without the file. A text longer than 23 lines is paged with
  Up/Down/PageUp/PageDown (a presentation difference from the
  `Text_SplitText` cut). The `max_app/tests/mission_story.rs` tests (7): the
  same `snapshot_bytes` with and without the screen (including the end-to-end
  `QaRunner` run), the visible fallback of the missing `maxmve2.mve`, the real
  `SC_C0001`/`SC_C0009` blocks, the deterministic `dt = 0` frame, the text →
  video transition. QA: `story-screens.qa` — PASS, new references
  `max-brh-qa/golden/story-screens/` (3), `visual-screens.qa` +
  `qa_golden_check` — 20/20 without drift. Details —
  `max-brh-docs/development/campaign-missions.md` §«Stage 3b implementation».

- **Campaign, stage 3a — the persistent `last_campaign`/`game_file_number`
  progression.** `settings.cpp:101-105` (SETUP, default 1) → the `Preferences`
  fields and `preferences.ini` (a byte-for-byte file round-trip, the load does
  not clamp the values). `menu.cpp:518-545`: a campaign-mission victory raises
  `game_file_number` to the next 1-based mission and `last_campaign` — a
  high-water mark (never lowered), then the settings are saved; the last
  mission and a defeat do not move the progression. `menu.cpp:1968-1983`:
  `GameSetupMenu_Menu` clamps `last_campaign` by the mission count, writes the
  clamp and opens the list at `game_file_number = last_campaign`;
  `gamesetupmenu.cpp:281-296`: the locked campaign missions (0-based index
  `>= last_campaign`) are visible as rows but inactive, without a title, not
  selectable and not startable. The `max_app::campaign` module (`menu_open`,
  `victory_advance`, `App::advance_campaign_after_victory` from
  `App::leave_local_game`, `App::apply_campaign_clamp`); the UI only reports
  the clamp (`UiContext::campaign_clamp`), the driver applies and syncs the
  settings mirror (`handle_session_input` and the network driver did not
  change). The `max_app/tests/campaign_progress.rs` tests (7): a Campaign 1
  victory → `last_campaign=2` on disk and after a restart, a defeat does not
  move it, the list opens exactly `last_campaign` missions, end-to-end Campaign
  1→2 through the menu == a direct `start_local_game_from_save` `SAVE2.CAM`
  (including 5 ticks), the 99 → 9 clamp, the progression outside the snapshot.
  QA: `save-load.qa` + `qa_golden_check` PASS (0 drift). Details —
  `max-brh-docs/development/campaign-missions.md` §«Stage 3a implementation».

- **Campaign, stage 2 — the New Game submenu and `GameSetupMenu` (the mission
  presentation layer).** `menu_new_game_menu_loop` (`menu.cpp:2171-2320`): the
  «New Game Menu» submenu with the oracle's seven buttons — Training Missions /
  Stand Alone Missions / Custom Game / Custom Scenarios / Campaign Game / Tips
  / Cancel (`_(182b)`/`_(02c9)`/`_(3d29)`/`_(884f)`/`_(878a)`/`_(3838)`/
  `_(7eec)`, 200×29 at x=385 with a step of 35, Cancel 100×30 (435,420)), the
  hotkeys `Shift+T/S/U/M/A/I/C`, the Tips window (`_(e81f)`, 296 px, 23 lines
  per page, `MNUUAROU`/`MNUDAROU`). `GameSetupMenu` (`gamesetupmenu.cpp`):
  12 mission rows of a category (18,184+20·i, 294×19), the description panel
  (`SUBTITLE` (400,174), `BIGSCRNL`/`BIGSCRNR`, the 266×201 text), the
  page/briefing arrows, `Cancel`/`?`/`Start`; the category titles and help
  sections as `Init/EventHelp`. The UI is presentation: the choice is handed
  over as the DTO `Transition::StartMission { category, index }`, the start —
  only through `App::start_mission_from_registry` (the stage-1 flow),
  `App.universe` is not mutated from the UI. A missing mission file is visible
  (`[missing]`, the description and the status name the file) and does not
  start an empty world. The `max_app/tests/game_setup_menu.rs` tests (12): all
  4 categories from the menu give the byte-identical `snapshot_bytes` of a
  direct `start_local_game_from_save` (including page turns and 5 ticks);
  0/1/3/7 open-close cycles of the menu do not change the snapshot; the grep
  audit of the new UI modules for mutations — 0. QA: `visual-screens.qa` PASS
  (451 frames, 20 snapshots, new references `new-game.png`, `new-game-tips.png`,
  `mission-select.png`), `qa_golden_check` 20/20 — 0 drift; `menu new_game` is
  kept (the driver passes New Game → Custom), `edge-cases.qa` is updated for
  the setup-cancel return in the submenu. Details —
  `max-brh-docs/development/campaign-missions.md` §«Stage 2 implementation».

- **S1 — parity save/load with the oracle (the RNG seed, `.bak`, quick
  save/load, the directory split).** `SaveLoadMenu_Save`
  (`saveloadmenu.cpp:593-630`) and `GameManager_SaveLoadGame`
  (`game_manager.cpp:4032`) are cross-checked against the oracle: **S1.1** — on
  write a fresh seed `base + Σ bytes of the file name` is written (C++ —
  `time()`, the port — the low word of the `Randomizer` state: the owner's
  decision about a deterministic seed for QA; the divergence is recorded in
  `save-load.md`), the seed byte-for-byte in the V70 header, on load it seeds
  `Randomizer` and through it enters `snapshot_bytes`/CRC; **S1.2** — the
  autosave (`backup = true`) before overwriting saves the previous slot into
  one `.bak` (no `.ba*` rotation — the owner's decision), an ordinary save
  makes no backup, as in C++; **S1.3** — `Alt+S`/`Alt+L` write/load the last
  slot (`SaveLoadMenu_SaveSlot`: 10 at the start, a successful write in the
  window, loading a non-campaign) through `OKCancelMenu` («OK to save/load
  file?» (quoted UI, EN)); the format byte-for-byte matches the window save;
  **S1.4** — `FilePathGamePref` for custom/hot-seat/multi and
  `FilePathGameData` for campaign/training/scenarios (`SaveLoad_GetFilePath`,
  `saveload.cpp:72-78`) applies to both writing and loading; by default both
  roots are the `MAX.RES` directory (the port has no SDL pref directory).
  Tests: `max_app/tests/save_load.rs` 13/13 (the seed, `.bak`, quick
  save/load, the split); `qa_run save-load.qa` + `qa_golden_check` — PASS
  (0 drift). Details — `max-brh-docs/development/save-load.md` §«S1
  implementation».

- **C3/C4/D2 — MVE audio and subtitles, the 0x06/0x10 formats, music
  (presentation).** Three independent sub-steps, each with a fallback and no
  impact on `snapshot_bytes`/CRC. **C3:** `max_assets::mve` decodes the audio
  track (`ALLOC_AUDIO_BUFFERS` 0x03, `AUDIO_FRAME` 0x08, `SILENCE_FRAME` 0x09,
  `SYNCH_AUDIO` 0x04) as an exact port of `sndDecompM16`/`sndDecompS16`
  (`snd_8to16`) with the track choice by `rm_track_bit & mask`;
  `MveDecoder::take_audio`/`decoder_with_track`, the format — `MveInfo::audio`.
  `max_app::subtitles` reads `INTROSUB` from `MAX.RES` (an ASCIIZ JSON name next
  to `MAX.RES`, `moviesubtitle.cpp`) and draws the lines as
  `MovieSubtitle::RenderSubtitle` (font 5, two lines, 90 % of the video height,
  white text with a black outline); `IntroScreen::with_media` + `take_audio`,
  `main.rs` puts the chunks into `AudioPlayer::play_pcm` with
  `movie_level`/`disable_movie`. **C4:** all three container video opcodes are
  supported: 0x06 (`nfDecomp` — raw 8×8 blocks without a map), 0x10
  (`nfDecompChg` — the 0x0E change map + the 0x0F code map, unchanged blocks
  are copied from `prv` after `nfAdvance`), 0x11 stays bit-for-bit (the
  reference frame hashes 0/50/100 did not change); the format — per frame
  (`MveInfo::video_formats`), the new errors `MissingChangeMap`/`BadChangeMap`.
  **D2:** `max_app::music::MusicDirector` — the `MAIN_MSC` menu, in a game the
  planet track `world/6 + SNOW_MSC` with a shuffle `MAIN_MSC..BKG9_MSC`,
  `WINR/LOSE` by `GameEvent::Turn`/`TurnNotice.status`; it reads only
  `&[GameEvent]` from the separate cursor `App::take_music_events()` (not
  `GameState`), the rotation — its own xorshift (not the simulation RNG);
  `disable_music`/`music_level` — `Preferences::music_enabled/music_volume`;
  `*.MSC` — PCM16 WAV, references from `MAX.RES`; `AudioPlayer` got
  `play_music/stop_music/set_music_volume` and the streaming movie/music sinks
  in `RodioBackend`. Tests: `mve` 11 (a real audio track: 22050 Hz stereo
  16-bit delta, 1469 frames per chunk; synthetic 0x06/0x10), `intro` 6,
  `music` 5+5, `subtitles` 5, `media_presentation` 3 (with/without content —
  the same `snapshot_bytes`/`state_digest`; the layers do not mutate the state;
  missing media — a visible diagnostic). `cargo check --workspace` and
  `cargo check -p max_app --features sound` — green; `cargo test -p max_assets
  -p max_core -p max_app` — 99 sets / 1654 tests; `qa_run visual-screens.qa` +
  `qa_golden_check` — PASS (intro/intro-logo — 0 drift); render-readonly and
  comments-language — PASS. Details — §45
  `max-brh-docs/analysis/visual-1to1-status.md`.

- **C1/C2 — the mine «drill» frames and the factory cycle: closed per the
  oracle (the visual did not change).** The C++ oracle (`max-cpp-port`,
  `711b3de`) has neither `frames.cpp` nor `MINING_DRILL_FRAMES_ENABLED`; the 16
  body frames of `MININGST` are **8 clan pairs** `off`/`on`
  (`image_base = (clan - 1) * 2`, `unitinfo.cpp:281-283`) with the same alpha
  silhouette and eight emblems, frames 16..23 — connectors. Turning the
  «drill» on would draw the mine with another clan's emblem, so
  `render::MINING_DRILL_FRAMES_ENABLED` stays `false`; activity gives the
  palette cycle of the 21–24 indicator (6 fps). The factory has no frame cycle:
  `UnitInfo::StartBuilding` keeps `image_base + 1`,
  `SpawnNewUnit`/`CancelBuilding` — `image_base`, the visible blinking — the
  palette cycles 9–30 (the intermediate 1/30 formula was removed earlier). The
  outdated comments about the «intermediate frame cycle» are removed, the
  constant's documentation is rewritten. The lock tests:
  `building_frames::mining_station_body_frames_are_eight_clan_pairs_not_a_drill_cycle`
  (alpha/emblems/pairs/the clan `image_base`) and the extended
  `building_animation::animation_clock_does_not_change_the_snapshot` (the mine
  + a working factory: `snapshot_bytes` does not change). QA
  `production`/`ai-turn`/`allocate` — PASS, the golden frames byte-for-byte as
  before the edit; `check_render_readonly.py`/`check_comments_language.py` —
  PASS. Details — §44 `max-brh-docs/analysis/visual-1to1-status.md`.

- **B6 — the Preferences debug section (C++ `invalid`, `OptionsMenu`).** The
  in-game dialog variant (`PREFSPIC`) gained six oracle debug controls:
  `Disable Fire` (`disable_fire`) and `Real Time` (`real_time`) — checkboxes,
  and four team-control fields — `red/green/blue/gray_team_player` (`0..3`, the
  `settings.cpp` `TEAMS` keys). The section is built per `OptionsMenu::Init`:
  only in a debug build (`#if !defined(NDEBUG)`) and with `debug=1`, the list
  starts 20 px higher (`window_uly = -20`), and the three read-only `options`
  section labels (`play_mode`/`opponent`/`victory_limit`) are removed — so six
  rows fit above the buttons. Enabling — `debug=1` in `preferences.ini` (C++
  `settings.json`), which the interactive launch reads.
- **Presentation/simulation separation (rule C3).** The toggles do not write
  `GameState`: on dialog close the values are set through the narrow facade
  install-API (`set_disable_fire`, `set_real_time`, `set_team_type` — following
  the `enemy_halt` pattern), like `GameManager_MenuClickPreferencesButton`
  (`game_manager.cpp:3925-3943`). `disable_fire`/`real_time`/`team_type` are
  canonical-digest fields, so changing them moves `snapshot_bytes` by design
  (C++ sends `real_time`/`disable_fire` in the game-start packet,
  `remote.cpp:2469`); the `debug` gate is pure UI state and does not touch the
  digest. `adopt_universe` applies the stored `disable_fire`/`real_time` to a
  new game (`GameManager_InitGame`, `game_manager.cpp:3025`).
- **B6 tests and gates.** Unit tests of the debug-section layout
  (313/313/333/333/353/353, the list length 26 with the gate on; `SETUPPIC` —
  still 14), the key parsing/ranges, the `preferences.ini` round-trip; the
  integration ones — the facade installation only on `Done`, `Cancel` returns
  the removed values, the digest gate (`debug` does not move `snapshot_bytes`,
  a set `disable_fire` does), the panel rendering. `preferences.qa` — PASS;
  the `preferences` golden set — PASS, the frames byte-for-byte match the
  pre-change run (the 0.445 % drift — the old one, below the 1 % threshold);
  render-readonly — PASS.

### Refactoring

- **Code refactoring to the new standards (phases Ф0–Ф5.3).** An internal
  rebuild without behavior changes: CRC/determinism/V70 — bit-for-bit with the
  C++ oracle (confirmed at each step by
  `mini_replay_matches_cpp_digest_bit_for_bit`,
  `demo_save1_five_ticks_matches_reference_digest`, the byte-wise V70
  round-trip and the snapshot/checksum/replay captures). Key changes:
  - **Names:** 14 `UnitType` variants are renamed to the canonical ones
    (`CommTower`→`GoldRefinery`, `Greenhouse`→`EcoSphere`,
    `ADump`→`MaterialStorage`, `FDump`→`FuelStorage`, `GoldSmelter`→`GoldVault`,
    `ResearchCenter`→`ResearchCentre`, `ArtilleryTurret`→`Artillery`,
    `AntiMissile`→`MissileLauncher`, `Block`→`ConcreteBlock`,
    `PersonnelCarrier`→`ArmouredPersonnelCarrier`, `Commando`→`Infiltrator`,
    `FastBoat`→`Escort`, `Battleship`→`Gunboat`, `MissileBoat`→`MissileCruiser`);
    `UnitType::tag()` (the resource token) and a User-Friendly Name layer
    outside `max_core` (`max_app/data/unit_names.json` +
    `unit_user_friendly_name()`) are added, the interface is moved to UFN.
  - **Classification with type-safe enums** (the owner's «variant C» decision —
    enum as the single source of truth, no marker traits): `CombatRole`,
    `Mobility`, `Environment`, `Footprint`, `ObjectKind`, `CargoKind` + the
    `is_*` helpers; ~230 `flags & …` checks in `max_core`/`max_app` are
    migrated to enum methods; the axes are verified against the oracle
    (amphibious units, `HOVERING` — a runtime state, turrets — buildings,
    `BARRACKS`/`SUPRTPLT` — non-producing, the 2×2 footprint — a separate
    axis).
  - **Layers:** the lower `max_types` crate (Infrastructure, only `serde`) with
    the pure domain/protocol types is extracted; the upward `max_assets →
    max_core` dependency is eliminated; `max_net` is moved to `max_types` for
    the pure types (the conscious read-only `max_net → max_core` link stays —
    5 «simulation → wire» projections, pinned and protected by the CI lock
    `check_maxnet_boundary.sh`); the `UnitInfo` presentation fields are moved
    out to `max_types::unit::UnitPresentation` (12 fields; `x`/`y` stayed sim
    state), `save.rs` remains the only owner of the V70 byte order.
  - **Documentation:** the `unit-name-review.md`/`domain-map.md`/
    `object-classifier.md` canons are aligned with the oracle and the owner's
    decisions; `AGENTS.md` (the agent map and the escalation order) is added.

### Changed

- **The project license is moved from MIT to GPL-3.0-or-later.** The owner's
  decision (2026-11-29): the root `LICENSE` — the full GNU GPL v3 text with the
  copyright «Copyright (C) 2026 MonadTeq — M.A.X.: Beyond Rust Horizon»; the
  SPDX field `license = "GPL-3.0-or-later"` is set in 22 manifests — the
  `max-brh` workspace (the field is inherited by 6 crates), 16
  `max-brh-server` crates, 5 `max-brh-qa-tools` tools. The MIT mentions in the
  README and documentation (`max-brh/README.md`,
  `max-brh/crates/max_render/data/README.md`,
  `max-brh-qa-tools/art-bank/README.md`,
  `max-brh-server/crates/plugin_player/README.md`,
  `max-brh-docs/architecture/server/dedicated-server-plan.md`,
  `max-brh-docs/development/release-checklist.md`) and in the release scripts
  (`release.sh`, `max-brh-cicd/scripts/build-windows-console.ps1`,
  `build-windows-ui.ps1`, `max-brh-installer/linux/build-distro.sh`) are
  replaced with GPL-3.0-or-later. There were no SPDX headers in `.rs` — no edit
  was needed. Third-party licenses are untouched: `max-brh-vendor/*` (SDL3, the
  `sdl3` fork), ENet in `max_net/vendor/enet`, the MIT/Apache-2.0 Rust crates
  stay under their licenses; `xbrz-rs` (GPL-3.0-only) is now compatible with
  the project license.

- **Windows builds are moved to native MSVC: Docker/mingw-w64 and wine for
  Windows are removed.** The headless build is now done by
  `max-brh-cicd/scripts/build-windows-console.ps1` — a PowerShell script on a
  Windows host: `vswhere` → `vcvars64.bat` → `cargo build --release --locked -p
  max_app --no-default-features` under the default target
  `x86_64-pc-windows-msvc` (no `--target`, no vcpkg/SDL3, no `sound`). The
  packaging is the same as the former cross-build:
  `bin/release/max_app-<ver>-windows-x86_64/` (`max-brh.exe`, `README.txt`,
  `LICENSE`, `CHANGELOG.md`, `SHA256SUMS`) + `.zip` + `.zip.sha256`. The checks
  run **natively on the host** (not under wine): `--help` and
  `--demo SAVE1.CAM --turns 1`; the PE subsystem stays Console (Subsystem=3),
  the imports — system DLLs + `vcruntime140.dll` (no mingw runtime and no
  `SDL3.dll`). The 1.1.0 artifacts are rebuilt: `max-brh.exe` 4 433 408 B,
  sha256
  `2a36cd6e13e5e590778a98bea77015722ea9e62d7d6b6e6aa27112dc10a9807d`; the zip
  1 807 530 B, sha256
  `f5388c39c52c6d2a069f4bfdc6087cba8efa323e3e98d96207305542069f06f1`;
  `--demo` gives `ticks=1 … units=312 state_digest=0x733D`.
  `max-brh-cicd/scripts/build-windows.sh` (Docker + mingw-w64,
  `x86_64-pc-windows-gnu`) and the references to it are removed: `release.sh`,
  `max-brh-cicd/scripts/README.md`, `max-brh-docs/development/build.md`,
  `max-brh-docs/development/release-checklist.md` §6, `max-brh/README.md`,
  `max-brh/crates/max_net/README.md`, `max-brh/crates/max_app/README.md`.
  `workspace-clean.ps1` cleans the target directories of the native Windows
  builds (`bin\target`, `bin\target-console`) and `build\msvc-console`.

### Fixed

- **The combat aircraft attacks the enemy by default; Manual over an enemy —
  a hang (the §52.1/§52.3 clarification).** The «combat/non-combat» oracle is
  `ATTRIB_ATTACK` (`object-classifier.md`), C++ carries it into
  `UnitInfo::weapon = 2` (`unitinfo.cpp:304-308`); the attack — `CURSOR_ENEMY`
  in range and `ORDER_MOVE_TO_ATTACK`/`CURSOR_FAR_TARGET` outside
  (`game_manager.cpp:4366-4382`, `:6150-6227`, `:6854-6868`). «Manual» — the
  `_(b0b9)` item only in `PLAY_MODE_SIMULTANEOUS_MOVES`
  (`units_manager.cpp:544-548`), toggling `disabled_reaction_fire`
  (`:532-541`, the `_(c35e)` status «Reaction Fire Off»,
  `game_manager.cpp:7634-7636`). The root: the port ignored
  `disabled_reaction_fire`, and over a type-invalid target (FIGHTER over TANK)
  went to `CURSOR_UNIT_GO` — a hang. The fix: `hud::air_attacks_foreign_unit`
  (combat `weapon == 2`, Manual off, a visible foreign target;
  `CNCT_4W`/`GROUND_COVER` except mines stay hover cells),
  `hud::air_move_over_foreign_unit` (non-combat or Manual), the common
  readiness `hud::air_ready_for_orders` (the C++ `:4305-4338` branch); in
  `session_map_left_click` — the «not ready for orders» guard (an enemy is only
  inspected, `:6903-6930`), the attack branch (`ORDER_MOVE_TO_ATTACK`) and the
  former hang branch; `cursor::window_cursor` returns `CURSOR_ENEMY`/
  `CURSOR_FAR_TARGET`. A conscious extension of the raw C++ `:4441-4464`
  branch (the owner: the attack per the actual combat unit, Manual — hover).
  Own units/buildings — the former hover. Input/cursor only,
  `snapshot_bytes`/CRC do not change. Tests: `max_app/src/hud_tests.rs::
  aircraft_attacks_a_foreign_unit_by_default_and_hovers_in_manual_or_non_combat`,
  `max_app/tests/cursor_table.rs::
  air_cursor_over_a_foreign_enemy_is_an_attack_for_an_armed_aircraft`,
  `max_app/tests/mouse_input_regressions.rs::
  combat_aircraft_left_click_attacks_a_foreign_unit`/`..._manual_aircraft_left_click_hovers_over_a_foreign_unit`/
  `..._manual_menu_item_turns_reaction_fire_off_and_allows_the_hover_click`;
  the former `..._aircraft_left_click_hovers_over_a_foreign_ground_unit` is
  moved to the non-combat `AIRTRANS`. QA `move-input.qa` + golden — PASS (7/7,
  maximum 0.184 %). Details —
  `max-brh-docs/analysis/visual-1to1-status.md` §52.5.

- **A focused aircraft hovers over OWN units/buildings too (a click on an own
  ground/water unit or an own building → `ORDER_MOVE`).** The oracle:
  `GameManager_GetWindowCursor` (`game_manager.cpp:4456-4457`) returns
  `CURSOR_FRIEND` for any own `SELECTABLE` unit (`Access_GetTeamUnit`,
  `access.cpp:1804-1839`, including a `STATIONARY` building with `SELECTABLE`,
  e.g. `MININGST` `0x01604210`), and `CURSOR_FRIEND` → `GameManager_ClickUnit`
  (`:6844-6852`, `:6265-6268`) selects it; this contradicts the manual
  («fly to any square … park in any square» (quoted manual, EN),
  `max-brh-assets/text/manual.txt:3365-3367`) and `Access_IsAccessible`
  (`access.cpp:107-137`), where an aircraft blocks only another air unit
  (`AccessModifier_SameClassBlocks`), while a ground/water unit and a
  `STATIONARY` building leave the cell passable (`result = 4`). The owner
  confirmed the hover over own units. The root: the port repeated the
  `CURSOR_FRIEND` selection for own units in any context. The fix:
  `hud::air_move_over_own_unit` (+ the common `air_hovers_over_own`) and the
  branch in `session_map_left_click` after the cursor modes — a focused
  aircraft (`is_air`, not `ORDER_IDLE`) over an own ground/water unit or an own
  `STATIONARY` building gets `ORDER_MOVE`/`INIT` (`Move (air)`), the focus stays
  on the aircraft; `cursor::window_cursor` in the same situation gives
  `CURSOR_UNIT_GO`/`CURSOR_WAY` (Shift) instead of `CURSOR_FRIEND`. The
  boundary: an own **aircraft** in the cell (air over air blocks), the
  aircraft's own cell (the menu/stack), `LANDPAD`/`GROUND_COVER` (the former
  `clicks_through_unit_to_move` path) and the active `cursor_mode`/
  `targeting_mode`/`enter_mode`, as well as the «not ready for orders»
  aircraft (`:4305-4338`) stay the former selection; the selection of own
  units without a focused aircraft did not change. CRC/snapshot do not change —
  input/cursor only. Tests:
  `max_app/src/hud_tests.rs::aircraft_hovers_over_its_own_ground_unit_and_building`,
  `max_app/tests/cursor_table.rs::
  air_cursor_over_own_ground_unit_and_building_is_unit_go`,
  `max_app/tests/mouse_input_regressions.rs::
  aircraft_left_click_hovers_over_an_own_ground_unit`/`..._over_an_own_building`,
  the controls `..._on_an_own_aircraft_still_selects_it`,
  `ground_selection_of_an_own_unit_is_unchanged`. QA `move-input.qa` + golden
  `move-input` — PASS (7/7, maximum 0.184 %). Details —
  `max-brh-docs/analysis/visual-1to1-status.md` §52.3.

- **A focused aircraft occupies a cell with a ground/water unit (hovers over
  it).** The oracle: `GameManager_GetWindowCursor` (`game_manager.cpp:4434-4465`)
  — the `case MOBILE_AIR_UNIT` branch gives `CURSOR_UNIT_GO` when the cell has
  no **own** `SELECTABLE` unit (`team_unit == nullptr`; otherwise
  `CURSOR_FRIEND`, `Access_GetTeamUnit`, `access.cpp:1804`, requires
  `GetOrder() != ORDER_IDLE`) and the click did not become
  `CURSOR_ENEMY`/`CURSOR_FAR_TARGET` (`:4366-4382` — only at
  `Access_IsValidAttackTarget`, `access.cpp:1968-1993`); LMB with
  `CURSOR_UNIT_GO` → `ORDER_MOVE`/`INIT` (`:6892-6898`). `Access_IsAccessible`
  does not block the aircraft with a ground/sea unit — the class check compares
  «air with air» (`access.cpp:131-137`, `AccessModifier_SameClassBlocks`), and
  `Paths_GetAirPath` is a straight line without obstacle avoidance. The root:
  in the port a click on a foreign unit always went to the «attack/inspect»
  branch, and over a visible but weapon-invalid target the focus jumped to the
  foreign unit instead of the movement order. The fix:
  `hud::air_move_over_foreign_unit` + the branch in `session_map_left_click`
  before «attack/inspect» — a focused aircraft over a visible foreign unit that
  is not a valid target gets `ORDER_MOVE` (`Move (air)`), the focus stays on
  it; `targeting_mode`/`enter_mode` and valid attack targets keep priority, a
  fogged (invisible) foreign unit stays on the former branch (a port
  simplification). CRC does not change — the edit is only in the input layer.
  Tests: `max_app/src/hud_tests.rs::aircraft_moves_over_a_foreign_ground_unit_only`,
  `max_app/tests/mouse_input_regressions.rs::
  aircraft_left_click_hovers_over_a_foreign_ground_unit`/`..._on_an_own_unit_...`.
  QA `move-input.qa` + golden — PASS. Details —
  `max-brh-docs/analysis/visual-1to1-status.md` §52.

- **The real-time AI turn closes by the `endturn` timer, not by a counter (1:1
  oracle).** The oracle: `GameManager_HandleTurnTimer` (`game_manager.cpp:893-916`
  — `settings["endturn"]`, no less than 15 s for an unclosed computer turn),
  `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828-2848` — `RefreshOrders` at
  `end_turn_retry_counter > 120` only in `PLAY_MODE_TURN_BASED`/
  `GAME_STATE_9_END_TURN`/demo; in real time the AI does not close its own
  turn), `GameManager_UpdateGui` (`:2470-2474` — on a computer turn in Turn
  Based `max(endturn, 45)`), `settings.cpp:118` (`endturn=45` by default). The
  port closed the AI turn with a counter in all modes (~121 ticks ≈ 2 s instead
  of 45 s), so the AI did not have time to work its interval and spent fewer
  shots/reloads than the oracle. The fix: `local::App::local_endturn_seconds`
  reads `settings["endturn"]` from the same source as the oracle
  (`Preferences`, default 45; min 15 in real time, 45 in Turn Based), the
  window is fixed at the AI turn start (`LocalGame::ai_window_ticks` =
  `endturn × 60` ticks at the fixed 60-Hz step) and the turn is closed by the
  **timer**; `end_turn_retry_counter > 120` stays the fallback without the
  setting (`End Turn: None`) and the main Turn Based trigger, as in the oracle.
  The shots/ammo gate: `max_app/tests/ai_turn_timer.rs` (6) — the 15/45 s
  windows = 900/2700 ticks, the same shots/ammo over the same interval
  (2 shots, 2 rounds, 0 reloads — the `TANK` budget `rounds=2`), the AI acts
  after the 121st tick too. QA `ai-turn.qa` is moved to Simultaneous Moves, the
  `ai-turn-ai-timer` frame is added (00:30, 15 s of 45 s); the golden
  `ai-turn` is re-captured (4 references) — the frames are updated because the
  AI closes the turn by the endturn timer (1:1 oracle), not by a counter; the
  owner's 2026-11-25 decision. `combat-tb.qa` (Turn Based) — unchanged, 0
  drift. Details — `max-brh-docs/analysis/visual-1to1-status.md` §48.

- **An off/paused factory no longer spends RAW and does not advance the
  construction (economy).** The oracle: `cargo.cpp:88-95`
  (`Cargo_GetNetProduction`: spending only at `ORDER_BUILD` and
  `ORDER_STATE != UNIT_READY`), `unitinfo.cpp:2905` (`UnitInfo::UpdateProduction`
  — the same condition), `production_manager.cpp:677-711` (`ValidateIndustry`
  stops the construction on shortage), `game_manager.cpp:8076-8094`
  (`GameManager_SpawnNewUnits` advances the `build_time` of a paid
  construction). The root: the port stops the construction **without leaving**
  `ORDER_BUILD` — it sets `build_paused`; `ProductionManager::charge_units`
  decided the spending by the current optimization's pause list and did not
  look at the flag itself, while `spawn_units` advanced `build_time` with no
  order check at all: an off (`ORDER_POWER_OFF`) or dequeued factory released
  a unit without payment, and an «orphaned» pause (a complex not in the team
  table) was paid for. The fix: the single predicate
  `production::is_construction_running` (`ORDER_BUILD`, not `UNIT_READY`, not
  `build_paused`, `build_time > 0`, a non-empty queue) — by it `charge_units`
  spends RAW from the complex, `spawn_units` advances the construction, and the
  UNIT panel draws the `USAGE` line (the condition was duplicated before). An
  off/paused factory pays nothing and releases no unit, the queue and
  `build_time` are kept; after unpausing the construction continues and pays
  again. **CRC/snapshot:** changes only in games where a factory was off or
  paused (the SAVE1 fixture has none — the reference digests did not move); the
  new test — `max_core/tests/construction_economy.rs::
  an_off_or_paused_factory_spends_no_raw_and_does_not_advance`.

- **Survey circles: a surveyed cell without a resource is marked again
  (visual).** The oracle: `survey.cpp:123-155` (`Survey_RenderMarkers` calls
  `Survey_RenderMarker` for **every** surveyed non-AIR cell), `survey.cpp:32-82`
  (`Survey_RenderMarker`: `resource_value = min(CargoMap & CARGO_MASK, 16)`, at
  `Gfx_ZoomLevel > 16` — `RAWMSK0/FUELMK0/GOLDMK0 + resource_value`, i.e.
  `*MK0` — the circle of an already surveyed cell; at `<= 16` — the small
  `SM*MK` and the early exit for `resource_value == 0`), `drawmap.cpp:1065`
  (`DrawMap_RenderSurveyDisplay`). The root:
  `max_render::map_render::render_resource_icons_into` skipped cells without a
  deposit (`entry.resource_type().filter(|_| entry.amount() > 0)`), so the
  overlay showed only the resource icons, and the «survey trail» on empty cells
  was absent. The fix: the marker is resolved by the survey mask, the family —
  by the cargo bits (`Gold` → `GOLDMK*`, `Fuel` → `FUELMK*`, otherwise
  `RAWMSK*`), the index — `min(amount, 16)`: an empty surveyed cell gets
  `*MK0` (the circle) at scale > 16 and nothing — at `<= 16`; the «mask first,
  then the resource» order as in C++. Presentation only. The golden frames
  `survey`, `survey-button`, `portrait`, `panels/panel-survey` are re-captured
  (0 drift); new tests — `max_app/tests/survey_circles.rs` (2 frame ones,
  require `MAX.RES`), `max_render::map_render::tests::a_surveyed_empty_cell_gets_the_circle_marker`.

- **`assert site=drawn` (the QA runner) checks the site rendering again.** The
  oracle: `unitinfogroup.cpp:59` (`UnitInfoGroup::IsRelevant` does not draw
  `ORDER_IDLE`). The root: the check «hid» the decal by clearing the team's
  visibility bit, but an own unit is always visible (`vision::presented_visible`
  returns `true` for the player's team — the `d62a8a7` behavior), so both
  frames matched and `production.qa` failed on `site=drawn` with the site
  drawn. The fix: the decal is hidden the way the oracle does it — by moving to
  `ORDER_IDLE` with the order/state restored; `qa_run production.qa` — PASS
  (1859 frames, 30 PNGs), the rest of the golden — PASS.

- **Loading into transport: the air transport did not take the unit on board
  (`ORDER_LOAD` was not issued).** The oracle: `airpath.cpp:281-283`
  (`AirPath::Execute` → `Paths_FinishMove`) and `airpath.cpp:408-456`
  (`Paths_FinishMove`: `UnitsManager_LoadUnit`, then the `AIRTRANS` branch —
  `parent` stands on the arrival cell, there is room in the bay →
  `SetOrder(ORDER_LOAD)`/`SetOrderState(ORDER_STATE_INIT)`),
  `units_manager.cpp:5027-5076` (`UnitsManager_LoadUnit`),
  `game_manager.cpp:6807-6842` (`CURSOR_LOAD` — the flight order with
  `parent = the passenger`), `units_manager.cpp:3092-3116`/`:4131-4179`
  (`ProcessOrderLoad`/`ProgressLoading`), `unitinfo.cpp:5161`
  (`ProcessLoading`), `access.cpp:1555` (`Access_GetUnit2`). The root: in the
  port `air_path_execute` on reaching the final cell immediately called
  `BlockedOnPathRequest` — `Paths_FinishMove` (and `UnitsManager_LoadUnit`)
  were not ported at all, so the air transport after the flight to the
  passenger stayed in `ORDER_AWAIT` with `parent = the passenger`, the
  passenger did not enter the bay: loading never started at any distance. The
  ground/sea transport loads through another branch (`ORDER_MOVE_TO_UNIT` →
  `ORDER_IDLE`/`ORDER_STATE_PREPARE_STORE` + compression →
  `UnitsManager_FinishUnitScaling`) — it worked. The fix: the port of
  `Paths_FinishMove` (`max_core::unit_order`: `paths_finish_move`),
  `UnitsManager_LoadUnit` (`load_unit`) and `access::get_unit2`; on the air
  transport's arrival with a passenger-`parent` on the cell and a free bay
  `ORDER_LOAD/INIT` is issued. **The behavior legally changes:** an aircraft
  that finished a move over its own landing pad/hangar now lands
  (`ORDER_LAND/INIT`) — before, the port simply stopped the unit. Tests:
  `unit_order::tests::air_transport_loads_passenger_on_arrival`,
  `unit_order::tests::air_unit_lands_on_landing_pad_after_move` and
  `max_app/tests/air_transport_load.rs` (the player path: the `load` item →
  the passenger click → the flight → loading). Validation: `cargo check
  --workspace`, `cargo test -p max_core -p max_app --no-default-features` —
  green; `qa_run move-input`/`cargo-full` + `qa_golden_check` — PASS (0 px).

- **The Windows PowerShell build scripts did not parse in PowerShell 5.1.**
  `pe-subsystem.ps1` and `build-windows-ui.ps1` were in UTF-8 **without BOM**,
  and Windows PowerShell 5.1 reads such a file as ANSI: the Cyrillic strings
  broke the parser (`Unexpected token`, `Missing closing '}'`), i.e. the PE
  check and the game build failed on the host before even starting. Both files
  are re-saved in UTF-8 **with BOM** (like the new
  `build-windows-console.ps1`); `pe-subsystem.ps1 -Expected 3` now works
  (rc=0).

- **Complex power: a factory does not start without power/life, buildings shut
  down on shortage, a shortage message on top.** The oracle: `cargo.cpp:70-138`
  (`Cargo_GetNetProduction`/`Cargo_ApplyUnitConsumption` — the factory spends
  raw+power+life from the pool), `unitinfo.cpp:2751-2794` (`StartBuilding`
  immediately spends `complex->material/power/workers` and calls
  `GameManager_OptimizeProduction`), `game_manager.cpp:2555-2584`,
  `production_manager.cpp:84-197` (active `POWERSTN`/`POWGEN`), `:481-562`
  (`OptimizePowerProduction`/`OptimizePowerConsumption`), `:642-664`
  (`CheckPowerNeed`: fuel), `:677-790` (`ValidateIndustry` and the shutdown
  order `RESEARCH` → `GREENHSE` → `COMMTWR` → constructions → `MININGST`),
  `:366-380` (`UpdateUnitLifeConsumption` — `HABITAT`), `:308-330/792-804`
  (`ComposeIndustryMessage`/`DrawResourceMessage`), `teamunits.cpp:170-175`
  (`OptimizeComplexes`), `game_manager.cpp:8183-8204` (`ProgressBuildState`).
  The port did not check `power`/`workers` at all before: a factory started and
  built without power, consumers did not shut down, there was no message. The
  new `max_core::power` (`optimize_complex`, `complex_totals`, `Shortage`,
  `IndustryOutcome`): the power/worker balance per complex, automatic
  producer on/off by demand and fuel, consumer shutdown in the C++ order (the
  generators recover by themselves; C++ itself does not re-enable shut-down
  consumers — only the player/AI), a construction pause instead of a queue
  loss. `ProductionManager::commit` checks the factory's first turn
  (`BuildError::NotEnoughPower/Fuel/Workers/Materials`) and keeps the queue;
  `progress`/`manage_economy` run the optimization, `GameState` accumulates
  `industry_message`, `App` shows it in `hud.hint` (the map top). Tests:
  `max_core/tests/power_economy.rs` (10: start without power/workers/raw, the
  shutdown order, pause/resume, the message, snapshot/CRC, determinism),
  `max_core/src/power.rs` (2), the `production`/`construction_economy`/
  `transfer` tests are updated for the complex power supply. QA:
  `production.qa`, `research.qa`, `research-help.qa` place
  `POWGEN`/`FDUMP`/`HABITAT`; the new QA command `complex fuel|gold N` (like
  `complex raw`), the golden `production`/`research`/`research-help` are
  regenerated (new buildings). Documentation:
  `max-brh-docs/architecture/client/game-mechanics.md` §3/§5,
  `max-brh-docs/analysis/visual-1to1-status.md` §42.
- **An aircraft built in AIRPLT stands ON the factory and is launched by the
  player's order.** The oracle: `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3489-3520`
  — the unit on the factory cell, `ORDER_IDLE`/`ORDER_STATE_STORE`,
  `scaler_adjust = 4`, `parent` — the factory, the factory's `parent` — the
  unit and `storage = 1`), `UnitsManager_Popup_InitFactories`/
  `Popup_PlaceNewUnit` (`units_manager.cpp:833-886` — a repeated factory click
  selects the finished unit), `GameManager_GetAirUnitCursor` +
  `GameManager_ManagePlayerAction` (`game_manager.cpp:5937-5962`, `:6918-6926`
  — `CURSOR_ACTIVATE` → `ORDER_ACTIVATE` to the factory),
  `UnitsManager_ActivateUnit` (`units_manager.cpp:3826-3913` — `--storage`,
  the parent removal, the next queue order start, the aircraft
  `ORDER_MOVE`/`INIT` + `ScaleUnit(EXPAND)` → takeoff; a ground unit — the
  click cell), `TaskActivate` (`taskactivate.cpp:65-201`) for the AI. The port
  used to spawn the unit into a neighboring cell, the factory immediately
  started the next order, and `ORDER_ACTIVATE` returned the former order. The
  new `unit_order::activate_unit`/`issue_factory_exit`/`activation_exit_cell`,
  `hud::build_activate_order`/`build_air_move_order` (aviation moves with the
  **08/P3** packet), `App::open_unit_menu` selects the finished unit,
  `TaskManager::find_task_for_unit` gives no tasks to an «in the bay» unit.
  Tests: `max_core/tests/production.rs` (`air_plant_*`,
  `repeated_build_keeps_producing_after_the_unit_is_launched`),
  `max_app/tests/airplant_launch.rs` (6). QA: `production.qa` +
  `assert factory-ready`/`unit-stored`, the `launch near|grid` command, the
  `factory-unit-ready`/`factory-unit-launched` frames.
- **Missiles fly a straight line in pixels, not by cells.** The oracle:
  `AirPath::Execute` (`airpath.cpp:175-295` — `m_step += m_delta`,
  `position = (m_step >> 16) + m_start`, `OffsetDrawZones`, `grid = pixel >> 6`,
  `Paths_DrawMissile`, `m_length`, `Paths_FinishMove`), `AirPath::AirPath`
  (`:46-62`), `Paths_GetMissilePath` (`units_manager.cpp:4759-4774`),
  `Paths_DrawMissile` (`:362-406`), `Paths_FinishMove` (`:408-420`). The port
  moved the projectile like a unit (a cell per tick by `DIRECTION_OFFSETS`),
  the trail was placed by cell centers. The new `unit_order::missile_path_execute`,
  the pixel `spawn_missile_trail`, `render::missile_pixel_anchor`. Tests:
  `unit_order` (`missile_flies_a_pixel_straight_line`,
  `missile_trail_particles_lie_on_the_line`,
  `missile_impact_uses_the_engine_cell_and_destroys_the_round`). QA: the new
  `missile-line.qa` + golden, `assert missile-line`, the `wait firing` command.
- **The X-FER arrow shows the transfer direction (from the source to the
  receiver).** The oracle: `TransferMenu::UpdateIndicators`
  (`transfermenu.cpp:94-96` — `button_arrow->SetRestState(total >= 0)`),
  `Button(XFRLFARO, XFRRTARO, …)` (`:239` — `up` = left, `down` = right),
  `win_set_button_rest_state` (`button.c:1022` — `rest_down` draws `down`). The
  port drew the opposite. `TransferMenu::arrow_points_right()` + the test
  `arrow_points_from_source_to_target`; the golden `xfer/` is regenerated.
- **Shot, hit and explosion sounds (the unit's gun, the explosion).** The
  oracle: `UnitInfo::PrepareFire` (`unitinfo.cpp:4725` — `SFX_TYPE_FIRE`),
  `UnitsManager_StartExplosion` (`units_manager.cpp:3922/3929` —
  `SFX_TYPE_HIT`/`SFX_TYPE_EXPLOAD`), `SoundManager::PlaySfx`
  (`sound_manager.cpp:413-490` — `volume / 100`), `ParseSoundEffects`
  (`units.cpp:228-290` — `units[TOKEN].sound_effects`, otherwise
  `default_sound_effects`; the explosions `LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/
  `BLDEXPLD`/`HITEXPLD` — `GEN_XPLD`, `TANK` — `TANK14/15/16`). The simulation
  accumulates `UnitSound` (`GameState::take_unit_sounds`, not in CRC), the
  client takes the tag from `data/unit_sfx.json` (the `tools/gen_unit_sfx.py`
  generator) and plays it through `AudioPlayer::play_gain`
  (`AudioBackend::play_scaled`, gain `volume/100`); the switch —
  `Preferences::disable_fx`. Tests: `max_app/tests/unit_sounds.rs` (5, a player
  mock), `audio.rs`, `sfx.rs`.
- **Complexes and connectors are ported 1:1 — the factory sees the base's raw
  materials again (the AWAC completes).** The oracle:
  `UnitsManager_UpdateConnectors` (`units_manager.cpp:2051-2225`),
  `UnitInfo::AttachComplex`/`AttachToPrimaryComplex`/`TestConnections`/
  `GetFirstUntestedConnection`/`DetachComplex` (`unitinfo.cpp:1978-2313`),
  `UnitsManager_RemoveConnections` (`units_manager.cpp:1556-1709`),
  `Access_GetTeamBuilding` (`access.cpp:2157`), `Complex::Grow/Shrink`/
  `GetCargoInfo` (`complex.cpp:136-215`). The new module `max_core/src/complex.rs`:
  the eight `CONNECTOR_*` directions are set to self and to the neighbor (for
  `CONNECTOR_UNIT`/`STANDALONE` — the «left/top» pair, as in C++),
  `AttachToPrimaryComplex` merges the whole connected subgraph into the complex
  with the smallest id, `DetachComplex` on building destruction/transfer splits
  the graph into connected groups (the temporary attachment of the detached
  building — as in C++), `RemoveConnections` clears the paired bits at the
  neighbors. The complex capacity/stock — the sum of the connected
  `ADUMP`/`FDUMP`/`GOLDSM`/mine storages (`Complex::GetCargoInfo`), the x-fer
  and `Complex::Transfer` work over the common pool. The merge happens at
  building spawn/reveal (`spawn_unit`, `ORDER_AWAIT_SCALING`/`EXPAND`) and on
  entering a new order — like `UnitsManager_UpdateConnectors` in C++.
  `GameState::snapshot_bytes` (and the `state_digest` CRC) now include
  `UnitInfo::complex` and `TeamUnits::complexes` (id,
  material/fuel/gold/power/workers/buildings), so determinism catches a complex
  collapse too.
- **The factory economy — the materials of ITS complex, not the whole team.**
  The oracle: `Cargo_GetNetProduction` (`cargo.cpp:70-130`,
  `Cargo_ApplyUnitConsumption`: `raw = Cargo_GetRawConsumptionRate(type,
  GetMaxAllowedBuildRate())`, fuel/power/life by rates, `gold = 0`),
  `UnitInfo::StartBuilding` (`unitinfo.cpp:2757`),
  `ProductionManager::ValidateIndustry` (`production_manager.cpp:673-707`).
  `production::complex_raw_materials`/`spend_complex_raw_materials` spend the
  rate from the storages of the complex's members in the
  `UnitsManager_StationaryUnits` order; a foreign storage (without connectors)
  is not paid by the factory — even if the team has raw materials. Along the
  way `spawn_unit` repeats `UnitsManager_DeployUnit` (`units_manager.cpp:2382-2384`):
  a new unit's storage is empty (except the `GAME_STATE_12_DEPLOYING_UNITS`
  phase), so a just-built `ADUMP` does not appear full. The former «rate from
  the team's common storage» binding (`team_raw_materials`) is removed. Tests:
  `max_core/tests/production.rs` (`awac_completes_from_the_merged_complex_pot`),
  `construction_economy.rs`
  (`factory_pays_the_connected_complex_materials...`,
  `factory_without_connected_storage_pauses...`), `transfer.rs`
  (`xfer_takes_materials_from_the_whole_connected_complex`), `complex.rs`.
- **A builder cannot be moved without an explicit cancel — as in C++.** The
  oracle: `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829-5935`: for
  `BUILD_IN_PROGRESS` — `CURSOR_UNIT_NO_GO`, no movement order is created),
  `UnitsManager_Popup_OnClick_BuildStop` → `ORDER_BUILD`/`BUILD_CANCEL` →
  `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231`). The «auto-cancel on
  moving away» rollback from 2de7085: `cancel_build_for_new_order` is removed
  from packets 08/38 and `GameState::set_order`; RMB during construction in
  `ui.rs` issues no order but prints «Cannot move while building … use stop»
  (quoted UI, EN). The cancel — only the popup `stop` (a mobile builder —
  `AWAIT`, the site is removed; a factory — `HALT_BUILDING`, the order lives
  and continues with the `start` item). A finished site
  (`ORDER_STATE_UNIT_READY`) is untouched: leaving by order (A1). Tests:
  `max_core/tests/builder_cancel.rs` (`move/packet 08/38 do not cancel`,
  `explicit_stop_cancels_the_build`), `max_app/tests/build_lifecycle_interactive.rs`
  (`right_click_while_building_is_no_go_and_keeps_the_site`), QA
  `build-cancel.qa` is rewritten to `move near refused` + `stop`.
- **QA/references:** `production.qa` now builds ADUMP next to the workshop and
  the mine (cell (30,21)) and puts 60 raw into the common pool via
  `complex raw` (`Complex::Transfer`; the QA command now distributes the
  difference over the storages), so the Infantry is really released from the
  complex's materials. `build-cancel.qa` — NO_GO + an explicit `stop`; the
  references `golden/production/factory-work-*`, `production-done`,
  `golden/build-cancel/*` (4 frames), `golden/xfer/menu|selected|set` are
  re-captured. `production.qa` and `xfer.qa` check the complex's common pool:
  `xfer.qa` adds `spawn at 29 22 ADump` next to the mine and `complex raw 100`
  (the storage gets 50 from the common stock), the `spawn at X Y NAME` QA
  command appeared for the exact placement.

- **Factories produce: they pay with the base's materials, not the team's
  gold.** The oracle — `Cargo_GetRawConsumptionRate` (`cargo.cpp:140`),
  `UnitInfo::StartBuilding` (`unitinfo.cpp:2757`: `complex->material -= rate`),
  `Cargo_GetNetProduction` (`cargo.cpp:88-95`: the same rate in the balance
  every turn), `ProductionManager::ValidateIndustry`
  (`production_manager.cpp:673-707`), `GameManager_SpawnNewUnits`
  (`game_manager.cpp:8076-8094`), the factory queue — `FactoryBuildMenu::Build`
  (`buildmenu.cpp:1171-1203`). After the «a mobile builder pays with raw,
  factories with gold» edit (011629f) the factory stopped forever as soon as
  the player spent credits on mobilization (the usual case): C++ takes no gold
  for production. Now `production::team_raw_materials`/
  `spend_team_raw_materials` spend the rate from the raw storages of the
  stationary buildings (the complex materials in C++; the port's complexes do
  not merge by connectors — the known §20 limitation), a shortage —
  `PausedNoMaterials` without an order loss, `build_time` does not advance; no
  gold is spent. Tests: `max_core/tests/production.rs` (28),
  `construction_economy.rs` (6); QA `production.qa` asserts that after the
  infantry release the gold did not change and the mine's materials are in
  place.
- **A working factory's animation — as in the original: the body is static, the
  palette cycles blink.** The intermediate frame cycle
  `WORKING_BUILDING_ANIM_FRAME_SECONDS = 1/30` is removed (the factory
  «jittered» 30 times faster than the original). C++ `UnitInfo::StartBuilding`
  (`unitinfo.cpp:2789`) keeps `image_base + 1`, `SpawnNewUnit`/`CancelBuilding`
  — `image_base` (`unitinfo.cpp:3507/4246`); `TRAINHAL`/`LIGHTPLT`/`LANDPLT`/
  `AIRPLT` in `MAX.RES` have exactly two body frames, and the visible blinking
  comes from the palette cycles `World::InitColorCycles` (`world.cpp:542`) — the
  `+1` frame uses the slots 9–12 (9 fps), 13–16 (6), 17–20 (9), 21–24 (6),
  25–30 (2). The DOS capture (`max-original-dasm/formats/unit-animation.md`
  §7.2/§7.3) confirms: the building body does not page over time. Tests:
  `max_app/tests/building_animation.rs` (5, the 1 s period = 9/6/9/6/2/6/8/8/
  10/6/6 steps, over 1/30 s the frame does not change), `building_frames.rs`
  (9); QA `production.qa` (`factory-work-a/b`) + the reference.
- **COLORS draws the team color (red/green/blue/gray), not the derelict.** The
  oracle — `DrawMap_RenderUnitDisplays` (`drawmap.cpp:581-598`): the frame
  color by the `HASH_TEAM_*` bits in `unit->flags`; `UnitInfo::UnitInfo`
  (`unitinfo.cpp:179`) adds `team_units->hash_team_id` (`resource_manager.cpp:969-981`:
  RED 0x2000, GREEN 0x1000, BLUE 0x800, GRAY 0x400); the frame itself —
  `DrawMap_RenderColorsDisplay` (`drawmap.cpp:511`), only for
  `!(flags & STATIONARY)`. The port did not set these bits, so all frames were
  the derelict color 0xA9. Now `overlays::team_color_index` repeats the same
  slot→color mapping; the save bits are honored directly, stationary buildings
  are skipped. `team_clan` in C++ has nothing to do with the frame color (it
  sets the mine's clan frames, `unitinfo.cpp:282`). Tests:
  `max_app/tests/overlay_colors.rs` (2, frame-wise: 4 different frames + the
  derelict), `max_core` — the `hash_team_id` correspondence to the C++
  constants; QA `panels.qa` + the updated references
  `golden/panels/panel-colors.png`, `panels-combined.png`.
- **Construction: the resource no longer goes negative, the constructor
  finishes.** The oracle — `Cargo_GetRawConsumptionRate` (`cargo.cpp:140`),
  `BuildMenu_GetMaxPossibleBuildRate`/`MobileBuildMenu::Build`
  (`buildmenu.cpp:729/903`), `UnitInfo::UpdateProduction`
  (`unitinfo.cpp:2904-2915`), `GameManager_SpawnNewUnits`
  (`game_manager.cpp:8076-8094`). A mobile builder pays with **raw from the
  storage** (not the team's gold), the spending happens only at
  `storage >= rate`, an unpaid turn — `PausedNoResources` without `build_time`
  movement (the new transient `UnitInfo::build_paused`, outside save/CRC); the
  completion — exactly `build_time <= build_rate`; `commit` repeats the
  `_(c529)` refusal (`BuildError::NotEnoughMaterials`). Tests:
  `max_core/tests/construction_economy.rs` (6).
- **Rubble after a ground unit's death.** The port of `UnitsManager_BuildClearing`
  (`units_manager.cpp:3646-3805`): `access::build_clearing` creates `SMLRUBLE`
  behind a unit and `LRGRUBLE` behind a building (the cargo —
  `GetNormalRateBuildCost()/2` + `storage` raw, the frame from
  `Randomizer_Generate`), leaves no rubble for the infantry/infiltrator, for
  mines, on water and on removal (`mode = false`). The call — from
  `UnitsManager_ProgressExplosion` (`units_manager.cpp:4021`) in the middle of
  the animation. The bulldozer clearing — the port of the `BULLDOZR` branch of
  `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3441-3487`): the rubble is removed,
  the cargo goes to the bulldozer. Tests: `max_core/tests/rubble.rs` (7).
- **3×3 buttons: caption centering and each button's behavior.**
  `Button::SetCaption` (`button.cpp:412-449`) centers the text in
  `width - x`/`height - y` — the port centered it in the full rectangle (the
  captions shifted 1-2 px). The `GameManager_MenuItemLabelOffsets` offset table
  (`game_manager.cpp:275-278`) and the `Text_TextLine` formula (`text.cpp:772`)
  are now 1:1 (`PanelButton::caption_offset`/`caption_position`). The new
  `max_app/src/overlays.rs` module draws all the layers: GRID (the grid in the
  surface color, `drawmap.cpp:922/956`), COLORS (the team frame, `:581`),
  STATUS (the `IL_DSBLD`/`IL_SPEED`/`IL_SHOTS` icons, `:444`), HITS/AMMO (the
  bars, `:605-669`), RANGE/SCAN (the circles, `game_manager.cpp:933-960`),
  NAMES (`drawmap.cpp:747`); SURVEY stays the resource icons. Tests:
  `panels.rs` (+2), `overlays.rs` (+3), QA `panels.qa` + `golden/panels`.
- **The cursor table 1:1.** `cursor::window_cursor` — a full port of
  `GameManager_GetWindowCursor` (`game_manager.cpp:4215-4564`) with
  `GetBuilderUnitCursor` (`:5829`), `GetAirUnitCursor` (`:5937`),
  `GetUnitActionCursor` (`:5976`) and `GetMilitaryCursor` (`:6150`): X-FER
  (`FRND_XFR`), repair (`FRND_FIX`), reload (`PTR_RLD`), load (`FRND_LOD`,
  including `DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`), `PTR_FTRG`, `WAY_PTR`,
  `ACTVTPTR`, `DISBLPTR`/`STEALPTR`. The mode comes from `HudState::cursor_mode`
  (the port of `UnitInfo::cursor`), `HudState::shift_pressed` is added
  (`GameManager_IsShiftKeyPressed`). `CURSOR_MAP` on the map is no longer
  selected — the oracle has no such branch. Tests:
  `max_app/tests/cursor_table.rs` (12).

### Added

- **B4/B5: the Preferences really take effect (1:1 with C++).** Before they
  were only saved:
  * `click_scroll`/`quick_scroll` — the new `max_app/src/scroll.rs` module: the
    `WINDOW_SCROLL_*` windows (`window_manager.cpp:90-101`) and
    `GameManager_SetGridOffset`/`ScrollMainMapView` (`game_manager.cpp:6351`,
    `:1652`); the camera step = `quick_scroll` screen pixels per 30-Hz frame,
    the panel buttons take priority over the scroll; in game and in the network
    frame;
  * `fast_movement` — the sprite speed ×2 (`UnitInfo::Move`,
    `unitinfo.cpp:1742`); `follow_unit` — the camera after the selected unit
    (`UnitInfo::FollowUnit`, `unitinfo.cpp:3597`);
  * `auto_select` — after an order/construction finishes the next unit is
    selected (`GameManager_AutoSelectNext`/`SelectNextUnit`,
    `game_manager.cpp:1779/1544`, `Access_IsValidNextUnit`); in a network game
    the hook in `App::tick`;
  * `enemy_halt` — simulation: `GameState::enemy_halt`,
    `access::target_class` and `UnitEventEmergencyStop` from
    `Access_UpdateMapStatus` (`access.cpp:827`);
  * `Turn Time`/`End Turn Time` from Preferences are read at the turn start
    (`GameManager_UpdateGui`, `game_manager.cpp:2416-2476`), the game start
    syncs them with the settings screen, the save writes the current ones;
  * `Player Name` — the team name from `menu.cpp:1944`, in-game `PREFSPIC`
    edits the current team's name (`optionsmenu.cpp:177/552`) and it is
    immediately visible in the HUD journal, on the victory screen and in V70
    (team names — `MXLS` v4).
  Tests: `max_app/tests/preferences_behavior.rs` (8),
  `max_core/tests/enemy_halt.rs` (4), `scroll` (9). QA: `preferences.qa` —
  `prefs set/toggle` for all settings, `prefs-text`,
  `assert prefs-value NAME>=N`; the new frame
  `golden/preferences/prefs-b4-settings.png`. Details — §34
  `max-brh-docs/analysis/visual-1to1-status.md`.
- **B1: the remaining unit-menu items — 1:1 with the C++ oracle.** `attack` is
  now the `targeting_mode` toggle (`units_manager.cpp:617`): aiming,
  `CURSOR_ENEMY` and firing at an empty cell in range
  (`GameManager_SetUnitOrder`, `game_manager.cpp:6360` → `ORDER_FIRE`). `load`
  — cursor mode 7 (`:1011`, `GameManager_ProcessMouse` CURSOR_LOAD `:6807`):
  `ORDER_MOVE_TO_UNIT` goes to the passenger, `ORDER_LAND`/`INIT` with
  `parent` — in the transport's cell. `disable`/`steal` — modes 9/8
  (`:921/910`) with `ORDER_AWAIT_DISABLE/STEAL_UNIT` and `stealth_dice_roll`;
  the port of `UnitsManager_IsValidStealthTarget` (`:1370`). The bulldozer:
  `Access_GetRemovableRubble` + `ORDER_CLEAR` (parent, `build_time` 4/1).
  Building `remove` — the port of `UnitsManager_SelfDestructMenu` (`:292`):
  `SELFDSTR`, `Arm`/`Cancel`, the `SLFDOPN1..6` frames, `OK` →
  `ORDER_EXPLODE`. `Upg. All` — `UnitsManager_Popup_OnClick_UpgradeAll`
  (`:414`): the complex materials, `ORDER_UPGRADE`/`EXECUTING_ORDER` with
  `parent = self`, the messages with the Roman mark. Still disabled with
  reasons: `activate` (`RepairShopMenu` is not ported) and the master builder.
- **B2: Help paging 1:1.** The `?`/`Help` button enables the help mode
  (`HelpMenu_Menu`, `helpmenu.cpp:315`): `CURSOR_HELP`, a click on an element →
  `HelpMenu_ScaleCursor` (`:412-471`) and `Help::GetEntry` (`help.cpp:140`) →
  the window shows **one** `help.json` entry (not the whole section). Scroll,
  `Keys`, `Done`, the mode return on `Esc` — as in C++; the QA commands
  `help entry NAME`, `help click X Y`, `help close`, `assert help-entry` are
  added.
- **B3: the engineer's site cursor.** `GameManager_GetBuilderUnitCursor` for
  `ENGINEER` (`game_manager.cpp:5854-5909`): a 1×1 tape in the cursor cell,
  only in the builder's row/column; the `Path` button (`BLDPTH_U`,
  `buildmenu.cpp:836`, `event_click_path_build`) in the engineer's `BuildMenu`;
  `BuildMenuAction::PathBuild` → the `ORDER_STATE_SELECT_SITE` site choice.
- **D1: menu/popup/construction/transport sounds.** The `sfx.rs` module:
  `KCARG0`, `NDONE0`, `NCANC0`, `MBUTT0`, `NHELP0`, `NHUMN0/NCOMP0/NNONE0/NCLAN0`,
  `V_M049` (site placement), `V_M210/V_M085/V_M224` (repair/refuel/transfer)
  and `GameManager_PlayUnitStatusVoice` (`game_manager.cpp:7943`) with
  `V_M093`. The `App::play_sfx` queue is played by `main.rs` through
  `AudioPlayer` with `disable_fx`/`disable_voice` and the volumes respected.
- **D3: `Alt+P` — pause/settings in game.** `PauseMenu_Menu` (`menu.cpp:1747`)
  → `DialogMenu` (`dialogmenu.cpp:148-204`): the `HELPFRAM` window, «Game
  Paused. Click OK to continue.» (`_(f9bb)`) (quoted UI, EN), `OK`/`Enter`/
  `Esc`; the local game's ticks and timer stand while the dialog is open.
  `Alt` now reaches the UI (`WindowKey::Alt` through the SDL `keymod` →
  `Key::Alt`).
- **QA/golden:** `unit-menu.qa` (the new items, `spawn`, `selfdestruct`,
  `cursor=…`, `targeting=…`), `research-help.qa` (the help mode + an entry by
  click), `preferences.qa` (`PREFS_MENU_SETUP` through the mode, `Alt+P`);
  `golden/research-help/*`, `golden/unit-menu/*` are re-captured,
  `unit-menu-targeting/load/infiltrator`, `self-destruct-arm/armed`,
  `pause-dialog`, `help-options-playmode` are added.

- **A4: the builder stays in the CENTER of the tape after completion.**
  `SpawnNewUnit` (`unitinfo.cpp:3440-3592`) does not move the builder's pixel
  `x`/`y`: the `PositionInTape` shift (+32 px to the 2×2 center) is removed
  only in `TAPE_POSITIONING_DEINIT`/`LEAVE`, i.e. by the player's order. The
  port (`max_app/src/buildsite.rs::tape_center_offset`) returned `0` for
  `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` and «pushed» the sprite into the tape
  corner — now the same `(±32, ±32)` is there. Also `ORDER_ACTIVATE`/
  `ORDER_STATE_IN_TRANSITION` (the frame between the player's click and the
  processing tick) stays centered: C++ has not changed `x`/`y` yet. Tests:
  `tests/app.rs::the_builder_stays_in_the_tape_centre_after_completion` (the
  frame: the builder marker in the tape center and **not** in the cell corner),
  `buildsite::tests::tape_center_offset_keeps_the_builder_on_the_tape_while_waiting`
  (`BUILD_IN_PROGRESS`/`UNIT_READY`/`IN_TRANSITION`).
- **A5: the `BLDMRK1..5` «cells with a symbol» markers — exactly the C++
  ring.** Cross-checked with `DrawMap_RenderBuildMarker` (`drawmap.cpp:353-390`)
  and `DrawMap_RedrawUnit` (`:304-337`): the start
  `(parent.x − 1, parent.y + 1)`, for `BUILDING` `+1` on `y`, then N/E/S/W
  with `limit = 3` cumulative steps, the `Access_IsAccessible(… SameClassBlocks)`
  filter — 12 cells around the 2×2, **not** the site's own cells; the `BLDMRK*`
  picture 62×62 (hotspot 31,31) in the cell center (`DrawMap_Callback2`,
  `:339-351`); the frame changes every three map draws
  (`DrawMap_BuildMMarkDelayCounter`, 5 frames). The port already drew this
  ring; the exact test
  `tests/app.rs::build_marker_cells_are_the_cpp_ring_around_a_two_by_two_site`
  is added (the cell set = the ring, no site cell is marked, the marker count =
  the cell count) and `assert build-center=yes` in `production.qa`. In the
  fullscreen fallback frame the markers are drawn now too (before — only in the
  windowed mode).
- **A6: the resource icons — only surveyed cells, only SURVEY/the scout and
  ABOVE buildings.** The port of `Survey_SurveyArea` (`survey.cpp:84-121`):
  `Access_UpdateMapStatus` (`access.cpp:762-768`) on adding coverage for
  `SURVEYOR`/`MINELAYR`/`SEAMNLYR`/`COMMANDO` walks 3×3 (`grid ± 1`), skips
  `AIR` and the **scout** sets the team bit in `ResourceManager_CargoMap`
  (`hash_team_id`, `RED = 0x2000`). The knowledge is cumulative (`|=`) and
  **enters the state** (snapshot/CRC/save) — determinism is kept. The bit
  correspondence is fixed: `HASH_TEAM_RED = 0x2000` (bit 13), `GREEN = 0x1000`,
  `BLUE = 0x0800`, `GRAY = 0x0400` — before, `ResourceMapEntry::is_visible_to`
  counted the bits in the reverse order. The rendering
  (`GameManager_RenderSurveyIndicator`, `game_manager.cpp:991-995`) turns on
  only by the SURVEY button or a selected scout
  (`Access_IsSurveyorOverlayActive`, `access.cpp:341`), the mask —
  `CargoMap & hash_team_id` (`Survey_RenderMarkers`, `survey.cpp:137-151`), and
  it goes **after** the units (`DrawMap_RenderUnits` →
  `RenderSurveyIndicator`), so the icons lie above the buildings. Tests:
  `max_core/tests/survey.rs` (5 tests: 3×3 for the own team, `AIR`, the
  accumulation, only `SURVEYOR`, the state/determinism, `ORDER_DISABLE`),
  `tests/app.rs::resource_icons_are_survey_knowledge_only_and_above_buildings`
  (the frame: without the overlay 0 icons; the scout → only the surveyed cell;
  SURVEY → the same mask; the cell pixels change ⇒ the icon is above the
  building); QA `visual-screens.qa` (`assert survey-overlay=yes/no`,
  `assert resource-icons>=1`, the `survey`, `survey-button` frames).
- **A7: the RADAR animation after completion.** `RADAR` (like the turrets and
  mines) is born in `ORDER_SENTRY` (`units_manager.cpp:2412-2421`), and
  `SpawnNewUnit` moves the building to `ORDER_IDLE`/`BUILDING_READY` through
  `SetNewOrderInt` (`unitinfo.cpp:3581` + `units_manager.cpp:1969-1975`), which
  keeps `prior_orders = ORDER_SENTRY`. After the builder leaves `BuildingReady`
  does `RestoreOrders` (`units_manager.cpp:4240`, `unitinfo.cpp:3783`) → again
  `ORDER_SENTRY`, and `ProcessOrderSentry` pages the 16 `D_RADAR` frames
  (`image_base = 0`, `image_count = 16`). The port hard-wrote
  `prior_orders = AWAIT`, so a built radar froze in `ORDER_AWAIT` — «the radar
  animation is broken». Now the prior is taken from `set_new_order_int`; the
  frame is computed as `image_base + (angle + step) % image_count` (C++ resets
  to `image_base`, not `image_base + angle`). Tests:
  `max_core/tests/production.rs::a_built_radar_restores_its_sentry_order`,
  `tests/app.rs::a_built_radar_keeps_rotating_its_sixteen_frames` (the frame:
  after completion and the builder's exit 16 `dt = 1/30` steps give another
  frame, a full rotation, and `dt = 0` returns the initial one — the golden are
  deterministic).
- **A8: the selected-unit indicator on the map
  (`GameManager_DrawUnitSelector`).** The port of `game_manager.cpp:744-836`
  and the call from `DrawMap_RenderUnit` (`drawmap.cpp:813-833`): three nested
  corner frames (`double_marker = true`), `size1` 32/16, `size2` 128/64, the
  «half-size» 64/32 in world pixels, the color — `GameManager_MarkerColor`
  (`0xFF`/`0x00`) with the `color ^= 0xFF` alternation; blinking every
  `TIMER_FPS_TO_MS(24) * 5 = 210 ms` (`game_manager.cpp:1189-1192`). For
  buildings (2×2) the corners are twice as long, as in C++. `dt = 0`
  (QA/headless) gives `0xFF`. Tests:
  `tests/app.rs::the_selected_unit_gets_the_cpp_corner_selector_and_it_blinks`
  (the frame: the corner pixels, the color change after 210 ms, the selection
  removal), `assert unit-selector=yes` in `production.qa`/`visual-screens.qa`.
- **The common parity edits found by these items.** `UnitInfo::new` now, like
  the C++ constructor (`unitinfo.cpp:201-204`), is born in
  `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER` (was `…/INIT`), therefore
  `RestoreOrders` returns the building to `AWAIT`/`EXECUTING_ORDER`; the
  `tools/sim_vectors` vectors are regenerated (`main.cpp`: `state`/
  `prior_state` = 1). `NewGameReport::resources_crc` is computed right after
  the map generation — before the scouts land, so as not to mix the generation
  with the accumulated knowledge. QA: the new checks
  `assert resource-icons[OP]N`, `assert survey-overlay=yes|no`,
  `assert unit-selector=yes|no`; the golden is re-captured consciously
  (`visual-screens`, `production`, `move-input`, `unit-menu`, `xfer`,
  `upgrade`, `allocate`, `research-help`, `mine-selected`/`portrait` + the new
  `survey`, `survey-button`), the repeated cross-check — 0 drift.
- **A1: the builder leaves the finished site only by the player's order.** The
  «auto-exit» (`TaskActivate`/`ActivateEngineer`, which the port called itself
  in `UnitsManager_ProcessOrderBuild`/`UNIT_READY`) is removed. Now exactly as
  `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3440-3592`): the building stands on
  the tape cell in `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` and is not drawn
  (`UnitInfoGroup::IsRelevant`), the builder stays in `ORDER_BUILD`/
  `ORDER_STATE_UNIT_READY` on the site (`ProcessOrderBuild`/`UNIT_READY` only
  animates), the tape/cones/slab stay in place. The exit is ordered by **the
  player** with a cell click — `game_manager.cpp:6879-6890`: `move_to_grid` =
  the click cell, `UnitsManager_SetNewOrder(ORDER_ACTIVATE,
  ORDER_STATE_IN_TRANSITION)` (packet 08/P3, `hud::build_builder_exit_order`);
  then `PositionInTape` DEINIT/LEAVE (the turn + 4×8 px), `ActivateEngineer`
  (the tape/cones are removed), `ORDER_MOVE`; `UnitsManager_BuildingReady`
  reveals the building (`ScaleUnit(EXPAND)`) when the builder left the 2×2
  bounds — the slab (`remove_slabs = false`) stays the foundation. The AI does
  the same with the task `TaskCreateBuilding::Activate` → `TaskActivate`
  (`taskactivate.cpp:104`, `unit_order::issue_builder_exit`), so the solo AI
  does not hang. Bonus: the blinking `BLDMRK1..5` markers
  (`DrawMap_RenderBuildMarker`/`DrawMap_RedrawUnit`) around the site — the very
  «cell with a symbol» from the `_(276c)` hint. QA `production.qa` (steps:
  completion → the builder waits → `move near` by the player →
  `assert unit-order=activate` → the exit → the building), `research.qa`/
  `research-help.qa`; the tests `max_core/tests/production.rs` (30 ticks
  without an order reveal nothing), `max_core/tests/ai_p6.rs` (the AI issues
  `ORDER_ACTIVATE` and the building appears), `max_app/tests/app.rs` (the
  frame with the markers).
- **A2: the turn timer 1:1 (`GameManager_DrawTurnTimer`).** The panel shows
  the **turn time left** in the `WINDOW_TURN_TIMER_DISPLAY` window
  (534,2…594,22, the `TIMER` resource 61×21), `FONT5`, the format
  `"%2.2i:%2.2i"` (minutes:seconds with leading zeros), centered on both axes
  (`Text_TextBox` with `horizontal_align`/`vertical_align = true`), the color
  `0xA2`, and at `turn_time <= 20` — `COLOR_RED` (`0x01`); zero (the timer off)
  is red too. The digit geometry is cross-checked with a DOS-original frame:
  «01:41» occupies x 551…575, y 9…15 — matches pixel by pixel. The value did
  not reach the panel at all before (`PanelState::timer_seconds` was a dead
  field, always «00:00»); now `App::turn_timer_seconds()` returns
  `GameManager_TurnTimerValue` of the local game (`ceil`), and the computer's
  turn starts from `settings["endturn"]`, but no less than 45 s
  (`game_manager.cpp:2426-2475`) and ticks too. The tests `panels::tests`
  (format/color/geometry), `app.rs`
  (`chrome_timer_shows_the_turn_timer_value_with_the_cpp_colors`).
- **A3: the End Turn button — the pressed look and the active team's color.**
  As `GameManager_MenuClickEndTurnButton` (`game_manager.cpp:3977`) +
  `GameManager_UpdateGui`: on a human turn (`TEAM_TYPE_PLAYER`) the button is
  unpressed (`ENDTRN_U`) with the caption `FontColor(0xA0, 0xA2, 0xE6)`; on a
  computer turn (`TEAM_TYPE_COMPUTER`) — pressed (`SetRestState(true)`) with
  the resource `R_ENDT_D/G_ENDT_D/B_ENDT_D/W_ENDT_D` (`CopyDown(R_ENDT_D +
  team)`) and the caption «End Turn» in the team color `FontColor(team + 1,
  team + 1, 0x3F)` (`game_manager.cpp:7860-7883`, GRAY `0xFF`). In hot-seat
  the button is unpressed for both humans. QA `ai-turn.qa` (my turn → the AI
  turn → the return; `assert endturn=normal|pressed`), golden `golden/ai-turn`;
  the tests `panels::tests` and `app.rs`
  (`chrome_end_turn_is_pressed_with_the_team_color_on_an_ai_turn`, three
  phases).

- **X-FER 1:1: `TransferMenu` + `ProcessOrderTransfer`.** The `x-fer` unit-menu
  item is no longer gray: for units with the `RAW..GOLD` cargo (order ≠
  `CLEAR`/`BUILD`) it enables `cursor = 3`
  (`UnitsManager_Popup_OnClick_Transfer`), and a click on an own unit goes to
  `GameManager_TransferCargo` — with the target replaced by the complex
  building with the needed storage (`GameManager_GetUnitWithCargoType`) and
  `SetParent`. The `XFERPIC` window 308×162 in the map area (249,160) — 1:1 per
  `transfermenu.cpp`: the unit icons/names, the source and target stock
  (`Complex::GetCargoInfo` for a foreign complex, otherwise
  `storage`/`ATTRIB_STORAGE`), `LimitedScrollbar` (`SMBRRAW/FUEL/GOLD`,
  `give_max/take_max`, a bar click and `±1`), the direction arrow,
  `Cancel`/`?`/`Done`, `Transfer_SETUP` on `?`. `Done`/`Enter` issues **08/P3**
  (`parent_unit`, `transfer_cargo`), `ProcessTransfer` moves
  materials/fuel/gold both ways: `TransferRaw/Fuel/Gold`, `Complex::Transfer`
  on `storage` shortage, `RestoreOrders`. `Esc`/a zero amount do not change the
  stocks; on close the cursor mode is dropped (as `~TransferMenu` →
  `MenuUnitSelect`). QA `xfer.qa` (1332 frames) + golden `golden/xfer`;
  `unit-menu-builder.png` is re-captured (x-fer green).
- **Complex storage accounting 1:1 (`ADUMP`/`FDUMP`/`GOLDSM`).**
  `UnitInfo::UpdateProduction` now distributes the complex stock over the
  storages: `storage = min(complex.material, ATTRIB_STORAGE)` and
  `complex.material -= storage` (the same for fuel/gold), so the mine output
  (`Access_UpdateResourcesTotal`) goes into `ADUMP` (50), `FDUMP` (50),
  `GOLDSM` (50) and the mine's own storage (25), instead of staying the complex
  cache. The excess over the capacity sum is lost on the next recount — as in
  C++; without a storage there is nowhere to keep fuel/gold. Also 1:1:
  `COMMTWR` (+5 gold), `GREENHSE` (`++storage`/`++team_points`), the mobile
  builder's raw (`Cargo_GetRawConsumptionRate`), `Resupply`/`Reload` through
  `Complex::Transfer(-1,0,0)`. The `max_core/tests/transfer.rs` tests (12
  with/without storage, the limit, overflow, determinism) + `xfer.qa`/
  `allocate.qa`.

- **The building builder's hint at the map top (C++
  `MessageManager_DrawMessage`).** A click on a builder in `ORDER_BUILD` shows
  the `MESSAGE_BOX_INFO` window above the map (`GameManager_UnitSelect` →
  `GameManager_DrawUnitStatusMessage` →
  `GameManager_DrawBuilderUnitStatusMessage`, `game_manager.cpp:7893/8038`):
  «Currently building: X.» / «Turns to completion: N.» (`_(ee24)`; the turns —
  `UnitInfo::GetTurnsToBuild`), «Was building X, with N turns …» (`_(cdf8)`)
  for a stopped construction, «Finished building X. To move the Y out of the
  construction site, …» (`_(276c)`) for `ORDER_STATE_UNIT_READY`, «Number of
  turns to clear site: N.» (`_(af4a)`) for the bulldozer (all quoted UI, EN).
  The background — the `MESSAGE_BOX_INFO` darkening table, the `FONT5` text
  with an outline, the word wrap (`MessageManager_WrapText`), the rectangle
  `(map.ulx, map.uly+10)`, the height `20 + 10·lines`; closed by a map click/a
  selection change (`MessageManager_ClearMessageBox`). QA:
  `assert hint=TEXT|none`, the `build-hint` frame.

- **The Preferences/Setup dialog 1:1 (C++ `OptionsMenu`, P8).** The port of
  `optionsmenu.cpp`: the `PREFSPIC` panel 400×422 at (120,29), the title
  `Setup`/`Preferences` (`FONT5`, `COLOR_GREEN`), the buttons
  `PRFDNE/PRFCAN/PRFHLP` (Done/Cancel/Help), the `window_uly` layout (the
  section +20, `ulx=25` +20, the label −7), the sliders `PRFSLIT`/`PRFSLIDE`,
  the checkboxes `UNCHKED`/`CHECKED`, the fields `PREFEDIT`/`PREFNAME`.
  Opening: the main menu's `Setup` item (`menu_setup_window`, `SETUPPIC`) and
  the game panel's `Preferences` button
  (`GameManager_MenuClickPreferencesButton`, `PREFSPIC`); the dialog is modal,
  `Done` saves, `Cancel` returns the snapshot, `?`/`Help` —
  `PREFS_MENU_SETUP`/`SETUP_MENU_SETUP`. Really effective: `effects` (the
  builder/`ANIMATED`/working-factory frames are static), `disable_fx` (the SFX
  sound on/off — `AudioPlayer`), `fx_sound_level` (the volume), `auto_save`
  (the slot-10 autosave). The remaining options (`click_scroll`,
  `quick_scroll`, `fast_movement`, `follow_unit`, `auto_select`, `enemy_halt`,
  `disable_music/voice/movie`, the Music/Voice/Video levels,
  `enhanced_graphics`, `host_address/port`, `Turn Time`/`End Turn Time`,
  `Player Name`) are saved but do not reach the game yet — marked in
  `max-brh-docs/analysis/visual-1to1-status.md` §27. Saving: `IniPreferences`
  (7 × `signed int`) into the V70 save (`SaveMeta::ini_preferences`, like
  `SaveLoad_Save`), reading on load (`SaveLoad_Load`), plus `preferences.ini`
  next to the saves. QA: `prefs open|toggle NAME|set NAME N|done|cancel|help`,
  `assert prefs=…`, `assert prefs-value NAME=N`, `prefs-effects/sound/audio`,
  the `preferences.qa` scenario, the golden `golden/preferences`; the
  unit/integration `preferences.rs` (9) and `tests/preferences.rs` (6).

### Fixed

- **Three divergences from the C++ oracle: builder removal, projectile trails,
  the firing flash.**
  * **The builder left, but the construction continued.** Any new order to a
    mobile builder (`ORDER_BUILD`, the site standing) now first removes the
    construction — the port of `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231`,
    the `!STATIONARY` branch) through `unit_order::cancel_build_for_new_order`:
    `build_list.Clear()`, `build_time = 0`, `Access_DestroyUtilities(grid,
    true, false, false, false)` (the tape, cones and slab; the
    road/rubble/connectors are untouched), `path = nullptr`,
    `ORDER_AWAIT`/`EXECUTING_ORDER`, the materials are not returned. Called
    from `GameState::set_order` (the AI/group/direct path) and from receiving
    packets 08/38 (the network), so the state matches on all peers; `prior`
    after the cancel — `AWAIT` (packet 08 carries the old `BUILD` in
    `prior_order`). Along the way the `Access_DestroyUtilities` flag set in the
    regular cancel (`ProcessOrderBuild`/`BUILD_CANCEL`,
    `ProcessOrderHaltBuilding`) is fixed: it was `true,true,true,true`, now the
    C++ `true,false,false,false`. The HUD prints «Build cancelled at (x, y)»
    (quoted UI, EN).
  * **The projectiles had no trail.** C++ `Paths_DrawMissile`
    (`airpath.cpp:362-406`) on each projectile transition to a new cell places
    three effect units in the **left** cell: `RKTSMOKE` for `ROCKET` (5
    `D_RKTSMOKE` frames) and `TRPBUBLE` for `TORPEDO` (3 `D_TRPBUBLE` frames),
    the flags from `SC_UNITS` (`EXPLODING|ANIMATED|MISSILE_UNIT`, the bubbles
    also `GROUND_COVER`), `ORDER_EXPLODE`/`DESTROY`;
    `UnitsManager_ProgressExplosion` pages the frame every two ticks and
    removes at `image_index_max` (4/2); `OffsetDrawZones` spreads the particles
    over 0/⅓/⅔ of the segment. The port — `unit_order::spawn_missile_trail`:
    three particles in the left cell, the spread is kept in the pixel `x/y`
    (the effects renderer takes them through `render::effect_pixel_anchor`),
    the visibility — like `InitStealthStatus` (the own team), so foreign trails
    are not drawn. The spawn does not depend on `GameManager_PlayerTeam` (a
    local UI field would split the client states, DESIGN §6.1) — in a solo game
    the result is 1:1.
  * **There was no firing flash.** C++ `UnitInfo::PrepareFire`
    (`unitinfo.cpp:4709-4747`) sets `firing_recoil_frames` (3; ×5 for
    `ANTIAIR`, ×2 for `SP_FLAK`/`FASTBOAT`; 8 for `COMMANDO`/`INFANTRY`) and
    draws the `firing_image_base` frame: for the turret
    `DrawSpriteTurretFrame(turret_angle + firing_image_base)`, for the body
    `DrawSpriteFrame(angle + firing_image_base)` (infantry — `104 + angle`,
    then `+8` per tick); `ProgressFire` (`:4824`) decrements the counter, for
    `ANTIAIR`/`SP_FLAK`/`FASTBOAT` switches the turret `±8`, at zero returns
    the normal frame. `max_app::render::{firing_body_frame_index,
    firing_turret_frame_index}` — the port of the `D_*` frame choice
    (`firing_image_base`/`firing_image_count`, already exported into
    `max-brh-assets/units` as `firing/`), wired into the common drawing point
    `draw_unit_sprites_with_animation`; the `dt = 0` golden-reference frames do
    not move.
  * Tests: `max_core/tests/builder_cancel.rs` (4: `set_order`, packets 38/08,
    the regular `stop`), `max_core/tests/turn_based_combat.rs` (+2: three
    particles per cell, the type/frames/removal/determinism),
    `max_app/tests/build_lifecycle_interactive.rs` (+1: the RMB removal in a
    live Turn Based game), `max_app/tests/unit_sprites.rs` (+1: the
    `firing_image_base` frames for `TANK`/`ARTILLRY`/`ANTIAIR`/`SP_FLAK`/
    `INFANTRY`). QA: `combat-tb.qa` — `assert firing=on`, `assert trail=on`,
    `assert unit-count RocketSmoke>=3`, the frames `combat-tb-trail`,
    `combat-tb-tank-fired`, `combat-tb-tank-restored`; the new
    `build-cancel.qa` (3 frames); the new asserts `firing`, `building`,
    `trail`, `unit-count NAME<op>N`. The golden `combat-tb` is regenerated
    (11 frames), the new `golden/build-cancel` (3). Details — §37
    `max-brh-docs/analysis/visual-1to1-status.md`.
- **Turn Based: the AI-turn hang after a shot/unit death (three oracle ports)
  and the real projectile/explosion animation.**
  * **The projectile stayed in `ORDER_MOVE` forever.** `UnitInfo::PrepareFire`
    creates `ROCKET`/`TORPEDO`/`ALNMISSL` as a unit with `speed = 0` from
    `SC_ATTRI` (an effect, not a machine). C++ `AirPath::Execute` checks the
    speed only **inside** `if (unit->flags & MOBILE_AIR_UNIT)`
    (`airpath.cpp:186-199`), while `unit_order::air_path_execute` applied the
    check to everyone: the projectile moved to `EXECUTING_ORDER` on the start
    cell and never moved again. Every tick `UnitsManager_ProcessOrder` sets
    `OrdersPending` for `MISSILE_UNIT` (`units_manager.cpp:3268-3271`), so
    `Ai_CheckEndTurn` was never called and the AI turn did not close until the
    emergency `LOCAL_AI_TICK_LIMIT` (12 000 frames). That was the «turn
    freeze»: `combat-tb.qa` spun 12 000 frames instead of 169.
  * **The explosion did not become an explosion.** `spawn_unit` checked
    `ANIMATED` by the calling layer's flags, while `UnitsManager_StartExplosion`
    passes only the class (`MOBILE_LAND`/`MOBILE_AIR`/`MOBILE_SEA`/
    `STATIONARY`): `ANIMATED` comes from `SC_UNITS`. The effects
    `LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD` were born in
    `AWAIT/EXECUTING_ORDER` and stayed on the map forever. Now the flags come
    from `merged_flags`, like `UnitInfo` + `UnitsManager_DeployUnit`
    (`units_manager.cpp:2390`).
  * **The dead unit was not removed.** `UnitsManager_ProgressExplosion`
    (`units_manager.cpp:4006-4032`) in the middle of the animation releases the
    parent and destroys it if `hits == 0`. The port did not do that: the killed
    unit hung in `ORDER_STATE_DESTROY` forever, `OrdersPending` was not reset —
    the AI turn again did not close (exactly this path is reproduced by
    `combat-tb.qa`: the AI tank kills the rocketeer). The port —
    `progress_explosion` + `GameState::destroy_unit`.
  * **The effect frames.** `max_core::frames` is added — the port of
    `Unit::GetFrameInfo()` (93 `D_*` entries: `image_base`, `image_count`, the
    turret frames, the data from `MAX.RES`/`PATCHES.RES`). `UnitInfo::new` now
    sets `image_index = image_base + angle`,
    `image_index_max = image_count + image_index - 1` (for
    `COMMANDO`/`INFANTRY` — `103`, for a rotating turret — by the turret
    frames, `units_manager.cpp:2443`). The explosion pages
    `image_index 0..13` (LND/AIR/SEA), `0..27` (BLD), `0..4` (HIT) one frame
    per two ticks and is removed; the infantry/infiltrator has its own 8-frame
    death `image_base = 168 + (angle/2)*8` (`units_manager.cpp:3932`). The
    renderer draws `EXPLODING` units with `image_index` (`UnitInfo::Render`),
    not the static frame.
  * **The effect visibility.** The explosion belongs to the dead unit's team;
    the target's visibility is copied to the effect, otherwise the attacker did
    not see the hit (in C++ `DeployUnit(..., skip_map_status_update = true)`
    does not recount the heat map).
  Tests: `max_core/tests/turn_based_combat.rs` (3: the AI turn closes after the
  rocket hit, the explosion types for land/air/sea/building + the frames and
  removal, a miss → `HITEXPLD` and removal), `max_app/tests/turn_based.rs` (3:
  a rocket in flight at the first turn's End Turn → the return in <3000 frames
  without leftover effects; hot-seat 2 humans + a computer; 4 SP rounds),
  `max_app/tests/unit_sprites.rs::frame_info_table_matches_game_data` (the
  `D_*` table is cross-checked against the assets). QA: `combat-tb.qa` (a
  rocket shot, the projectile, the explosion by frames,
  `assert endturn-frames<2000`), `sp-tb.qa` (Turn Based with two computers,
  `RED→GREEN→BLUE→RED`, `endturn-frames`), the golden `golden/sp-tb/`,
  `golden/combat-tb/`. The default soak — Turn Based (`SoakOptions::play_mode`,
  `soak_headless --mode tb`), `soak-100.qa` is already Turn Based. Details —
  §36 `max-brh-docs/analysis/visual-1to1-status.md`.

- **A click on a finished site selects the BUILDER (the `BLDMRK*` markers, the
  «Finished building …» hint and the site exit work again).** A regression
  after A1/A4. `PositionInTape` keeps the builder in the tape center
  (`tape_center_offset` = ±32 px) after completion too, so its sprite stands in
  the corner of the four 2×2 cells, not in its `grid`. The player clicked the
  drawn builder, landed on a neighboring site cell, and `hud::unit_at_screen`
  (the port of `Access_GetTeamUnit`, `access.cpp:1804`) returned the **decal**:
  the cones/slab — they are not `ORDER_IDLE`, and the port had neither the
  `SELECTABLE` filter nor the «tape → parent» rule (decals are not
  `SELECTABLE` — in C++ their click is not taken at all). Consequences: the
  `BLDMRK1..5` markers were not drawn and the hint did not appear
  (`render::build_marker_cells`/`panels::builder_status_message` require a
  selected builder in `ORDER_BUILD`/`UNIT_READY`); a right click on the map
  with a selected decal cancelled the order («Unit cannot move
  (air/stationary)» (quoted UI, EN)), so the builder could not be moved away,
  and `UnitsManager_BuildingReady` (`units_manager.cpp:4183`) did not reveal
  the building. Now `unit_at_screen` is verbatim C++: `Access_GetTeamUnit`
  (own: `SELECTABLE` + not `ORDER_IDLE`, first without `GROUND_COVER`/tapes,
  then any `SELECTABLE`) and `Access_GetEnemyUnit` (`access.cpp:1731`: foreign,
  mines — an exception from `GROUND_COVER`), and a found tape returns
  `unit->GetParent()` — the builder. Plus the C++ player path is closed: LMB on
  a cell «next to the building» (`GameManager_IsUnitNextToPosition`,
  `game_manager.cpp:3208` — the 4×4 around the 2×2, i.e. the symbol ring)
  issues `ORDER_ACTIVATE`/`IN_TRANSITION`
  (`hud::builder_exit_zone_contains`/`build_builder_exit_click_order`,
  `:5832-5843` + `:6879-6890`), as the `_(276c)` hint promises. `dt` has
  nothing to do with it: `local_update` ticks once per frame both at `dt = 0`
  and at `dt > 0` — the interactive-path difference is only in the input (QA
  selects the builder with the `select type` command, not by a sprite click).
  Tests: `max_app/tests/build_lifecycle_interactive.rs` (4; two full
  `local_update(1/60)` cycles — the markers after a click on the drawn builder,
  then the exit and the building reveal by LMB and by RMB; a decal click returns
  the builder; the 4×4 `IsUnitNextToPosition` zone), `hud::tests`
  (`ground_cover_slab_under_a_building_does_not_steal_the_click`). The golden
  did not change (the rendering is untouched).

- **The `x-fer` item is no longer disabled; the mine output counts into the
  storage limit.** Before, `unitmenu` built the item with `.disabled("… не
  портированы (TODO P3)" (quoted UI, RU))`, and
  `GameState::update_production`/`resupply` were stubs: the complex stock
  (`Complex::material/fuel/gold`) was not distributed over the buildings'
  `storage`, so `ADUMP`/`FDUMP`/`GOLDSM` stayed empty and the mine output
  «hung» in the complex cache without a limit. Now the item is enabled (see
  above), and `update_production` performs the C++ step 5
  (`storage = min(complex.field, ATTRIB_STORAGE)`) — the stock is limited by
  the storage capacities, the excess is lost on the next
  `Access_UpdateResourcesTotal`, as in the original. `Reload` is no longer a
  TODO: the ammo comes from the complex through `Complex::Transfer(-1,0,0)`.

- **Completion 1:1: the builder first LEAVES the site, then the building
  appears.** Before, `ProductionManager::spawn_new_unit` immediately placed the
  finished building and removed the tape — the builder stayed standing inside
  and was covered by the building. Now the C++ order: `UnitInfo::SpawnNewUnit`
  (`unitinfo.cpp:3440`) places the building on the tape cell in
  `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` (not drawn —
  `UnitInfoGroup::IsRelevant`) and moves the builder to `ORDER_BUILD`/
  `ORDER_STATE_UNIT_READY` (a mutual `SetParent`); the builder leaves the site
  (`TaskActivate`/`TaskCreateBuilding::Activate` → `ORDER_ACTIVATE`/
  `IN_TRANSITION` → `PositionInTape` DEINIT/LEAVE: the turn and 4 × 8 px, the
  cell recomputed from the pixel position `x / 64` → `ActivateEngineer` →
  `ORDER_MOVE` to a free cell around the building), and only after that
  `UnitsManager_BuildingReady` (`units_manager.cpp:4183`) removes the
  tape/cones (`remove_slabs = false` — the slab stays), restores the orders and
  reveals the building `ScaleUnit(EXPAND)`. Added:
  `production::builder_exit_cell` (the exit-cell search as `TaskActivate`),
  `production::unit_bounds_contains` (`GetBounds` 2×2/1×1),
  `unit_order::building_ready`/`return_to_construction_site`/`start_leaving_site`;
  `tape_center_offset` shows the tape exit too. Tests:
  `max_core/tests/production.rs::completion_waits_for_the_builder_to_leave_before_the_building_appears`,
  `completion_sequence_is_deterministic`; QA `production.qa` — the before/after
  frames.

- **The construction-site slab appears instantly on the place confirmation.**
  `ProductionManager::commit` placed the site right away, while the
  «map-click» path (`build place` → packet 08/P4) waited for the next tick
  (`ORDER_BUILD`/`INIT` → `StartBuilding`). Now `events::apply_command` places
  the site (`DeployConstructionSiteUtilities` + `PrepareConstructionSite`) at
  the order application moment: `LRGTAPE`+`LRGCONES`+`LRGSLAB` are visible on
  the confirmation frame; `start_building` on the next tick is idempotent.

- **The game hang on turn 8 (the AI turn did not end for 12 000 frames).** The
  cause: `AiPlayer::CheckEndTurn` counted «there is work» by the static
  `TaskManager::has_pending_work` check («there are unfinished tasks»). The
  `CreateBuilding` task waited for a unit whose turn speed ran out, so the flag
  never reset and the AI turn did not close (QA `production.qa`: `end_turn` on
  turn 8 spun 12 000 frames). Now the same flag as in C++ is used —
  `tasks_pending` (`Ai_SetTasksPendingFlag` from `UnitsManager_ProcessOrder*`/
  `ExecuteMove`/`PositionInTape`, reset in `UnitsManager_ProcessOrders`): a
  unit that cannot do anything this turn does not set the flag, and the turn
  closes (`AiPlayer::CheckEndTurn`, `aiplayer.cpp:2828`). QA `production.qa`
  passes turn 8 in 516 frames, soak-100 (100 turns) and soak_headless (120
  turns) — PASS.

- **A building waiting for the builder's exit is no longer selected by a
  click.** An `ORDER_IDLE` unit is not drawn (`IsRelevant`), so `unit_at_screen`
  skips it too: otherwise the player could order the «unfinished» building and
  leave the builder in `ORDER_STATE_UNIT_READY` forever (this is how
  `research.qa` failed: the «Finished building» hint and a `tick` before the
  building reveal are added to the scenario).

- **Golden: three outdated `visual-screens` frames (0.25 % drift).**
  `golden/game.png`, `golden/mine-selected.png` and `golden/portrait.png` were
  captured before the `FRAMEPIC+WRL` palette fix (commit 04237e9) and missed
  its re-capture: `POWGEN` kept magenta hot-point/palette pixels. The 771 px
  (0.251 %) drift passed the 1 % threshold, so CI was green; the frames are
  re-captured with the current deterministic output (two `visual-screens.qa`
  runs match bitwise) — `qa_golden_check` gives **0 pixels on all 15 frames**.

- **The WRL palette cycles (building beacons) and the complex connectors — per
  the DOS capture.** The DOS capture (`max-original-dasm/formats/unit-animation.md`
  §7.3) showed that the beacon blinking is **palette cycles**, not sprite
  frames: `World::InitColorCycles` (`world.cpp:542`) rotates 11 DAC slot ranges
  (9–12 @9 fps, 13–16 @6 fps, 17–20 @9 fps, 21–24 @6 fps, 25–30 @2 fps,
  31 @6 fps, 96–102/103–109 @8 fps, 110–116 @10 fps, 117–122/123–127 @6 fps).
  The port carries them 1:1 into `max_render::palette::{ColorCycles,
  rotate_palette, COLOR_CYCLES}`: the clocks accumulate `dt` per cycle and
  rotate the range by a step (`rotate_direction` 0/1, the special single slot
  31 — the green channel 63→31→15→7→63). The application — **in the renderer**,
  not in the simulation: `App::update_color_cycles(dt)` builds a system-palette
  snapshot (`Assets::system_palette`), `App::animated_palette()` gives it to
  the unit drawing; `dt = 0` resets the clocks, the palette is the original —
  the golden does not drift. The system palette — as in the original
  (`World::ApplyPaletteAndTints`): the slots 0–63/160–255 from `FRAMEPIC`,
  64–159 from `.WRL`; this also fixed the sprite pixels in the slots 2–31
  (before they came from `COLOR.PAL`, where 9–31 are magenta placeholders). The
  mine beacons (slots 13–16, the `image_base + 1` frame) now blink yellow →
  orange → red → orange with a 166.7 ms phase and a full 666.7 ms cycle, the
  drill indicator (21–24) flashes red 166.7 ms every 666.7 ms — as in the
  captured AVI. The mine's frames `16..23` and `POWGEN`'s `2..5` are **not
  drilling particles and not smoke**, but the complex connectors
  (`D_MINING.connector_image_base = 16/count = 8`,
  `D_SMLBLD.connector_image_base = 2/count = 4`). The port carries
  `UnitInfo::RenderWithConnectors` (`unitinfo.cpp:3151`): the
  `connector_image_base + n` frames (the order
  N_L/N_R/S_L/S_R/E_T/E_B/W_T/W_B, the offsets 0/4/2/6/1/5/3/7) with their own
  shadow at the same anchor (the frame hot spot sets the side). The mask —
  `UnitInfo::connectors` (saved in V70/CRC) ∪ the per-frame computed copy of
  `UnitsManager_UpdateConnectors` (`render::connector_mask_for`), while the
  simulation update is a stub; in a dense base the mine sets all 8 bits (the
  DOS capture §7.1 saw all eight «particles» at once), `POWGEN` — the four
  N/E/S/W pipes. **The idle mine no longer pages the body** (§7.2: over ~118 s
  it is always frame 0, a working one — `+1`): `working_building_animation_active`
  is off for the mine, the drill frames 1..15 are disabled by the constant
  `render::MINING_DRILL_FRAMES_ENABLED = false` (a capture of the active mining
  is needed). The cycle stayed only for the factory with a queue. Tests:
  `max_render::palette` (7 new: the table/periods/directions/slot 31/`dt = 0`),
  `tests/building_animation.rs` (the beacons blink, the body is static, the
  connectors by mask, the snapshot does not change),
  `tests/building_frames.rs` (the mine is static, 8 connectors, 4 `POWGEN`
  pipes). QA/golden are re-captured (35 frames in `allocate`/`production`/
  `move-input`/`unit-menu`/`upgrade`/`research`/`research-help`: +0.2–0.4 % of
  pixels — the beacons and pipes), `qa_golden_check` — **0 drift** on all sets.

- **The full frame cycle of working buildings instead of the «pulse» (the
  intermediate rule before the DOS capture).** The former activity indicator
  (`activity_step`: two state frames `image_base` ↔ `image_base + 1` every
  0.5 s) is replaced with the full C++ frame cycle: for a powered-on mine
  (`ORDER_POWER_ON`) and a factory with a non-empty queue (`ORDER_BUILD` +
  `build_list`) the frame pages over the block
  `image_base + angle .. image_index_max`, where
  `image_index_max = image_count + image_index - 1` (`unitinfo.cpp:293`), in a
  loop at the `RADAR`/`ProcessOrderSentry` speed — 1 frame per 1/30 s
  (`render::WORKING_BUILDING_ANIM_FRAME_SECONDS`). The block is computed by
  `render::working_building_frame_block`; it does not leave the `D_*` body
  frames (for `MININGST` the 24-frame strip: 16 body frames + 8 drilling
  particles, for the factories 2 state frames + 8 connectors).
  `render::FrameAnimation::work_step` — the frame number; step 0 gives exactly
  the C++ static frame (`POWER_ON` → `+1`, the factory → `image_base`), so
  `dt = 0` (QA/golden) does not drift. Enabling/speed — one line:
  `WORKING_BUILDING_ANIMATION_ENABLED` /
  `WORKING_BUILDING_ANIM_FRAME_SECONDS`; `effects = false` also returns the
  static frame. The builder's cycle (`+16/+24/+32`) and `RADAR` (16 `D_RADAR`
  frames) did not change; the simulation/CRC/save are unaffected. Tests:
  `tests/building_frames.rs` (8: the mine's 16-frame cycle, the factory's
  2-frame one, `RADAR`, the builder), `tests/building_animation.rs` (4, on the
  game data: a 1/30 s tick, a full rotation, `dt = 0`, the snapshot),
  `construction_animation` (3); QA `allocate.qa`/`production.qa` —
  `mine-work-a/b`, `factory-work-a/b`, `qa_golden_check` — **0 drift** (the
  edits are below the 1 % threshold, no re-capture was needed); the Windows UI
  is rebuilt. *(The mine cycle in this entry is later cancelled by the DOS
  capture — see the entry above.)*

- **Per-frame animation of working buildings and builders.** C++ has exactly
  one per-tick building frame cycle — `UnitsManager_ProcessOrderSentry`
  (`units_manager.cpp:3029-3041`): for units with the `ANIMATED` flag each tick
  `image_index + 1`, after the last frame — `image_index = image_base`. Among
  the buildings only `RADAR` has `ANIMATED` (16 frames from `D_RADAR`, although
  the sprite has 20 — the last 4 are connectors). The mines/factories have no
  per-frame animation in C++ **at all**: there are two state frames
  (`image_base`/`image_base + 1`) set by `ProcessOrderPowerOn`/`PowerDown`;
  `UnitInfo::Animate` only adds the draw bounds. The Rust renderer did not read
  `image_index` at all and always drew `image_base + angle`, so `RADAR` stood
  still. Now `render::FrameAnimation` (the builder `+8`/`-16`, `sentry_step`
  for `ANIMATED`) is updated by `App::update_unit_animations(dt)`; a powered-on
  mine (`ORDER_POWER_ON`) and a factory with a non-empty queue (`ORDER_BUILD`)
  additionally alternate the two state frames (0.5 s) — a visual activity
  indicator C++ does not have. `dt = 0` (QA/headless) gives the C++ static
  frame, the clocks are not part of the snapshot/CRC/save. Tests:
  `tests/building_animation.rs` (4, on the game data), `tests/building_frames.rs`
  (8, +4: mine/factory/`RADAR`), the 3 former `construction_animation`; QA
  `production.qa` — `factory-work-a/b`, `allocate.qa` — `mine-work-a/b`, the
  golden `production/`/`allocate/` — 0 drift; `bash ci.sh` — **754 s, all
  stages PASS**.

- **`BuildMenu`: the selected building's stats with icons.** In C++
  `AbstractBuildMenu::Draw` (`buildmenu.cpp:531-536`) after the portrait writes
  `stats_background` (11,293,250,174) and calls `UnitStats_DrawStats` for the
  **selected** row (for a factory — the active list/queue): the military rows,
  `Cargo`, `Prod./Uses`, `Armor/Hits/Scan`, `Speed`, `Cost`; the numbers and
  the upgrade deltas — by the team's current values, the show conditions — by
  the base ones; the icons — the `I_*` pips, `Cost` — `I_GOLD`/`I_GOLDE`. The
  port had a short builder text there («Constructor / Hits / Armor / Build
  rate / Order»). Now `BuildMenu` reuses the `CargoMenu` code:
  `Mobilization::stats_rows_for(&team_units.base_values,
  &team_units.current_values, unit_type)` + `mobilize::draw_stats` at the same
  coordinates; the clan modifiers and the upgrades are already inside
  `current_values`. Tests: `tests/build_menu_render.rs` (5, +1: the `STATS`
  table is drawn, `Hits`/`Armor`/`Cost`, `Cost = 2 × 10 = 20` with
  `I_GOLD`/`I_GOLDE`), the unit
  `buildmenu::stats_rows_for_a_building_carry_icons_and_the_cpp_cost`; QA
  `production.qa` — the `buildmenu`/`buildmenu-factory` frames with the stats.

- **The construction cost by rate — as `UnitInfo::GetTurnsToBuild`, with clan
  modifiers and the storage.** In C++ (`buildmenu.cpp:545-660`,
  `unitinfo.cpp:3393`) the `Turns`/`Cost` columns are computed as: 1× —
  `turns = GetTurnsToBuild(unit_type)` and
  `turns * Cargo_GetRawConsumptionRate(builder, 1)`; 2×/4× — the loop
  `while (turns > 0)`: `min(rate, BuildMenu_GetMaxPossibleBuildRate(builder,
  turns, storage))`, the rate sum, `storage -= cost`, `turns -= rate`. I.e.
  `Cost` is the **full** price, not the per-turn rate, and the turns may not
  divide by the rate (on storage exhaustion the rate drops 2× → 1×).
  `ATTRIB_TURNS` comes from `UnitsManager_GetCurrentUnitValues`, so the clan
  `CLAN_TRADEOFFS` (e.g. CrimsonPath: SHIPYARD −5 turns) immediately change
  both the turns and the price. In the port `rate_numbers` showed the per-turn
  rate and `ceil(turns/rate)`, and `charge_units` did not reduce `storage`, so
  the actual turns/price diverged from the menu. Now
  `max_core::production::turns_and_consumption` — the exact port of
  `GetTurnsToBuild`; `charge_units` reduces the mobile builder's `storage` by
  the rate (C++ `UpdateProduction`), so the real construction matches the
  columns (the example: 40 raw, MININGST 2× → 4×8 + 4×2 = 40 gold for 8
  turns). `BuildMenu::max_rate`: for `TRAINHAL` 2×/4× are off (C++), for the
  mobile builder the 2×/4× rows hide on storage shortage. Tests:
  `max_core/tests/production.rs` 22 (+2: `turns_and_consumption` for 1×/2×/4×,
  the `build_time` remainder, the Training Hall, the SHIPYARD clan; a real 2×
  with 40 raw — 8 turns/40 gold/`storage=0`), the unit `buildmenu` 10 (+5:
  `(4,12)/(2,24)/(1,36)`, `TRAINHAL` 1×, CrimsonPath 40→30, the `Cost` row, the
  factory's active-selector numbers). QA `production.qa`/golden `production/*`
  — 0 drift (the game frames did not change; only `buildmenu*.png` are
  re-captured).

- **The builder drives into the tape center at its own angle: first the turn,
  then the slide along `DIRECTION_OFFSETS[angle]`.** In C++
  (`UnitInfo::PositionInTape`, `unitinfo.cpp:4414-4482`) the loop is:
  `if (moved || !Paths_UpdateAngle(this, target_angle))` — until the builder
  turns to `GetTargetUnitAngle` (`unitinfo.cpp:4147`), `moved` does **not**
  grow and `OffsetDrawZones` is not called; then for four ticks the sprite
  rides `DIRECTION_OFFSETS[target_angle] * 8` (32 px — to the 2×2 center), and
  on completion C++ turns the unit one more step (`(angle + 1) & 0x07`) into
  the working pose. The port had no turn: the sprite rode diagonally, looking
  at a third direction (usually north), so the movement read as a
  straight/vertical shift. Now `max_core::unit_order::get_target_unit_angle`
  ports C++ (SE/NE/SW/NW by the tape cell; for `LEAVE` — toward `target_grid`),
  `position_in_tape` first rotates in place and only after the angle matches
  grows `moved`, and `max_app::buildsite::tape_center_offset` takes the
  direction from **the unit's angle** (`DIRECTION_OFFSETS[unit.angle]`), not
  from a fixed diagonal; on `BUILD_IN_PROGRESS` — the entry angle
  (`(angle - 1) & 7`, since C++ turned a step). Tests: the unit `buildsite` 9
  (+3: the direction = the angle, including (1,0)*8 for looking east; the four
  2×2 corners → SE/NE/SW/NW and the tape center; a rotation tick + four steps
  of exactly 8 px and the `NW→N` turn), the frame one `tests/build_site.rs::
  builder_turns_to_the_tape_and_slides_diagonally_by_eight_pixels_per_tick`
  (the sprite bbox shifts exactly (−8,−8) per tick). QA `production.qa`: the
  new frames `build-slide-turn`/`build-slide-1..4` + `assert angle=7`,
  `angle=0`, `build-center=no/yes`; the golden `production/*` — 0 drift (the
  game frames `build-ordered`/`build-site*`/`build-work-*` did not change).

- **`BuildMenu`: the `I_*` icons in the list rows and the selected building's
  portrait (`P_*`).** In C++ the rows are drawn by `ReportStats_DrawListItem`
  → `ReportStats_DrawListItemIcon` (the `I_*` icon with the hot spot at (16,16)
  of the row; buildings — scale 1:4, `divisor = 2`; for
  `TURRET_SPRITE`/`SPINNING_TURRET` — the second frame with the
  `angle_offsets[2] >> divisor` shift; the team-slot recolor
  `color_index_table`), the name — `Text_TextBox(ulx + 35, uly, 80, 32)`, the
  turns — `ReportStats_DrawNumber` on the right (483 + 135 + 20 = 618; `0xA2`,
  red if the builder's storage is short), the selection — the white corners
  `GameManager_DrawUnitSelector`; the portrait — `AbstractBuildMenu::Draw`
  (`buildmenu.cpp:509-529`): `GetPortrait()` big image `P_*` 300×240 at (11,13),
  the window palette, **without** the 280×240 crop (in `CargoMenu` its own
  window). The port drew the **builder's** sprite 2× and had no icons. Now
  `buildmenu` reuses `mobilize::{draw_icon, team_lut, center_y, draw_text_right}`
  (the `CargoMenu` pattern), `CargoMenuAssets::portrait` (the lazy `P_*` cache),
  draws the icon/name/turns/corners in the list rows and the factory queue, and
  the portrait — for the selected row (for a factory — the active selector: the
  list or the queue). Tests: `tests/build_menu_render.rs` (4): the icon in each
  visible row (the diff from the background > 20 px), the RED/GREEN icon
  recolor, the portrait matches `P_MINING` per-pixel (>80 %) in the (11,13)
  300×240 window, a row/queue change changes the portrait. QA `production.qa`:
  `buildmenu`/`buildmenu-factory` are re-captured with the icons and `P_*`;
  golden — 0 drift.

- **The site-selection ghost and the tape center reached the player: the
  packaged Windows UI was stale; both `Build` paths are now checked by a live
  test.** The old `ui-test-construction.ps1` took
  `build/win-msvc-target/release/max-brh.exe`, while
  `bin/release/max_app-1.1.0-windows-x86_64-ui/` held an exe built **before**
  `SELECT_SITE`: it placed the site into the automatically found cell
  (`find_build_site`) right away, so the player did not see the ghost, the site
  did not cover the builder, and `PositionInTape` did not center it. Now the
  script checks the **packaged** exe by default (the build-target is the
  fallback), `-OpenVia key|popup` runs both `BuildMenu` open paths (the `B`
  key and the popup's `Build` item — both go through one `open_build_menu`),
  the trace gains `site=open@x,y cursor=x,y valid=…`. The live test checks: the
  ghost is drawn, before LMB there is no `LRGTAPE`/`LRGCONES` in the world, the
  2×2 anchor covers the builder, after LMB the site covers it, and the
  frame-pixel bbox check gives the builder sprite's center in the center of the
  yellow-black tape (tolerance 10 px; the key/popup runs — ≤1.5 px). In the
  code the invariant is pinned: `BuildSiteSelect::is_valid_at` rejects an
  anchor that does not cover the builder, and `tape_center_offset` does not
  shift the sprite to a tape that does not cover it. Tests: the unit
  `buildsite` 6 (+2), `tests/build_site.rs` 7 (+2: the popup path and the ghost
  after both paths). The packaged Windows UI is rebuilt; QA `production.qa`
  PASS, the golden `production/` — 0 drift. The live frames:
  `build/ui-test-construction/` (key) and
  `build/ui-test-construction-popup/` (popup).

- **The builder no longer «gets stuck»: `stop` cancels the construction,
  `start` continues it (TC-0630).** In C++ the builder popup's `stop` item
  (`_(bf85)`, position `7`) is `UnitsManager_Popup_OnClick_BuildStop` →
  `GameManager_SelectBuildSite` (`game_manager.cpp:3529`): `ORDER_BUILD` +
  `ORDER_STATE_BUILD_CANCEL`, then `UnitInfo::CancelBuilding` (for a mobile
  builder it clears `build_list`/`build_time` and returns `ORDER_AWAIT`). Our
  item was **gray** («`GameManager_SelectBuildSite` не портирован» (quoted UI,
  RU)), so the engineer/constructor, having started the construction, stayed
  with the `stop`+`Done` popup and no way to build anything: `Build` in C++
  during `ORDER_BUILD` is replaced by `stop` (`UnitsManager_Popup_InitBuilders:716`).
  Now `stop` is enabled and cancels the construction (`max_app::App::
  activate_unit_menu_item` → P1 `ORDER_BUILD`/`BUILD_CANCEL`), and a stopped
  factory gets the enabled `start` — `UnitInfo::BuildOrder` (`ORDER_BUILD`/
  `INIT`, the queue and `build_time` kept by the stop). Tests: 2 unit
  (`unitmenu::tests::{builder_mid_build_offers_enabled_stop_instead_of_build,
  halted_factory_offers_enabled_start}`), the frame
  `tests/unit_menu.rs::builder_stop_cancels_the_build_and_build_returns`, QA
  `production.qa` (the order → `stop` → `assert unit-order=await` → `Build` in
  the menu again → the repeated order → the construction reaches the end; the
  golden `production/*` — 0 drift).

### Added

- **The construction-site selection mode (`ORDER_STATE_SELECT_SITE`) and the
  builder in the tape center (`PositionInTape`).** Before, a mobile builder's
  building order immediately placed the site into the automatically found cell
  (`find_build_site`, radius 8), and the constructor stayed on its cell — the
  player could not choose the place, as in the original. Now after `Done` in
  `BuildMenu` for a building (`MobileBuildMenu::Build`, `buildmenu.cpp:921`:
  `(base_unit.GetFlags() & BUILDING)`) the order **does not go**:
  `UnitsManager_SetNewOrderInt(unit, ORDER_BUILD, ORDER_STATE_SELECT_SITE)` and
  the ghost tape `GameManager_TempTape` (`LRGTAPE`/`SMLTAPE`) follow the
  cursor — `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829`) binds
  the 2×2 to the builder and returns `CURSOR_MAP2`/`CURSOR_UNIT_NO_GO` by the
  passability (`UnitsManager_MoveUnitAndParent`/`IsAccessible`) and the cursor
  being inside the 2×2. LMB — `GameManager_PathBuild` (`game_manager.cpp:4566`):
  `move_to = TempTape->grid`, the order `ORDER_BUILD`/`INIT` through packet
  08/P4, the site (`LRGTAPE`+`LRGCONES`+`LRGSLAB`) stands on the chosen cell on
  the next tick (`UnitInfo::StartBuilding`). RMB/Esc (and LMB on an invalid
  cell, like `ManagePlayerAction`) cancel the choice without an order. After
  `StartBuilding` the constructor passes `ORDER_AWAIT_TAPE_POSITIONING`:
  `UnitInfo::PositionInTape` (`unitinfo.cpp:4414`) moves the sprite 8 px per
  tick for four ticks (`OffsetDrawZones`) — 32 px, half a cell, exactly into
  the 2×2 center; the builder's grid does not change. The core:
  `production::is_site_accessible[_ignoring]`, `initial_build_site`,
  `site_anchor_for_cursor`, `site_covers`, `access::is_accessible_ignoring`
  (C++ temporarily takes the builder out of the hash); the UI:
  `max_app::buildsite` (the mode, the ghost, `tape_center_offset`), the cursor
  `CursorContext::BuildSite`, `BuildMenu::command_at`/`build_order_command`.
  The factory — as before, straight into the queue. Tests: the unit `buildsite`
  (4: anchor/validity/center offset), `max_app/tests/build_site.rs` (5:
  cursor+validity, the ghost in the frame, LMB places the site on the given
  cell and the builder works in the center, LMB on an invalid cell cancels, the
  digest determinism), `unit_menu::builder_stop_cancels_the_build_and_build_returns`
  (the order through the cell confirmation). QA `production.qa` is extended:
  `build done` → `assert build-site=open/valid` → `build cursor 30 21`
  (`invalid`) → `key ESC` (cancel) → `build place 28 20` →
  `assert site-pos=28,20` → … → `assert build-center=yes`; the new checks
  `build-site=…`, `build-center`, `site-pos=X,Y` and the commands
  `build place X Y|near`, `build cursor X Y`. `research.qa`/
  `research-help.qa` are updated (`build place near`). The golden
  `production/` is re-captured (10 frames: `build-site-select`,
  `build-site-invalid`, `build-ordered` + the updated `build-site*`/
  `build-work-*`), `research/` and `research-help/` are re-captured because of
  the new construction place — 0 drift. The live Windows run —
  `max-brh-cicd/scripts/ui-test-construction.ps1` (the ghost, the cell choice,
  the builder in the center).

- **The construction animation: the constructor frames and the building
  «growing».** C++ `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856`)
  during `ORDER_BUILD`/`ORDER_STATE_BUILD_IN_PROGRESS` switches the constructor
  frame every second tick: `DrawSpriteFrame(image_index + 8)`, and at
  `image_index + 8 >= 40` — `image_index - 16`, i.e. the cycle
  `+16 → +24 → +32 → +16`; the engineer keeps the constant working pose `+16`
  (`UnitInfo::StartBuilding`, `unitinfo.cpp:2789`). Before, the port drew only
  the constant pose. Now `max_app::render::unit_frame_index_for_animation` +
  `App::build_animation_step` page the frames by the **real `dt`**
  (`BUILDER_ANIM_FRAME_SECONDS = 100 ms`; C++ switches every 2 ticks), and
  `dt = 0` (QA/headless) gives the deterministic construction-start frame
  `+16`. The «growing» (`UnitsManager_ProcessOrderAwaitScaling` +
  `UnitInfo::RenderSprite`/`RenderShadow`): the scale `2^-scaler_adjust`
  (1/16 … 1) comes from the simulation `scaler_adjust` and is brought to the
  full size over `dt` for `GROWTH_ANIM_SECONDS = 1 s`; `dt = 0` — immediately
  the full size. Both visual clocks are applied by `App::draw_units` (the
  sprite, shadow and turret scale by one reduced `zoom`, like the
  `Gfx_DecodeSpriteSetup` divisor), and `IsRelevant` is now repeated fully:
  `GROUND_COVER` is not drawn at `zoom < 8`. Tests:
  `max_app/tests/construction_animation.rs` (3: two `dt > 0` frames differ by
  the builder frame, `dt = 0` — the `+16` pose; the slab grows from 1/16 to
  full; a unit without `scaler_adjust` does not scale), the unit tests
  `render.rs` (the `+16→+24→+32` cycle and `scaler_scale`), the per-decal pixel
  check in `tests/construction_site.rs`. QA `production.qa`:
  `assert site=drawn` (the tape/cones/slab give their pixels) + `anim 60`/
  `anim 1000` (`shot build-site-grow`/`build-site-grown`) and `tick 6`/
  `anim 150` (`shot build-work-a`/`build-work-b`); the golden `production/` —
  7 frames, 0 drift. The live Windows run
  `max-brh-cicd/scripts/ui-test-construction.ps1` writes `03-construction-site`
  and `04-construction-grown` (the frames differ).

- **The construction site on the map (`PrepareConstructionSite` /
  `DeployConstructionSiteUtilities`).** Before, after a construction order there
  was nothing on the map, and at the turns' end a finished building appeared at
  once. C++ places the site from **real decal units**
  (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3802`, and
  `PrepareConstructionSite`, `unitinfo.cpp:4122`): the cones
  `LRGCONES`/`SMLCONES` and the tape `LRGTAPE`/`SMLTAPE` — in the order cell
  (angle 0 on land; on water/coast no cones, the tape — angle 1), the tape with
  the builder parent; if the type has `REQUIRES_SLAB` — the slab
  `LRGSLAB`/`SMLSLAB` with the `Randomizer_Generate(image_count)` frame (5/1),
  `scaler_adjust = 4` and `ScaleUnit(EXPAND)`. The port:
  `max_core::production::{deploy_construction_site, construction_utility,
  construction_utility_types, construction_slab_type}` (idempotent: the order
  places the site right away, `start_building` does not duplicate it and does
  not burn RNG); `ProductionManager::spawn_new_unit` on completion repeats
  `SpawnNewUnit` + `UnitsManager_BuildingReady`: the tape/cones are removed,
  the slab stays the foundation, the building stands on the same cell and
  «grows». The working-frame rendering — `max_app::render::unit_frame_index`:
  during `ORDER_BUILD`/`BUILD_IN_PROGRESS` for `ENGINEER`/`CONSTRCT` the frame
  `image_base + angle + 16` (C++ `DrawSpriteFrame(image_index + 16)`), after
  completion — the base one again. A click on the finished building is no
  longer stolen by the slab (`hud::unit_at_screen` prefers non-`GROUND_COVER`,
  like `Access_GetTeamUnit`). Tests: `max_core/tests/production.rs` (6: the
  large/small site, water without cones, the cleanup on completion and cancel,
  determinism/snapshot), `max_app/tests/building_frames.rs` (+2: the `+16`
  frame and the sprites of all decals), `max_app/tests/construction_site.rs`
  (the site is visible in the frame before/after the construction), QA
  `production.qa` (`assert site=large|none`, `shot build-site`, the golden
  `golden/production/build-site.png`), the `research.qa` golden is re-captured
  (the Research Center now has the slab foundation, as in C++),
  `research-help/research-plan.png` — too (the building on the slab), the live
  Windows run `max-brh-cicd/scripts/ui-test-construction.ps1` (the screenshots
  `build/ui-test-construction/`, `03-construction-site.png` — the site in the
  window). The full docker gate — green, the golden — 0 drift.

- **The mine output distribution (`Allocate`, `AllocMenu`, TC-0627–0629).** The
  `allocate` item of the `MININGST` commands menu is no longer gray:
  `max_app::allocmenu` — the 1:1 port of `allocmenu.cpp`. The `ALLOCFRM`
  window 640×480 (`Window(ALLOCFRM, GetDialogWindowCenterMode())`, `win_move`
  presses it to `(0,0)`), the title `Allocation Menu` (`_(c771)`, `FONT5`,
  `COLOR_GREEN`), three sections `Raw`/`Fuel`/`Gold` with the labels
  `Usage`/`Reserve` (`_(8481)`, `_(1e19)`, `_(5ae6)`, `_(a80f)`, `_(5432)`,
  `_(04dd)`, `_(dff1)`, `_(e187)`, `_(89a3)`), three bars 240×30 per section:
  the output (`BARRAW`/`BARFUEL`/`BARGOLD` + the `BARTAPE` «tape»), the
  consumption (`%i (%+i / turn)`), the complex stock; the label — `FONT1`, the
  color `0xFF`, the outline `0x00`, the underlay recolored
  `Color_GenerateIntensityTable1(0, 0, 25, 1, 1)`. The arrows `LFARO_OF`/
  `RTARO_OF` — `±1` unit (`case 1001/1002/1004/1005/1007/1008`), a bar click —
  the absolute level `(capacity·(x−174)+120)/240` (`OnClick*Bar`), `?` →
  `ALLOCATE_SETUP`, `Done`/`Esc`/`KP_Enter` — close (C++ has no separate
  `Cancel`: the values apply at the click moment). The Rust client's keyboard
  (a documented difference): `↑/↓`/`Tab` — the section, `←/→` and `−/+` — the
  change, `H`/`?` — help. The dialog is modal
  (`GameManager_DisableMainMenu`), the fullscreen `ALLOCFRM` is not covered by
  the status line. The value is **not** a `TeamUnits` field, but the three
  counters of each `MININGST` (`raw_mining`/`fuel_mining`/`gold_mining`, the sum
  ≤ 16, `total_mining`) — as in C++ (`unitinfo.hpp:434-440`); they are already
  in the snapshot/CRC and in the V70 save. `Done`/`Esc` set each complex mine
  `ORDER_NEW_ALLOCATE` — packet **08**, processor **P5** (`payload P5` in
  `max-brh-docs/architecture/client/protocol.md`), like
  `Remote_SendNetPacket_11` (`remote.cpp:2195`). The economy: `max_core::alloc`
  — `AllocMenu_Optimize`/`AllocMenu_ReduceProduction`/`Balance` (the
  `Allocator` with the `cargo_material_type` mask), `Complex::GetCargoMining`/
  `GetCargoMinable`/`GetCargoInfo`, `Cargo_GetInventory`/
  `Cargo_GetCargoCapacity`, `Access_UpdateResourcesTotal`;
  `GameState::manage_economy` now calls `update_complex_resources` (it was a
  TODO before and `Complex::material` stayed zero), so the mine share becomes
  the complex's per-turn output (`raw += raw_mining` etc. — the
  `cargo.cpp:105-126` formulas, with the `×5/4`/`×6/4` difficulty factor).
  `GameState::spawn_unit` — `UnitInfo::UnitInfo` (`unitinfo.cpp:316`): a
  building immediately gets its complex (`AttachComplex(CreateComplex(team))`),
  `destroy_unit` — `DetachComplex`/`Complex::Shrink`; without this the mine had
  no `GetComplex()` and `allocate` did not open. Tests: 9 `max_core::alloc`,
  12 `max_app::allocmenu`, 9 frame `tests/alloc_menu.rs`, QA `allocate.qa`
  (128 frames) + the golden `golden/allocate` (0 drift; the other references —
  also 0 drift), the live Windows run
  `max-brh-cicd/scripts/ui-test-allocate.ps1` (the screenshots
  `build/ui-test-allocate/`). The conscious divergence: the building connectors
  are not modeled, so a complex = one building.

- **The selected unit's commands menu (`GameManager_PopupButtons`,
  TC-0622–0626).** `max_app::unitmenu` — the port of
  `GameManager_InitPopupButtons`/`DeinitPopupButtons`/`ProcessPopupMenuInput`
  (`game_manager.cpp:3568/3664/2607`) and `UnitsManager_Popup_Init*`
  (`units_manager.cpp:543-1352`): the popup opens on a **repeated click** on an
  already selected own unit (`GameManager_ClickUnit`, `unit1 == unit2`; the
  first click only selects), closes on `Esc`, a repeated unit click, a click
  outside the menu and the right button; while the menu is open, the map gets
  no orders (like `GameManager_DisableMainMenu` in C++). The layout — per C++:
  the vertical list of `UNTBTN_U`/`UNTBTN_D` buttons (42×21) with the
  `height + 3` step, the window `image.width + 6` × `height * count +
  (count+1) * 3`, the anchor `ulx = unit->x + 32` (the cell's right edge),
  `uly = unit->y - height/2` (the cell center), the shift left by
  `width + Gfx_ZoomLevel` at the map's right edge; the caption — 
  `GNW_TEXT_FONT_2` in `COLOR_GREEN` at the button center, a pressed item draws
  `UNTBTN_D`; the item order — like `UnitsManager_RegisterButton` (a stable
  sort by the position character, `'0'` → `':'`). The item set — the
  `UnitInfo::Init` table (`unitinfo.cpp:454-582`): the tank
  `attack/enter/sentry/Done` (+ `x-fer` with cargo, `stop` on a route), the
  builder `Build`, the factory `Build/start/stop`, the transport
  `activate/load`, the mine `allocate/stop`, the generator `start/stop`, the
  research center `resrch/stop`, the gold factory `start|stop + buy upg`, etc.
  The keyboard: the position character or the caption's first letter
  (`GameManager_ProcessPopupMenuInput`); the arrows/`Enter` do not work in the
  C++ popup — here either. The items call the existing handlers: `Build` →
  `BuildMenu`, `buy upg` → `UpgradeMenu`, `resrch` → `ResearchMenu`,
  `start/stop` → `build_power_order`, `sentry` → `ORDER_SENTRY`/`ORDER_AWAIT`
  (packet 08, P1), `stop` → `ORDER_AWAIT`+`CLEAR_PATH` (P3), `upgrade` →
  `ORDER_UPGRADE` (P2), `place`/`remove` mine → `ORDER_LAY_MINE` (P1), `enter`
  → `enter_mode` + `ORDER_MOVE_TO_UNIT` (P3), `repair`/`reload` → the cursor
  mode (`cursor` 4/6) + `ORDER_REPAIR`/`ORDER_RELOAD` with the parent (P2),
  `Auto` → `auto_survey`, `Done` → `UnitsManager_PerformAction` (in the stack
  scope: `Await`+`STATIONARY` → `READY_TO_EXECUTE_ORDER`, the selection drop).
  Honestly **disabled** (a gray item, the reason in `UnitMenuItem::note` and
  `max-brh-docs/analysis/visual-1to1-status.md`): `x-fer`
  (`TransferMenu_Menu`/`ProcessOrderTransfer` — TODO P3, although the
  `Transfer` order exists in the protocol), `attack` (`targeting_mode`; the
  attack — by an enemy click), `load` (transport loading: `Land` — P1 and
  carries no parent), `activate` (`RepairShopMenu`), the factory `start`
  (`BuildOrder`), the construction `stop` (`GameManager_SelectBuildSite`), the
  building `remove` (`UnitsManager_SelfDestructMenu`), the bulldozer
  (`Access_GetRemovableRubble`), `Upg. All` (complexes/materials), the master
  builder (the site check), and the infiltrator's `disable`/`steal`. Tests: 13
  unit (`unitmenu`), 12 frame (`tests/unit_menu.rs`), QA `unit-menu.qa`
  (+golden `unit-menu-*`). The C++ divergence (conscious): for a stationary
  unit the menu no longer opens already on selection — otherwise the existing
  references would change (`mine-selected`). The `allocate` item (`AllocMenu`)
  is **enabled** since this slice — see the entry above.

- **The per-unit-type statistics panel (`WINDOW_STAT_WINDOW`, TC-0601).**
  `max_app::panels::rows_for` — the port of `GameManager_UpdateInfoDisplay` +
  `GameManager_DrawInfoDisplayRow`/`DrawInfoDisplayType1/2/3` from
  `game_manager.cpp`: the four rows are chosen by the attributes and the type,
  not by the fixed `Hits/Ammo/Speed/Shots` set. Mobile ground/sea/air: `Hits`,
  `Ammo` (at `ATTRIB_ATTACK != 0`), `Speed`, `Shots`; turrets:
  `Hits/Ammo/Shots` (Speed = 0 — no row); the mine and storages: `Hits`,
  `Cargo` (`ATTRIB_STORAGE`), `Total` (the complex stock, `_(d28b)`); the
  factories: `Hits`, `Usage`, `Total` workers (`DrawInfoDisplayType1`); the
  power stations/generators: `Hits`, `Power`, `Total`, `Usage` (`Type2`); the
  habitat: `Hits`, `Teams`, `Total`; the player's greenhouse: `points`,
  `Total` (`Type3`). A row with a zero base or a zero factor is not drawn by
  C++ at all (`if (base_value && factor)`) — so the mine has no `Speed`/
  `Shots` anymore, and the data-less rows stay the window background. The
  threshold colors are kept (`COLOR_RED` ≤ 1/4, `COLOR_YELLOW` ≤ 1/2,
  `COLOR_GREEN` otherwise), the labels — the `en-US` values from
  `language.json` (`Hits/Ammo/Cargo/Speed/Shots/Usage/Power/Teams/Total/points`).
  The `CargoMenu` (`UnitStats_DrawStats`) and the unit bottom panel were
  already conditional — the «a building has no Speed» regression tests are
  added. Tests: 10 unit in `panels` (mine/tank/turret/scout/factory/power
  station/habitat/foreign unit/colors + all 93 types), 2 frame
  `tests/stat_panel.rs`, +1 `hud`, +1 `mobilize`; QA `visual-screens.qa` and
  `move-input.qa` capture `mine-selected` (the mine without Speed), the golden
  is updated.

- **The MVE intro (`Introduction`, `INTROFLC` → `maxint.mve`, TC-0108).**
  `max_assets::mve` — the Interplay MVE video decoder: the container (the
  signature, the `u16 size/type` records, the opcodes), `CREATE_TIMER`
  (15 FPS), `SET_PALETTE` (6-bit → 8-bit), `SET_DECODING_MAP` (a nibble per 8×8
  block) and `VIDEO_DATA_11`; the video codec — the exact port of `nfPkDecomp`
  (the frame copies/motion vectors/the 2–64 color templates, the
  `nf_pk_lut_4/5/6` tables, the `0xA` row-by-row branch). `maxint.mve`:
  432×320, **4391 frames**, 13 palette updates; the FNV-1a of the frames
  0/50/100 matches the C harness over `nfPkDecomp` (`74CDBDC5`/`22EB1E36`/
  `158D8E0D`), the full 4391-frame pass — in the test. `max_app::intro`
  decodes frame 0 on entry (deterministic `dt = 0`), spins 15 FPS, scales
  432×320 → 640×474 with letterbox (`cscale`), Esc/click/video end — to the
  menu. The `INTROSUB` audio and subtitles are not ported (an honest
  limitation). QA: `shot intro` (dt = 0) + `tick 210` → `shot intro-logo` (the
  Interplay logo), the references `golden/intro.png`/`golden/intro-logo.png`.
- **The second frame of the turret icons — verified and covered by tests.**
  The `angle_offsets` lie not in `.SPW` (those are WAV sounds), but in the
  24-byte `D_*` resource (`Unit::GetFrameInfo`: 8 counters + 8 `(dx,dy)`
  pairs); the turret frame — frame 1 of the `I_*` resource. `CargoMenu`/
  `UpgradeMenu` draw the body + the turret with the `angle_offsets[2] >>
  divisor` shift; the test is extended to all **11** turret types (frame 1
  exists, the shift matches `D_*`) plus the pixel check «the tank's turret in
  the list».
- **The `ResearchMenu` research screen (`RSRCHPIC`) and the Help screens
  (`HELPFRAM`).** `max_app::researchmenu` — the port of `researchmenu.cpp`: the
  `RSRCHPIC` window 360×331 at (223,76), the title `Research Topics`, the
  labels `Labs/Topics/Turns`, 8 topics (Attack/Shots/Range/Armor/Hits/Speed/
  Scan/Cost) with the `I_*` icons, the center counters, the «turns to
  completion» (`(centers+turns−1)/centers`), `+N%`, the arrows `UPGLFT/UPGRGT`
  (the disabled `_X`), the `PRFSLIDE` slider with a slot click, `Cancel/Help/
  Done` (`DPTBAY/DPTHP`). The distribution — as C++: `free_capacity` starts at
  0, decreasing a topic frees centers, `Done` (`set_research_allocation`)
  reassigns/turns off centers; `ResearchMenu_NewTurn` in `finish_turn` already
  ticks the same `research_topics`. The screen opens with the `R` key for a
  selected powered-on Research Center (the «Research» popup in C++; the popup
  is not ported). `max_app::helpmenu` — the `HELPFRAM` window 301×231
  ((169,124) in the menu, (253,126) in game), font 5 + the outline, 16 lines
  per page, `PageUp/PageDown` + `BLDUP__/BLDDWN`, `Done`/`Enter`/`Esc`, `Keys`
  at `GAME_SCREEN_SETUP`. The texts — the `tools/gen_help_data.py` generator →
  `data/help.json` (32 sections, 661 entries from `help.json` +
  `language.json`). The `?` on Options/Planet/Players/Clan, the `Help` of
  CargoMenu/ResearchMenu/UpgradeMenu, the `HELP_OF` panel and the in-game `?`
  are wired. Tests: `researchmenu` 10, `helpmenu` 9, `ui` +3, `qa_driver` +1.
- **QA `research-help.qa`** — the `OPTIONS_SETUP`/`PLANET_SETUP`/
  `NEW_GAME_SETUP`/`CARGO_SETUP` windows (scrolling, `Done`), `ResearchMenu`,
  `RESEARCH_SETUP`/`GAME_SCREEN_SETUP`+`Keys`, the Attack→Shots allocation and
  the check after 16 turns (Shots=1, Attack=0); the new commands
  `research open/select/row/done/cancel`, `help SECTION/page/up/down/keys/
  done/close` and the checks `research-menu`, `research-alloc`, `help`,
  `help-section`, `help-row`; 9 golden frames `golden/research-help/` in
  `ci.sh`/GitHub CI.

- **The unit portrait FLIC animation (`WINDOW_CORNER_FLIC`, TC-0919).**
  `max_assets::flic` — the Autodesk FLIC decoder per the public spec (the
  128-byte header, the `0xF1FA` frames, the `COLOR_256`/`DELTA_FLC`(SS2)/
  `COLOR_64`/`BLACK`/`BYTE_RUN`/`LITERAL` chunks, `PSTAMP` is skipped,
  `DELTA_FLI` for completeness; errors — by values, no panics). In `MAX.RES`
  there are 71 `F_*` entries — not pictures, but ASCIIZ names of `*.FLC` next
  to the archive; all 71 files (1115 frames, 36 animated × 30 frames, 35
  static; 128×128, `SAVELOAD.FLC` 128×256) are parsed and cross-checked with
  C++ (`tools/flic_vectors`): 6 full frames bit-for-bit + the FNV-1a-32 of
  **every** frame. `max_app::portrait`: the type → `F_*` mapping from
  `SC_UNITS` (`flics_animation`, 71 types), the 15-FPS animation
  (`GameManager_AdvanceFlic`), the looping (`animate = 2`), the frame 1:1 with
  the window palette (`FRAMEPIC`, `load_flic_palette = 0` as in C++),
  `dt = 0` in headless/QA — frame 0 (the golden determinism), the selection
  drop — the black window, the fallback — the sprite ×2 (22 types without
  `F_*` and `MASTER` without `F_MASTER`). Tests: `max_assets` (`flic` 7,
  `flic_assets` 3 — all 71 MAX.RES entries and the `manifest.csv` cross-check,
  `flic_vectors` 2), `max_app/tests/portrait.rs` (6).

- **The main menu's `Introduction` and `Credits` screens (TC-0108).**
  `Credits` — the line-by-line port of `menu_credits_menu_loop`: the `CREDITS`
  background 640×480 with its own palette, the 450×230 area at (95,125), the
  1 px-per-step scroll every 10 ms (`1000/speed`), a new line every 20 steps,
  `-`/`+` change the speed to 9, Esc/any key — to the menu, the auto-close at
  the scroll end; the table — 171 lines from `menu.cpp` (65 titles + 106
  names), the title texts from `language.json` (`tools/gen_credits_data.py` →
  `data/credits.json`). `Introduction` — the `INTROFLC` MVE video →
  `maxint.mve` through `max_assets::mve` (see above); without the file — a stub
  with the `MLOGO` 640×480 background and a text, Esc — exit.

### Changed

- The `Help`/`?` buttons no longer print «the screen is not ported»: they open
  the `HELPFRAM` window (`Screen::Help` for the menu/mobilization,
  `App::help_screen` in game); `R` in a game opens `ResearchMenu`, `?` —
  `GAME_SCREEN_SETUP`; in `ResearchMenu`/`UpgradeMenu` `Help` opens the
  corresponding sections.
- The `CORNER_FLIC` portrait draws the FLC frame instead of the static ×2
  sprite; the menu screens: new keyboard-focus items (`Introduction`,
  `Credits`), the `I`/`R` hotkeys, in QA — the `menu intro`/`menu credits`
  commands and the `assert screen=Introduction|Credits` screens.
- The golden frames are rebased only where the selected unit's portrait is
  visible: `golden/portrait.png`, `golden/intro.png`, `golden/credits.png`
  (new), `golden/move-input/{game-selected,move-preview,game-after}.png`,
  `golden/upgrade/upgrade-done.png`; the other references — 0 drift.
- The new P8 golden frames — `golden/research-help/` (9 PNGs: the Help windows,
  `research-menu`, `research-plan`); the existing sets are not re-captured
  (0 drift).

### Fixed

- **The unit angle always faces the movement direction (TC-0933,
  2026-11-17).** A mobile unit's sprite could look 45°/90° away from the actual
  movement: the angle at the turn cell changed later than the C++ oracle, and
  the frame read the simulation `angle`, although the visual queue was still
  playing the previous segment.
  - **The oracle.** `Paths_GetAngle` (`paths.cpp:219`, the `DIRECTION_OFFSETS`
    from `path.hpp:51` — N/NE/E/SE/S/SW/W/NW → 0..7), `Paths_UpdateAngle`
    (`paths.cpp:258`, one 45° step per call), `GroundPath::Execute`
    (`groundpath.cpp:236/260`: first the turn, the movement only on a match),
    `GroundPath::UpdateUnitAngle` (`groundpath.cpp:430`: at the cell completion
    — one step toward the next step), `UnitInfo::UpdateAngle`
    (`unitinfo.cpp:1161`: the turret turns with the body), `UnitInfo::Move`
    (`unitinfo.cpp:1781`), `RenderWithConnectors` (`unitinfo.cpp:4838`).
  - **The port.** `max_core::unit_order::paths_update_angle` is extended with
    the `turret_angle` binding (`TURRET_SPRITE`); `ground_path_update_unit_angle`
    is added; `unit_move` calls it after spending the `PathStep` — like
    `path->UpdateUnitAngle(this)`. The «first the turn, then the step» order is
    kept, after a stop `angle` = the last direction.
  - **The frame.** The visual queue (`App::update_visual_units`) stores
    `VisualStep.angle` — the segment direction from the actual cell offset
    (`Paths_GetAngle`); `App::visual_angle` returns the current segment's angle
    (or `unit.angle` when the queue is empty).
    `render::draw_unit_sprites_with_angle`/`unit_frame_index_for_angle` draw
    the body `image_base + angle` and the turret with the
    `angle_offsets[angle]` shift; the HUD portrait/tests use `unit.angle`.
  - **Determinism.** `angle` is part of `GameState::snapshot_bytes` (the state
    CRC), but not of the packet-45 network CRC — as in C++
    (`GameManager_GetUnitListChecksum`); two identical runs give byte-identical
    snapshots on every tick.
  - **Tests.** `max_core::unit_order::tests` — 8 directions, the L-turn, the
    cell boundary, the turret, determinism; `max_app` —
    `visual_angle_stays_on_the_segment_being_animated`,
    `explicit_body_angle_selects_the_corresponding_sprite_frame`,
    `frame_index_uses_the_given_body_angle_and_power_on_offset`. QA
    `move-input.qa` — `assert angle=2` (the new `assert angle=N` command);
    the golden `move-input/*` — 0 drift. Windows UI — `ui-test-move2.ps1`
    (`build/ui-test-move2/*.png`), headless — `qa-out/move-input/*` and the
    `--example angle_demo` (`qa-out/angle/{01-east-with-sim-ne,02-turn,03-stopped-north}.png`).

- **The visible unit movement, the generator overlapping the mine, the
  building power frames (2026-11-17).**
  - **Movement.** `App::update_visual_units` no longer «catches up» with the
    simulation at a 12 cells/s cap and a snap on a > 2.5 divergence. The frame
    keeps the actual route queue (`visual_goals`/`visual_paths`) and walks it
    cell by cell at the original speed: `UnitInfo::Move` 8 px/tick × ~30 Hz /
    64 px ≈ 4 cells/s. In the interactive window a unit with `Move` now
    visibly rides after End Turn; `dt = 0` (headless/QA) — the snapshot by
    `grid`, `snapshot_bytes`/CRC do not change. `local_update` plays the route
    out in the `Advancing` phase/at the turn-transition window.
  - **The layout.** `deploy.rs` is cross-checked with
    `GameManager_GetStartingPositionPowerGenerator`: the mine `(22,22)`, the
    generator `(21,23)` — **different cells** (the RNG/`spawn_unit` order is
    untouched). The overlap was a rendering error: C++ `UnitInfo::SetPosition`
    for `flags & BUILDING` shifts the anchor by `+31` px (`MININGST`,
    `LRGSLAB` — 2×2). `render::unit_anchor_world` is added; the mine sprite no
    longer enters the generator's cell.
  - **The building frames.** `render::unit_frame_index` chooses
    `image_base + 1` at `ORDER_POWER_ON` and `image_base` on power-off (C++
    `ProcessOrderPowerOn`/`PowerDown`); `image_base_for` gives the mine's clan
    variant `(team_clan - 1) * 2`. The oracle has no per-frame time animation
    for buildings — the «animation» of a powered-on mine/generator is the
    second state frame (the power indicator), which was not drawn before.
  - **Tests.** `tests/app.rs::movement_is_visible_between_frames_and_finishes_on_the_target_cell`,
    `tests/local_sp.rs::local_update_with_real_dt_animates_move_orders`,
    `tests/move_input.rs::generator_and_mining_station_are_on_different_cells_without_sprite_overlap`,
    `max_core::deploy::tests::power_generator_starts_next_to_the_mining_station_but_not_on_it`,
    `tests/building_frames.rs` (3). The golden `move-input/*`,
    `visual-screens/{game,portrait}`, `upgrade/upgrade-done`,
    `research/research-done`, `research-help/*` (help-game/help-game-keys/
    help-research/research-menu/research-plan) are re-captured;
    `qa_golden_check` — 0 drift.

- **«The unit does not move»: the camera after landing did not settle on the
  base** (`max_app/src/lib.rs` — `App::focus_player`, `max_app/src/render.rs`
  — `render_with_chrome`):
  - **The root.** After landing the camera centered on the first unit of the
    canonical walk — and that is `GROUND_COVER` (`SMLSLAB`/`LRGSLAB`), a cell
    one down-left of the mine. In C++ the view sets
    `GameManager_GetFirstRelevantUnit` (`game_manager.cpp:3140`):
    `Access_GetFirstMiningStation` → the first active ground/sea → air →
    stationary. Because of the one-cell shift the clicks computed «from the
    base» landed on a neighboring cell: instead of the `Surveyor` the
    stationary mine was selected (`sel-6` in the `move-debug` run — the Mining
    Station portrait), RMB answered «Unit cannot move (air/stationary)»
    (quoted UI, EN), there was no green preview, and the turn moved nothing.
    **The units were drawn** — the FOW/`ORDER_IDLE` filter
    (`UnitInfoGroup::IsRelevant`) had nothing to do with it.
  - **The camera.** `App::focus_player` repeats
    `GameManager_GetFirstRelevantUnit` 1:1: the own team's mine from
    `StationaryUnits`, otherwise the first non-`IDLE` unit in `MobileLandSea`
    → `MobileAir` → `Stationary`. `Viewport::center_on_grid` puts the cell
    center (`grid*64+32`) into the `MAIN_MAP` center, like
    `GameManager_CenterMainMapView`.
  - **The route preview in the windowed mode.** `render_with_chrome` draws the
    green RMB line over the units in the map buffer: with chrome `render_hud`
    is not called (the panels come from `FRAMEPIC`), so before, the preview was
    visible only in the fullscreen fallback (0.04 % of green pixels in `move-1`
    vs a whole line now).
  - **Enter on the landing screen works** (verified by a new scenario:
    `key ENTER` → `assert screen=InGame`). The «Enter does not confirm the
    landing» in the `move-debug` run is an artifact of the scenario itself: the
    click `501 472` missed the mobilization `Done` by 1 px (`DONE_BUTTON` =
    447,452,54×23, `contains` — the right bound exclusive), `Enter` went to
    `CargoMenu` (`Key::Enter` = Done) and moved to the landing screen — so
    `game-before`/`sel-1`/`sel-2` were still the landing screen.
  - **Tests.** `max_app/tests/move_input.rs` (6): the camera on the mine (the
    frame center); `Enter` confirms the point (`Transition::StartLocal` +
    `start_positions`); the starting units draw as sprites (`units_drawn >= 7`,
    `units_skipped = 0`); the scenario coordinate `(468,178)` lands on the
    `Surveyor` cell; the click selects (`hud.selected`), RMB gives the preview
    + «Move: N steps» + green pixels in the frame; after the ticks the unit
    stands on the target cell.
  - **QA.** The new `max-brh-qa/scripts/move-input.qa` — the whole path **by
    clicks** (menu → mobilization → the landing `Enter` → a click on the own
    `Surveyor` → RMB → `End Turn` → the position changed) with the asserts
    `selected`/`unit-pos`/`preview`/`log=Move:`/`log=Cancelled`; added to
    `ci.sh` (stage 3/4). The debug `move-debug.qa`/`tmp-probe.qa` are removed.
    Golden: the new `golden/move-input/*` (5 frames: the start with the units,
    the selection, the preview, turn 2, the turn after the movement),
    `golden/game.png` and `golden/research/research-done.png` are re-captured
    (the camera on the base instead of the slab); `qa_golden_check` — 0 drift
    on all sets.
- **The fog of war: foreign units are no longer visible without scouting**
  (`max_core/src/game.rs`, `max_core/src/combat.rs`,
  `max_core/src/ai/threat.rs`, `max_app/src/render.rs`):
  - **The bug root.** `GameState::spawn_unit` repeated
    `UnitInfo::InitStealthStatus` imprecisely: all ordinary (non-stealth) units
    were marked `visible_to_team = true` for **all** teams. Because of that the
    map and the minimap showed foreign bases and units outside the FOV. Now as
    in C++ (`unitinfo.cpp:2796`): the invisible types
    (`LANDMINE`/`SEAMINE`/`COMMANDO`/`SUBMARNE`) are hidden, the rest are
    visible only at `GameManager_AllVisible`, and the own team sees always.
  - **The recount after landing.** `GameState::update_visibility_status` is
    added — the port of `Access_UpdateVisibilityStatus` (`access.cpp:880`):
    `InitStealthStatus`, the heat-map clear and the repeated coverage by each
    unit's scan. Called after `deploy_starting_units*` (like
    `game_manager.cpp:1965`), so the visibility does not depend on the team
    landing order.
  - **The rendering.** `App::draw_units` additionally requires
    `orders != ORDER_IDLE` (`UnitInfoGroup::IsRelevant`, `unitinfogroup.cpp:59`);
    foreign units are still drawn only at `is_visible_to_team`
    (`DrawMap_RenderUnits`). The minimap (`panels::paint_minimap_units`) already
    filtered by visibility — now the filter gets the correct flags.
  - **Tests.** `max_core/tests/fog_of_war.rs` (4): the spawn is visible only to
    the own team; the scan opens the enemy in the FOV and does not open it
    outside; `AllVisible`; a stealth unit outside the FOV is hidden.
    `render::tests` — a foreign unit is not drawn on the map until visible, and
    appears after `set_visible_to_team`; `panels::tests` — the same for the
    minimap dots.
  - **QA.** `sp-full`/`hs-2` PASS; in the `game-start`/`hs-green-turn` frames
    the minimap shows only the own dots. The golden `game.png`,
    `upgrade-done.png`, `research-done.png` are re-captured (0 drift).
- **The live diagnostics of «the units do not move» and the interactive
  landing (2026-11-17).** The oracles (`max-cpp-port`) did not change.
  - **«The generator on the mine's cell» — a trace-reading error.** `[tick]`
    printed `unit_type as u8`, not the id: `17@(22,22)` — that is `LRGSLAB`,
    `40@(22,22)` — `MININGST`; the slab is placed into the mine's cell per C++
    (`UnitsManager_DeployUnit(LRGSLAB, …, mining_station_location)`), and the
    generator `2@(21,23)` — a separate cell
    (`GameManager_GetStartingPositionPowerGenerator`). In the live run the
    landing cell holds exactly `17,40`, there is no generator there.
  - **The interactive flow.** After `generate_map` (the port of
    `GameManager_PopulateMapWithResources`: `FindValidStartingPosition` +
    `Optimize`) the position is synced for **all** `TeamDeployment`, not only
    for the added AIs: the landing goes by the final
    `TeamMissionSupplies[team].starting_position`, as in C++. The golden did
    not change (the point from the landing phase is valid, so there is no
    shift).
  - **The `MAX_DEBUG_INPUT` trace.** The local loop now increments `App::ticks`
    (before, the trace showed `tick 0` forever), `[tick]` prints the `grid` and
    the visual `vX.Y` of every unit + `preview=N`; the `[rclick]` is added with
    the grid/selected/result (`move`/`cancel`/`no-path`/…). Without the
    environment variable nothing is printed.
  - **The live test.** `max-brh-cicd/scripts/ui-test-move2.ps1` — `SendInput`
    (`MOUSEEVENTF_*`; the `INPUT` union — at offset 8, as in Win32), the focus
    check before each click, `Enter` on the landing, the coordinates from the
    trace. It checks `[in] … RightClick`, `[rclick] result=move`, the `preview`,
    the green chrome-frame pixels (**152 px**) and after End Turn `grid=25,21`
    with the visual pass `23,21 → 23.8,21 → 24.7,21 → 25,21`.
  - **Tests.** `tests/move_input.rs`:
    `interactive_landing_keeps_the_generator_off_the_mining_station_cell`
    (`PreGameFlow` → `TeamDeployment` → different cells; on the mine's cell
    only `MININGST` + `LRGSLAB`) and
    `rmb_then_end_turn_moves_the_unit_through_the_path_in_the_local_loop`
    (real LMB/RMB → `local_update(dt)` → End Turn by the panel button →
    `grid`/`vis` at the target, the re-selection on the new turn).
  - **QA.** `move-input.qa` PASS, `golden/move-input/*` — **0 drift** (the
    layout did not change).

### Changed

- **The landing screen — 1:1 with C++: the real `.WRL` tiles, the
  marker/circle/construction markers, no flat colors** (`max_app/src/landing.rs`,
  `max_render/src/terrain.rs`, `max_app/src/pregame.rs`,
  `max_app/src/menu.rs`):
  - **Tiles.** Instead of the `TileStyle` fill the `TerrainAtlas` (the real
    `.WRL` pixels) is drawn with the exact `Gfx_DecodeMapTile` sampling
    (`gfx.cpp:125-210`): `factor = ((64-1)<<16)/(size-1)+8`, the source
    `(i*factor)>>16` — at zoom 4 it is `0, 21, 42, 63`, not `0,16,32,48`.
    `TerrainAtlas::render_tile_cpp_into` + `cpp_tile_sample_offsets` are added;
    the window palette is extended with the `.WRL` colors for the indices
    64…159 (`UiPalette::with_wrl_palette`, like `World::Load`). `landing::load`
    reads the `WRL` once (`load_parts`), `PreGameFlow` keeps the atlas.
  - **Cursor/selection.** In the ordinary choice C++ `MASTER` does not exist
    yet: `GameManager_SelectSite` runs the interactive `GameManager_ProgressTurn`
    until the `MASTER` spawn (it is needed only for the proximity-check
    branch), so the map has neither the 4×4 frame, nor `DrawUnitSelector`, nor
    the `DrawCircle` view circle, nor `BLDMRK*` — confirmed by the C++ port's
    frame `build/tmp/oracle-MAX0002.png`. The point selection — the mouse
    cursor (`GameManager_GetWindowCursor`): `CURSOR_UNIT_GO` over a valid cell,
    `CURSOR_UNIT_NO_GO` over an invalid one, `HANDPTR` outside the map. It is
    set in the SDL layer (`main.rs`) and drawn into the frame for headless QA
    (`Cursor_RenderToBuffer`, like in `screendump.cpp`).
  - **The message.** `MessageManager_DrawMessage` (`_(dfe1)`): «Select starting
    location.» (quoted UI, EN) as one line (`Font5`, the outline) in the map
    area's top-left corner (`+0,+10`), the background — the map-pixel darkening
    through the palette (`ResourceManager_DarkeningColorIndexTable` +
    `Color_MapColor`), the height `20 + 10`. The extra hint and the
    `Cancel`/`Done` buttons are removed (C++ has none). A click on a valid cell
    confirms the choice right away (`game_manager.cpp:6718-6727`); Esc/Enter
    are kept.
  - **Tests.** `max_app/tests/landing_wrl.rs` — the frame contains >40 colors
    and the cell pixels match the raw `WRL` (independently of the renderer),
    the `UNIT_GO` cursor is drawn in the frame; the fallback without `.WRL`
    does not crash. `terrain::tests` — the `Gfx_DecodeMapTile` sampling
    formula.
  - **QA/artifacts.** `sp-full`/`hs-2`/`visual-screens` and the other 10
    scenarios PASS; the golden `landing.png` is re-captured (the real tiles
    instead of the flat colors), `game.png`/`upgrade-done.png`/
    `research-done.png` — after the fog-of-war fix; `qa_golden_check` — 0
    drift. The Windows artifacts
    `bin/release/max_app-1.1.0-windows-x86_64-ui` (MSVC/SDL3, the live frame —
    `build/landing-ui.png`) and `bin/release/max_app-1.1.0-windows-x86_64`
    (mingw, headless) are rebuilt; `bash ci.sh` — CI OK (496 s).

### Added

- **The sprites of all 93 unit types on the map and in the HUD**
  (`max_app/src/assets.rs`, `max_app/src/render.rs`, `max_app/src/panels.rs`,
  `max_app/src/cargo_unit_data.rs`, `max-brh/tools/gen_cargo_unit_data.py`):
  - **The table.** `UNIT_SPRITES` is extended from 43 to **93** entries — the
    row-by-row port of `SC_UNITS` (`assets/PATCHES.RES`, `Units::LoadResource`):
    `sprite` (`Unit::GetSprite()`) and `shadow` (`Unit::GetShadow()`), in the
    `UnitType` order. The `gen_cargo_unit_data.py` generator now also puts
    `sprite`/`shadow` into `data/cargo_unit_data.json`; the test
    `assets::tests::unit_sprite_table_mirrors_sc_units` cross-checks the table
    row by row against the oracle. 92 bodies and 75 shadows load (`SC_UNITS`
    declares 77, but `S_MASTER`/`S_SUBMAR` are absent from the archives); for
    the 11 types with `TURRET_SPRITE`/`SPINNING_TURRET` the
    `turret_image_base`, `turret_image_count` and `angle_offsets` come from
    `D_*`.
  - **The rendering.** `render::draw_unit_sprites` — the single
    «shadow → body → turret with the `angle_offsets` shift» point at the
    `zoom/64` scale. It is used by the map (`App::draw_units`), the HUD
    portrait (`panels::draw_portrait`, the same path instead of the code copy),
    and through `assets.sprite()` — `BuildMenu`/`UpgradeMenu`. Only `MASTER`
    stays the team marker: the `MASTER`/`S_MASTER` resource exists neither in
    `MAX.RES` nor in `PATCHES.RES` (C++ `UnitInfo::RenderSprite` draws nothing
    for it either; the game directory holds the orphaned `MASTR17.SPW` with no
    archive reference). `SUBMARNE` lacks the `S_SUBMAR` shadow declared in
    `SC_UNITS` — the submarine is shadowless, as in the original.
  - **Tests.** The new `tests/unit_sprites.rs`: for each of the 93 types the
    render frame is not empty (92 sprites + the `MASTER` marker), the turret —
    for exactly 11 flagged types, the 640×640 map frame with the units of all
    93 types (`units_drawn=92`, `units_marker=1`), the HUD portrait for all
    types; `assets::tests` check the loading of all bodies/shadows and the
    `D_*` turret frames.
  - **QA/artifacts.** `qa_run` — all 10 scenarios PASS; the golden is
    re-captured: `golden/game.png`, `golden/upgrade/upgrade-done.png`,
    `golden/research/research-done.png` (0 drift after the re-capture);
    `soak-100.qa` and `soak_headless --turns 120` PASS. `bash ci.sh` — CI OK
    (577 s): cargo check/test default + sound + no-default, Horizon, all QA,
    the golden 0 drift, soak. The Windows headless artifacts
    (`max_app-1.1.0-windows-x86_64`), the Windows UI (`…-windows-x86_64-ui`)
    and Linux (`max_app-1.1.0-linux-x86_64`) are rebuilt.

- **P7 — mobilization: the `P_*` portrait 1:1, the unit descriptions and the
  stats-icon grid** (`max_app/src/mobilize.rs`,
  `max_app/src/cargo_unit_data.rs`,
  `max-brh-docs/development/PLAN-production.md`):
  - **Descriptions.** The source — `SC_UNITS` (`description` → a hex key) +
    `assets/language.json` (en-US), like `Unit::GetDescription()`. The
    `max-brh/tools/gen_cargo_unit_data.py` generator decrypts the XOR resource
    and puts the 93 entries into `max_app/data/cargo_unit_data.json` (read by
    `include_str!` + serde_json). There are 69 texts: the 24 service types
    (rubble, explosions, projectiles, `HARVSTER`, `WALDO`) have no description
    in the original, but they are unreachable in `CargoMenu`
    (`IsUnitFiltered`). Drawn like `AbstractUpgradeMenu::DrawUnitInfo`:
    `Text_TextBox(16,17,280,230, GNW_TEXT_OUTLINE | 0xA2)` over the portrait,
    font 5, the `Text_SplitText` wrap (width 280, 20 lines, 11 px spacing, the
    black `Text_BlitTTF` outline).
  - **The portrait.** C++ draws `Unit::GetPortrait()` — the `P_*` big image
    300×240, `WindowManager_LoadBigImage(..., palette_from_image=false)` 1:1 at
    (11,13); we use the `CARGOPIC` window palette, the `unit_portrait_window`
    280×240 crop (the C++ port writes 300 px without a clip — 20 right pixels
    step onto the background). 71 `P_*` resources, the lazy
    `CargoMenuAssets::portraits` cache.
  - **The stats icons.** `UnitStats_DrawStats` 1:1: the 19 px rows, the number
    at the right edge x=24 (`ReportStats_DrawNumber`), the label x=28 (a 49 px
    clip) from `language.json` (`Attack`, `Shots`, `Range`, `Ammo`, `Cargo`,
    `Prod.`, `Uses`, `Armor`, `Hits`, `Scan`, `Speed`, `Cost`), the pips
    `UnitStats_DrawIcons` from `I_HRDATK`/`I_SHOTS`/`I_RANGE`/`I_AMMO`/
    `I_RAW`/`I_FUEL`/`I_GOLD`/`I_POWER`/`I_LIFE`/`I_ARMOR`/`I_HITS`/`I_SCAN`/
    `I_SPEED`, the upgrade delta — the empty icons of the same row (for `Cost`
    — `I_GOLDE`) behind the red line, the red lines under the rows. The `Cost`
    row — the builder's rate (`Builder_GetBuilderType`) × the turns, not the
    purchase price.
  - **Tests.** 4 UNIT `cargo_unit_data` tests (93 entries, 71 portraits, 69
    descriptions, all openable types described), 6 UNIT `mobilize` tests
    (Cargo/Uses/`Prod.`, `min(ROUNDS, AMMO)`, the builder's rate, the delta
    pips), the frame tests `tests/cargo_render.rs` (the portrait, the
    description on/off, the pips, the lines, the type change), `qa_driver` —
    the `cargo-description` frame.
  - **QA.** `assert cargo-description/cargo-stat-icons/cargo-portrait`;
    `cargo-full.qa` opens the Tank and checks the description/portrait/icons;
    the new golden `golden/cargo/cargo-description.png`, the re-captured
    `cargo-buy`/`cargo-upgrade`/`cargo-upgraded` and `golden/mobilize.png`
    (0 drift).

- **P7 — the pre-landing mobilization screen is brought to parity with
  `CargoMenu`** (`max-brh-docs/development/PLAN-production.md`,
  `max_app/src/mobilize.rs`):
  - **The unit pictures in the lists.** The `Available`/`Purchased` rows draw
    the `I_*` resources (`Unit::GetIcon()`): 32×32, the hot spot at the row
    center, the scale like `ReportStats_DrawListItemIcon` (mobile — 1:2,
    stationary — 1:4), the `ColorLut` team-slot recolor. Loaded from `MAX.RES`
    with the assets (`CargoMenuAssets::icons`, 71 types).
  - **The indicators.** The gold bar `gold_background` (361,276 40×140) with
    `VERTGOLD` from the bottom and the credit number on top
    (`AbstractUpgradeMenu::DrawUnitStats`), the cargo slider
    `LimitedScrollbar` (421,301 20×115) with `VERTRAW`/`VERTFUEL`/`VERTGOLD`
    and the `5·N` counter (421,276 20×10); 1 credit per 5 cargo units, the
    capacity `storage/5` (`GOLDTRCK` — 0), the free `SC_L0001` cargo is not
    removed.
  - **The full purchase list.** `CargoMenu::unit_types1` — 15 types, 9 visible
    32 px rows, the `BLDUP__`/`BLDDWN` scroll, the row price — the
    `CONSTRCT`/`TRAINHAL`/`LANDPLT` rate × `turns`
    (`PurchaseTypeSelector::Draw`), the purchase price — `3 × turns` of the
    current values (`BuyUnit`), the sale refund — the same price + `cargo/5`.
  - **The upgrade mode.** The `CRGTOG` switch (542,446; the labels `Buy
    Units`/`Upgrades` in `Fonts_DarkOrageColor`/`Fonts_GoldColor`), the full
    `IsUnitFiltered`/`IsBetterUnit` list (62 types by default), the
    `SELGRD`/`SELAIR`/`SELSEA`/`SELBLD`/`SELCBT` filters (in purchase —
    `CRGSELDX`), the `UPGLFT`/`UPGRGT` upgrade column with the
    `UpgradeControl` steps (Attack/Rounds/Range/Ammo/Armor/Hits/Scan/Speed,
    step 1/2/5/10, limit 800) and the `UpgradeControl_CalculateCost` prices;
    `Done` spends the credits and fixes the `UnitValues` of all the type's
    units **before the landing** (`TeamDeployment::upgrades` →
    `TeamUnits.current_values` → `stats_gold_spent_on_upgrades`).
  - **Tests.** `max_app/tests/cargo_vectors.rs` — the bit-for-bit cross-check
    with the new C++ generator `tools/cargo_vectors` (through
    `tools/gen_cargo_data.py`): 15 purchase prices, 93 list prices, 7 upgrade
    list sets (the filters), the rows and the first upgrade costs of all 93
    types; `tests/cargo_render.rs` — the rendering (the icons, the bars, the
    arrows, `CRGTOG`, the scroll); 25 UNIT `mobilize` tests + 4
    `cargo_unit_data`; `start_phases::mobilization_upgrades_reach_the_deployed_units`.
  - **QA.** The new `cargo-full.qa` scenario (a purchase from the end of the
    full list, the cargo, the switch to upgrade, the filters, the upgrade,
    `Done`), the commands `mobilize mode|filter|select|loadout|row|cargo`, the
    checks `assert cargo-mode/cargo-types/cargo-credits`; the golden frames
    `golden/cargo/{cargo-buy,cargo-upgrade,cargo-upgraded}.png` and the updated
    `golden/mobilize.png`; `ci.sh`/GitHub CI run `cargo-full` and its golden.

### Fixed

- **Mobilization: the tank, the mobile AA and the escort lost the turret on
  the list icons** (`max_app/src/mobilize.rs`, `max_app/src/assets.rs`,
  `max_assets/src/sprite.rs`). In C++ `ReportStats_DrawListItemIcon` for
  `TURRET_SPRITE`/`SPINNING_TURRET` draws the **second frame** of `I_*` with
  the `angle_offsets[2] >> divisor` shift (divisor 1 — mobile, 2 —
  stationary). Now `D_*` (`Unit::GetFrameInfo()`) is parsed into `FrameInfo`,
  the icon keeps the body (frame 0) and the turret (frame 1), `draw_icon`
  overlays it. The same `FrameInfo` is wired to the map (`render.rs`), the HUD
  portrait (`panels.rs`), the upgrade menu and `BuildMenu`: the turret is drawn
  as a separate `turret_image_base + turret_angle` frame with the
  `angle_offsets[body_angle]` shift (`SpriteRenderer::draw_turret_scaled`) —
  like `UnitInfo::RenderWithConnectors`. Tests: `FrameInfo::decode`
  (D_TANK/D_FIRING), `turret_icons_carry_*`,
  `turret_is_painted_over_the_tank_icon_in_the_list`,
  `sprite_renderer_draws_the_tank_turret_as_a_separate_frame`; the golden
  `cargo-*`/`mobilize` are re-captured (0 drift).

## [1.1.0] — 2026-11-16

### Added

- **P6 — research/upgrades, the final QA sweep and the v1.1.0 release**
  (`max-brh-docs/development/PLAN-production.md`):
  - **Research and purchasable upgrades (the last gameplay gap).**
    `max_core::research` — the port of `researchmenu.cpp`/`upgradecontrol.cpp`/
    `teamunits.cpp`: `ResearchMenu_CalculateFactor`, the research turns
    `pow(base+0.1,7.5)…`, the `ResearchMenu_ApplyUpgrades` deltas for all 93
    types, `UpgradeControl_CalculateCost`/`TeamUnits_UpgradeCost`.
    `pow(x,7.5)` is computed **integer-only** (Q48 + an integer `sqrt`), no
    `f64`; the reference vectors `tools/upgrade_vectors` (C++ `std::pow`) are
    generated for 135 452 lines and cross-checked bit-for-bit in
    `max_core/tests/research.rs` (58 086 costs, 656 turns, 61k deltas).
  - **The research progress in the simulation:** `GameState::advance_research`
    is called from `finish_turn` before the production (like
    `ResearchMenu_NewTurn` in `GameManager_ProgressBuildState`); powering the
    `RESEARCH` center (`Power On`, packet 08/P1) does
    `UpdateResearchProgress(+1)`, power-off and the infiltrator — `-1`.
    `manage_economy` initializes the new level's `turns_to_complete`.
  - **The Upgrade screen 1:1:** `max_app::upgrademenu` — the `UPGRADE`
    background 640×480, the portrait (11,13), the statistics (11,293), the
    prices (321,293), the gold (361,276), the arrows `UPGLFT/UPGRGT` (283/301,
    step 19), the type list 482,80 (9×32), the filters
    `SELGRD/AIR/SEA/BLD/CBT`, `Done/Help/Cancel`; the `U` key; the modal input;
    `Done` fixes `TeamUnits.current_values` and spends the gold, `Cancel`
    rolls back; in the network the changed types go by packet **10** (there is
    no packet 09 in the Rust protocol — the limitation is documented).
  - **Unit power:** the `O` key — the `Power On/Off` popup (packet 08/P1),
    powers the research center on.
  - **QA:** the new `upgrade.qa` (gold 150→142, the type values, `Cancel` does
    not change the gold) and `research.qa` (the Research Center for 12 turns →
    power → 16 turns → `Attack` level 1) scenarios; the golden frames
    `golden/upgrade/`, `golden/research/`; the QA commands `upgrade …`,
    `assert upgrade=`, `assert gold`, `assert research <topic>=`.
  - **The final QA sweep:** all 🟡/❌ `suite/*.md` are closed — 161 ✅, 0 🟡,
    18 ⏭ not planned with reasons (the spectator, mixed Rust+C++, FLIC, the
    manual WINDOW, the end-to-end damage); the coverage matrix in
    `max-brh-qa/suite/README.md`.
  - **Release:** the `max-brh` workspace → **1.1.0**; the Windows UI/headless
    and Linux artifacts are rebuilt, `SHA256SUMS`/`release-checklist.md`
    updated.
  - **Tests:** +16 `max_core/tests/research.rs`, +5 `max_app/tests/upgrade.rs`
    (780 total, 0 failed); the full `ci.sh` (tests + QA + golden + soak) is
    green.

- **P5 — network maturity** (`max-brh-docs/development/PLAN-production.md`):
  - **Three clients.** `max-brh-cicd/scripts/live-smoke-3.sh`: Horizon +
    C++ headless + 3 Rust clients (`--min-players 3`, the RED/GREEN/BLUE
    slots), N turns. It checks `peers=2`, the relay of 00 from the two other
    teams to each client, the 00/52/54/45 pass-through, `barrier_timeouts=0`
    and the `state_checksum` match at everyone. The live 3×10 run — **PASS**,
    the CRC `0x34D5` at the three clients. `horizon_probe` got the optional
    `min_players` (the 4th argument).
  - **Reconnect without a game loss.** `max_app::net`:
    `SessionEvent::Disconnected` no longer ends the run after a successful
    ENet+TP00 — the session continues; `TurnBarrierFsm::resume_state_sync`
    publishes its team's 54 with the last `sync_index`, the incoming 54s fix
    the removed teams, the 52/54/45 barriers play out.
    `reconnect_pending_state=false` after the resume; the limits (no SNAP, 54
    only for the own team/economy, C++ ELIMINATED after 30 s) —
    `max-brh-docs/architecture/client/protocol.md` §9.
  - **Tests:** the unit `resume_state_sync_publishes_the_last_completed_index`;
    the in-process 3-client relay mock
    `three_clients_survive_disconnect_and_converge_via_state_sync` (B offline,
    a copy of its unit is corrupted, after the return the owner's 54 restores
    the state; the CRC/turn_counter match at everyone).
  - **C++ parity — PARTIAL.** `max-brh-cicd/scripts/live-smoke-mixed.sh`:
    Rust×2 + the C++ server as the desync oracle (the Rust CRC `0x7035`, no
    `Desync check failed`). The full mixed session is blocked: the headless
    `src/` knows only `--server`, there is no `--client`/`--connect`, the GUI
    client needs X11 and manual input (`src/main.cpp`); the blocker is recorded
    by the script and the documentation.
  - **The spectator — impossible without the server:** there is no
    `TEAM_TYPE_SPECTATOR`, `Remote_SetupPlayers` requires a team, a late join
    gets no snapshot (protocol.md §9.2). **MAX_LOG** (a simple
    level/`target=level`) enables the debug logs for the smoke without enabling
    `env-filter`.
  - Documentation: `protocol.md` §9/§11/§12, `barrier-flow.md` (the P5
    status), `PLAN-production.md` P5, `max-brh-cicd/scripts/README.md`,
    `max-brh-qa/suite/05-network.md`, `release-checklist.md` §3.1.
  - **Tests:** 759 passed / 0 failed (`cargo test`, default; + sound and
    `--no-default-features` — green).

- **P4 — client stability and performance**
  (`max-brh-docs/development/PLAN-production.md`):
  - **Soak 100+ turns.** `max-brh-qa/scripts/soak-100.qa`: RED (human,
    `end_turn` + `select`/`move`) vs GREEN (Clueless, Duration 200), 100
    turns, `assert turn=21/41/61/81/101`, `shot`/`mem` every 20 turns,
    `save_v70 soak-turn100.dta`. **PASS**: 12 208 frames, the V70 save
    157 921 bytes, RSS 54 696 → 60 944 KiB (+6.1 MiB, a plateau after turn
    20). Headless `max_app/examples/soak_headless.rs` (RED + 2 computers,
    `--turns 120`, `dt = 1/60`): **PASS**, 120/120 turns, 362 502 frames,
    21.8 s, RSS 53 548 → 53 708 KiB (+160 KiB, peak 53 884).
  - **The `max_app::mem` memory measurement**: RSS/peak without external crates
    (Linux `/proc/self/status` `VmRSS`/`VmHWM`, Windows
    `GetProcessMemoryInfo`); the qa-driver `mem` command + the automatic
    `# mem start/end` (with the delta) in every `log.txt`; `soak_headless`
    writes `soak.txt` with a line per turn, the `SOAK RESULT` summary,
    `MEMORY` (the 64 MiB stability threshold) and `PROFILE`.
  - **The `max_app::profile` tick profile** (`MAX_TICK_PROFILE=1`): the time of
    every `App::local_update` and every `GameState::finish_turn`, the
    average/maximum/the count of frames over the 60-Hz budget (16.67 ms) + the
    maximum's turn number. QA-soak (debug): the average frame 289 µs, max
    15.69 ms, over budget 0; `finish_turn` at turn 100 23.7 µs (max 56.6 µs).
    Headless 120 turns (debug): the average frame 59.9 µs, one scheduling
    outlier 121.9 ms (1 of 362 502). The release build of the same 120 turns:
    2.47 s, the average frame **6.76 µs**, max 5.21 ms, the frames over
    16.67 ms — **0**, the average turn 20.6 ms, RSS 51 544 → 51 824 KiB
    (+280 KiB); `finish_turn` avg 58 µs, max 5.19 ms. The simulation
    order/arithmetic do not change — `Instant::now()` wraps the same calls.
  - **The frame optimization without a determinism change**:
    `App::update_visual_units` updates the visual-position map in place
    (`retain` + `insert`) instead of assembling a `HashMap` every frame; the
    visual positions are not part of the CRC/snapshot — `AppDigest` and the
    simulation order are the same.
  - **The TC-11xx edge cases**: `max-brh-qa/scripts/edge-cases.qa` — 50 clicks
    on the main menu's empty areas + 50 on the map, a non-ASCII `type` in the
    chat and the name field (rejected without panics, the `edge-unicode-*`
    frames), exit → New Game → Cancel → the full second start (the
    `edge-second-game` frame); TC-1112 — `tests/app.rs::app_can_be_created_twice_and_start_exit_twice`
    (`App::new` twice, the same save file, fresh `turn=1`/`ticks=0`, the same
    digest); TC-1107 — the explicit neutrality of the alt-tab/minimize SDL
    events `max_render::sdl_window::window_event_is_input_neutral` (+the test).
    `suite/11-edge-cases.md`: **13 ✅ / 1 🟡** (the live alt-tab — a manual
    WINDOW item).
  - **Tests**: `tests/soak.rs` (the soak determinism, the profile sees every
    frame, the 60-Hz budget, the memory), `tests/qa_driver.rs` (the `mem`
    command, the `soak-100.qa` structure check — 100 `end_turn`/frames/the
    final assert, the `edge-cases.qa` run), the `profile`/`mem`/
    `window_event_is_input_neutral` unit tests.
  - **CI**: `ci.sh` — the **4/4 SOAK** stage (`soak-100.qa` with
    `MAX_TICK_PROFILE=1` + `soak_headless --turns 120`); the `soak` job in
    `.github/workflows/ci.yml` (`timeout-minutes: 45`, push/manual run, not
    PR) with the `soak.txt`/`log.txt` artifacts on failure; `edge-cases.qa` is
    added to stage 3/4 and the `qa` job.
  - Documentation: `max-brh-docs/development/PLAN-production.md` (P4 closed),
    `max-brh-qa/scripts/README.md` §P4 (the commands, metrics, thresholds),
    `max-brh-qa/plans/qa-plan.md`, `max-brh-docs/development/release-checklist.md`
    §2.9 (the soak evidence), `max-brh-qa/suite/11-edge-cases.md`.

- **P3 — writing V70 saves from a live game**
  (`max-brh-docs/development/PLAN-production.md`):
  - `max_core::save_write`: `build_save_file(&GameState) -> SaveFile`,
    `GameState::to_save()`/`to_save_bytes()`, `SaveMeta` — the
    `GameState → SaveFile` bridge for **all** V70 structures:
    `SaveFormatHeader` (type/name/planet/mission/the team names and
    types/clan/seed/timers/`PlayMode`), `IniOptions` (12 fields),
    `IniPreferences`, `SurfaceMap`/`ResourceMap`, `TeamInfo`×4 (+ the UI
    fields `markers`/`screen_locations`/`selected_unit`/zoom/camera/buttons),
    `GameManagerState`, `TeamUnits`×4 (gold, 93 base + 93 current
    `UnitValues`, the complexes), the five `UnitInfo` lists with all the V70
    fields (including the `experience` packing into `storage` for
    `COMMANDO`/`REGENERATING_UNIT` and `recoil_delay`), `UnitHash`, `MapHash`,
    the heat maps ×4, the message logs ×4, the computer teams' `AiPlayer`
    (the strategy, the spotted units, `info_map`/`mine_map`,
    `target_location`).
  - The V70 object numbers are rebuilt by walking the C++ writer (`TeamUnits`
    — first all base values, then the current ones and the complexes; then the
    unit lists, the unit body — path → `base_values` → complex →
    `parent_unit` → `enemy_unit`), the `UnitValues`/`Complex` identity — by
    value, `UnitHash`/`MapHash` — the order from the loaded file (`SaveMeta`).
    What the runtime does not keep is carried into `SaveMeta` as V70 fields
    (`AiPlayer::unused_v70`/`target_team`, the raw
    `stats_gold_spent_on_upgrades`, the `info_map`/`mine_map` presence), the
    UI fields get the `CTInfo::Reset` defaults, the heat maps are written as
    `i8` (C++ clamps the negatives on load).
  - **The byte-wise cross-check**: `SAVE1.CAM` and `SAVE2.CAM` → `GameState` →
    `to_save` → the bytes are **identical** to the source files
    (`max_core/tests/save_write.rs`), plus the equivalence of all the key
    fields after the cycle and the «save → load → save» stability.
  - `max_app::saveload` — the 1:1 save/load window per `saveloadmenu.cpp`: the
    `LOADPIC` background, 10 slots 200×70 (`FILE1_UP`…`FILE9_UP`, `FILE10UP`)
    in the `402*(i/5)+16, 76*(i%5)+44` grid, pages of 10 (`MNUUAROU`/
    `MNUDAROU`), the `Save`/`Load`/`Cancel` buttons (`MNUBTN2U`/`MNUBTN4U`/
    `MNUBTN6U`), the slot preview (the name, the turn, the planet, the teams,
    the unit count), the `char[30]` name input. The file names — like
    `SaveLoad_GetSaveFileName` (`save<slot>.dta|cam|hot|…`), the directory —
    `--save-dir` or the `MAX.RES` directory.
  - The autosave: the round end (`local_finish_round` → `App::autosave`), slot
    10, the name «(Turn N)», disabled by `AppConfig::with_autosave(false)` —
    like `SETUP.auto_save` + `GameManager_UpdateGui`. Manual `S`/`L` in a local
    game (C++ `Alt+F`/`Alt+L`); in the network the window does not open (packet
    16 saving is not ported, the loading is forbidden in the original too).
  - QA: the `save_v70 NAME` command (a real V70, unlike the `MXLS` container
    of the `save` command), the `max-brh-qa/scripts/save-load.qa` scenario
    (2 turns → `save_v70` → `load` into a fresh state → the same turn/units),
    the `save-menu`/`after-load` frames; the run in `ci.sh`.
  - Tests: `max_core/tests/save_write.rs` (6 tests, including the byte-wise
    SAVE1/SAVE2), `max_app/tests/save_load.rs` (4 tests: save→load into a
    fresh `App`, the slot-10 autosave, the slots/pages/name window, the hotkeys
    and the network ban), the unit tests `save_write.rs`/`saveload.rs`.
  - The artifacts are rebuilt: Windows headless (`build-windows.sh --no-wine`)
    and Linux (`release.sh`, the `sdl-from-source,sound` features); the current
    size and sha256 — in `SHA256SUMS`/`*.zip.sha256`/`*.tar.gz.sha256`. The
    Windows UI (`max_app-*-windows-x86_64-ui`) is **not** rebuilt:
    `build-windows-ui.ps1` requires a Windows host with MSVC, vcpkg
    `sdl3:x64-windows` and rustup — this environment has none (cross-building
    SDL3 from Linux is unsupported, see the artifact's README).

- **P2 — production and construction**
  (`max-brh-docs/development/PLAN-production.md`):
  - `max_core::production` — the port of `buildmenu.cpp`/`unitinfo.cpp`/
    `game_manager.cpp`: the `max_builder_capability_list` table from
    `default.game_rules.lua` (`BUILDABLE`: 7 builders, 45 types),
    `turns_to_build` (`BuildMenu_GetTurnsToBuild` with the AI difficulty
    multiplier), `cost_per_turn` (`Cargo_GetRawConsumptionRate`),
    `max_possible_build_rate` (1×/2×/4×, `buildmenu.cpp:729` 1:1),
    `ProductionManager` (queue/enqueue/commit/cancel/progress/`SpawnNewUnit`),
    the `find_build_site` site and the release free cell (the deterministic
    walk).
  - The economy: per turn the C++ rate is spent from the **team gold** (the
    complex raw — TODO(P3)); at 1× the total cost =
    `Cargo_GetRawConsumptionRate(builder, 1) × ATTRIB_TURNS` (=
    `GetNormalRateBuildCost`/`CargoMenu::BuyUnit`). A gold shortage pauses the
    construction, the order is not lost; the cancel — `CancelBuilding` (the
    queue is cleared, `build_time = 0`).
  - `GameState::finish_turn` now performs the production turn for the playing
    teams in the `RED..GRAY` order: the spending (`ManageEconomy`) → the spawn
    over the lists `GroundCover → MobileLandSea → Stationary → MobileAir`
    (`GameManager_ProgressBuildState`). The events —
    `GameState::take_production_events` (the HUD journal).
  - `max_app::buildmenu` — the 1:1 `BuildMenu` screen: the `FACBUILD`/
    `CONBUILD` background (640×480), the lists 483,60 (11×32) and the factory
    queue 337,60 (6×32), the buttons `BLDBLD`/`BLD2X`/`BLD4X`/`BLDONE`/
    `BLDCAN`/`BLDUP__U`/`BLDDWN_U`/`BLDDEL_U`/`BLDREP_U`/`BLDDES_U` at the C++
    coordinates, the portrait sprite, the «turns/price» numbers. The `B` key
    opens the screen for the selected constructor/engineer/factory; the screen
    is modal (`GameManager_DisableMainMenu`). The order goes as
    `Command::Order` with `PayloadP4` (packet 08) — the same scheme as in the
    network (`build_list`, `build_time`, `build_rate`, `repeat_build`).
  - AI: `builder_type_for`/`turns_to_build` delegate to `production` (the
    single `max_builder_capability_list` table), the AI queue now reaches the
    spawn.
  - Tests: `max_core/tests/production.rs` (13 tests: the tables, the prices,
    the queue over N turns, the 2× acceleration, the cancel, the no-gold
    pause, determinism, `finish_turn`), `max_app/src/buildmenu.rs` (unit), the
    AI test `ai_completes_a_build_queue_through_production`.
  - QA: the new commands `build open|select N|add|delete|rate N|repeat|step N|
    queue step N|done|cancel`, `select last`, `select type NAME`,
    `assert build=open|closed`, `assert unit=NAME`; the
    `max-brh-qa/scripts/production.qa` scenario (the constructor → BuildMenu →
    TRAINHAL in 10 turns → the factory → INFANTRY in 2 turns), the golden
    frame `max-brh-qa/golden/production/buildmenu.png`, the runs in `ci.sh` and
    `.github/workflows/ci.yml`.

### Fixed

- **TC-1109 — the game-data search from the exe directory**: `max_app::assets`
  got the common root order (`data_search_roots`): the `MAX.RES` directory and
  its parent → the current directory and its parent → the running exe's
  directory (`std::env::current_exe`) and up the tree to the nearest directory
  with `max-original`. The resolvers `resolve_max_res` (new),
  `resolve_patches_res`, `resolve_color_pal` walk this list; a
  `bin\release\max_app.exe` run from a foreign CWD finds the data, and the
  `MAX.RES` error now hints `--data-dir/--max-res`. Tests:
  `assets::tests::exe_dir_resolves_game_data_when_cwd_is_elsewhere`,
  `exe_ancestors_are_searched_up_to_the_data_root`; `absent_everywhere…` is
  made hermetic (empty roots).

- **The M-SP game-start phases (the port of
  `GameManager_PlayerMissionSetup`)**: after the `Players` screen the game no
  longer starts right away — the two original phases await the human, for each
  human team in the C++ order (the slot descending):
  - **mobilization** (`CargoMenu`, the `CARGOPIC` background): the list of 15
    starting units (`CargoMenu::unit_types1`), the price
    `Cargo_GetRawConsumptionRate(LANDPLT, 1) = 3` × `ATTRIB_TURNS` of the
    team's current values, the `start_gold` credits, buy/sell, `Buy`/
    `Delete`/`Cancel`/`Done`; the free `SC_L0001` loadout (`CONSTRCT` 40,
    `ENGINEER` 20, `SURVEYOR` 0) is not removed. At `start_gold = 0` there is
    no phase (as C++). `max_app/src/mobilize.rs`.
  - **the landing-point choice** (`GameManager_SelectSite`,
    `GAME_STATE_7_SITE_SELECT`): the 112×112 map in the 448×448 area (4 px per
    cell, the C++ zoom 4), the 4×4 cursor, the
    `GameManager_IsValidStartingPosition` check (a 4×4 of pure land),
    `Enter`/`Done` — confirm, `Esc`/`Cancel` — cancel, the arrows move the
    cursor. `max_app/src/landing.rs`.
  - the phase results go into `LocalSetup::start_positions`/`team_loadouts`/
    `team_gold` → `NewGameConfig::deployments` → the new
    `deploy::deploy_starting_units_with`: the base stands at the chosen point,
    the credits and the composition — as bought. The AI teams choose the point
    themselves (`setup::ai_choose_starting_position` =
    `Ai_SelectStartingPosition`: a 5×5 of land, ≥ `AI_SAFE_ENEMY_DISTANCE`);
    their composition — the standard loadout.
  - QA: `mobilize buy|delete|step|done|cancel`, `landing click|grid|done|cancel`,
    `assert screen=Mobilize|Landing|Clan`; the `sp-full.qa`/`hs-2.qa`/
    `victory.qa`/`visual-screens.qa` scenarios are updated, the new golden
    frames `mobilize.png`, `landing.png`.
- **The clan choice in the game setup** (`ClanSelectMenu`): the `CLANSEL`
  screen with 8 `CH_CN1..8_U/D` cards and the `CLN1..8LOGO` logos,
  Random/Cancel/?/Done; the chosen clan goes to `LocalSetup::team_clans`, into
  `NewGameConfig::clans` and changes the team's starting unit attributes
  (`ResourceManager_InitClanUnitValues`). The `MXLS` container — version 3
  (`team_clans`), the old v2 are read with the Random clans.
- **M-SP — the solo game vs the AI**
  (`max-brh-docs/architecture/client/plan-modes.md`):
  - the 1:1 setup screen of the C++ port's three screens
    (`max_app/src/setup.rs`): `GameConfigMenu` (`OPTNFRM`: the AI difficulty,
    the timers, the game mode, the credits, the resource levels, the victory
    condition), `PlanetSelectMenu` (`PLANETSE`: 3×2 mini-maps from `.WRL`, the
    group arrows, the descriptions of the 24 planets), `ChoosePlayerMenu`
    (`CHOSPLYR`: 4 Human/Computer/None slots, the team flags with the clan
    emblem);
  - the local loop (`max_app/src/local.rs`, the port of
    `GameManager_TeamTurnTurnBased`): `manage_economy` → `Ai_BeginTurn` → the
    AI ticks until `end_turn_retry_counter > 120` → packet `06` → the next team
    → `finish_turn`; End Turn, the turn timer, the pause; 1 human + 1–3
    computers, V70 is read into a local game;
  - the 1:1 victory/defeat screen (`max_app/src/winloss.rs`):
    `menu_draw_game_over_screen` — `ENDGAME1..9`, the places, the statistics,
    `ENDARM`/`ENDOK`;
  - the local-game save container `MXLS` (`App::local_save_bytes`/
    `write_local_save`/`read_local_save`): the settings + the phase + the state
    snapshot with the CRC (the `GameState → V70` write is an open item);
  - the 12 end-to-end tests `max_app/tests/local_sp.rs`, the
    `cargo run -p max_app --example sp_frames` frames.

### Fixed

- **The clan emblems on the `Players` and `Clans` screens**: the
  `CLN0..8LOGO` logos draw with the (41,40) anchor inside the button, like
  `Button::Copy(id, 41, 40)`: the resource's own `ulx/uly` are subtracted
  (`WindowManager_DecodeSimpleImage`: `ulx -= image->ulx`). Before, the picture
  drew from `(41,40)` without the correction and rode right-down, out of the
  flag/card (`max_app/src/menu.rs::blit_simple_anchored`).
- **The `?` centering**: cross-checked with the C++ port's oracle frame
  (Alt+C, `Players` 640×480) — the `?` caption in the 48×40 button matches
  pixel-by-pixel with `Button::SetCaption`/`Text_TextLine`; the formula is
  pinned by a test.
- **The units move smoothly in the frame**: `App::update_visual_units` catches
  up with the simulation cell (`UnitInfo::Move` in the original moves the
  sprite pixel-wise); `dt = 0` (headless/QA) leaves the snapshot without
  interpolation, so the golden frames do not drift.
- **The unit sprites scale with the map** (`zoom / 64`): on the camera
  zoom-out/in the unit and the shadow shrink/grow, the hot spot stays in the
  cell center (`SpriteRenderer::draw_unit_scaled`).
- **The buttons no longer look pressed on hover**: `*D`/the dark caption stay
  only for the selected radio/toggle buttons; the hover does not press
  (`draw_image_button`, the team screens, hot-seat, victory/defeat).
- **The big-image decoder**: the RLE starts at byte 776, not 777 (C++
  `WindowManager_DecodeBigImage` reads from `&image->transparent_color`).
  Before the fix `FRAMEPIC` and `ENDGAME1..9` decoded with a one-byte shift
  (the «scanline» artifacts); the fix touched the game-window chrome, the
  victory-screen backgrounds and all the menu big images.

### Changed

- **GUI — the default mode: `default = ["sdl-from-source"]` in `max_app`.**
  `cargo run -p max_app` (and a plain `cargo build`) no longer require flags:
  SDL3 3.4.20 comes from the vendored `sdl3-src` and builds through CMake from
  source — no system SDL3 and no vcpkg, only a C compiler and `cmake`. Before,
  `default = []`, and a flag-less run crashed with «GUI-режим … требует сборки
  с feature sdl» (quoted log, RU). The headless builds explicitly build with
  `--no-default-features` (`max-brh-cicd/scripts/build-windows.sh`, `ci.sh`,
  QA); the explicit window features (`sdl`, `sdl-vcpkg`) cannot be combined
  with the default — they also need `--no-default-features`, otherwise
  `sdl-from-source` is added on top (`max-brh-cicd/scripts/build-windows-ui.ps1`,
  `release.sh`). Sound (`sound`) is **not** in the default: rodio/cpal drags
  ALSA/WASAPI — it is enabled explicitly with `--features sound`.
- **CI/Docker: the system dependencies for building SDL3 from source.**
  `ci.sh` and `.github/workflows/ci.yml` install the X11/Wayland/ALSA/GL/KMSDRM/
  dbus/udev dev headers (the set from
  `max-brh-docs/development/release-checklist.md` §2.3); `cargo test` runs with
  `LD_LIBRARY_PATH=target/debug` (`libSDL3.so.0` is there). The QA examples
  (`qa_run`, `qa_golden_check`) build with `--no-default-features` — they need
  no window. `cargo test --no-default-features` (the headless path and the
  cfg branches without the `sdl` feature) and `cargo build …
  --no-default-features` in `release.sh` for the headless release are added.
  Along the way the QA scenario paths in `ci.sh`/`ci.yml`/`release-checklist`
  are fixed (`../max-brh-qa/scripts/…`, `../max-brh-qa/golden` — the
  `max-brh/qa/` directory is long gone, which made stage 3/3 miss the scripts)
  and the QA artifact path in the workflow. `ci.sh`/`release.sh` export
  `MSYS_NO_PATHCONV` (otherwise in Git Bash `docker run -w /src/max-brh` broke
  on `C:/Program Files/Git/...`).
- **`max-brh/.cargo/config.toml`: the 8 MiB stack for the Windows targets.**
  The main thread's PE stack is 1 MiB, and the debug build of the headless
  modes (`--demo`/`--new-game`) did not fit into it —
  `thread 'main' has overflowed its stack`; the release build worked.
  `-C link-arg=/STACK:8388608` (msvc) and `-Wl,--stack,8388608` (gnu) align
  the behavior with Linux.
- **The Windows GUI builds without a console window**:
  `max_app/src/main.rs` — `#![cfg_attr(feature = "sdl", windows_subsystem =
  "windows")]`; the `sdl-vcpkg`/`sdl-from-source` features enable `sdl`, so all
  the window builds get **PE Subsystem=2** (a double click — only the SDL3
  window), while the headless without `sdl` stays **Console (3)**:
  `--demo`/`--new-game`/`--connect` and the `qa_run` example still print to the
  terminal/CI. `max-resources-viewer` — the unconditional
  `#![windows_subsystem = "windows"]`; so that the headless modes do not lose
  the output, the result and the errors are duplicated into files
  (`<OUT_ROOT>/export-log.txt`, `./report.txt`,
  `./max-resources-viewer-error.txt`). The builds check the PE subsystem
  (`max-brh-cicd/scripts/pe-subsystem.ps1`), `build-windows.sh` — console for
  the headless; the README/checklist are updated.
- **The client binary is renamed `max_app` → `max-brh`** (Windows:
  `max-brh.exe`). The crate and the library stay `max_app`, the `qa_run`/
  `qa_golden_check` examples are untouched; `cargo run -p max_app` still works
  (the package has one binary), and the artifacts are now `max-brh(.exe)`. The
  artifact directories (`max_app-<version>-…`) are kept.
- **A flag-less launch opens the GUI** (the SDL3 menu): the headless modes are
  available only through the explicit `--demo`, `--new-game`, `--connect`;
  `--ui` stays a compatible alias. In the headless build
  (`--no-default-features`, no `sdl` feature) a flag-less launch gives a clear
  error hinting to build without `--no-default-features` and the headless
  flags.
- The help text, the build/release scripts and the documentation are moved to
  `max-brh.exe`; the Windows UI artifact contains `max-brh.exe` + `SDL3.dll`.

### The 1.1.0 release contents (everything since v1.0.0)

- **Modes:** the solo game (a human + 1–3 AIs), hot-seat 2–4 humans, the
  network game through Horizon (2 and 3 clients, reconnect), mobilization, the
  landing-point choice, victory/defeat (generic + missions).
- **The 1:1 visuals:** the MAINPIC menu, Options/Planet/Players/Clan, the
  `FRAMEPIC` chrome, the `.WRL` tiles, the sprites/shadows, the minimap, the
  cursors, the GNW fonts, BuildMenu, Save/Load, UpgradeMenu, Game Over, the
  golden frames in CI.
- **The gameplay:** orders/movement/combat/reactive fire, the production
  economy (the factory queues, `SpawnNewUnit`, the C++ rates), research and
  purchasable upgrades (P6), the AI (tasks/strategy/fleet).
- **Saves:** the byte-for-byte V70 read/write (SAVE1/SAVE2), the autosave, the
  1:1 Save/Load window, our game's V70 save loads back.
- **The network:** the Horizon lobby, TP00/03, the 00/52/54/45 relay, the CRC
  barriers, 3 clients, the reconnect through 54; the C++ mixed — PARTIAL (the
  headless-client blocker).
- **QA/stability:** the 100-turn soak, the 60-Hz budget, the memory, the edge
  cases, the golden drift, the full `ci.sh`; the RNG/map/simulation
  determinism.
- **Build/delivery:** the project rename to **max-brh**; the default game build
  (`cargo run -p max_app` opens the game, bundled SDL3); the Windows
  UI/headless and Linux artifacts, `SHA256SUMS`, `release-checklist.md`.

## [1.0.1] — 2026-11-15

- Fixed the mirrored UI text rendering (the font8x8 glyph bit order —
  LSB-first); the Windows UI and Linux artifacts are rebuilt.

## [1.0.0] — 2026-11-15

The first release slice of the Rust client: a standalone M.A.X. client under
Horizon that builds without SDL/ALSA for headless checks and includes the SDL3
window and the sound as separate feature flags.

### Added

- **M6.2 — sound**:
  - `max_assets::wav` — a pure-stdlib RIFF/WAVE PCM16 parser (mono/stereo),
    returns `WavClip { sample_rate, channels, samples: Vec<i16> }`; skips the
    `smpl`/`fact`/unknown chunks, does not panic on broken data;
  - `max_assets::res::parse_file_ref` and `ResArchive::file_reference` —
    reading the `MAX.RES` ASCIIZ references (`TANK1` → `"tank1.spw"`);
  - `max_app::audio` — `AudioBackend` (`NoopBackend` always, `RodioBackend`
    behind the `sound` feature), `AudioPlayer` with a cache, `play_once`/
    `play_loop` and the case-insensitive file search next to `MAX.RES`;
  - the menu clicks in `--ui` are sounded (`KBUY0` → `kbuy0.spw`); the sound
    does not block the game loop and silently degrades to a no-op without a
    device/files.
- **M6.4 — release**:
  - the `max-brh` workspace version — **1.0.0** (all five crates inherit it);
  - `max-brh-docs/development/release-checklist.md` — the full release
    checklist;
  - `release.sh` — the Linux binary build in Docker, the `release/` packaging
    with `README.txt`, `LICENSE`, `CHANGELOG.md`, `SHA256SUMS` and `.tar.gz`;
    the `v1.0.0` tag preparation/creation by the `--tag` flag;
  - `ci.sh` and GitHub Actions check the build with the `sound` feature.

### The client can

- Load the original game's data: `MAX.RES`, `PATCHES.RES`, `COLOR.PAL`, the
  `*.WRL` maps/the `SNOW_1`…`DESERT_6` resources, the unit sprites and shadows.
- Play a local game: `setup::generate_map`, the landing, the turns, the orders,
  victory/defeat (`max_core` — the deterministic model).
- Work over the network: Horizon gRPC → the ticket → the ENet session, the
  lobby (creation/list/join), the 08/38/41/50 orders, the 18 chat, the 45/52
  CRC barriers, the transport reconnect (ENet + `TP 00`) with configurable
  attempts.
- Show the SDL3 window with the menu, the map, the HUD, the minimap, the unit
  panel, the journal and the route preview (the `sdl` / `sdl-from-source`
  feature).
- Play the menu sounds (the `sound` feature).

### The 1.0.0 limitations

- The reconnect restores only the transport; the re-entry into a running game
  (SNAP/54-restoration) and the spectator — after 1.0.0 (the M6.1 final).
- The FLC/MVE videos do not play.
- Only the menu clicks are sounded; the unit/shot/explosion sounds decode
  (`WavClip`), but the call points in the game loop come later.
- The Windows binary is not built automatically in this repository: the
  instructions — in `max-brh-docs/development/release-checklist.md` §6 (MSVC +
  vcpkg SDL3 are needed).
- The M4 human scenario and the 2×10 live-smoke are release gates, not a code
  property: they are checked per the checklist on a machine with SDL/the game
  data.

### Stages

| Stage | Result |
|---|---|
| R1 | The workspace scaffold, the clean crate boundaries, the CI draft. |
| R2 | The RES/WRL/sprite parsers, the Horizon WS lobby, the UDP session, the map rendering. |
| M3 | The game loop: the ticks, the orders, the CRC barriers, two clients vs headless. |
| M4 | The SDL3 window, the menu, the game creation/join, the HUD, the mouse/hotkeys, the chat (18). |
| M5 | Horizon from the config, docker-compose (Horizon + C++ headless), the healthcheck. |
| M6 | The reconnect draft, the sound (feature), CI, version 1.0.0, the checklist, the release. |

[1.0.0]: https://github.com/klei1984/max/releases/tag/v1.0.0



