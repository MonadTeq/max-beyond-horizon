//! Parsers of unit, building and research commands.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn parse_build(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err("build: ожидалось действие (open|select N|add|delete|rate N|repeat|step N|queue step N|done|cancel)".to_string());
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("open", [_]) => BuildCommand::Open,
        ("select", [_, index]) => BuildCommand::Select(parse_u32(index, "build select")?),
        ("add", [_]) => BuildCommand::Add,
        ("delete", [_]) => BuildCommand::Delete,
        ("rate", [_, rate]) => {
            let rate = parse_u32(rate, "build rate")?;

            if ![1, 2, 4].contains(&rate) {
                return Err(format!("build rate: скорость {rate} не из 1/2/4"));
            }

            BuildCommand::Rate(rate as u16)
        }
        ("repeat", [_]) => BuildCommand::Repeat,
        ("step", [_, delta]) => BuildCommand::Step(parse_i32(delta, "build step")?),
        ("queue", [_, step, delta]) if step.eq_ignore_ascii_case("step") => {
            BuildCommand::QueueStep(parse_i32(delta, "build queue step")?)
        }
        ("done", [_]) => BuildCommand::Done,
        ("path", [_]) => BuildCommand::Path,
        ("cancel", [_]) => BuildCommand::Cancel,
        ("place", [_, "near"]) => BuildCommand::PlaceNear,
        ("place", [_, x, y]) => BuildCommand::Place(
            x.parse::<i16>()
                .map_err(|_| format!("build place: X не число: «{x}»"))?,
            y.parse::<i16>()
                .map_err(|_| format!("build place: Y не число: «{y}»"))?,
        ),
        ("cursor", [_, x, y]) => BuildCommand::Cursor(
            x.parse::<i16>()
                .map_err(|_| format!("build cursor: X не число: «{x}»"))?,
            y.parse::<i16>()
                .map_err(|_| format!("build cursor: Y не число: «{y}»"))?,
        ),
        _ => {
            return Err(format!(
                "build: неизвестное действие «{rest}» (open|select N|add|delete|rate N|repeat|step N|queue step N|done|path|place X Y|place near|cursor X Y|cancel)"
            ))
        }
    };

    Ok(Command::Build(command))
}

/// `spawn [enemy] NAME` — QA-only unit on a free cell.
pub(crate) fn parse_spawn(rest: &str) -> Result<Command, String> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Err("spawn: ожидалось «spawn [enemy] NAME» или «spawn at X Y NAME»".to_string());
    }

    if let Some(rest) = rest.strip_prefix("at ") {
        // `spawn at X Y [enemy] NAME` — the type name may consist of several
        // words («Missile Crawler», «Training Hall»), so we cut only the first
        // two numbers, and treat the rest as the name (with an optional `enemy`).
        let mut parts = rest.splitn(3, char::is_whitespace);
        let x = parts.next().unwrap_or_default();
        let y = parts.next().unwrap_or_default();
        let tail = parts.next().unwrap_or_default().trim();

        if x.is_empty() || y.is_empty() || tail.is_empty() {
            return Err(format!(
                "spawn at: ожидалось «spawn at X Y [enemy] NAME», получено «{rest}»"
            ));
        }

        let name = match tail.strip_prefix("enemy ") {
            Some(rest) => format!("enemy {}", rest.trim()),
            None => tail.to_string(),
        };

        return Ok(Command::SpawnAt {
            x: parse_i16(x, "spawn at x")?,
            y: parse_i16(y, "spawn at y")?,
            name,
        });
    }

    let (enemy, name) = match rest.strip_prefix("enemy ") {
        Some(name) => (true, name.trim()),
        None => (false, rest),
    };

    if name.is_empty() {
        return Err("spawn: пустое имя типа".to_string());
    }

    Ok(Command::Spawn {
        enemy,
        name: name.to_string(),
    })
}

/// `selfdestruct arm|ok|cancel|advance N`.
pub(crate) fn parse_selfdestruct(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    let command = match parts.as_slice() {
        ["arm"] => SelfDestructCommand::Arm,
        ["ok"] => SelfDestructCommand::Ok,
        ["cancel"] => SelfDestructCommand::Cancel,
        ["advance", millis] => {
            SelfDestructCommand::Advance(parse_count(millis, "selfdestruct advance")?)
        }
        _ => {
            return Err(format!(
                "selfdestruct: ожидалось arm|ok|cancel|advance N, получено «{rest}»"
            ))
        }
    };

    Ok(Command::SelfDestruct(command))
}

