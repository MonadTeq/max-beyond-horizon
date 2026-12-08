//! Parsers of the window, menu and unit-order commands.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn parse_prefs(rest: &str) -> Result<Command, String> {
    let (action, args) = split_word(rest.trim());
    let action = action.to_ascii_lowercase();
    let args = args.trim();

    match action.as_str() {
        "open" => {
            if !args.is_empty() {
                return Err(format!("prefs open не принимает аргументов: «{args}»"));
            }
            Ok(Command::Prefs(PrefsCommand::Open))
        }
        "done" | "ok" => {
            if !args.is_empty() {
                return Err(format!("prefs done не принимает аргументов: «{args}»"));
            }
            Ok(Command::Prefs(PrefsCommand::Done))
        }
        "cancel" | "close" => {
            if !args.is_empty() {
                return Err(format!("prefs cancel не принимает аргументов: «{args}»"));
            }
            Ok(Command::Prefs(PrefsCommand::Cancel))
        }
        "help" => {
            if !args.is_empty() {
                return Err(format!("prefs help не принимает аргументов: «{args}»"));
            }
            Ok(Command::Prefs(PrefsCommand::Help))
        }
        "toggle" => {
            let name = args.trim();
            if name.is_empty() || name.split_whitespace().count() != 1 {
                return Err(format!(
                    "prefs toggle: требуется имя опции (effects|disable_fx|click_scroll|…), получено «{args}»"
                ));
            }
            let key = crate::preferences::PrefKey::parse(name)
                .ok_or_else(|| format!("prefs toggle: неизвестная опция «{name}»"))?;
            if !key.is_checkbox() {
                return Err(format!(
                    "prefs toggle: «{name}» не чекбокс (для слайдера — prefs set NAME N)"
                ));
            }
            Ok(Command::Prefs(PrefsCommand::Toggle(name.to_string())))
        }
        "set" => {
            let Some((name, value)) = args.trim().split_once(char::is_whitespace) else {
                return Err(format!(
                    "prefs set: ожидалось «NAME VALUE», получено «{args}»"
                ));
            };
            let name = name.trim();
            let value = value.trim();
            if value.is_empty() {
                return Err(format!(
                    "prefs set: ожидалось «NAME VALUE», получено «{args}»"
                ));
            }
            let key = crate::preferences::PrefKey::parse(name)
                .ok_or_else(|| format!("prefs set: неизвестная опция «{name}»"))?;
            if key.is_checkbox() {
                return Err(format!(
                    "prefs set: «{name}» — чекбокс (для него — prefs toggle NAME)"
                ));
            }
            if !key.is_slider() && !key.is_edit() {
                return Err(format!("prefs set: «{name}» не имеет значения"));
            }
            if key.is_slider() {
                parse_i32(value, "prefs set: значение")?;
            }
            Ok(Command::Prefs(PrefsCommand::Set {
                name: name.to_string(),
                value: value.to_string(),
            }))
        }
        other => Err(format!(
            "prefs: неизвестное действие «{other}» (open|toggle NAME|set NAME N|done|cancel|help)"
        )),
    }
}

pub(crate) fn parse_help(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err(
            "help: ожидалось «help cargo|planet|newgame|options|research|upgrades|game» или page up|down|up|down|keys|done"
                .to_string(),
        );
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("page", [_, direction]) if direction.eq_ignore_ascii_case("up") => HelpCommand::PageUp,
        ("page", [_, direction]) if direction.eq_ignore_ascii_case("down") => HelpCommand::PageDown,
        ("row", [_, direction]) if direction.eq_ignore_ascii_case("up") => HelpCommand::Up,
        ("row", [_, direction]) if direction.eq_ignore_ascii_case("down") => HelpCommand::Down,
        ("up", [_]) => HelpCommand::Up,
        ("down", [_]) => HelpCommand::Down,
        ("keys", [_]) => HelpCommand::Keys,
        ("done", [_]) | ("ok", [_]) => HelpCommand::Done,
        ("close", [_]) | ("cancel", [_]) => HelpCommand::Close,
        ("entry", [_, _, ..]) => {
            let name = parts[1..].join(" ");

            if name.is_empty() {
                return Err("help entry: пустое имя записи".to_string());
            }

            HelpCommand::Entry(name)
        }
        ("click", [_, x, y]) => HelpCommand::Click(parse_i32(x, "help click")?, parse_i32(y, "help click")?),
        (section, [_]) => {
            let section = crate::helpmenu::HelpSection::parse(section).ok_or_else(|| {
                format!(
                    "help: неизвестная секция «{section}» (cargo|planet|newgame|options|research|upgrades|game|hotseat|clan)"
                )
            })?;
            HelpCommand::Open(section)
        }
        _ => {
            return Err(format!(
                "help: неизвестное действие «{rest}» (SECTION|page up|page down|up|down|keys|done|close)"
            ))
        }
    };

    Ok(Command::Help(command))
}

