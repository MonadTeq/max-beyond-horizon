//! Event journal lines and the prompt-injection guard of the texture.
//!
//! Split from `prompt` under HR-2.2; behaviour-neutral.

use super::*;

/// One journal line: `seq kind payload` (§5.1 "recent events").
///
/// The line is one line: strings are sanitized and control characters never survive
/// into the prompt (§5.5), whatever the chat or the HUD message contained.
pub fn event_line(event: &AiVisibleEvent) -> String {
    match event {
        AiVisibleEvent::Phase {
            seq,
            phase,
            turn_counter,
            active_turn_team,
        } => format!(
            "{seq} phase {:?} turn={turn_counter} active={}",
            phase,
            slot_label(*active_turn_team)
        ),
        AiVisibleEvent::EnemySpotted {
            seq,
            unit,
            unit_type,
            team,
            grid,
            hits,
            order,
        } => format!(
            "{seq} enemySpotted e{} {} team={} @{},{} hp={} ord={}",
            unit.0,
            token_of(*unit_type),
            slot_label(*team),
            grid.x,
            grid.y,
            hits.map(|hits| hits.to_string())
                .unwrap_or_else(|| "?".to_string()),
            order.map(order_name).unwrap_or_else(|| "?".to_string()),
        ),
        AiVisibleEvent::EnemyLost {
            seq,
            unit,
            unit_type,
            grid,
        } => format!(
            "{seq} enemyLost e{} {} last=@{},{}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::UnitAttacked {
            seq,
            unit,
            unit_type,
            grid,
            hits,
            damage,
        } => format!(
            "{seq} unitAttacked u{} {} @{},{} hp={} dmg={damage}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y,
            hits
        ),
        AiVisibleEvent::UnitDestroyed {
            seq,
            unit,
            unit_type,
            grid,
        } => format!(
            "{seq} unitDestroyed u{} {} @{},{}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::Sabotage {
            seq,
            unit,
            unit_type,
            captured,
            turns,
        } => format!(
            "{seq} sabotage u{} {} captured={} turns={turns}",
            unit.0,
            token_of(*unit_type),
            u8::from(*captured)
        ),
        AiVisibleEvent::Production {
            seq,
            spawned,
            unit_type,
            builder,
            kind,
        } => format!(
            "{seq} production u{} {} builder={} kind={:?}",
            spawned.0,
            token_of(*unit_type),
            builder
                .map(|builder| builder.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            kind
        ),
        AiVisibleEvent::Research { seq, topic, level } => format!(
            "{seq} research {} level={level}",
            research_topic_name(*topic as usize)
        ),
        AiVisibleEvent::Industry {
            seq,
            complex,
            message,
        } => format!(
            "{seq} industry c{complex} '{}'",
            neutralise(message, MAX_EVENT_TEXT_CHARS)
        ),
        AiVisibleEvent::MinefieldSpotted {
            seq,
            grid,
            mine_type,
        } => format!(
            "{seq} minefield {} @{},{}",
            token_of(*mine_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::Chat { seq, team, text } => format!(
            "{seq} chat {} '{}'",
            slot_label(*team),
            neutralise(text, MAX_EVENT_TEXT_CHARS)
        ),
        AiVisibleEvent::OrderRejected {
            seq,
            kind,
            unit,
            reason,
        } => format!(
            "{seq} orderRejected {kind:?} unit={} reason={}",
            unit.map(|unit| unit.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            reason.as_str()
        ),
        AiVisibleEvent::AttackAggregate {
            seq,
            enemy,
            unit_type,
            attacks,
            window_ticks,
            ..
        } => format!(
            "{seq} attackAggregate e{} {} attacks={attacks} window={window_ticks}",
            enemy.0,
            token_of(*unit_type)
        ),
        AiVisibleEvent::ResourceOpenAggregate {
            seq,
            grid,
            kind,
            amount,
            opened_seq,
        } => format!(
            "{seq} resourceOpened {} @{},{} amount={amount} at={opened_seq}",
            resource_kind_name(*kind),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::EnemyCompositionAggregate {
            seq,
            unit_type,
            team,
            seen,
            last_seen_seq,
        } => format!(
            "{seq} enemyCensus {} {} seen={seen} last={last_seen_seq}",
            token_of(*unit_type),
            slot_label(*team)
        ),
    }
}

/// Keeps printable ASCII, drops control characters, collapses the rest and bounds the
/// length — the prompt-injection/control-escape guard of §5.5.
pub fn neutralise(text: &str, limit: usize) -> String {
    let mut out = String::with_capacity(text.len().min(limit));

    for character in text.chars() {
        if out.chars().count() >= limit {
            break;
        }

        if character.is_ascii_graphic() || character == ' ' {
            out.push(character);
        } else if !character.is_control() {
            out.push('?');
        }
    }

    out
}