/// `complex raw N` — QA-only complex raw stock.
pub(crate) fn parse_complex(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    match parts.as_slice() {
        ["raw", value] => Ok(Command::ComplexRaw(parse_i32(value, "complex raw")?)),
        ["fuel", value] => Ok(Command::ComplexFuel(parse_i32(value, "complex fuel")?)),
        ["gold", value] => Ok(Command::ComplexGold(parse_i32(value, "complex gold")?)),
        _ => Err(format!(
            "complex: ожидалось «complex raw|fuel|gold N», получено «{rest}»"
        )),
    }
}

/// `teamvalues NAME ATTR VALUE` — QA-only current value of a team attribute.
pub(crate) fn parse_teamvalues(rest: &str) -> Result<Command, String> {
    let value_start = rest.trim_end().rsplit_once(' ').ok_or_else(|| {
        format!("teamvalues: ожидалось «teamvalues NAME ATTR VALUE», получено «{rest}»")
    })?;
    let (head, value) = value_start;
    let value = parse_i32(value.trim(), "teamvalues value")?;
    let (name, attribute) = head.trim_end().rsplit_once(' ').ok_or_else(|| {
        format!("teamvalues: ожидалось «teamvalues NAME ATTR VALUE», получено «{rest}»")
    })?;

    if name.trim().is_empty() || attribute.trim().is_empty() {
        return Err("teamvalues: пустое имя типа или атрибута".to_string());
    }

    Ok(Command::TeamValues {
        name: name.trim().to_string(),
        attribute: attribute.trim().to_ascii_lowercase(),
        value,
    })
}

/// `credits N` — QA-only team treasury value.
pub(crate) fn parse_credits(rest: &str) -> Result<Command, String> {
    let value = parse_i32(rest.trim(), "credits")?;
    let value = u32::try_from(value)
        .map_err(|_| format!("credits: ожидалось неотрицательное число, получено «{rest}»"))?;

    Ok(Command::Credits(value))
}

pub(crate) fn parse_upgrade(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err(
            "upgrade: ожидалось действие (open|select N|row N up|down|done|cancel)".to_string(),
        );
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("open", [_]) => UpgradeCommand::Open,
        ("select", [_, index]) => UpgradeCommand::Select(parse_u32(index, "upgrade select")?),
        ("row", [_, row, direction]) => {
            let row = parse_u32(row, "upgrade row")?;
            let increase = match direction.to_ascii_lowercase().as_str() {
                "up" | "inc" | "increase" => true,
                "down" | "dec" | "decrease" => false,
                other => {
                    return Err(format!(
                        "upgrade row: ожидалось up|down, получено «{other}»"
                    ))
                }
            };
            UpgradeCommand::Adjust { row, increase }
        }
        ("done", [_]) => UpgradeCommand::Done,
        ("cancel", [_]) => UpgradeCommand::Cancel,
        _ => {
            return Err(format!(
                "upgrade: неизвестное действие «{rest}» (open|select N|row N up|down|done|cancel)"
            ))
        }
    };

    Ok(Command::Upgrade(command))
}

pub(crate) fn parse_research(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err(
            "research: ожидалось действие (open|select N|row N up|down|done|cancel)".to_string(),
        );
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("open", [_]) => ResearchCommand::Open,
        ("select", [_, index]) => ResearchCommand::Select(parse_u32(index, "research select")?),
        ("row", [_, row, direction]) => {
            let row = parse_u32(row, "research row")?;
            let increase = match direction.to_ascii_lowercase().as_str() {
                "up" | "inc" | "increase" | "+" => true,
                "down" | "dec" | "decrease" | "-" => false,
                other => {
                    return Err(format!(
                        "research row: ожидалось up|down, получено «{other}»"
                    ))
                }
            };
            ResearchCommand::Row { row, increase }
        }
        ("done", [_]) => ResearchCommand::Done,
        ("cancel", [_]) => ResearchCommand::Cancel,
        _ => {
            return Err(format!(
                "research: неизвестное действие «{rest}» (open|select N|row N up|down|done|cancel)"
            ))
        }
    };

    Ok(Command::Research(command))
}