pub(crate) fn parse_unit_menu(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err("unit-menu: ожидалось «unit-menu open|item NAME|key CHAR|close»".to_string());
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("open", [_]) => UnitMenuCommand::Open,
        ("close", [_]) | ("cancel", [_]) => UnitMenuCommand::Close,
        ("key", [_, character]) => {
            let mut chars = character.chars();
            match (chars.next(), chars.next()) {
                (Some(character), None) => UnitMenuCommand::Key(character),
                _ => {
                    return Err(format!(
                        "unit-menu key: ожидался один символ, получено «{character}»"
                    ))
                }
            }
        }
        ("item", [_, ..]) => {
            let name = rest
                .trim_start_matches(|character: char| character.is_ascii_alphabetic())
                .trim();

            if name.is_empty() {
                return Err("unit-menu item: нужна подпись пункта".to_string());
            }

            UnitMenuCommand::Item(name.to_string())
        }
        _ => {
            return Err(format!(
                "unit-menu: неизвестное действие «{rest}» (open|item NAME|key CHAR|close)"
            ))
        }
    };

    Ok(Command::UnitMenu(command))
}

/// `allocate open|select R|set N|row R up|down|done|cancel` — the
/// extraction allocation dialog (C++ `AllocMenu`).
pub(crate) fn parse_allocate(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some(first) = parts.first().map(|part| part.to_ascii_lowercase()) else {
        return Err(
            "allocate: ожидалось «allocate open|select R|set [R] N|row R up|down|done|cancel»"
                .to_string(),
        );
    };

    let mining = |text: &str| -> Result<max_core::alloc::MiningKind, String> {
        max_core::alloc::MiningKind::parse(text)
            .ok_or_else(|| format!("allocate: ожидался ресурс raw|fuel|gold, получено «{text}»"))
    };

    let command = match (first.as_str(), parts.as_slice()) {
        ("open", [_]) => AllocateCommand::Open,
        ("done", [_]) => AllocateCommand::Done,
        ("cancel", [_]) | ("close", [_]) => AllocateCommand::Cancel,
        ("select", [_, kind]) => AllocateCommand::Select(mining(kind)?),
        // `allocate set N` — the selected resource; `allocate set raw N` — explicit.
        ("set", [_, level]) => AllocateCommand::Set {
            kind: None,
            level: parse_i32(level, "allocate set")?.clamp(0, 16),
        },
        ("set", [_, kind, level]) => AllocateCommand::Set {
            kind: Some(mining(kind)?),
            level: parse_i32(level, "allocate set")?.clamp(0, 16),
        },
        ("row", [_, direction]) => {
            let increase = parse_direction(direction)?;
            AllocateCommand::Adjust {
                kind: None,
                increase,
            }
        }
        ("row", [_, kind, direction]) => AllocateCommand::Adjust {
            kind: Some(mining(kind)?),
            increase: parse_direction(direction)?,
        },
        ("up", [_]) => AllocateCommand::Adjust {
            kind: None,
            increase: true,
        },
        ("down", [_]) => AllocateCommand::Adjust {
            kind: None,
            increase: false,
        },
        _ => {
            return Err(format!(
                "allocate: неизвестное действие «{rest}» (open|select R|set [R] N|row [R] up|down|done|cancel)"
            ))
        }
    };

    Ok(Command::Allocate(command))
}

/// `transfer amount N|right|left|done|cancel|help` — the X-FER window.
pub(crate) fn parse_transfer(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    let command = match parts.as_slice() {
        ["amount", value] | ["set", value] => {
            TransferCommand::Amount(parse_i32(value, "transfer amount")?)
        }
        ["amount"] | ["set"] => {
            return Err("transfer amount: требуется число".to_string());
        }
        ["right"] | ["inc"] | ["+"] => TransferCommand::Right,
        ["left"] | ["dec"] | ["-"] => TransferCommand::Left,
        ["done"] | ["confirm"] => TransferCommand::Done,
        ["cancel"] | ["close"] => TransferCommand::Cancel,
        ["help"] | ["?"] => TransferCommand::Help,
        [] => {
            return Err(
                "transfer: требуется действие (amount N|right|left|done|cancel|help)".to_string(),
            );
        }
        _ => {
            return Err(format!(
                "transfer: неизвестное действие «{rest}» (amount N|right|left|done|cancel|help)"
            ));
        }
    };

    Ok(Command::Transfer(command))
}

pub(crate) fn parse_direction(text: &str) -> Result<bool, String> {
    match text.to_ascii_lowercase().as_str() {
        "up" | "right" | "increase" | "+" | "inc" => Ok(true),
        "down" | "left" | "decrease" | "-" | "dec" => Ok(false),
        other => Err(format!(
            "allocate: ожидалось up|down (или right|left), получено «{other}»"
        )),
    }
}

