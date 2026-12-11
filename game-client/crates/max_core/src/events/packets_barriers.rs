//! Turn, barrier, chat and complex packets plus the test and network command builders.
//! Split from `events` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// 06 / 52 / 45 / 00 / 01 — end of turn and barriers
// ---------------------------------------------------------------------------

pub(crate) fn apply_packet_06(
    state: &mut GameState,
    packet: &crate::input::Packet06FinishedTurn,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    // `GameManager_RefreshOrders` (`game_manager.cpp:838-891`) runs right before
    // `Remote_SendNetPacket_06`: it credits the turn's mining into the complex
    // stocks (`Access_UpdateResourcesTotal`) and only then determines the shortage
    // (`GameManager_OptimizeProduction`). Doing it in the `06` application keeps
    // every peer at the same deterministic point — the end-of-turn resource
    // processing of the oracle (manual defect "resources are not spent/credited
    // at the end of the turn").
    //
    // A team that already closed its turn **in-core** — the AI's `>120`
    // `GameManager_RefreshOrders` (`aiplayer.cpp:2845-2848`, `AiPlayer::CheckEndTurn`)
    // — has run that pass already. The remote `06` receiver only sets
    // `finished_turn` (`remote.cpp:1947`); a second refresh would credit and
    // optimize the complexes twice.
    //
    // A **repeated** 06 (the reconnect/repeat path of the network loop, which keeps
    // re-sending the one-shot signal while a peer's turn is awaited) is a no-op for
    // a team that is already closed: the packet must not move the phase of the team
    // that plays now (`GameState = END_TURN` would stop a computer team's
    // `AiPlayer::CheckEndTurn` from closing its own turn).
    if state.teams[packet.team.0 as usize].finished_turn {
        return ApplyOutcome::Ignored;
    }

    // A received 06 is the closing peer's `GameManager_RefreshOrders` result: the
    // sender only transmits it after its own close passed the shortage gate, and
    // the oracle's `Remote_ReceiveNetPacket_06` (`remote.cpp:1947`) sets
    // `finished_turn` unconditionally. The pass is therefore **forced** here — the
    // shortage gate lives in the local close
    // ([`crate::universe::GameUniverse::end_local_turn`]).
    if !state.refresh_orders(packet.team, true) {
        return ApplyOutcome::Ignored;
    }

    mark_finished_turn(state, packet.team);

    ApplyOutcome::Applied
}

/// The tail of `GameManager_RefreshOrders` (`game_manager.cpp:868-888`): the team's
/// turn is closed, the built-in AI fallback of the slot is spent (it covers one
/// turn) and, in Turn Based, the phase becomes `GAME_STATE_9_END_TURN`.
///
/// Split from the end-of-turn economy pass ([`GameState::refresh_orders`]) so that
/// the local close can run the shortage gate itself and only then mark the turn
/// closed — exactly the order of the oracle, which never marks `finished_turn` on
/// the `return false` path (`game_manager.cpp:854-856`).
///
/// Returns `false` for a team outside the state (nothing to mark).
pub(crate) fn mark_finished_turn(state: &mut GameState, team: TeamId) -> bool {
    if state.teams.get(team.0 as usize).is_none() {
        return false;
    }

    state.teams[team.0 as usize].finished_turn = true;

    // The `BuiltinForTurn` fallback of the modular AI (`ai-plugin-design.md` §4.5)
    // covers exactly one turn: once the slot's turn is closed, the built-in AI no
    // longer drives it (`GameState::begin_builtin_fallback`).
    if let Some(fallback) = state.builtin_fallback.get_mut(usize::from(team.0)) {
        *fallback = false;
    }

    if state.play_mode == crate::enums::PlayMode::TurnBased {
        state.game_state = crate::enums::GameStateType::EndTurn;
    } else {
        // `GameManager_HandleTurnTimer()` — UI; the check "are there still
        // unfinished teams" is for logs/messages.
        let _pending = !state.are_teams_finished_turn();
    }

    true
}

pub(crate) fn apply_packet_52(
    state: &mut GameState,
    packet: &crate::input::Packet52EndTurnBarrier,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }
    state.turn_indices[packet.team.0 as usize] = packet.counter;
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_45(
    state: &mut GameState,
    packet: &crate::input::Packet45CrcBarrier,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }
    state.next_turn_indices[packet.team.0 as usize] = packet.next_turn_index;
    state.team_data_crc16[packet.team.0 as usize] = packet.crc16;
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_00(
    state: &mut GameState,
    packet: &crate::input::Packet00TurnBarrier,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }
    state.frame_sync_counter[packet.team.0 as usize] = packet.counter;
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_01(
    state: &mut GameState,
    packet: &crate::input::Packet01FrameBarrier,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }
    state.frame_sync_counter2[packet.team.0 as usize] = packet.counter;
    ApplyOutcome::Applied
}

