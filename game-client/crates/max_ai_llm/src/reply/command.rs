//! Building a `Command` from a validated intent through the shared order constructors.
//!
//! Split from `reply` under HR-2.2; behaviour-neutral.

use super::*;

/// Builds the `Command` of one intent with the shared constructors (§5.2 item 3).
///
/// Public because the hybrid's micro script ([`crate::hybrid::DeterministicMicro`])
/// rebuilds each plan goal against the **current** observation: a unit that died
/// between the plan and its execution yields `None` and the goal is skipped.
pub fn intent_command(view: &PlayerView, intent: &ToolIntent) -> Option<Command> {
    match intent {
        ToolIntent::Move { unit, to } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let source = OrderSource::from_view(view_unit);

            move_order_from_source(&source, UnitId(*unit), *to)
        }
        ToolIntent::Attack { unit, target_unit } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let enemy = view
                .visible_units
                .iter()
                .find(|candidate| candidate.id == *target_unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.move_to = enemy.grid;
            source.fire_on = enemy.grid;
            source.enemy_unit = Some(UnitId(enemy.id));

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::MoveToAttack,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Stop { unit } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.enemy_unit = None;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Await,
                UnitOrderState::ClearPath,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Build { unit, building, at } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.build_list = vec![*building];
            source.move_to = *at;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Build,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Produce {
            unit,
            unit_type,
            repeat,
        } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.build_list = vec![*unit_type];
            source.repeat_build = *repeat;
            source.move_to = view_unit.grid;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Build,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Allocate {
            unit,
            raw,
            fuel,
            gold,
        } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.raw_mining = *raw;
            source.fuel_mining = *fuel;
            source.gold_mining = *gold;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::NewAllocate,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Chat { .. } | ToolIntent::EndTurn => None,
    }
}
