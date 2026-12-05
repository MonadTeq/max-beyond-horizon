//! The AI's pre-deployment purchases — `AiPlayer::RollTeamMissionSupplies`.
//!
//! # Oracle
//!
//! `AiPlayer::RollTeamMissionSupplies` (`aiplayer.cpp:1305-1645`) is called from
//! `AiPlayer::SelectStrategy` (`aiplayer.cpp:4075`), i.e. inside `Ai_SetupStrategy`
//! (`game_manager.cpp:3098`) **before** `GameManager_PopulateMapWithResources`
//! (`:3106`) and the landings (`GameManager_ProcessTeamMissionSupplyUnits`,
//! `:3110`). The AI therefore spends its starting deposit on units and attribute
//! upgrades *before* the first unit touches the map, exactly like a human in the
//! `CargoMenu` (`cargomenu.cpp:546-566` `BuyUnit`, `upgradecontrol.cpp:134-140`,
//! `cargomenu.cpp:430-459` `CommitUpgradeChanges`):
//!
//! 1. the deposit starts at `settings["start_gold"]` plus the clan credits
//!    (`aiplayer.cpp:1314-1318`; in `SC_CLANS` every clan has 0 credits —
//!    `Clans::GetCredits`, the same constant the human `CargoMenu` uses,
//!    `max_app::mobilize::Mobilization::new`);
//! 2. the free mission loadout (`GetMissionLoadout` → `SC_L0001`) is appended
//!    first, then the strategy's unit list (`AddUnitToTeamMissionSupplies`,
//!    `:1257-1284`): a unit costs `Ai_GetNormalRateBuildCost` plus `cargo / 5`,
//!    the cargo is clamped to what the remaining deposit can carry, and at most
//!    20 units are bought;
//! 3. `ChooseInitialUpgrades` (`:2056-2073`) buys attribute upgrades from the
//!    strategy's build orders until the deposit no longer covers the cheapest
//!    one — the same `ChooseUpgrade`/`UpgradeUnitType` the in-match turn loop
//!    uses (`aiplayer.cpp:2503-2522`).
//!
//! The unspent remainder does **not** join the match economy: the treasury starts
//! at zero (owner decision 2026-12-02, see [`crate::deploy`]).
//!
//! # Where it is ported
//!
//! `deploy::deploy_starting_units_with` runs the roll for every computer slot
//! before any landing, then lands the returned list — the oracle order. Human
//! slots keep the loadout the `CargoMenu` produced ([`crate::deploy::TeamDeployment`]).
//!
//! The outcome only depends on the match settings, the strategy, the clan and the
//! team's unit values; the only RNG draws are the `Randomizer_Generate` calls of
//! the strategy arms (the upgrade budget) and `SelectTeamClan`, so the roll is
//! reproducible from the match seed like the rest of the setup.

use crate::deploy::{TeamSupply, DEFAULT_MISSION_LOADOUT};
use crate::enums::{AiStrategy, TeamClan, UnitType, VictoryType};
use crate::game::GameState;

use super::build_orders::is_buildable;
use super::research::choose_initial_upgrades;
use super::strategy::{normal_rate_build_cost, AiPlayer};

/// `mission_supplies->units.GetCount() < 20` (`aiplayer.cpp:1262`) — the loadout
/// limit of the mobilization screen.
pub const MAX_MISSION_SUPPLY_UNITS: usize = 20;

/// One cargo point costs 1/5 of a unit's build cost (`supplies / 5`,
/// `aiplayer.cpp:1271`).
pub const SUPPLY_CARGO_COST_DIVISOR: i32 = 5;

/// `TeamMissionSupplies` after `AiPlayer::RollTeamMissionSupplies`.
///
/// `units` is the final list (the free mission loadout plus the purchases) in
/// landing order; `team_gold` is the unspent deposit, burned at landing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiMissionSupplies {
    /// `units`/`cargos` — the landing list.
    pub units: Vec<TeamSupply>,
    /// `team_gold` — the deposit left after the purchases.
    pub team_gold: u32,
}

/// `Clans::GetCredits(clan_id)` (`resource_manager.cpp:1654-1660`).
///
/// All clans of `SC_CLANS` carry zero credits, which is also what the port's
/// `CargoMenu` shows for a human team (`max_app::mobilize::Mobilization::new`):
/// the deposit is `start_gold` alone.
fn clan_credits(_clan: TeamClan) -> u32 {
    0
}

