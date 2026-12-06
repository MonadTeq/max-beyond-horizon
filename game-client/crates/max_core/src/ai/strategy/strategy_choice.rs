//! Strategy selection, clan, greenhouse and minefield rolls.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

/// `menu_team_strategy_setting` values in `AiStrategy` order
/// (`aiplayer.cpp:3886-3888`).
pub const TEAM_STRATEGY_NAMES: [&str; AI_STRATEGY_MAX as usize] = [
    "random",
    "defensive",
    "missiles",
    "air",
    "sea",
    "scout horde",
    "tank horde",
    "fast attack",
    "combined arms",
    "espionage",
];

/// Parses a `menu_team_strategy_setting` value (`settings.cpp` keys
/// `red_team_strategy` … `alien_team_strategy`) the way `aiplayer.cpp:3893-3905`
/// does: a case-insensitive comparison with the ten strategy names
/// (`SDL_strcasecmp`).
///
/// Returns `None` for `random` and for unknown names — both leave the strategy to
/// the score-weighted roll, exactly like the C++ string setting whose `random`
/// score is always zero.
pub fn parse_team_strategy(value: &str) -> Option<AiStrategy> {
    TEAM_STRATEGY_NAMES
        .iter()
        .position(|name| value.eq_ignore_ascii_case(name))
        .and_then(|index| AiStrategy::try_from(index as u8).ok())
        .filter(|strategy| *strategy != AiStrategy::Random)
}

impl AiPlayer {
    // -----------------------------------------------------------------------
    // Strategy
    // -----------------------------------------------------------------------

