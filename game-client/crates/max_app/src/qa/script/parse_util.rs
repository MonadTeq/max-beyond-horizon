//! Lexical helpers of the script parser (numbers, names, keys, teams).
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

/// Cuts the `#…` comment without touching the contents of quotes.
pub(crate) fn strip_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quoted = false;

    for character in line.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                out.push(character);
            }
            '#' if !quoted => break,
            _ => out.push(character),
        }
    }

    out
}

/// The first word and the rest of the line.
pub(crate) fn split_word(source: &str) -> (&str, &str) {
    match source.find(char::is_whitespace) {
        Some(index) => (&source[..index], &source[index..]),
        None => (source, ""),
    }
}

pub(crate) fn parse_i32(text: &str, what: &str) -> Result<i32, String> {
    text.parse::<i32>()
        .map_err(|_| format!("{what}: ожидалось целое число, получено «{text}»"))
}

/// Cell coordinate (`i16`) with a range check.
pub(crate) fn parse_i16(text: &str, what: &str) -> Result<i16, String> {
    let value = parse_i32(text, what)?;

    i16::try_from(value).map_err(|_| format!("{what}: вне диапазона i16: «{text}»"))
}

pub(crate) fn parse_u32(text: &str, what: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| format!("{what}: ожидалось неотрицательное число, получено «{text}»"))
}

/// Map cell pair `X,Y` / `X Y` (for `assert unit-pos`).
pub(crate) fn parse_grid_pair(text: &str, what: &str) -> Result<(i16, i16), String> {
    let parts: Vec<&str> = text
        .split(|character: char| character == ',' || character == ':' || character.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();

    if parts.len() != 2 {
        return Err(format!(
            "{what}: ожидалось «X,Y» (две координаты клетки), получено «{text}»"
        ));
    }

    let x = parts[0]
        .parse::<i16>()
        .map_err(|_| format!("{what}: X не число: «{}»", parts[0]))?;
    let y = parts[1]
        .parse::<i16>()
        .map_err(|_| format!("{what}: Y не число: «{}»", parts[1]))?;

    if x < 0 || y < 0 || x >= max_core::geo::MAP_WIDTH || y >= max_core::geo::MAP_HEIGHT {
        return Err(format!(
            "{what}: клетка ({x}, {y}) вне карты {}×{}",
            max_core::geo::MAP_WIDTH,
            max_core::geo::MAP_HEIGHT
        ));
    }

    Ok((x, y))
}

/// 640×480 frame coordinate pair.
pub(crate) fn parse_point(rest: &str) -> Result<(i32, i32), String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts.len() != 2 {
        return Err(format!(
            "ожидалось «X Y» (две координаты кадра), получено «{rest}»"
        ));
    }

    let x = parse_i32(parts[0], "X")?;
    let y = parse_i32(parts[1], "Y")?;

    if !(0..FRAME_WIDTH).contains(&x) || !(0..FRAME_HEIGHT).contains(&y) {
        return Err(format!(
            "точка ({x}, {y}) вне кадра {FRAME_WIDTH}×{FRAME_HEIGHT}"
        ));
    }

    Ok((x, y))
}

pub(crate) fn parse_count(rest: &str, what: &str) -> Result<u32, String> {
    if rest.is_empty() {
        return Err(format!("{what}: требуется число кадров"));
    }

    parse_u32(rest, what)
}

/// Frame/save file name: no paths and no spaces.
pub(crate) fn parse_name(rest: &str, what: &str) -> Result<String, String> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Err(format!("{what}: требуется имя файла"));
    }
    if rest.contains('/') || rest.contains('\\') || rest.contains("..") {
        return Err(format!(
            "{what}: имя «{rest}» не должно содержать путь (файлы пишутся в каталог вывода)"
        ));
    }
    if !rest
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
    {
        return Err(format!(
            "{what}: в имени «{rest}» допустимы только A-Z a-z 0-9 . _ -"
        ));
    }

    Ok(rest.to_string())
}

