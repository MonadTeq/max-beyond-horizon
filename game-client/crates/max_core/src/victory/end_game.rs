//! End-of-game evaluation and condition checks.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `WinLoss_EvaluateStatus` (`winloss.cpp:53`) — a verbatim port.
///
/// `turn_counter` is kept for C++ signature compatibility; the predicates read
/// [`GameState::turn_counter`] (like `MAX_REGISTRY.TeamTurnValue`).
pub(crate) fn evaluate_status(state: &GameState, turn_counter: i32) -> WinLossStatus {
    let _ = turn_counter;

    let mut status = WinLossStatus {
        mission_type: state.mission_category as i32,
        team_type: [0; TEAM_SLOTS],
        team_status: [WinLossState::Generic; TEAM_SLOTS],
        team_rank: [0; TEAM_SLOTS],
        teams_total: 0,
        teams_in_play: 0,
        teams_humans_in_play: 0,
        teams_non_computers: 0,
    };
    let mut teams_in_play = [0u16; TEAM_SLOTS];

    for team in 0..TEAM_SLOTS - 1 {
        status.team_type[team] = state.teams[team].team_type as i32;
    }

    for team in 0..TEAM_SLOTS {
        let team_id = TeamId(team as u8);
        let kind = state.teams[team].team_type;

        // C++: `PLAYER_TEAM_ALIEN` has `team_type = TEAM_TYPE_NONE` (`ResourceManager_InitTeamInfo`),
        // so the service derelict team does not enter `teams_total`/
        // `teams_in_play` and does not participate in victory conditions. In max_core the
        // `ALIEN` slot is marked `Computer`, so we skip it explicitly.
        if team == TeamId::ALIEN.0 as usize || kind == TeamKind::None {
            continue;
        }

        status.team_status[team] =
            mission_win_loss(state, state.mission_category, state.mission_index, team_id)
                .unwrap_or(WinLossState::Generic);

        status.teams_total += 1;

        if kind != TeamKind::Computer {
            status.teams_non_computers += 1;
        }

        if status.team_status[team] != WinLossState::Lost && kind != TeamKind::Eliminated {
            if kind != TeamKind::Computer {
                status.teams_humans_in_play += 1;
            }

            teams_in_play[status.teams_in_play as usize] = team as u16;
            status.teams_in_play += 1;
        }
    }

    // C++ bubble sort (`winloss.cpp:98`): by descending points, and on
    // equality by "base worth" (higher worth — higher).
    for i in 0..(status.teams_in_play as usize).saturating_sub(1) {
        for j in (i + 1)..(status.teams_in_play as usize) {
            let left = teams_in_play[i] as usize;
            let right = teams_in_play[j] as usize;

            if state.teams[left].team_points < state.teams[right].team_points {
                teams_in_play.swap(i, j);
            } else if state.teams[right].team_points == state.teams[left].team_points {
                let difference = get_total_worth_of_assets(state, TeamId(left as u8))
                    - get_total_worth_of_assets(state, TeamId(right as u8));

                if difference < 0 {
                    teams_in_play.swap(i, j);
                }
            }
        }
    }

    for i in 0..status.teams_in_play as usize {
        status.team_rank[teams_in_play[i] as usize] = i as i32 + 1;
    }

    status
}

/// `menu_check_end_game_conditions` (`menu.cpp:548`) for the generic
/// game rules (without UI).
///
/// End-of-game conditions (checked for each team, as in C++):
/// 1. the local player's status is `WON`/`LOST`;
/// 2. one player remains (`teams_in_play == 1`, `teams_total > 1`) and it is not
///    `PENDING`;
/// 3. no players remain (`teams_in_play == 0`);
/// 4. all humans are eliminated, but not all were computers;
/// 5. `VICTORY_TYPE_DURATION` and the turn limit is reached;
/// 6. `VICTORY_TYPE_SCORE` and the team points ≥ the limit.
///
/// Additionally (non-network branch, `menu.cpp:593-609`): if the
/// local player's status is `GENERIC` and a human team lost, it is
/// marked `TeamKind::Eliminated`.
///
/// Returns `true` if the game is over (`menu_wrap_up_game`).
pub(crate) fn check_end_game_conditions(state: &mut GameState) -> bool {
    let status = evaluate_status(state, state.turn_counter);
    let player_team = state.player_team.0 as usize;

    for team in 0..TEAM_SLOTS {
        let kind = state.teams[team].team_type;

        if team == TeamId::ALIEN.0 as usize || kind == TeamKind::None {
            continue;
        }

        let player_status = status.team_status[player_team];
        let turn_limit_reached = state.victory_type == VictoryType::Duration
            && state.victory_limit <= state.turn_counter;
        let score_limit_reached = state.victory_type == VictoryType::Score
            && kind != TeamKind::None
            && state.teams[team].team_points as i64 >= i64::from(state.victory_limit);

        let end = player_status == WinLossState::Won
            || player_status == WinLossState::Lost
            || (player_status != WinLossState::Pending
                && status.teams_in_play == 1
                && status.teams_total > 1)
            || status.teams_in_play == 0
            || (status.teams_humans_in_play == 0 && status.teams_non_computers > 0)
            || turn_limit_reached
            || score_limit_reached;

        if end {
            return true;
        }

        if player_status == WinLossState::Generic
            && kind == TeamKind::Player
            && status.team_status[team] == WinLossState::Lost
        {
            // A network game in C++ returns true; the local one marks the team
            // eliminated and continues. max_core is lockstep, so we take
            // the non-network branch.
            if state.network_game {
                return true;
            }

            state.teams[team].team_type = TeamKind::Eliminated;
        }
    }

    false
}