    /// `AiPlayer::SelectStrategy` (`aiplayer.cpp:3719`) — **without map
    /// regeneration**: continents are built from the ready `SurfaceMap` with the
    /// `Continent` class logic (`continent.cpp`).
    ///
    /// The landing point is chosen by `Continent::SelectLandingSite` and written to
    /// `target_location` and to `TeamMissionSupplies[team].starting_position`
    /// (C++ writes the latter; `target_location` is the AI-side copy used by the
    /// port's consumers).
    ///
    /// Returns `false` if there is no suitable continent on the map: in C++ this
    /// switches the team to `TEAM_TYPE_NONE` (and `Ai_SetupStrategy` returns
    /// `false`).
    pub(crate) fn select_strategy(&mut self, world: &mut GameState) -> bool {
        #[cfg(feature = "telemetry")]
        let previous_strategy = self.strategy;
        let proximity_range = world.ai.settings.proximity_range;
        let mut continents = land_continents(world);
        let mut strategy_scores = [0i32; AI_STRATEGY_MAX as usize];

        let opponent = world.ai.settings.opponent;

        // `aiplayer.cpp:3765-3805`: a single viable continent on a map with
        // continents of at least 80 cells favors a tank horde.
        if opponent >= Opponent::Average as u8 {
            let mut continent_size = 0;
            for continent in &continents.list {
                continent_size = continent_size.max(continent.size);
            }

            let mut continent_score = 0;
            for index in 0..continents.list.len() {
                if continent_size <= 80 || continents.list[index].size >= 80 {
                    if continents.is_viable_continent(
                        world,
                        index,
                        true,
                        self.player_team,
                        proximity_range,
                    ) {
                        continent_score += 1;
                    } else {
                        continent_score = 100;
                    }
                }
            }

            if continent_score == 1 {
                strategy_scores[AiStrategy::TankHorde as usize] = match opponent {
                    value if value == Opponent::Average as u8 => 1,
                    value if value == Opponent::Expert as u8 => 6,
                    value if value == Opponent::Master as u8 => 12,
                    value if value == Opponent::God as u8 => 24,
                    _ => 0,
                };
            }
        }

        // `aiplayer.cpp:3807-3811`: isolation is tested before the proximity filter.
        for index in 0..continents.list.len() {
            continents.test_isolated(index, proximity_range);
        }

        // `aiplayer.cpp:3813-3830`: drop continents without a safe landing site,
        // then (for maps with a large land mass) the small ones.
        let mut continent_size = 0;
        for index in (0..continents.list.len()).rev() {
            if continents.is_viable_continent(world, index, true, self.player_team, proximity_range)
            {
                continent_size = continent_size.max(continents.list[index].size);
            } else {
                continents.list.remove(index);
            }
        }

        if continent_size > 80 {
            continents.list.retain(|continent| continent.size >= 80);
        }

        let isolated_continents = continents
            .list
            .iter()
            .filter(|continent| continent.is_isolated)
            .count() as i32;
        let continents_in_close_proximity = continents
            .list
            .iter()
            .filter(|continent| is_close_proximity(continent.bounds, proximity_range))
            .count() as i32;
        let count = continents.list.len() as i32;

        strategy_scores[AiStrategy::Missiles as usize] = count;

        if opponent >= Opponent::Apprentice as u8 {
            strategy_scores[AiStrategy::Defensive as usize] = count;
        }

        if opponent >= Opponent::Average as u8
            && strategy_scores[AiStrategy::TankHorde as usize] == 0
        {
            strategy_scores[AiStrategy::Defensive as usize] = count;

            strategy_scores[AiStrategy::ScoutHorde as usize] =
                if isolated_continents > 0 { 1 } else { count };

            if opponent >= Opponent::Master as u8 {
                strategy_scores[AiStrategy::ScoutHorde as usize] *= 2;
            }

            if opponent >= Opponent::God as u8 {
                strategy_scores[AiStrategy::ScoutHorde as usize] *= 2;
            }
        }

        strategy_scores[AiStrategy::Air as usize] = continents_in_close_proximity * 2;

        if opponent >= Opponent::Expert as u8 {
            strategy_scores[AiStrategy::Espionage as usize] = count;
        }

        strategy_scores[AiStrategy::Sea as usize] = isolated_continents * 2;
        strategy_scores[AiStrategy::FastAttack as usize] = count - continents_in_close_proximity;
        strategy_scores[AiStrategy::CombinedArms as usize] =
            (count - continents_in_close_proximity) * 2;

        self.strategy = AiStrategy::Random;

        // `aiplayer.cpp:3884-3907`: `menu_team_strategy_setting[player_team]` forces
        // a strategy only when the name is recognized **and** its score is non-zero;
        // otherwise C++ falls back to the weighted roll.
        if let Some(forced) = world
            .ai
            .settings
            .team_strategy
            .get(self.player_team.0 as usize)
            .copied()
            .flatten()
        {
            self.strategy = if strategy_scores[forced as usize] == 0 {
                AiStrategy::Random
            } else {
                forced
            };
        }

        if self.strategy == AiStrategy::Random {
            // Teams choose different strategies (C++ excludes foreign ones).
            let mut potential_strategies =
                strategy_scores.iter().filter(|score| **score > 0).count() as i32;

            for team in 0..PLAYER_TEAM_COUNT {
                let team_id = TeamId(team as u8);
                if team_id == self.player_team {
                    continue;
                }

                let other = &world.ai.players[team];
                if world.teams[team].team_type == TeamKind::Computer
                    && other.strategy != AiStrategy::Random
                {
                    potential_strategies -= 1;
                }
            }

            if potential_strategies > 0 {
                for team in 0..PLAYER_TEAM_COUNT {
                    let team_id = TeamId(team as u8);
                    if team_id == self.player_team {
                        continue;
                    }

                    if world.teams[team].team_type == TeamKind::Computer {
                        let other_strategy = world.ai.players[team].strategy;
                        if other_strategy != AiStrategy::Random {
                            strategy_scores[other_strategy as usize] = 0;
                        }
                    }
                }
            }

            let total_score: i32 = strategy_scores.iter().sum();

            if total_score > 0 {
                // One RNG roll, as in C++ (`Randomizer_Generate(total_score)`).
                let mut roll = world.rng.generate_i32(total_score) + 1;
                let mut index = 0usize;

                while index + 1 < strategy_scores.len() && roll > strategy_scores[index] {
                    roll -= strategy_scores[index];
                    index += 1;
                }

                self.strategy = AiStrategy::try_from(index as u8).unwrap_or(AiStrategy::Random);
            }
        }

        // `aiplayer.cpp:3957-3982`: strategy-dependent continent filters.
        match self.strategy {
            AiStrategy::Sea => {
                continents.list.retain(|continent| continent.is_isolated);
            }

            AiStrategy::FastAttack | AiStrategy::CombinedArms => {
                continents
                    .list
                    .retain(|continent| !is_close_proximity(continent.bounds, proximity_range));
            }

            AiStrategy::Air => {
                continents
                    .list
                    .retain(|continent| is_close_proximity(continent.bounds, proximity_range));
            }

            _ => {}
        }

        // `aiplayer.cpp:3984-3998`: avoid landing on a continent already occupied by
        // another computer team's landing point.
        for team in 0..PLAYER_TEAM_COUNT {
            let team_id = TeamId(team as u8);
            if team_id == self.player_team
                || continents.list.len() <= 1
                || world.teams[team].team_type != TeamKind::Computer
            {
                continue;
            }

            let Some(supplies) = world.mission_supplies[team].as_ref() else {
                continue;
            };

            if supplies.units.is_empty() {
                continue;
            }

            let filler = filler_at(&continents.cells, supplies.starting_position);
            let mut index = continents.list.len();

            while index > 0 && continents.list.len() > 1 {
                index -= 1;

                if continents.list[index].filler == filler {
                    continents.list.remove(index);
                }
            }
        }

        let map_center = Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2);