pub(crate) fn parse_key(rest: &str) -> Result<Key, String> {
    let name = rest.trim();

    if name.is_empty() {
        return Err("key: требуется имя клавиши".to_string());
    }

    let key = match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Key::Enter,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" | "bs" => Key::Backspace,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "pageup" | "page_up" | "pgup" => Key::PageUp,
        "pagedown" | "page_down" | "pgdn" => Key::PageDown,
        // `F1` — focus the last spotted enemy (`GNW_KB_KEY_F1`).
        "f1" => Key::F1,
        // `Alt+P` — `PauseMenu_Menu` (`GNW_KB_KEY_LALT_P`).
        "alt_p" | "altp" => Key::Alt('p'),
        "alt_f" | "altf" => Key::Alt('f'),
        "alt_l" | "altl" => Key::Alt('l'),
        // `Alt+S` — quick save into the last slot (`GNW_KB_KEY_LALT_S`).
        "alt_s" | "alts" => Key::Alt('s'),
        // `Alt+Z` — the debug quick-build panel (`GNW_KB_KEY_LALT_Z`).
        "alt_z" | "altz" => Key::Alt('z'),
        _ => {
            let mut characters = name.chars();

            match (characters.next(), characters.next()) {
                (Some(character), None) if character.is_ascii_graphic() => Key::Char(character),
                _ => {
                    return Err(format!(
                        "key: неизвестная клавиша «{name}» (ENTER/ESC/TAB/BACKSPACE/UP/DOWN/LEFT/RIGHT/PAGEUP/PAGEDOWN или один символ)"
                    ))
                }
            }
        }
    };

    Ok(key)
}

/// Text for `type`: in quotes — as is (spaces allowed), otherwise a word.
pub(crate) fn parse_text(rest: &str) -> Result<String, String> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Err("type: требуется текст".to_string());
    }

    if let Some(inner) = rest.strip_prefix('"') {
        let Some(inner) = inner.strip_suffix('"') else {
            return Err("type: незакрытая кавычка".to_string());
        };

        Ok(inner.to_string())
    } else if rest.contains(char::is_whitespace) {
        Err("type: текст с пробелами заключается в кавычки".to_string())
    } else {
        Ok(rest.to_string())
    }
}

pub(crate) fn parse_team(text: &str) -> Result<u8, String> {
    let lowered = text.trim().to_ascii_lowercase();

    let team = match lowered.as_str() {
        "red" => 0,
        "green" => 1,
        "blue" => 2,
        "gray" | "grey" => 3,
        _ => {
            let value = parse_u32(&lowered, "команда")?;
            if value > 3 {
                return Err(format!("команда {value}: слотов всего 4 (0..=3)"));
            }
            value as u8
        }
    };

    Ok(team)
}

pub(crate) fn parse_team_kind(text: &str) -> Result<TeamKind, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "human" | "player" => Ok(TeamKind::Player),
        "computer" | "ai" | "cpu" => Ok(TeamKind::Computer),
        "none" | "empty" => Ok(TeamKind::None),
        other => Err(format!(
            "players: тип «{other}» (ожидалось human|computer|none)"
        )),
    }
}

pub(crate) fn parse_research_topic(text: &str) -> Result<max_core::enums::ResearchTopic, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "attack" => Ok(max_core::enums::ResearchTopic::Attack),
        "shots" => Ok(max_core::enums::ResearchTopic::Shots),
        "range" => Ok(max_core::enums::ResearchTopic::Range),
        "armor" => Ok(max_core::enums::ResearchTopic::Armor),
        "hits" => Ok(max_core::enums::ResearchTopic::Hits),
        "speed" => Ok(max_core::enums::ResearchTopic::Speed),
        "scan" => Ok(max_core::enums::ResearchTopic::Scan),
        "cost" => Ok(max_core::enums::ResearchTopic::Cost),
        other => Err(format!(
            "assert research: неизвестная тема «{other}» (attack|shots|range|armor|hits|speed|scan|cost)"
        )),
    }
}
