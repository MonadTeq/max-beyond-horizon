//! World construction and the human-team predicate.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

/// Resolves a `Random` clan to a concrete `1..=8` clan.
///
/// Oracle: `ResourceManager_InitClanUnitValues` does
/// `Randomizer_Generate(8) + 1` when the team's clan is `TEAM_CLAN_RANDOM` and
/// writes the result back into `menu_team_clan_setting[team]`
/// (`resource_manager.cpp:1285-1290`). The port resolves at the same point in
/// the sequence: the initial clan loop runs before the match stream is reseeded
/// (the port's match-seed stand-in for the oracle's menu RNG), and a computer
/// slot whose strategy is still unresolved rolls from the AI-setup stream.
fn resolve_clan(clan: TeamClan, rng: &mut Randomizer) -> TeamClan {
    if clan != TeamClan::Random {
        return clan;
    }

    let roll = rng.generate_i32(8) + 1;

    TeamClan::try_from(roll as u8).expect("Randomizer_Generate(8) + 1 is a clan 1..=8")
}

/// Whether `team` is a **human** slot of the match: an entry of
/// [`NewGameConfig::human_teams`] (the local player, the peers, hot-seat slots).
///
/// The match configuration is **common to every peer**: `human_teams` — never the
/// local `player_team` — decides the team type. The oracle reads the team types
/// from `menu_team_player_setting` in `GameManager_InitGame`
/// (`game_manager.cpp:3067-3071`) after `Remote_SetupPlayers` (`remote.cpp:544-591`)
/// filled that setting from the lobby: the own slot becomes `TEAM_TYPE_PLAYER`, the
/// peers' slots `TEAM_TYPE_REMOTE`, an unoccupied slot `TEAM_TYPE_NONE`; only
/// `TEAM_TYPE_COMPUTER` slots run `Ai_SetupStrategy` (`:3088-3104`) or an AI loadout.
/// A network match has no computer slot, so every peer generates the same world
/// (`qa/plans/qa-backlog.md` §6, QA-CRC45-HOST-1).
///
/// An empty `human_teams` keeps the legacy `player_team`-only typing for callers
/// that predate the field (`NewGameConfig::human_teams`).
pub(crate) fn is_human_team(config: &NewGameConfig, team: TeamId) -> bool {
    if config.no_humans {
        return false;
    }

    if config.human_teams.is_empty() {
        team == config.player_team
    } else {
        config.human_teams.contains(&team)
    }
}