        // `aiplayer.cpp:4000-4026`: defensive strategies land far from the map center.
        if matches!(
            self.strategy,
            AiStrategy::Defensive | AiStrategy::Air | AiStrategy::Sea | AiStrategy::Espionage
        ) {
            let mut maximum_distance = 0;

            for continent in &continents.list {
                maximum_distance = maximum_distance.max(
                    crate::access::approximate_distance_points(map_center, continent.center()),
                );
            }

            continents.list.retain(|continent| {
                crate::access::approximate_distance_points(map_center, continent.center())
                    >= maximum_distance / 2
            });
        }

        // `aiplayer.cpp:4028-4051`: a scout horde lands near the map center.
        if self.strategy == AiStrategy::ScoutHorde {
            let mut minimum_distance = i32::from(MAP_WIDTH) + i32::from(MAP_HEIGHT);

            for continent in &continents.list {
                minimum_distance = minimum_distance.min(
                    crate::access::approximate_distance_points(map_center, continent.center()),
                );
            }

            continents.list.retain(|continent| {
                crate::access::approximate_distance_points(map_center, continent.center())
                    <= minimum_distance * 2
            });
        }

        // `aiplayer.cpp:4053-4088`: a size-weighted continent roll, then the landing
        // point on it (`Randomizer_Generate(total_continent_size)`).
        let total_continent_size: i32 =
            continents.list.iter().map(|continent| continent.size).sum();

        let result = if total_continent_size > 0 {
            let mut roll = world.rng.generate_i32(total_continent_size) + 1;
            let mut index = 0usize;

            loop {
                roll -= continents.list[index].size;

                if roll <= 0 || index + 1 >= continents.list.len() {
                    break;
                }

                index += 1;
            }

            let site =
                continents.select_landing_site(world, index, self.player_team, proximity_range);
            self.target_location = site;

            if let Some(supplies) = world.mission_supplies[self.player_team.0 as usize].as_mut() {
                supplies.starting_position = site;
            }

            let clan = self.select_team_clan(world);
            world.teams[self.player_team.0 as usize].team_clan = clan;
            apply_clan(world, self.player_team, clan);

            if self.greenhouse_ratio < 0 {
                self.roll_greenhouse_ratio(world);
            }

            if self.minefield_density < 0 {
                self.roll_minefield_density(world);
            }

            true
        } else {
            world.teams[self.player_team.0 as usize].team_type = TeamKind::None;
            false
        };

        // Ar9/D13: a strategy transition is one `ai_strategy_switches_total`
        // increment (`telemetry-catalog.md` §3). Observation only.
        #[cfg(feature = "telemetry")]
        if previous_strategy != self.strategy {
            crate::telemetry::record_strategy_switch(
                self.player_team,
                previous_strategy,
                self.strategy,
            );
        }