// ---------------------------------------------------------------------------
// 18 / 11 / 53 — chat, complexes
// ---------------------------------------------------------------------------

pub(crate) fn apply_packet_18(
    state: &mut GameState,
    packet: &crate::input::Packet18Chat,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.sender) {
        return ApplyOutcome::Ignored;
    }
    state.chat_log.push((packet.sender, packet.message.clone()));
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_11(
    state: &mut GameState,
    packet: &crate::input::Packet11ComplexOrder,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    let Some(complex) = state.complex_mut(packet.team, packet.complex_id) else {
        return ApplyOutcome::Ignored;
    };

    complex.raw = packet.raw;
    complex.fuel = packet.fuel;
    complex.gold = packet.gold;
    complex.power = packet.power;
    complex.workers = packet.workers;
    complex.buildings = packet.buildings;
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_53(
    state: &mut GameState,
    packet: &crate::input::Packet53ComplexSummary,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    // Apply all entries; missing complexes are skipped (like
    // `TeamUnits::ReadComplexPacket` with `GetComplex(id)` == nullptr in the port).
    for entry in &packet.complexes {
        if let Some(complex) = state.complex_mut(packet.team, entry.complex_id) {
            complex.raw = entry.values[0];
            complex.fuel = entry.values[1];
            complex.gold = entry.values[2];
            complex.power = entry.values[3];
            complex.workers = entry.values[4];
            complex.buildings = entry.values[5];
        }
    }

    ApplyOutcome::Applied
}

// ---------------------------------------------------------------------------
// Helpers for tests and the network layer
// ---------------------------------------------------------------------------

/// Builds a `P1` payload with an order, keeping the other fields as on `unit`.
pub fn payload_p1_for(
    order: UnitOrder,
    state: UnitOrderState,
    prior_order: UnitOrder,
    prior_state: UnitOrderState,
) -> PayloadP1 {
    PayloadP1 {
        order,
        state,
        prior_order,
        prior_state,
        disabled_reaction_fire: false,
    }
}

/// Builds command 08 with a `P1`-level payload.
pub fn command_order_p1(unit: UnitId, p1: PayloadP1) -> Command {
    Command::Order(Packet08Order {
        unit,
        payload: OrderPayload::P1(p1),
    })
}

/// Builds command 38 "movement along a linear route" (as
/// `GroundPath::AppendLinearSteps`).
pub fn command_move_linear(
    unit: UnitId,
    from: Point,
    to: Point,
    order: UnitOrder,
    state: UnitOrderState,
) -> Command {
    let mut steps = Vec::new();
    let mut x = i32::from(to.x) - i32::from(from.x);
    let mut y = i32::from(to.y) - i32::from(from.y);

    while x != 0 || y != 0 {
        let step_x = x.signum() as i8;
        let step_y = y.signum() as i8;
        steps.push(crate::geo::PathStep::new(step_x, step_y));
        x -= i32::from(step_x);
        y -= i32::from(step_y);
    }

    Command::Move(crate::input::Packet38Move {
        unit,
        order,
        state,
        grid: from,
        move_to: to,
        group_speed: 0,
        path: Some(MovePathData::Ground(steps)),
    })
}

/// Builds command 06 (end of the team's turn).
pub fn command_finished_turn(team: TeamId) -> Command {
    Command::FinishedTurn(crate::input::Packet06FinishedTurn { team })
}

/// Builds command 52 (end-of-turn barrier).
pub fn command_end_turn_barrier(team: TeamId, counter: u8) -> Command {
    Command::EndTurnBarrier(crate::input::Packet52EndTurnBarrier { team, counter })
}

/// Research topic by index — checking the shape of packets 10/20 in tests.
pub fn research_topic_at(index: u8) -> Option<ResearchTopic> {
    RESEARCH_TOPICS.get(index as usize).copied()
}

pub(crate) const RESEARCH_TOPICS: [ResearchTopic; 8] = [
    ResearchTopic::Attack,
    ResearchTopic::Shots,
    ResearchTopic::Range,
    ResearchTopic::Armor,
    ResearchTopic::Hits,
    ResearchTopic::Speed,
    ResearchTopic::Scan,
    ResearchTopic::Cost,
];

/// Unit type from a `u16` (for building packets) — `None` outside `UNIT_END`.
pub fn unit_type_from_raw(raw: u16) -> Option<UnitType> {
    UnitType::try_from(raw).ok()
}
