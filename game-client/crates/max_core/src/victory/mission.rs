//! Mission win/loss rules ported from the mission scripts.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// Team status by mission rules (`WinLossHandler::TestWinLossConditions`).
///
/// `None` — an unknown mission (in C++ `SDL_assert(0)` in
/// `WinLoss_EvaluateStatus`); the caller substitutes `GENERIC`, as
/// `winloss.cpp:77`.
///
/// Each branch is a verbatim translation of a Lua script from `assets/PATCHES.RES`
/// (the resource code is given in the comment).
pub(crate) fn mission_win_loss(
    state: &GameState,
    category: MissionCategory,
    mission_index: u16,
    team: TeamId,
) -> Option<WinLossState> {
    use WinLossState::{Generic, Lost, Pending, Won};

    let red = team == TeamId::RED;
    // Common script prologue: `b` — "team is alive" (PENDING or GENERIC).
    let base = |alive_state| survival_status(state, team, alive_state);

    let status = match category {
        // --- Training missions (SC_T0001..SC_T0015, SAVE1..15.TRA) ---
        MissionCategory::Training => match mission_index {
            // SC_T0001
            1 => {
                let a;
                if has_materials(state, TeamId::RED, CargoType::Raw) < 1
                    || has_materials(state, TeamId::RED, CargoType::Fuel) < 1
                    || count_ready_units(state, TeamId::RED, UnitType::MaterialStorage) <= 0
                {
                    if count_ready_units(state, TeamId::RED, UnitType::MiningStation) > 0
                        && count_ready_units(state, TeamId::RED, UnitType::Engineer) > 0
                    {
                        a = Pending;
                    } else {
                        a = Lost;
                    }
                } else {
                    a = Won;
                }
                a
            }
            // SC_T0002
            2 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, team, UnitType::LightVehiclePlant) > 0
                            && count_ready_units(state, team, UnitType::GunTurret) > 0
                        {
                            b = Won;
                        } else if (count_ready_units(state, team, UnitType::Engineer) > 0
                            || count_ready_units(state, team, UnitType::GunTurret) > 0)
                            && (count_ready_units(state, team, UnitType::Constructor) > 0
                                || count_ready_units(state, team, UnitType::LightVehiclePlant) > 0)
                        {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0003
            3 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, team, UnitType::HeavyVehiclePlant) > 0
                            && count_ready_units(state, team, UnitType::Scout) > 2
                        {
                            b = Won;
                        } else if (count_ready_units(state, team, UnitType::LightVehiclePlant) > 0
                            || count_ready_units(state, team, UnitType::Scout) > 2)
                            && count_ready_units(state, team, UnitType::MiningStation) > 0
                            && (count_ready_units(state, team, UnitType::Constructor) > 0
                                || count_ready_units(state, team, UnitType::HeavyVehiclePlant) > 0)
                        {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0004
            4 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        let (raw_mining_max, _fuel, _gold) = count_total_mining(state, team);
                        if raw_mining_max < 22 {
                            if count_ready_units(state, team, UnitType::Constructor) > 0
                                && count_ready_units(state, team, UnitType::MiningStation) > 0
                            {
                                b = Pending;
                            } else {
                                b = Lost;
                            }
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0005
            5 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::GREEN, UnitType::MiningStation) > 0 {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0006
            6 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if get_total_units_being_constructed(state, team, UnitType::GunTurret) > 0 {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0007
            7 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if get_total_power_consumption(state, team, UnitType::LightVehiclePlant)
                            + get_total_power_consumption(state, team, UnitType::HeavyVehiclePlant)
                            > 1
                            && get_total_mining(state, team, CargoType::Fuel)
                                - get_total_consumption(state, team, CargoType::Fuel)
                                > 0
                        {
                            b = Won;
                        } else if count_ready_units(state, team, UnitType::LightVehiclePlant)
                            + count_ready_units(state, team, UnitType::HeavyVehiclePlant)
                            > 1
                            && count_ready_units(state, team, UnitType::MiningStation) > 0
                        {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0008
            8 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if has_materials(state, team, CargoType::Gold) > 0 {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0009
            9 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if has_unit_above_mark_level(state, team, UnitType::Tank, 1) {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0010
            10 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if state.teams[team.0 as usize].team_points > 0 {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0011
            11 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if has_unit_experience(state, team, UnitType::Infiltrator) {
                            b = Won;
                        } else if count_ready_units(state, TeamId::RED, UnitType::TrainingHall) > 0
                            && count_ready_units(state, TeamId::RED, UnitType::Habitat) > 0
                            && count_ready_units(state, TeamId::RED, UnitType::MiningStation) > 0
                        {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0012
            12 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::RED, UnitType::LandMine) > 0
                            && count_casualties(state, TeamId::GREEN, UnitType::LandMine) > 0
                        {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0013
            13 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::RED, UnitType::Tank) < 3
                            || count_damaged_units(state, TeamId::RED, UnitType::Tank) > 0
                        {
                            if count_casualties(state, TeamId::RED, UnitType::Tank) > 0 {
                                b = Lost;
                            } else {
                                b = Pending;
                            }
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0014
            14 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::RED, UnitType::Tank) < 3
                            || count_units_with_reduced_attrib(
                                state,
                                TeamId::RED,
                                UnitType::Tank,
                                ATTRIB_AMMO,
                            ) > 0
                        {
                            if count_casualties(state, TeamId::RED, UnitType::Tank) > 0 {
                                b = Lost;
                            } else {
                                b = Pending;
                            }
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_T0015
            15 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if get_research_level(state, TeamId::RED, ResearchTopic::Armor) > 0 {
                            b = Won;
                        } else if count_ready_units(state, TeamId::RED, UnitType::ResearchCentre)
                            > 0
                        {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            _ => default_win_loss_conditions(state, team),
        },

        // --- Single player scenarios (SC_S0001..SC_S0024, SAVE1..24.SCE) ---
        MissionCategory::Scenario => match mission_index {
            // SC_S0009: a scenario comparing team points.
            9 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if i64::from(state.teams[TeamId::RED.0 as usize].team_points)
                            > i64::from(state.teams[TeamId::GREEN.0 as usize].team_points)
                        {
                            b = Won;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_S0018: green has 0 research centers → red wins.
            18 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::GREEN, UnitType::ResearchCentre) > 0 {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_S0024: green has 0 greenhouses → red wins.
            24 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::GREEN, UnitType::EcoSphere) > 0 {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            _ => default_win_loss_conditions(state, team),
        },

        // --- Campaign (SC_C0001..SC_C0009, SAVE1..9.CAM) ---
        MissionCategory::Campaign => match mission_index {
            // SC_C0001: green lost its research center → red loses;
            // 0 greenhouses at green → victory.
            1 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::GREEN, UnitType::ResearchCentre) == 0 {
                            b = Lost;
                        } else if count_ready_units(state, TeamId::GREEN, UnitType::EcoSphere) > 0 {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_C0002: losing red's research center → defeat; the turn
            // limit → victory.
            2 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_casualties(state, TeamId::RED, UnitType::ResearchCentre) > 0 {
                            b = Lost;
                        } else if team_turn_value(state) < team_turn_victory_limit(state) {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_C0003: supplies and the saboteur.
            3 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::RED, UnitType::SupplyTruck)
                            + count_ready_units(state, TeamId::GREEN, UnitType::SupplyTruck)
                            < 2
                        {
                            b = Lost;
                        } else if count_ready_units(state, TeamId::RED, UnitType::SupplyTruck) > 1 {
                            b = Won;
                        } else if count_ready_units(state, TeamId::RED, UnitType::Infiltrator) > 0 {
                            b = Pending;
                        } else {
                            b = Lost;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_C0004 / SC_C0005 / SC_C0009: 0 greenhouses at green → victory.
            4 | 5 | 9 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        if count_ready_units(state, TeamId::GREEN, UnitType::EcoSphere) > 0 {
                            b = Pending;
                        } else {
                            b = Won;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_C0008: alien units, turn limit.
            8 => {
                let mut b = base(Pending);
                if red {
                    if b != Lost {
                        let alien = |team: TeamId| {
                            count_ready_units(state, team, UnitType::AlienPlane)
                                + count_ready_units(state, team, UnitType::AlienTank)
                                + count_ready_units(state, team, UnitType::AlienAssaultGun)
                                + count_ready_units(state, team, UnitType::Juggernaut)
                        };
                        let c = alien(TeamId::RED);
                        let d = alien(TeamId::GREEN);

                        if c + d < 4 {
                            b = Lost;
                        } else if c > 3 {
                            b = Generic;
                        } else if team_turn_value(state) >= team_turn_victory_limit(state) {
                            b = Lost;
                        } else {
                            b = Pending;
                        }
                    }
                } else if b != Lost {
                    b = Generic;
                }
                b
            }
            // SC_C0006 / SC_C0007 and others — the generic script.
            _ => default_win_loss_conditions(state, team),
        },

        // --- Custom / Multiplayer / Hot-seat / Demo / MPS — SC_L0002 ---
        _ => default_win_loss_conditions(state, team),
    };

    Some(status)
}
