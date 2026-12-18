//! The script entry point and the generic command parser.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

/// A script line with the parsed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Line number in the file (1-based).
    pub line: usize,
    /// Source text without the comment.
    pub source: String,
    /// Command.
    pub command: Command,
}

/// Parses the whole script.
pub fn parse_script(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();

    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let source = strip_comment(raw);
        let source = source.trim();

        if source.is_empty() {
            continue;
        }

        let command = parse_command(source)
            .map_err(|error| format!("строка {line}: {error} — в «{source}»"))?;

        steps.push(Step {
            line,
            source: source.to_string(),
            command,
        });
    }

    Ok(steps)
}

pub(crate) fn parse_command(source: &str) -> Result<Command, String> {
    let (name, rest) = split_word(source);
    let name = name.to_ascii_lowercase();
    let rest = rest.trim();

    match name.as_str() {
        "click" => {
            // `click unit NAME` — a click on a specific unit (cursor modes).
            if let Some(name) = rest
                .strip_prefix("unit ")
                .or_else(|| rest.strip_prefix("UNIT "))
            {
                let name = name.trim();

                if name.is_empty() {
                    return Err(format!(
                        "click unit: ожидалось «click unit NAME», получено «{rest}»"
                    ));
                }

                return Ok(Command::ClickUnit(name.to_string()));
            }
            // `click enemy NAME [team TEAM] [near viewport]` — a click on a
            // foreign unit (attack order or inspection).
            if let Some(name) = rest
                .strip_prefix("enemy ")
                .or_else(|| rest.strip_prefix("ENEMY "))
            {
                let (name, team, near_viewport) = parse_enemy_target(name.trim())?;

                return Ok(Command::ClickEnemy {
                    name,
                    team,
                    near_viewport,
                });
            }
            let (x, y) = parse_point(rest)?;
            Ok(Command::Click(x, y))
        }
        "rclick" | "right_click" => {
            let (x, y) = parse_point(rest)?;
            Ok(Command::RightClick(x, y))
        }
        "key" => Ok(Command::Key(parse_key(rest)?)),
        "type" => Ok(Command::Type(parse_text(rest)?)),
        "wait" => {
            // `wait firing` — frames until the firing frame of the selected unit.
            if rest.eq_ignore_ascii_case("firing") {
                Ok(Command::WaitFiring)
            } else {
                Ok(Command::Wait(parse_count(rest, "wait")?))
            }
        }
        "tick" => Ok(Command::Tick(parse_count(rest, "tick")?)),
        "anim" => Ok(Command::Anim(parse_count(rest, "anim")?)),
        "mem" => {
            if rest.is_empty() {
                Ok(Command::Mem)
            } else {
                Err(format!("mem не принимает аргументов: «{rest}»"))
            }
        }
        "shot" => Ok(Command::Shot(parse_name(rest, "shot")?)),
        "assert" => Ok(Command::Assert(parse_assertion(rest)?)),
        "save" => Ok(Command::Save(parse_name(rest, "save")?)),
        "save_v70" | "savev70" => parse_save_v70(rest),
        "load" => Ok(Command::Load(parse_name(rest, "load")?)),
        "exit" => {
            if rest.is_empty() {
                Ok(Command::Exit)
            } else {
                Err(format!("exit не принимает аргументов: «{rest}»"))
            }
        }
        "menu" => Ok(Command::Menu(parse_menu(rest)?)),
        "setup" => Ok(Command::Setup(parse_setup(rest)?)),
        "players" => parse_players(rest),
        "builtin_ai" | "builtin-ai" => parse_builtin_ai(rest),
        "ai_only" | "ai-only" => parse_ai_only(rest),
        "ai_rounds" | "ai-rounds" => Ok(Command::AiRounds(parse_count(rest, "ai_rounds")?)),
        "snapshot" => Ok(Command::Snapshot(parse_name(rest, "snapshot")?)),
        "ai_report" | "ai-report" => {
            if rest.is_empty() {
                Ok(Command::AiReport)
            } else {
                Err(format!("ai_report takes no arguments: «{rest}»"))
            }
        }
        "select" => parse_select(rest),
        "move" => parse_move(rest),
        "hover" => parse_hover(rest),
        "center" => parse_center(rest),
        "burst" => parse_burst(rest),
        "nofow" | "no_fow" => parse_nofow(rest),
        "mobilize" | "cargo" => parse_mobilize(rest),
        "landing" => parse_landing(rest),
        "build" => parse_build(rest),
        "upgrade" => parse_upgrade(rest),
        "research" => parse_research(rest),
        "help" => parse_help(rest),
        "unit-menu" | "unit_menu" => parse_unit_menu(rest),
        "allocate" | "alloc" => parse_allocate(rest),
        "transfer" | "xfer" => parse_transfer(rest),
        "prefs" | "preferences" => parse_prefs(rest),
        "launch" => parse_launch(rest),
        "spawn" => parse_spawn(rest),
        "selfdestruct" | "self_destruct" => parse_selfdestruct(rest),
        "complex" => parse_complex(rest),
        "teamvalues" | "team_values" => parse_teamvalues(rest),
        "credits" => parse_credits(rest),
        "multiplayer" => parse_multiplayer(rest),
        "desync" => parse_desync(rest),
        "chat" => parse_chat_window(rest),
        "end_turn" | "endturn" => {
            if rest.is_empty() {
                Ok(Command::EndTurn)
            } else {
                Err(format!("end_turn не принимает аргументов: «{rest}»"))
            }
        }
        other => Err(format!(
            "неизвестная команда «{other}» (см. qa/scripts/README.md)"
        )),
    }
}