impl AiPlayer {
    /// `AiPlayer::AddUnitToTeamMissionSupplies` (`aiplayer.cpp:1257-1284`).
    ///
    /// Returns `false` when the type is not buildable, the list is full or the
    /// deposit does not cover the bare build cost — the C++ `while (...) {}`
    /// purchase loops of [`Self::roll_team_mission_supplies`] stop on `false`.
    pub(crate) fn add_unit_to_team_mission_supplies(
        &self,
        world: &GameState,
        unit_type: UnitType,
        supplies: u16,
        out: &mut AiMissionSupplies,
    ) -> bool {
        let build_cost = normal_rate_build_cost(world, self.player_team, unit_type);
        let team_gold = out.team_gold as i32;

        if !is_buildable(unit_type) || out.units.len() >= MAX_MISSION_SUPPLY_UNITS {
            return false;
        }

        if build_cost > team_gold {
            return false;
        }

        // `supplies = (team_gold - build_cost) * 5` — the cargo the deposit can still
        // carry after the bare build cost (`aiplayer.cpp:1264-1266`).
        let mut supplies = i32::from(supplies);

        if supplies > (team_gold - build_cost) * SUPPLY_CARGO_COST_DIVISOR {
            supplies = (team_gold - build_cost) * SUPPLY_CARGO_COST_DIVISOR;
        }

        out.units.push(TeamSupply {
            unit_type,
            cargo: supplies.max(0) as u16,
        });
        out.team_gold = (team_gold - (supplies / SUPPLY_CARGO_COST_DIVISOR + build_cost)) as u32;

        true
    }

    /// `AiPlayer::GetVictoryConditionsFactor` (`aiplayer.cpp:1286-1303`).
    ///
    /// The strategy arms add surveyors and extra builders only when the match is
    /// long enough: a duration victory at 100+ turns scores 1, at 200+ — 2; any
    /// other victory type scores 2 at once.
    pub(crate) fn victory_conditions_factor(&self, world: &GameState) -> i32 {
        if world.victory_type != VictoryType::Duration {
            return 2;
        }

        if world.victory_limit < 100 {
            0
        } else if world.victory_limit < 200 {
            1
        } else {
            2
        }
    }