/// The common world generator of the local and the network constructors (stage C A3).
///
/// The body is the former `App::new_game_on_surface` without the application state:
/// only the dispatcher differs between `App<LocalDispatcher>` and
/// `App<NetworkDispatcher>`, so the canonical world bytes are identical
/// (`game-universe-stage-c.md` §4.1). SDL/UI Stage C3: the only caller is the
/// narrow install API [`App::install_world`], which builds the facade for the match
/// dispatcher and adopts it; the generator writes the world **in place**, so the
/// 75 KB state is not moved while it is being built (`start_local_game` →
/// `new_game` → `new_game_on_surface` is a deep debug-build stack). The resulting
/// state is exactly [`GameUniverse::with_setup_and_dispatcher`] + the deployment
/// tail, so the bytes are identical.
///
/// A port of `GameManager_InitGame` to the extent of P2 + M3.2: `setup::generate_map`
/// (resources + alien debris), then `GameState::with_setup`, deployment of
/// alien debris (`UnitsManager_DeployUnit` with `team = PLAYER_TEAM_ALIEN`),
/// landing of the starting armies
/// ([`max_core::deploy::deploy_starting_units`] —
/// `GameManager_ProcessTeamMissionSupplyUnits`) and continuation of the RNG stream
/// (as in C++, where `Randomizer_SetSeed` stands at the start of the match generation).
///
/// # Starting armies
///
/// Each playing team gets a mine, a generator, two slabs and the `SC_L0001`
/// loadout (`CONSTRCT` 40, `ENGINEER` 20, `SURVEYOR` 0), gold —
/// [`NewGameConfig::start_gold`]. Without this the victory/defeat conditions
/// (`SC_L0002`) consider the team eliminated already on the first turn.
///
/// # Alien debris
///
/// The [`NewGameReport::aliens`] order is the `setup::generate_map` order
/// (slab → building → bridges → units), in which C++
/// `GameManager_SpawnAlienDerelicts` calls `UnitsManager_DeployUnit`.
/// The units are created in `GameState` on behalf of `TeamId::ALIEN`; heat maps
/// and team statistics/victory conditions do not see them (as in C++:
/// `PLAYER_TEAM_ALIEN` has `team_type == TEAM_TYPE_NONE` and `heat_map == null`).
pub(crate) fn build_world_into<D: Dispatcher>(
    config: &NewGameConfig,
    surface: &SurfaceMap,
    out: &mut GameUniverse<D>,
) -> NewGameReport {
    let settings = GenerationSettings::from_menu_levels(
        config.raw,
        config.fuel,
        config.gold,
        config.derelicts,
    );
    let alien_costs = AlienUnitCosts {
        alien_tank: base_unit_values(UnitType::AlienTank).get_attribute(ATTRIB_TURNS),
        juggernaut: base_unit_values(UnitType::Juggernaut).get_attribute(ATTRIB_TURNS),
        alien_assault_gun: base_unit_values(UnitType::AlienAssaultGun).get_attribute(ATTRIB_TURNS),
        alien_plane: base_unit_values(UnitType::AlienPlane).get_attribute(ATTRIB_TURNS),
    };
    let mut setup = GameSetup {
        planet: config.planet,
        settings,
        teams: config.teams.clone(),
        alien_costs,
    };
    let mut rng = Randomizer::new(config.seed);

    // The start phases (`CargoMenu` + site select) have already run: the humans
    // chose their points themselves and **first** (`GameManager_InitGame`,
    // `game_manager.cpp:3056-3124`). The computers do not get a pre-chosen point:
    // the oracle has exactly one rule for them — `Ai_SetupStrategy` →
    // `SelectStrategy` → `Continent::SelectLandingSite`
    // (`continent.cpp:135-144`), which writes `TeamMissionSupplies[team].starting_position`
    // and is the point the landing then uses. The former
    // `Ai_SelectStartingPosition` pre-choice (`ai.cpp:105`) was the *fallback* of the
    // point-confirmation branch, not the standard computer landing, and it hid the
    // humans from the primary rule (`analysis/glow-clan-landing.md` §3.2).
    let mut deployments = config.deployments.clone();
    // The interactive path: the start phases produced the deployments, so the
    // oracle's two-stage landing (humans first, computers after) applies. The legacy
    // path (no start phases: lobby/network and unit-level callers) keeps its former
    // order of the loadout rolls ([`max_core::deploy::deploy_starting_units`]).
    let interactive = !deployments.is_empty();

    // Teams from setup (positions could have been moved by `FindValidStartingPosition`).
    //
    // The team types are the **shared** match configuration, not the local slot:
    // `human_teams` carries the PLAYER/REMOTE slots of the lobby (the own slot is
    // the local player, the other occupied slots are the peers) and the rest of the
    // participating teams are the computers of the match. Basing the type on
    // `config.player_team` made every peer run `Ai_SetupStrategy` and the AI loadout
    // for the *other* human teams, so the starting worlds differed per peer
    // (`qa/plans/qa-backlog.md` §6, QA-CRC45-HOST-1). The exact `Player`/`Remote`
    // split is applied by `App::initialize_game` after the world is installed.
    let mut team_kinds = [TeamKind::None; PLAYER_TEAM_COUNT];
    for start in &setup.teams {
        let index = start.team.0 as usize;
        if index < PLAYER_TEAM_COUNT {
            team_kinds[index] = if is_human_team(config, start.team) {
                TeamKind::Player
            } else {
                TeamKind::Computer
            };
        }
    }

    // Stage B §7: the generated world enters the facade through its config
    // layer — `GameState` fields are crate-private now. Stage C A3: the world
    // generator is generic over the dispatcher (`build_world`), so the local and
    // the network constructor produce the same bytes.
    // A3: the generated world is written into the universe in place (the
    // dispatcher is kept; the facade counters start over).
    //
    // Oracle order of `GameManager_InitGame` (`game_manager.cpp:3056-3124`):
    // `Ai_SetupStrategy` for the computer slots (`:3088-3104`) runs **before**
    // `GameManager_PopulateMapWithResources` (`:3106`, `:4730`). The strategy reads
    // only the raw surface (continents), the AI settings and the humans'
    // `TeamMissionSupplies`; the resource pass then validates the AI's own point
    // (`FindValidStartingPosition` + `Optimize`, `:4745-4752`) and
    // `GameManager_FindSpot` (`:4763`) sees the final team points. The previous
    // order generated the map first: for a computer slot the pass optimized the
    // `START_POSITIONS` quarter, the AI's `target_location` overwrote the landing
    // point afterwards without validation — on a small or coastal continent the
    // mine's spiral fell through to water (`game_manager.cpp:1828` assert dropped).
    out.reset_world(
        Map::from_parts(surface.clone(), ResourceMap::new()),
        team_kinds,
    );
    let state = out;
    state.set_player_team(config.player_team);
    // Clans from the settings — before deploying units: `deploy_starting_units`
    // takes the attributes from `team_units` (`ResourceManager_InitClanUnitValues`).
    // The call rebuilds base and current values from `SC_ATTRI` and clears the
    // team complexes, exactly like the C++ initialization; the derelict slot
    // (`PLAYER_TEAM_ALIEN`) was already set by `GameState::with_setup`.
    //
    // A `Random` clan is resolved here, exactly like the oracle's
    // `ResourceManager_InitClanUnitValues`: the concrete clan is written to the
    // team and its trade-offs are applied. The roll happens before the match
    // stream is reseeded below, like the oracle. The port's deterministic stand-in
    // for the oracle's menu (wall-clock) RNG is the match seed; the match stream
    // reseed discards these pre-match draws, so the simulation stream is unchanged.
    let mut clan_rng = Randomizer::new(config.seed);

    for index in 0..PLAYER_TEAM_COUNT {
        let requested = config.clans.get(index).copied().unwrap_or(TeamClan::Random);
        let clan = resolve_clan(requested, &mut clan_rng);
        let team = TeamId(index as u8);
        state.team_mut(team).expect("team slot").team_clan = clan;
        state
            .team_units_mut(team)
            .expect("team economy")
            .init_clan_unit_values(clan);
    }

    // `CargoMenu::CommitUpgradeChanges`: upgrades bought before landing
    // (`unitvalues_actual`) replace the team's current values before
    // `GameManager_ProcessTeamMissionSupplyUnits`, so the landed units
    // get the already improved attributes.
    for deployment in &deployments {
        let index = deployment.team.0 as usize;

        if index >= PLAYER_TEAM_COUNT {
            continue;
        }

        for (unit_type, values) in &deployment.upgrades {
            let slot = *unit_type as usize;
            if slot < state.snapshot().team_units()[index].current_values.len() {
                state
                    .team_units_mut(deployment.team)
                    .expect("team economy")
                    .current_values[slot] = *values;
            }
        }
        state
            .team_mut(deployment.team)
            .expect("team slot")
            .stats_gold_spent_on_upgrades = deployment.gold_spent_on_upgrades;
    }
    // `GameManager_InitGame` (`game_manager.cpp:3088-3104`): `Ai_Init`, then
    // `Ai_SetupStrategy(team)` for every computer slot — the strategy, the clan and
    // the mission supplies (`RollTeamMissionSupplies`) are decided **before** the
    // landings (`:3110`). The AI settings of the match are applied first: the setup
    // reads `opponent` (`SelectStrategy`), the victory settings
    // (`GetVictoryConditionsFactor`) and the forced per-slot strategy.
    //
    // The setup draws from its **own** stream seeded with the match seed: in C++ the
    // generator is seeded with `Remote_RngSeed` before `Ai_SetupStrategy` and
    // re-seeded with the same value in `GameManager_PopulateMapWithResources`
    // (`game_manager.cpp:4730`). Keeping the two streams apart makes the AI loadout
    // independent of the map/debris generation (the level of alien debris must not
    // change the starting armies) and keeps the landing stream exactly where it was.
    *state.rng_mut() = Randomizer::new(config.seed);
    state.ai_mut().settings.opponent = config.opponent;
    state.ai_mut().settings.team_strategy = config.team_strategy;
    state.set_victory_type(config.victory_type);
    state.set_victory_limit(config.victory_limit);

    if interactive {
        // `GameManager_PlayerMissionSetup` (`game_manager.cpp:3078-3082`) runs before
        // `Ai_SetupStrategy`: the humans' `TeamMissionSupplies` already carry their
        // units and landing points, which is what
        // `Continent::IsDangerousProximity` (`continent.cpp:32-47`) reads when the
        // first computer picks its own site. The port keeps the same records in the
        // deployments, so they are copied into the world's mission supplies here.
        let mut supplies = state.snapshot().mission_supplies().clone();

        for deployment in &deployments {
            let index = deployment.team.0 as usize;

            if index >= PLAYER_TEAM_COUNT || !is_human_team(config, deployment.team) {
                continue;
            }

            supplies[index] = Some(max_core::input::Packet12MissionSupply {
                team: deployment.team,
                round: 0,
                start_gold: config.start_gold.min(u32::from(u16::MAX)) as u16,
                team_gold: deployment.gold.min(u32::from(u16::MAX)) as u16,
                units: deployment
                    .supplies
                    .iter()
                    .map(|supply| max_core::input::MissionSupplyEntry {
                        unit_type: supply.unit_type,
                        cargo: supply.cargo,
                    })
                    .collect(),
                gold_spent_on_upgrades: deployment.gold_spent_on_upgrades,
                starting_position: deployment.position,
                proximity_alert_ack: 0,
            });
        }

        state.set_mission_supplies(supplies);
    }

    state.ai_init();
    for index in 0..PLAYER_TEAM_COUNT {
        let team = TeamId(index as u8);

        if team_kinds[index] != TeamKind::Computer {
            continue;
        }

        // The strategy, the clan and the landing site (`AiPlayer::SelectStrategy`).
        // The loadout is rolled at the landing (`deploy::ai_mission_supplies`) as
        // before; the site is already in `target_location` and steers the next
        // computer slot's proximity check (`is_dangerous_proximity`).
        let _ = state.ai_setup_strategy(team);
    }

    // A computer slot whose strategy is still unresolved leaves `SelectTeamClan`
    // with `Random` (the oracle's `default` branch asserts and the subsequent
    // `InitClanUnitValues` resolves it from the current stream). Do the same here,
    // so no team ever keeps `Random` after the AI setup stage.
    for index in 0..PLAYER_TEAM_COUNT {
        if state.snapshot().teams()[index].team_clan != TeamClan::Random {
            continue;
        }

        let team = TeamId(index as u8);
        let clan = resolve_clan(TeamClan::Random, state.rng_mut());
        state.team_mut(team).expect("team slot").team_clan = clan;
        state
            .team_units_mut(team)
            .expect("team economy")
            .init_clan_unit_values(clan);
    }

    // The AI's own point is the one `PopulateMapWithResources` must validate and
    // enrich (`game_manager.cpp:4745-4752`): feed it into the team list the
    // resource pass iterates. The humans' points are already there (site select).
    if interactive {
        for index in 0..PLAYER_TEAM_COUNT {
            let team = TeamId(index as u8);

            if team_kinds[index] != TeamKind::Computer || is_human_team(config, team) {
                continue;
            }

            let state_ref = state.snapshot();

            if state_ref.teams()[index].team_type != TeamKind::Computer {
                // The strategy stage eliminated the team (`TEAM_TYPE_NONE`): it is not
                // landed, so it needs no point.
                continue;
            }

            // A caller-supplied `TeamMissionSupplies` record (a lobby packet 12) is
            // the point; otherwise the freshly selected site is.
            let position = state_ref.mission_supplies()[index]
                .as_ref()
                .map(|record| record.starting_position)
                .unwrap_or_else(|| state_ref.ai().players[index].target_location);

            if let Some(start) = setup.teams.iter_mut().find(|start| start.team == team) {
                start.position = position;
            }
        }
    }

    // `GameManager_PopulateMapWithResources` (`game_manager.cpp:4730`) — the
    // resources are generated **after** the AI site choice, and the pass validates
    // every team point (`FindValidStartingPosition`, then `Optimize` of
    // materials/fuel).
    let resources =
        populate_map_with_resources(&setup.settings, surface, &mut setup.teams, &mut rng);
    // Resource map snapshot **right after generation**
    // (`GameManager_PopulateMapWithResources`, `game_manager.cpp:4730`):
    // `NewGameReport::resources_crc` is checked against the P2 generation vector and must
    // not contain the team survey accumulated by the landed
    // scouts (`Survey_SurveyArea` → `CargoMap |= hash_team_id`).
    let generated_resources_crc = crc::crc16(&resources.to_le_bytes());

    // `GameManager_PopulateMapWithAlienUnits` (`game_manager.cpp:4942`): the
    // derelict separation (`GameManager_FindSpot`, `:4763`) reads the **final**
    // team points, so the aliens are placed after the resource pass.
    let aliens = populate_map_with_alien_units(
        &setup.settings,
        surface,
        &setup.teams,
        &setup.alien_costs,
        &mut rng,
    );

    // Install the populated map over the raw surface; the AI state (strategy,
    // clan, site) stays as `Ai_SetupStrategy` left it.
    *state.map_mut() = Map::from_parts(surface.clone(), resources);

    // `GameManager_PopulateMapWithResources` (`:4745-4752`) has moved every playing
    // team's `starting_position`: `ProcessTeamMissionSupplyUnits` (and
    // `GetStartPositionMiningStation`) must see the **final** point.
    for deployment in deployments.iter_mut() {
        if let Some(start) = setup
            .teams
            .iter()
            .find(|start| start.team == deployment.team)
        {
            deployment.position = start.position;
        }
    }

    // The oracle updates `TeamMissionSupplies[team].starting_position` in place
    // (`GameManager_FindValidStartingPosition` receives its address).
    {
        let mut supplies = state.snapshot().mission_supplies().clone();

        for start in &setup.teams {
            let index = start.team.0 as usize;

            if index < PLAYER_TEAM_COUNT {
                if let Some(record) = supplies[index].as_mut() {
                    record.starting_position = start.position;
                }
            }
        }

        state.set_mission_supplies(supplies);
    }

    if interactive {
        // One landing point per computer: the site the primary rule selected. The
        // oracle writes it to `TeamMissionSupplies[team].starting_position` and lands
        // by it; the port lands by `TeamDeployment.position`, so the two are made the
        // same point — no second (fallback) choice
        // (`analysis/glow-clan-landing.md` §3.2/§3.3).
        for index in 0..PLAYER_TEAM_COUNT {
            if team_kinds[index] != TeamKind::Computer {
                continue;
            }

            let team = TeamId(index as u8);

            // A hot-seat/remote human already chose the point in the site select:
            // only a computer slot gets the AI landing site
            // (`analysis/glow-clan-landing.md` §3.1).
            if is_human_team(config, team) {
                continue;
            }

            let state_ref = state.snapshot();

            if state_ref.teams()[index].team_type != TeamKind::Computer {
                // The strategy stage eliminated the team (`TEAM_TYPE_NONE`): it is not
                // landed (`deploy_starting_units_with` skips a `None` team), so it
                // needs no deployment.
                continue;
            }

            // The point `PopulateMapWithResources` validated and enriched for this
            // slot (`FindValidStartingPosition` + `Optimize`), not the raw site.
            let position = setup
                .teams
                .iter()
                .find(|start| start.team == team)
                .map(|start| start.position)
                .unwrap_or_else(|| state_ref.ai().players[index].target_location);

            match deployments
                .iter_mut()
                .find(|deployment| deployment.team == team)
            {
                Some(deployment) => deployment.position = position,
                None => deployments.push(TeamDeployment::default_loadout(
                    team,
                    position,
                    config.start_gold,
                )),
            }
        }
    }

    // The RNG stream continues after generation — as in the original.
    *state.rng_mut() = rng;

    // `GameManager_SpawnAlienDerelicts`: all placements — `DeployUnit` with
    // `team = PLAYER_TEAM_ALIEN`, in generation order. C++ passes
    // `skip_map_status_update = true`; in max_core `update_map_status`
    // ignores `ALIEN` itself (the team has no heat map), so
    // the result is the same — the team layers are not touched.
    for placement in &aliens {
        let _ = state.spawn_unit(placement.unit_type, TeamId::ALIEN, placement.position, 0);
    }

    // `GameManager_ProcessTeamMissionSupplyUnits` for each team
    // (`team_type != NONE`), in ascending team index order and already
    // after the alien debris — exactly as in `GameManager_InitGame`. Without this
    // `menu_check_end_game_conditions` ends the match right after the first
    // turn: the teams have neither infrastructure nor troops.
    //
    // If the start phases have already run (`Mobilization` + site select), each
    // team has its own landing point, credits and loadout
    // (`TeamMissionSupplies` in C++).
    let start_units = if !interactive {
        state.deploy_starting_units(
            config.start_gold,
            setup.settings.max_resources,
            &setup.teams,
        )
    } else {
        state.deploy_starting_units_with(setup.settings.max_resources, &deployments)
    };

    // `Access_UpdateVisibilityStatus` after landing (`game_manager.cpp:1965`):
    // resets unit visibility by `InitStealthStatus` and rebuilds
    // the scanning coverage/heat maps. Without this the landing order
    // left "one-way" visibility (whoever landed later sees
    // those landed earlier, but not vice versa), and `visible_to_team` from spawn
    // made foreign bases visible to everyone without survey.
    state.update_visibility_status(true);

    // The final clans: the `Random` slots were resolved above and the AI setup may
    // have picked another concrete clan for a computer slot. The caller writes
    // them back into the match settings (`menu_team_clan_setting`).
    let clans = std::array::from_fn(|index| state.snapshot().teams()[index].team_clan);
    let report = NewGameReport {
        planet: config.planet,
        seed: config.seed,
        teams: setup.teams.len(),
        clans,
        aliens: aliens.len(),
        start_units,
        units: state.snapshot().unit_count(),
        surface_crc: crc::crc16(&state.snapshot().map().surface.to_bytes()),
        resources_crc: generated_resources_crc,
    };

    tracing::info!(
            "new game: planet={:?} seed={} teams={} aliens={} start_units={} units={} surface_crc=0x{:04X}",
            report.planet,
            report.seed,
            report.teams,
            report.aliens,
            report.start_units,
            report.units,
            report.surface_crc
        );

    // Stage A/C3: the generated state becomes the facade-owned state of the match;
    // `App::install_world` adopts it through `App::adopt_universe`, which also
    // re-subscribes the event cursors because the buffer starts empty.
    report
}