/// `click enemy NAME [team TEAM] [near viewport]`: splits the trailing target
/// modifiers from the unit name (names may contain spaces: "Mining Station").
fn parse_enemy_target(name: &str) -> Result<(String, Option<u8>, bool), String> {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    let mut team = None;
    let mut near_viewport = false;

    loop {
        let len = words.len();

        if len >= 2
            && words[len - 2].eq_ignore_ascii_case("near")
            && words[len - 1].eq_ignore_ascii_case("viewport")
        {
            near_viewport = true;
            words.truncate(len - 2);
            continue;
        }
        if !words.is_empty() && words[len - 1].eq_ignore_ascii_case("near") {
            near_viewport = true;
            words.truncate(len - 1);
            continue;
        }
        if len >= 2 && words[len - 2].eq_ignore_ascii_case("team") {
            let parsed = parse_team(words[len - 1])?;

            if team.replace(parsed).is_some() {
                return Err(format!("click enemy: команда указана дважды — «{name}»"));
            }

            words.truncate(len - 2);
            continue;
        }

        break;
    }

    if words.is_empty() {
        return Err(format!(
            "click enemy: ожидалось «click enemy NAME [team TEAM] [near viewport]», получено «{name}»"
        ));
    }

    Ok((words.join(" "), team, near_viewport))
}

/// `ai_only on|off` — QA-only: allow an all-AI match.
fn parse_ai_only(rest: &str) -> Result<Command, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "on" | "yes" | "true" | "1" => Ok(Command::AiOnly(true)),
        "off" | "no" | "false" | "0" => Ok(Command::AiOnly(false)),
        other => Err(format!("ai_only: expected «on» or «off», got «{other}»")),
    }
}

/// `save_v70 FILE` (the QA output directory) or `save_v70 --recipe FILE`
/// (the `qa/saves/` fixture bank, pinned in the manifest).
fn parse_save_v70(rest: &str) -> Result<Command, String> {
    if let Some(file) = rest.strip_prefix("--recipe") {
        return Ok(Command::SaveV70Recipe(parse_name(
            file,
            "save_v70 --recipe",
        )?));
    }

    Ok(Command::SaveV70(parse_name(rest, "save_v70")?))
}

/// `multiplayer setup` — the QA-only `.mlt` fixture stamp.
fn parse_multiplayer(rest: &str) -> Result<Command, String> {
    if rest.eq_ignore_ascii_case("setup") {
        Ok(Command::MultiplayerSetup)
    } else {
        Err(format!(
            "multiplayer: ожидалось «multiplayer setup», получено «{rest}»"
        ))
    }
}

/// `desync open|restart|quit` — the desync popup.
fn parse_desync(rest: &str) -> Result<Command, String> {
    let action = match rest.trim().to_ascii_lowercase().as_str() {
        "open" => DesyncCommand::Open,
        "restart" => DesyncCommand::Restart,
        "quit" => DesyncCommand::Quit,
        other => {
            return Err(format!(
                "desync: ожидалось «desync open|restart|quit», получено «{other}»"
            ))
        }
    };

    Ok(Command::Desync(action))
}

/// `chat open` — the in-game chat window.
fn parse_chat_window(rest: &str) -> Result<Command, String> {
    if rest.trim().eq_ignore_ascii_case("open") {
        Ok(Command::ChatWindow(ChatWindowCommand::Open))
    } else {
        Err(format!("chat: ожидалось «chat open», получено «{rest}»"))
    }
}

/// `builtin_ai SLOT` — QA-only: the engine fallback AI leads a `Computer` slot.
fn parse_builtin_ai(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts.len() != 1 {
        return Err(format!("builtin_ai: expected «SLOT», got «{rest}»"));
    }

    let slot = parse_u32(parts[0], "builtin_ai: slot")?;
    if slot > 3 {
        return Err(format!("builtin_ai: slot {slot} (only 0..=3 exist)"));
    }

    Ok(Command::BuiltinAi { slot: slot as u8 })
}