/// Order name (`ORDER_SENTRY`, `Sentry`, `sentry`) → [`max_core::enums::UnitOrder`].
pub(crate) fn parse_unit_order(text: &str) -> Result<max_core::enums::UnitOrder, String> {
    use max_core::enums::UnitOrder;

    let name = text
        .trim()
        .trim_start_matches("ORDER_")
        .trim_start_matches("order_")
        .to_ascii_lowercase();

    let order = match name.as_str() {
        "await" | "awaiting" => UnitOrder::Await,
        // `ORDER_AWAIT_TAPE_POSITIONING` — the constructor's drive-in/out
        // (`unitinfo.cpp:4414`); the build-cancel scenario asserts the drive-back.
        "awaittapepositioning" | "positioning" => UnitOrder::AwaitTapePositioning,
        "transform" | "transforming" => UnitOrder::Transform,
        "move" | "moving" => UnitOrder::Move,
        "fire" | "firing" | "attack" | "attacking" => UnitOrder::Fire,
        "build" | "building" => UnitOrder::Build,
        "activate" => UnitOrder::Activate,
        "newallocate" | "allocate" => UnitOrder::NewAllocate,
        "poweron" => UnitOrder::PowerOn,
        "poweroff" => UnitOrder::PowerOff,
        "explode" | "exploding" => UnitOrder::Explode,
        "unload" | "unloading" => UnitOrder::Unload,
        "clear" | "clearing" => UnitOrder::Clear,
        "sentry" => UnitOrder::Sentry,
        "land" | "landing" => UnitOrder::Land,
        "takeoff" => UnitOrder::TakeOff,
        "load" | "loading" => UnitOrder::Load,
        "idle" => UnitOrder::Idle,
        "repair" | "repairing" => UnitOrder::Repair,
        "reload" | "reloading" => UnitOrder::Reload,
        "transfer" | "transferring" => UnitOrder::Transfer,
        "haltbuilding" => UnitOrder::HaltBuilding,
        "movetounit" => UnitOrder::MoveToUnit,
        "upgrade" | "upgrading" => UnitOrder::Upgrade,
        "laymine" => UnitOrder::LayMine,
        "movetoattack" => UnitOrder::MoveToAttack,
        "disable" | "disabled" => UnitOrder::Disable,
        other => {
            return Err(format!(
                "assert unit-order: неизвестный приказ «{other}» (await|move|fire|build|sentry|poweron|…)"
            ))
        }
    };

    Ok(order)
}

pub(crate) fn parse_select(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts
        .first()
        .is_some_and(|part| part.eq_ignore_ascii_case("unit"))
    {
        if parts.len() != 2 {
            return Err(format!(
                "select unit: ожидалось «select unit N», получено «{rest}»"
            ));
        }

        return Ok(Command::SelectUnit(parse_u32(parts[1], "select unit")?));
    }

    if parts
        .first()
        .is_some_and(|part| part.eq_ignore_ascii_case("last"))
    {
        if parts.len() != 1 {
            return Err(format!("select last: лишние аргументы «{rest}»"));
        }

        return Ok(Command::SelectLast);
    }

    if parts
        .first()
        .is_some_and(|part| part.eq_ignore_ascii_case("type"))
    {
        let name = rest
            .trim_start_matches(|character: char| character.is_ascii_alphabetic())
            .trim();

        if name.is_empty() {
            return Err(format!(
                "select type: ожидалось «select type NAME», получено «{rest}»"
            ));
        }

        return Ok(Command::SelectType(name.to_string()));
    }

    let (x, y) = parse_point(rest)?;

    Ok(Command::Select(x, y))
}

/// `launch near` / `launch grid X Y` — bringing a ready unit out of a factory.
pub(crate) fn parse_launch(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    match parts.first().map(|part| part.to_ascii_lowercase()) {
        Some(word) if word == "near" => {
            if parts.len() != 1 {
                return Err(format!("launch near: лишние аргументы «{rest}»"));
            }

            Ok(Command::Launch(LaunchCommand::Near))
        }
        Some(word) if word == "grid" => {
            if parts.len() != 3 {
                return Err(format!(
                    "launch grid: ожидалось «launch grid X Y», получено «{rest}»"
                ));
            }

            let x = parse_i32(parts[1], "launch grid X")?;
            let y = parse_i32(parts[2], "launch grid Y")?;

            if !(0..112).contains(&x) || !(0..112).contains(&y) {
                return Err(format!("launch grid: клетка ({x}, {y}) вне карты 112×112"));
            }

            Ok(Command::Launch(LaunchCommand::Grid(x as i16, y as i16)))
        }
        _ => Err(format!(
            "launch: ожидалось «launch near» или «launch grid X Y», получено «{rest}»"
        )),
    }
}