        result
    }
    /// `AiPlayer::SelectTeamClan` (`aiplayer.cpp:1109`).
    pub(crate) fn select_team_clan(&mut self, world: &mut GameState) -> TeamClan {
        // `menu_team_clan_setting` — an entry setting; in max_core it is stored in
        // `TeamInfo::team_clan` (P3) and applied by the caller layer.
        match self.strategy {
            AiStrategy::Defensive => {
                if world.rng.generate_i32(7) != 0 {
                    TeamClan::SevenKnights
                } else {
                    TeamClan::AxisInc
                }
            }
            AiStrategy::Missiles => {
                if world.rng.generate_i32(7) != 0 {
                    TeamClan::AyersHand
                } else {
                    TeamClan::AxisInc
                }
            }
            AiStrategy::Air => {
                if world.rng.generate_i32(7) != 0 {
                    TeamClan::TheChosen
                } else {
                    TeamClan::AxisInc
                }
            }
            AiStrategy::Sea => {
                if world.rng.generate_i32(7) != 0 {
                    TeamClan::CrimsonPath
                } else {
                    TeamClan::AxisInc
                }
            }
            AiStrategy::ScoutHorde => TeamClan::SacredEight,
            AiStrategy::TankHorde => TeamClan::Musashi,
            AiStrategy::FastAttack => TeamClan::SacredEight,
            AiStrategy::CombinedArms => {
                if world.rng.generate_i32(7) != 0 {
                    let offset = world.rng.generate_i32(3) as u8;
                    match offset {
                        0 => TeamClan::VonGriffin,
                        1 => TeamClan::AyersHand,
                        _ => TeamClan::Musashi,
                    }
                } else {
                    TeamClan::AxisInc
                }
            }
            AiStrategy::Espionage => {
                if world.rng.generate_i32(7) != 0 {
                    TeamClan::CrimsonPath
                } else {
                    TeamClan::VonGriffin
                }
            }
            _ => TeamClan::Random,
        }
    }
    /// `AiPlayer::RollGreenhouseRatio` (`aiplayer.cpp:1191`).
    pub(crate) fn roll_greenhouse_ratio(&mut self, world: &mut GameState) {
        self.greenhouse_ratio = match self.strategy {
            AiStrategy::Defensive | AiStrategy::Air | AiStrategy::Sea => {
                world.rng.generate_i32(6) as i16 + 7
            }
            AiStrategy::ScoutHorde | AiStrategy::TankHorde => 5,
            AiStrategy::Missiles
            | AiStrategy::FastAttack
            | AiStrategy::CombinedArms
            | AiStrategy::Espionage => world.rng.generate_i32(4) as i16 + 4,
            _ => 0,
        };
    }
    /// `AiPlayer::RollMinefieldDensity` (`aiplayer.cpp:1217`).
    pub(crate) fn roll_minefield_density(&mut self, world: &mut GameState) {
        if world.ai.settings.opponent >= Opponent::Average as u8 {
            self.minefield_density = match self.strategy {
                AiStrategy::Air | AiStrategy::Sea => {
                    if world.rng.generate_i32(100) + 1 < 50 {
                        let first = world.rng.generate_i32(5);
                        let second = world.rng.generate_i32(5);
                        ((first + second) * 6) as i16
                    } else {
                        0
                    }
                }
                AiStrategy::Defensive => {
                    let first = world.rng.generate_i32(7);
                    let second = world.rng.generate_i32(7);
                    ((first + second) * 12) as i16
                }
                AiStrategy::ScoutHorde | AiStrategy::TankHorde => 0,
                AiStrategy::Missiles
                | AiStrategy::FastAttack
                | AiStrategy::CombinedArms
                | AiStrategy::Espionage => {
                    if world.rng.generate_i32(100) + 1 < 25 {
                        let first = world.rng.generate_i32(5);
                        let second = world.rng.generate_i32(5);
                        ((first + second) * 6) as i16
                    } else {
                        0
                    }
                }
                _ => 0,
            };
        } else {
            self.minefield_density = 0;
        }
    }
}

/// Applying a clan to the team's unit values (`ResourceManager_InitClanUnitValues`).
///
/// Like the C++ function, this is a full re-initialization, not an increment:
/// `ClearComplexes()` + `TeamUnits::Init()` rebuild the clean `SC_ATTRI` base
/// before `SetClanUpgradesFromClans` adds the clan deltas, and the result is
/// written to both base and current values. Calling it again (or with another
/// clan) therefore cannot stack trade-offs.
pub(crate) fn apply_clan(world: &mut GameState, team: TeamId, clan: TeamClan) {
    let team_index = team.0 as usize;
    world.team_units[team_index].init_clan_unit_values(clan);
}