    /// `AiPlayer::RollTeamMissionSupplies` (`aiplayer.cpp:1305-1645`).
    ///
    /// `clan` — the clan `SelectTeamClan` returned for this strategy (the C++
    /// caller passes it directly); `start_gold` — `settings["start_gold"]`.
    pub(crate) fn roll_team_mission_supplies(
        &mut self,
        world: &mut GameState,
        clan: TeamClan,
        start_gold: u32,
    ) -> AiMissionSupplies {
        let mut out = AiMissionSupplies {
            units: DEFAULT_MISSION_LOADOUT.to_vec(),
            team_gold: start_gold.wrapping_add(clan_credits(clan)),
        };

        // `TEAM_CLAN_AXIS_INC` fields fewer support units in every arm.
        let not_axis = clan != TeamClan::AxisInc;
        let factor = self.victory_conditions_factor(world);

        match self.strategy {
            AiStrategy::Defensive => {
                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );

                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);

                if not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        8,
                        &mut out,
                    );
                }

                let budget = factor_budget(world.rng.generate_i32(5) + 4, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::MineLayer, 16, &mut out);

                if factor > 1 {
                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Engineer,
                        8,
                        &mut out,
                    ) {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Engineer,
                            24,
                            &mut out,
                        );
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Constructor,
                            20,
                            &mut out,
                        );
                    }
                } else {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                    let budget = out.team_gold / 2;
                    self.roll_initial_upgrades(world, &mut out, budget);

                    if world.ai.settings.opponent >= crate::enums::Opponent::Average as u8 {
                        while self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Tank,
                            0,
                            &mut out,
                        ) {}
                    } else {
                        while self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Tank,
                            0,
                            &mut out,
                        ) {
                            self.add_unit_to_team_mission_supplies(
                                world,
                                UnitType::MissileCrawler,
                                0,
                                &mut out,
                            );
                        }
                    }
                }
            }
            AiStrategy::Missiles => {
                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);

                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        0,
                        &mut out,
                    );
                }

                let budget = factor_budget(world.rng.generate_i32(5) + 4, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                }

                while self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out) {
                    if factor > 1 {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Constructor,
                            20,
                            &mut out,
                        );
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Engineer,
                            8,
                            &mut out,
                        );
                    }

                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::MissileCrawler,
                        0,
                        &mut out,
                    );
                }
            }
            AiStrategy::Air => {
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        4,
                        &mut out,
                    );
                }

                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 8, &mut out);
                }

                let budget = factor_budget(world.rng.generate_i32(4) + 1, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);

                    if not_axis {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Constructor,
                            40,
                            &mut out,
                        );
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Engineer,
                            8,
                            &mut out,
                        );
                    }
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 1 {
                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        40,
                        &mut out,
                    ) {}
                } else {
                    let budget = out.team_gold / 2;
                    self.roll_initial_upgrades(world, &mut out, budget);

                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::MissileCrawler,
                        0,
                        &mut out,
                    ) {}
                }
            }
            AiStrategy::Sea => {
                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );

                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        0,
                        &mut out,
                    );
                }

                let budget = factor_budget(world.rng.generate_i32(4) + 1, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                self.add_unit_to_team_mission_supplies(world, UnitType::MobileAntiAir, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        40,
                        &mut out,
                    );
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 8, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 1 {
                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        40,
                        &mut out,
                    ) {}
                } else {
                    let budget = out.team_gold / 2;
                    self.roll_initial_upgrades(world, &mut out, budget);

                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Scout,
                        0,
                        &mut out,
                    ) {}
                }
            }
            AiStrategy::ScoutHorde => {
                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                let budget = factor_budget(world.rng.generate_i32(4) + 2, out.team_gold, 8);
                self.roll_initial_upgrades(world, &mut out, budget);

                while self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out) {}
            }
            AiStrategy::TankHorde => {
                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::RepairUnit, 0, &mut out);

                let budget = factor_budget(world.rng.generate_i32(6) + 1, out.team_gold, 8);
                self.roll_initial_upgrades(world, &mut out, budget);

                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                while self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out) {}
            }
            AiStrategy::FastAttack => {
                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::AssaultGun, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::AssaultGun, 0, &mut out);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        0,
                        &mut out,
                    );
                }

                let budget = factor_budget(world.rng.generate_i32(5) + 3, out.team_gold, 12);
                self.roll_initial_upgrades(world, &mut out, budget);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                }

                while self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out) {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::AssaultGun,
                        0,
                        &mut out,
                    );
                    self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::AssaultGun,
                        0,
                        &mut out,
                    );

                    if factor > 1 {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Constructor,
                            20,
                            &mut out,
                        );
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Engineer,
                            8,
                            &mut out,
                        );
                    }
                }
            }
            AiStrategy::CombinedArms => {
                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        0,
                        &mut out,
                    );
                }

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );
                self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);

                let budget = factor_budget(world.rng.generate_i32(10) + 3, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                while self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out) {
                    if factor > 1 {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Constructor,
                            20,
                            &mut out,
                        );
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::Engineer,
                            8,
                            &mut out,
                        );
                    }

                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::MissileCrawler,
                        0,
                        &mut out,
                    );
                    self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out);
                }
            }
            AiStrategy::Espionage => {
                if not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                self.add_unit_to_team_mission_supplies(world, UnitType::Scanner, 0, &mut out);
                self.add_unit_to_team_mission_supplies(
                    world,
                    UnitType::MissileCrawler,
                    0,
                    &mut out,
                );
                self.add_unit_to_team_mission_supplies(world, UnitType::Scout, 0, &mut out);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        0,
                        &mut out,
                    );
                }

                let budget = factor_budget(world.rng.generate_i32(11) + 2, out.team_gold, 16);
                self.roll_initial_upgrades(world, &mut out, budget);

                if factor > 0 && not_axis {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Engineer, 0, &mut out);
                }

                if factor > 1 {
                    self.add_unit_to_team_mission_supplies(world, UnitType::Surveyor, 0, &mut out);
                }

                if factor > 1 {
                    while self.add_unit_to_team_mission_supplies(
                        world,
                        UnitType::Constructor,
                        20,
                        &mut out,
                    ) {}
                } else {
                    while self.add_unit_to_team_mission_supplies(world, UnitType::Tank, 0, &mut out)
                    {
                        self.add_unit_to_team_mission_supplies(
                            world,
                            UnitType::MissileCrawler,
                            0,
                            &mut out,
                        );
                    }
                }
            }
            // `AI_STRATEGY_RANDOM` has no arm in the C++ switch: only the final
            // `ChooseInitialUpgrades` below runs.
            AiStrategy::Random => {}
        }

        // `ChooseInitialUpgrades(mission_supplies->team_gold)` (`aiplayer.cpp:1644`).
        let budget = out.team_gold;
        self.roll_initial_upgrades(world, &mut out, budget);

        out
    }

    /// `AiPlayer::ChooseInitialUpgrades` (`aiplayer.cpp:2056`) on the deposit of the
    /// roll: `budget` limits this call (the arms pass a fraction of the deposit),
    /// the spend is charged to `out.team_gold` like the C++ wallet.
    fn roll_initial_upgrades(
        &mut self,
        world: &mut GameState,
        out: &mut AiMissionSupplies,
        budget: u32,
    ) {
        choose_initial_upgrades(self, world, &mut out.team_gold, budget);
    }
}

/// `((Randomizer_Generate(n) + offset) * team_gold) / divisor`.
///
/// The C++ arms compute the upgrade budget as a fraction of the deposit:
/// `((Randomizer_Generate(5) + 4) * team_gold) / 16` etc. The arithmetic is
/// 32-bit like the original (`int32_t team_gold` argument).
fn factor_budget(roll: i32, team_gold: u32, divisor: u32) -> u32 {
    ((roll as i64 * i64::from(team_gold)) / i64::from(divisor)) as u32
}

#[cfg(test)]
#[path = "supplies_tests.rs"]
mod tests;