pub(crate) fn parse_move(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    match parts.first().map(|part| part.to_ascii_lowercase()) {
        Some(word) if word == "near" => {
            if parts.len() == 1 {
                return Ok(Command::MoveNear);
            }
            if parts.len() == 2 && parts[1].eq_ignore_ascii_case("refused") {
                return Ok(Command::MoveNearRefused);
            }
            Err(format!("move near: лишние аргументы «{rest}»"))
        }
        Some(word) if word == "grid" => {
            if parts.len() != 3 {
                return Err(format!(
                    "move grid: ожидалось «move grid X Y», получено «{rest}»"
                ));
            }

            let x = parse_i32(parts[1], "move grid X")?;
            let y = parse_i32(parts[2], "move grid Y")?;

            if !(0..112).contains(&x) || !(0..112).contains(&y) {
                return Err(format!("move grid: клетка ({x}, {y}) вне карты 112×112"));
            }

            Ok(Command::MoveGrid(x as i16, y as i16))
        }
        _ => {
            let (x, y) = parse_point(rest)?;
            Ok(Command::Move(x, y))
        }
    }
}

/// `hover grid X Y` — move the pointer over a map cell without a click.
pub(crate) fn parse_hover(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    match parts.as_slice() {
        [word] if word.eq_ignore_ascii_case("center") => Ok(Command::HoverCenter),
        [word, x, y] if word.eq_ignore_ascii_case("grid") => {
            let x = parse_i32(x, "hover grid X")?;
            let y = parse_i32(y, "hover grid Y")?;

            if !(0..112).contains(&x) || !(0..112).contains(&y) {
                return Err(format!("hover grid: клетка ({x}, {y}) вне карты 112×112"));
            }

            Ok(Command::HoverGrid(x as i16, y as i16))
        }
        _ => Err(format!(
            "hover: ожидалось «hover grid X Y» или «hover center», получено «{rest}»"
        )),
    }
}

/// `center team NAME` / `center grid X Y` — camera only (no click, no order).
pub(crate) fn parse_center(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    let (action, args) = match parts.as_slice() {
        [] => return Err("center: ожидалось «center team TEAM» или «center grid X Y»".to_string()),
        [on, action, args @ ..] if on.eq_ignore_ascii_case("on") => (*action, args),
        [action, args @ ..] => (*action, args),
    };

    if action.eq_ignore_ascii_case("team") {
        let [team] = args else {
            return Err(format!(
                "center team: ожидалось «center team TEAM», получено «{rest}»"
            ));
        };

        return Ok(Command::Center(CenterTarget::Team(parse_team(team)?)));
    }

    if action.eq_ignore_ascii_case("grid") || action.eq_ignore_ascii_case("cell") {
        let [x, y] = args else {
            return Err(format!(
                "center grid: ожидалось «center grid X Y», получено «{rest}»"
            ));
        };
        let x = parse_i32(x, "center grid X")?;
        let y = parse_i32(y, "center grid Y")?;

        if !(0..112).contains(&x) || !(0..112).contains(&y) {
            return Err(format!("center grid: клетка ({x}, {y}) вне карты 112×112"));
        }

        return Ok(Command::Center(CenterTarget::Grid(x as i16, y as i16)));
    }

    Err(format!(
        "center: неизвестная цель «{action}» (team TEAM|grid X Y)"
    ))
}

/// `burst NAME N` / `burst N` — N animation frames of the visual clock.
pub(crate) fn parse_burst(rest: &str) -> Result<Command, String> {
    const MAX_BURST_FRAMES: u32 = 240;

    let parts: Vec<&str> = rest.split_whitespace().collect();

    let (name, count) = match parts.as_slice() {
        [count] => (None, *count),
        [name, count] => (Some(parse_name(name, "burst")?), *count),
        _ => {
            return Err(format!(
                "burst: ожидалось «burst NAME N» или «burst N», получено «{rest}»"
            ))
        }
    };
    let frames = parse_count(count, "burst")?;

    if frames == 0 {
        return Err("burst: требуется хотя бы один кадр".to_string());
    }
    if frames > MAX_BURST_FRAMES {
        return Err(format!(
            "burst: {frames} кадров больше предела {MAX_BURST_FRAMES}"
        ));
    }

    Ok(Command::Burst { name, frames })
}

/// `nofow on|off` — the debug `GameManager_AllVisible` observation mode.
pub(crate) fn parse_nofow(rest: &str) -> Result<Command, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "on" => Ok(Command::NoFow(true)),
        "off" => Ok(Command::NoFow(false)),
        other => Err(format!(
            "nofow: ожидалось «nofow on» или «nofow off», получено «{other}»"
        )),
    }
}
