//! Field parsers and observation lookups of the reply validator.
//!
//! Split from `reply` under HR-2.2; behaviour-neutral.

use super::*;

/// Rejects a field the tool does not define (and unknown keys in general).
pub(super) fn check_fields(
    object: &Map<String, Value>,
    tool: &str,
) -> Result<(), (String, RejectReason)> {
    let allowed: &[&str] = match tool {
        tools::TOOL_MOVE => &["unit", "to"],
        tools::TOOL_ATTACK => &["unit", "target_unit"],
        tools::TOOL_STOP => &["unit"],
        tools::TOOL_BUILD => &["unit", "building", "at"],
        tools::TOOL_PRODUCE => &["unit", "unit_type", "repeat"],
        tools::TOOL_ALLOCATE => &["unit", "raw", "fuel", "gold"],
        tools::TOOL_CHAT => &["text"],
        _ => &[],
    };

    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err((key.clone(), RejectReason::UnknownField));
        }
    }

    Ok(())
}

pub(super) fn int_field(object: &Map<String, Value>, field: &str) -> Result<u16, RejectedCall> {
    match object.get(field) {
        Some(Value::Number(number)) => number
            .as_u64()
            .filter(|value| *value <= u64::from(u16::MAX))
            .map(|value| value as u16)
            .ok_or_else(|| malformed(field, "must be a non-negative integer")),
        Some(_) => Err(malformed(field, "must be an integer")),
        None => Err(malformed(field, "is required")),
    }
}

pub(super) fn small_int(object: &Map<String, Value>, field: &str) -> Result<u8, RejectedCall> {
    let value = int_field(object, field)?;

    u8::try_from(value).map_err(|_| malformed(field, "must be 0..=255"))
}

pub(super) fn point_field(object: &Map<String, Value>, field: &str) -> Result<Point, RejectedCall> {
    let Some(Value::Array(items)) = object.get(field) else {
        return Err(malformed(field, "must be an [x, y] array"));
    };

    if items.len() != 2 {
        return Err(malformed(field, "must have exactly two elements"));
    }

    let mut coordinates = [0i16; 2];

    for (index, item) in items.iter().enumerate() {
        let value = item
            .as_i64()
            .filter(|value| *value >= i64::from(i16::MIN) && *value <= i64::from(i16::MAX))
            .ok_or_else(|| malformed(field, "coordinates must be integers"))?;
        coordinates[index] = value as i16;
    }

    Ok(Point::new(coordinates[0], coordinates[1]))
}

pub(super) fn type_field(
    object: &Map<String, Value>,
    field: &str,
) -> Result<max_types::enums::UnitType, RejectedCall> {
    let Some(Value::String(token)) = object.get(field) else {
        return Err(malformed(field, "must be a canonical type token"));
    };

    tools::unit_type_by_token(token).ok_or_else(|| {
        malformed(
            field,
            "is not a canonical type token (use the tokens the observation prints)",
        )
    })
}

pub(super) fn string_field(
    object: &Map<String, Value>,
    field: &str,
) -> Result<String, RejectedCall> {
    match object.get(field) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(malformed(field, "must be a string")),
        None => Err(malformed(field, "is required")),
    }
}

fn malformed(field: &str, problem: &str) -> RejectedCall {
    RejectedCall {
        tool: String::new(),
        reason: RejectReason::Malformed,
        detail: format!("`{field}` {problem}"),
    }
}

pub(super) fn own_unit(view: &PlayerView, id: u16) -> Result<&ViewUnit, RejectedCall> {
    let Some(unit) = view.own_units.iter().find(|unit| unit.id == id) else {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnknownOwnUnit,
            detail: format!("unit {id} is not in the observation"),
        });
    };

    if unit.hits == 0 {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::DeadUnit,
            detail: format!("unit {id} is destroyed"),
        });
    }

    Ok(unit)
}

pub(super) fn ensure_mobile(unit: &ViewUnit) -> Result<(), RejectedCall> {
    use max_core::enums::unit_flags;

    if unit.flags & unit_flags::STATIONARY != 0 {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnitCannotMove,
            detail: format!("unit {} is stationary", unit.id),
        });
    }

    if unit.in_transit {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnitCannotMove,
            detail: format!("unit {} is in transit", unit.id),
        });
    }

    Ok(())
}

pub(super) fn visible_enemy(view: &PlayerView, id: u16) -> Result<&ViewEnemyUnit, RejectedCall> {
    view.visible_units
        .iter()
        .find(|enemy| enemy.id == id)
        .ok_or_else(|| RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnknownEnemy,
            detail: format!("enemy {id} is not visible to the slot"),
        })
}

pub(super) fn in_bounds(cell: Point) -> bool {
    cell.x >= 0 && cell.y >= 0 && cell.x < MAP_WIDTH && cell.y < MAP_HEIGHT
}
