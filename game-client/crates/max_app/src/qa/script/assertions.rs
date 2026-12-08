//! The assertion grammar: parsing the checks of a script step.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn parse_assertion(rest: &str) -> Result<Assertion, String> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Err("assert: требуется проверка".to_string());
    }

    let lowered = rest.to_ascii_lowercase();

    match lowered.as_str() {
        "victory" | "win" => return Ok(Assertion::Victory),
        "defeat" | "lose" => return Ok(Assertion::Defeat),
        "selected" => return Ok(Assertion::Selected),
        "preview" => return Ok(Assertion::Preview),
        "missile-line" | "missile_line" => return Ok(Assertion::MissileLine),
        _ => {}
    }

    // `prefs-value NAME=N` contains its own `=`; otherwise the generic operator
    // parsing would take "prefs-value NAME" for the check name.
    if lowered.starts_with("prefs-value ") {
        let body = &rest["prefs-value ".len()..];
        let (name, cmp, expected) = if let Some((name, value)) = body.split_once(">=") {
            (name, Cmp::Ge, value)
        } else if let Some((name, value)) = body.split_once("<=") {
            (name, Cmp::Le, value)
        } else if let Some((name, value)) = body.split_once('=') {
            (name, Cmp::Eq, value)
        } else {
            return Err(format!(
                "assert prefs-value: ожидалось NAME=N или NAME>=N, получено «{rest}»"
            ));
        };
        let key = crate::preferences::PrefKey::parse(name.trim())
            .ok_or_else(|| format!("assert prefs-value: неизвестная опция «{}»", name.trim()))?;

        return Ok(Assertion::PrefsValue(
            key,
            cmp,
            parse_i32(expected.trim(), "assert prefs-value")?,
        ));
    }

    // `prefs-text NAME=VALUE` — a string option (`player_name`).
    if lowered.starts_with("prefs-text ") {
        // The prefix is the same length in lowercase, so we take the body from
        // the source line — the name value is case-sensitive.
        let body = &rest["prefs-text ".len()..];
        let (name, expected) = body
            .split_once('=')
            .ok_or_else(|| format!("assert prefs-text: ожидалось NAME=VALUE, получено «{rest}»"))?;
        let key = crate::preferences::PrefKey::parse(name.trim())
            .ok_or_else(|| format!("assert prefs-text: неизвестная опция «{}»", name.trim()))?;

        if !key.is_edit() {
            return Err(format!(
                "assert prefs-text: «{}» — не поле ввода",
                name.trim()
            ));
        }

        return Ok(Assertion::PrefsText(key, expected.trim().to_string()));
    }

    // We search the operator from the longest, otherwise ">=" would split into ">" and "=".
    let (key, operator, value) = if let Some(index) = rest.find(">=") {
        (&rest[..index], Cmp::Ge, &rest[index + 2..])
    } else if let Some(index) = rest.find("<=") {
        (&rest[..index], Cmp::Le, &rest[index + 2..])
    } else if let Some(index) = rest.find('=') {
        (&rest[..index], Cmp::Eq, &rest[index + 1..])
    } else if let Some(index) = rest.find('>') {
        (&rest[..index], Cmp::Gt, &rest[index + 1..])
    } else if let Some(index) = rest.find('<') {
        (&rest[..index], Cmp::Lt, &rest[index + 1..])
    } else {
        return Err(format!(
            "assert: нет оператора в «{rest}» (например turn>=3, screen=InGame, victory)"
        ));
    };

    let key = key.trim().to_ascii_lowercase();
    let value = value.trim();

    if value.is_empty() {
        return Err(format!("assert {key}: пустое значение"));
    }

    match key.as_str() {
        "turn" => Ok(Assertion::Turn(operator, parse_i32(value, "assert turn")?)),
        "endturn-frames" | "end_turn_frames" | "ai-turn-frames" => Ok(
            Assertion::EndTurnFrames(operator, parse_u32(value, "assert endturn-frames")?),
        ),
        "units" => Ok(Assertion::Units(
            operator,
            parse_u32(value, "assert units")?,
        )),
        k if k.starts_with("unit-count ") => {
            let name = k["unit-count ".len()..].trim();

            if name.is_empty() {
                return Err("assert unit-count: пустое имя типа".to_string());
            }

            Ok(Assertion::UnitCount(
                name.to_string(),
                operator,
                parse_u32(value, "assert unit-count")?,
            ))
        }
        "firing" => parse_on_off(value, "assert firing").map(Assertion::Firing),
        "building" => parse_on_off(value, "assert building").map(Assertion::Building),
        "trail" => parse_on_off(value, "assert trail").map(Assertion::Trail),
        "team" => Ok(Assertion::Team(parse_team(value)?)),
        "screen" => {
            let screen = ScreenName::parse(value)
                .ok_or_else(|| format!("assert screen: неизвестный экран «{value}»"))?;
            Ok(Assertion::Screen(screen))
        }
        "phase" => {
            let phase = PhaseName::parse(value)
                .ok_or_else(|| format!("assert phase: неизвестная фаза «{value}»"))?;
            Ok(Assertion::Phase(phase))
        }
        "notice" => {
            if value.eq_ignore_ascii_case("none") {
                Ok(Assertion::Notice(None))
            } else {
                Ok(Assertion::Notice(Some(parse_team(value)?)))
            }
        }
        "build" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::BuildOpen(true)),
            "closed" | "none" => Ok(Assertion::BuildOpen(false)),
            other => Err(format!(
                "assert build: ожидалось open|closed, получено «{other}»"
            )),
        },
        "build-site" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" | "selecting" => Ok(Assertion::BuildSiteOpen(true)),
            "closed" | "none" => Ok(Assertion::BuildSiteOpen(false)),
            "valid" => Ok(Assertion::BuildSiteValid(true)),
            "invalid" => Ok(Assertion::BuildSiteValid(false)),
            other => Err(format!(
                "assert build-site: ожидалось open|closed|valid|invalid, получено «{other}»"
            )),
        },
        "build-center" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" => Ok(Assertion::BuildCenter(true)),
            "no" | "false" | "off" => Ok(Assertion::BuildCenter(false)),
            other => Err(format!(
                "assert build-center: ожидалось yes|no, получено «{other}»"
            )),
        },
        "site-pos" => {
            let (x, y) = parse_grid_pair(value, "assert site-pos")?;
            Ok(Assertion::SitePos(x, y))
        }
        "builder" => match value.to_ascii_lowercase().as_str() {
            "inside" | "on-site" | "on_site" => Ok(Assertion::BuilderInside(true)),
            "outside" | "off-site" | "off_site" => Ok(Assertion::BuilderInside(false)),
            other => Err(format!(
                "assert builder: ожидалось inside|outside, получено «{other}»"
            )),
        },
        "build-ready" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" | "waiting" => Ok(Assertion::BuildReady(true)),
            "no" | "false" | "off" | "ready" => Ok(Assertion::BuildReady(false)),
            other => Err(format!(
                "assert build-ready: ожидалось yes|no, получено «{other}»"
            )),
        },
        "factory-ready" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" | "waiting" => Ok(Assertion::FactoryReady(true)),
            "no" | "false" | "off" | "ready" => Ok(Assertion::FactoryReady(false)),
            other => Err(format!(
                "assert factory-ready: ожидалось yes|no, получено «{other}»"
            )),
        },
        "unit-stored" => {
            if value.is_empty() {
                return Err("assert unit-stored: пустое имя типа".to_string());
            }

            if value.eq_ignore_ascii_case("none") {
                Ok(Assertion::UnitStored(None))
            } else {
                Ok(Assertion::UnitStored(Some(value.to_string())))
            }
        }
        "resource-icons" => Ok(Assertion::ResourceIcons(
            operator,
            parse_u32(value, "assert resource-icons")?,
        )),
        "survey-overlay" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" => Ok(Assertion::SurveyOverlay(true)),
            "no" | "false" | "off" => Ok(Assertion::SurveyOverlay(false)),
            other => Err(format!(
                "assert survey-overlay: ожидалось yes|no, получено «{other}»"
            )),
        },
        "unit-selector" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" => Ok(Assertion::UnitSelector(true)),
            "no" | "false" | "off" => Ok(Assertion::UnitSelector(false)),
            other => Err(format!(
                "assert unit-selector: ожидалось yes|no, получено «{other}»"
            )),
        },
        "panel" => {
            let (name, state) = value
                .split_once(':')
                .ok_or_else(|| "assert panel: ожидалось NAME:on|off".to_string())?;
            let button = parse_panel_button(name.trim())?;

            match state.trim().to_ascii_lowercase().as_str() {
                "on" | "yes" | "true" | "pressed" => Ok(Assertion::PanelToggle(button, true)),
                "off" | "no" | "false" | "released" => Ok(Assertion::PanelToggle(button, false)),
                other => Err(format!(
                    "assert panel={name}: ожидалось on|off, получено «{other}»"
                )),
            }
        }
        "caption" => {
            let (name, state) = value
                .split_once(':')
                .ok_or_else(|| "assert caption: ожидалось NAME:up|down".to_string())?;
            let button = parse_panel_button(name.trim())?;

            match state.trim().to_ascii_lowercase().as_str() {
                "down" | "on" | "pressed" | "checked" => Ok(Assertion::CaptionColor(button, true)),
                "up" | "off" | "released" => Ok(Assertion::CaptionColor(button, false)),
                other => Err(format!(
                    "assert caption={name}: ожидалось up|down, получено «{other}»"
                )),
            }
        }
        "overlay" => Ok(Assertion::OverlayPixels(
            operator,
            parse_u32(value, "assert overlay")?,
        )),
        "endturn" | "end-turn" => match value.to_ascii_lowercase().as_str() {
            "pressed" | "down" | "on" => Ok(Assertion::EndTurnPressed(true)),
            "normal" | "up" | "released" | "off" => Ok(Assertion::EndTurnPressed(false)),
            other => Err(format!(
                "assert endturn: ожидалось pressed|normal, получено «{other}»"
            )),
        },
        "hint" => {
            if value.eq_ignore_ascii_case("none") {
                Ok(Assertion::Hint(None))
            } else {
                Ok(Assertion::Hint(Some(value.to_string())))
            }
        }
        "upgrade" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::UpgradeOpen(true)),
            "closed" | "none" => Ok(Assertion::UpgradeOpen(false)),
            other => Err(format!(
                "assert upgrade: ожидалось open|closed, получено «{other}»"
            )),
        },
        "research-menu" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::ResearchMenuOpen(true)),
            "closed" | "none" => Ok(Assertion::ResearchMenuOpen(false)),
            other => Err(format!(
                "assert research-menu: ожидалось open|closed, получено «{other}»"
            )),
        },
        "unit-menu" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::UnitMenuOpen(true)),
            "closed" | "none" => Ok(Assertion::UnitMenuOpen(false)),
            other => Err(format!(
                "assert unit-menu: ожидалось open|closed, получено «{other}»"
            )),
        },
        "unit-stats" | "unit_stats" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::UnitStatsOpen(true)),
            "closed" | "none" => Ok(Assertion::UnitStatsOpen(false)),
            other => Err(format!(
                "assert unit-stats: ожидалось open|closed, получено «{other}»"
            )),
        },
        "unit-menu-item" => Ok(Assertion::UnitMenuItem(value.to_string())),
        "unit-menu-disabled" => Ok(Assertion::UnitMenuDisabled(value.to_string())),
        "unit-menu-enabled" => Ok(Assertion::UnitMenuEnabled(value.to_string())),
        "cursor" => Ok(Assertion::CursorMode(value.to_ascii_lowercase())),
        "targeting" => match value.to_ascii_lowercase().as_str() {
            "on" | "yes" | "1" => Ok(Assertion::Targeting(true)),
            "off" | "no" | "0" => Ok(Assertion::Targeting(false)),
            other => Err(format!(
                "assert targeting: ожидалось on|off, получено «{other}»"
            )),
        },
        "self-destruct" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::SelfDestructOpen(true)),
            "closed" | "none" => Ok(Assertion::SelfDestructOpen(false)),
            other => Err(format!(
                "assert self-destruct: ожидалось open|closed, получено «{other}»"
            )),
        },
        "pause" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::PauseOpen(true)),
            "closed" | "none" => Ok(Assertion::PauseOpen(false)),
            other => Err(format!(
                "assert pause: ожидалось open|closed, получено «{other}»"
            )),
        },
        "unit-order" => Ok(Assertion::UnitOrder(parse_unit_order(value)?)),
        "help-entry" => {
            if value.trim().is_empty() {
                return Err("assert help-entry: пустое имя записи".to_string());
            }

            Ok(Assertion::HelpEntry(value.trim().to_string()))
        }
        "help" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::HelpOpen(true)),
            "closed" | "none" => Ok(Assertion::HelpOpen(false)),
            other => Err(format!(
                "assert help: ожидалось open|closed, получено «{other}»"
            )),
        },
        "help-section" => {
            let section = crate::helpmenu::HelpSection::parse(value).ok_or_else(|| {
                format!("assert help-section: неизвестная секция «{value}»")
            })?;
            Ok(Assertion::HelpSection(section))
        }
        "help-row" => Ok(Assertion::HelpRow(
            operator,
            parse_u32(value, "assert help-row")?,
        )),
        other if other.starts_with("research-alloc ") => {
            let topic = parse_research_topic(other["research-alloc ".len()..].trim())?;
            Ok(Assertion::ResearchAlloc(
                topic,
                operator,
                parse_u32(value, "assert research-alloc")?,
            ))
        }
        "gold" => Ok(Assertion::Gold(
            operator,
            parse_u32(value, "assert gold")?,
        )),
        "unit" => Ok(Assertion::UnitType(value.to_string())),
        "site" => match value.to_ascii_lowercase().as_str() {
            "large" | "big" => Ok(Assertion::ConstructionSite(Some(true))),
            "small" => Ok(Assertion::ConstructionSite(Some(false))),
            "none" | "closed" | "absent" => Ok(Assertion::ConstructionSite(None)),
            "drawn" | "visible" => Ok(Assertion::ConstructionSiteDrawn),
            other => Err(format!(
                "assert site: ожидалось large|small|none|drawn, получено «{other}»"
            )),
        },
        "unit-pos" => {
            let (x, y) = parse_grid_pair(value, "assert unit-pos")?;
            Ok(Assertion::UnitPos(x, y))
        }
        "angle" => {
            let angle = parse_u32(value, "assert angle")?;
            if angle > 7 {
                return Err(format!(
                    "assert angle: угол 0..7 (0 = север), получено «{value}»"
                ));
            }
            Ok(Assertion::Angle(angle as u8))
        }
        "log" => Ok(Assertion::Log(value.to_string())),
        "cargo-mode" => match value.to_ascii_lowercase().as_str() {
            "buy" | "purchase" => Ok(Assertion::CargoMode(true)),
            "upgrade" | "upgrades" => Ok(Assertion::CargoMode(false)),
            other => Err(format!(
                "assert cargo-mode: ожидалось buy|upgrade, получено «{other}»"
            )),
        },
        "cargo-types" => Ok(Assertion::CargoTypes(
            operator,
            parse_u32(value, "assert cargo-types")?,
        )),
        "cargo-credits" => Ok(Assertion::CargoCredits(
            operator,
            parse_u32(value, "assert cargo-credits")?,
        )),
        "cargo-description" => Ok(Assertion::CargoDescription(
            operator,
            parse_u32(value, "assert cargo-description")?,
        )),
        "cargo-stat-icons" => Ok(Assertion::CargoStatIcons(
            operator,
            parse_u32(value, "assert cargo-stat-icons")?,
        )),
        "cargo-portrait" => match value.to_ascii_lowercase().as_str() {
            "yes" | "true" | "1" => Ok(Assertion::CargoPortrait(true)),
            "no" | "false" | "0" => Ok(Assertion::CargoPortrait(false)),
            other => Err(format!(
                "assert cargo-portrait: ожидалось yes|no, получено «{other}»"
            )),
        },
        "alloc" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::AllocOpen(true)),
            "closed" | "none" => Ok(Assertion::AllocOpen(false)),
            other => Err(format!(
                "assert alloc: ожидалось open|closed, получено «{other}»"
            )),
        },
        "alloc-raw" => Ok(Assertion::AllocRaw(
            operator,
            parse_i32(value, "assert alloc-raw")?,
        )),
        "alloc-fuel" => Ok(Assertion::AllocFuel(
            operator,
            parse_i32(value, "assert alloc-fuel")?,
        )),
        "alloc-gold" => Ok(Assertion::AllocGold(
            operator,
            parse_i32(value, "assert alloc-gold")?,
        )),
        "alloc-free" => Ok(Assertion::AllocFree(
            operator,
            parse_i32(value, "assert alloc-free")?,
        )),
        "complex-raw" => Ok(Assertion::ComplexRaw(
            operator,
            parse_i32(value, "assert complex-raw")?,
        )),
        "complex-fuel" => Ok(Assertion::ComplexFuel(
            operator,
            parse_i32(value, "assert complex-fuel")?,
        )),
        "complex-gold" => Ok(Assertion::ComplexGold(
            operator,
            parse_i32(value, "assert complex-gold")?,
        )),
        "transfer" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::TransferOpen(true)),
            "closed" | "none" => Ok(Assertion::TransferOpen(false)),
            other => Err(format!(
                "assert transfer: ожидалось open|closed, получено «{other}»"
            )),
        },
        "transfer-amount" => Ok(Assertion::TransferAmount(
            operator,
            parse_i32(value, "assert transfer-amount")?,
        )),
        "unit-storage" => Ok(Assertion::UnitStorage(
            operator,
            parse_i32(value, "assert unit-storage")?,
        )),
        "digest" => {            let digits = value.trim_start_matches("0x").trim_start_matches("0X");
            let digest = u16::from_str_radix(digits, 16)
                .map_err(|_| format!("assert digest: ожидалось hex16, получено «{value}»"))?;
            Ok(Assertion::Digest(digest))
        }
        other if other.starts_with("research ") => {
            let topic = match other["research ".len()..].trim() {
                "attack" => max_core::enums::ResearchTopic::Attack,
                "shots" => max_core::enums::ResearchTopic::Shots,
                "range" => max_core::enums::ResearchTopic::Range,
                "armor" => max_core::enums::ResearchTopic::Armor,
                "hits" => max_core::enums::ResearchTopic::Hits,
                "speed" => max_core::enums::ResearchTopic::Speed,
                "scan" => max_core::enums::ResearchTopic::Scan,
                "cost" => max_core::enums::ResearchTopic::Cost,
                other => {
                    return Err(format!(
                        "assert research: неизвестная тема «{other}» (attack|shots|range|armor|hits|speed|scan|cost)"
                    ))
                }
            };
            Ok(Assertion::ResearchLevel(
                topic,
                operator,
                parse_u32(value, "assert research")?,
            ))
        }
        "prefs" => match value.to_ascii_lowercase().as_str() {
            "open" | "opened" => Ok(Assertion::PrefsOpen(true)),
            "closed" | "none" => Ok(Assertion::PrefsOpen(false)),
            other => Err(format!(
                "assert prefs: ожидалось open|closed, получено «{other}»"
            )),
        },
        "prefs-effects" => parse_on_off(value, "assert prefs-effects").map(Assertion::PrefsEffects),
        "prefs-sound" => parse_on_off(value, "assert prefs-sound").map(Assertion::PrefsSound),
        "prefs-audio" => parse_on_off(value, "assert prefs-audio").map(Assertion::PrefsAudio),
        "prefs-value" => {
            let (name, expected) = value
                .split_once('=')
                .ok_or_else(|| format!("assert prefs-value: ожидалось NAME=N, получено «{value}»"))?;
            let key = crate::preferences::PrefKey::parse(name).ok_or_else(|| {
                format!("assert prefs-value: неизвестная опция «{name}»")
            })?;
            Ok(Assertion::PrefsValue(
                key,
                operator,
                parse_i32(expected, "assert prefs-value")?,
            ))
        }
        "lobby" => match value.to_ascii_lowercase().as_str() {
            "host" => Ok(Assertion::LobbyMode(
                crate::networkmenu::NetworkMenuMode::Host,
            )),
            "join" | "client" => Ok(Assertion::LobbyMode(
                crate::networkmenu::NetworkMenuMode::Join,
            )),
            other => Err(format!(
                "assert lobby: ожидалось host|join, получено «{other}»"
            )),
        },
        "lobby-players" => Ok(Assertion::LobbyPlayers(
            operator,
            parse_u32(value, "assert lobby-players")?,
        )),
        "lobby-jar" => {
            let (slot, kind) = value.split_once(':').ok_or_else(|| {
                format!("assert lobby-jar: ожидалось N:player|remote|computer|closed, получено «{value}»")
            })?;
            let slot = parse_u32(slot, "assert lobby-jar")?;
            let kind = match kind.to_ascii_lowercase().as_str() {
                "player" | "local" => crate::networkmenu::TeamSlotKind::Player,
                "remote" | "human" => crate::networkmenu::TeamSlotKind::Remote,
                "computer" | "cpu" => crate::networkmenu::TeamSlotKind::Computer,
                "closed" | "free" | "none" => crate::networkmenu::TeamSlotKind::Closed,
                other => {
                    return Err(format!(
                        "assert lobby-jar: неизвестный тип «{other}» (player|remote|computer|closed)"
                    ))
                }
            };
            Ok(Assertion::LobbyJar(slot as usize, kind))
        }
        "lobby-control" => {
            let (control, state) = value.split_once(':').ok_or_else(|| {
                format!("assert lobby-control: ожидалось start|ready:on|off|absent, получено «{value}»")
            })?;
            let control = match control.to_ascii_lowercase().as_str() {
                "start" => LobbyControl::Start,
                "ready" => LobbyControl::Ready,
                other => {
                    return Err(format!(
                        "assert lobby-control: неизвестная кнопка «{other}» (start|ready)"
                    ))
                }
            };
            let state = match state.to_ascii_lowercase().as_str() {
                "on" | "enabled" => LobbyControlState::On,
                "off" | "disabled" => LobbyControlState::Off,
                "absent" | "none" => LobbyControlState::Absent,
                other => {
                    return Err(format!(
                        "assert lobby-control: неизвестное состояние «{other}» (on|off|absent)"
                    ))
                }
            };
            Ok(Assertion::LobbyControl(control, state))
        }
        "lobby-clan" => {
            let clan = parse_u32(value, "assert lobby-clan")?;
            let clan = u8::try_from(clan).map_err(|_| {
                format!("assert lobby-clan: ожидалось 0..=8 (CLN0LOGO..CLN8LOGO), получено «{value}»")
            })?;

            if clan > 8 {
                return Err(format!(
                    "assert lobby-clan: ожидалось 0..=8 (CLN0LOGO..CLN8LOGO), получено «{value}»"
                ));
            }
            Ok(Assertion::LobbyClan(clan))
        }
        other => Err(format!(
            "assert: неизвестная проверка «{other}» (turn|team|units|screen|phase|notice|digest|victory|defeat|selected)"
        )),
    }
}

pub(crate) fn parse_on_off(value: &str, what: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" | "enabled" => Ok(true),
        "off" | "false" | "0" | "no" | "disabled" => Ok(false),
        other => Err(format!("{what}: ожидалось on|off, получено «{other}»")),
    }
}

/// Left panel toggle name (`assert panel=NAME:on|off`, `assert caption=NAME:up|down`).
pub(crate) fn parse_panel_button(name: &str) -> Result<crate::panels::PanelButton, String> {
    use crate::panels::PanelButton;

    match name.to_ascii_lowercase().as_str() {
        "survey" => Ok(PanelButton::Survey),
        "status" => Ok(PanelButton::Status),
        "colors" | "colours" => Ok(PanelButton::Colors),
        "hits" => Ok(PanelButton::Hits),
        "ammo" => Ok(PanelButton::Ammo),
        "range" => Ok(PanelButton::Range),
        "scan" => Ok(PanelButton::Scan),
        "grid" => Ok(PanelButton::Grid),
        "names" | "name" => Ok(PanelButton::Names),
        other => Err(format!(
            "assert panel/caption: неизвестная кнопка «{other}» (survey|status|colors|hits|ammo|range|scan|grid|names)"
        )),
    }
}

pub(crate) fn parse_menu(rest: &str) -> Result<MenuTarget, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "new_game" | "new" | "newgame" => Ok(MenuTarget::NewGame),
        "multiplayer" | "multi" => Ok(MenuTarget::Multiplayer),
        "host" | "network_host" | "lobby_host" => Ok(MenuTarget::Host),
        "hot_seat" | "hotseat" | "hot" => Ok(MenuTarget::HotSeat),
        "join" | "network_join" | "lobby_join" => Ok(MenuTarget::Join),
        "introduction" | "intro" => Ok(MenuTarget::Introduction),
        "credits" => Ok(MenuTarget::Credits),
        "setup" => Ok(MenuTarget::Setup),
        other => Err(format!(
            "menu: неизвестный пункт «{other}» (new_game|multiplayer|host|hot_seat|join|intro|credits|setup)"
        )),
    }
}

pub(crate) fn parse_setup(rest: &str) -> Result<SetupAction, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "done" | "ok" => Ok(SetupAction::Done),
        "cancel" | "back" => Ok(SetupAction::Cancel),
        "random" => Ok(SetupAction::Random),
        other => Err(format!(
            "setup: неизвестное действие «{other}» (done|cancel|random)"
        )),
    }
}

pub(crate) fn parse_players(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts.len() != 2 {
        return Err(format!(
            "players: ожидалось «SLOT human|computer|none», получено «{rest}»"
        ));
    }

    let slot = parse_u32(parts[0], "players: слот")?;
    if slot > 3 {
        return Err(format!("players: слот {slot} (всего 4: 0..=3)"));
    }

    Ok(Command::Players {
        slot: slot as u8,
        kind: parse_team_kind(parts[1])?,
    })
}

pub(crate) fn parse_mobilize(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts.is_empty() {
        return Err("mobilize: требуется действие".to_string());
    }

    let action = match parts[0].to_ascii_lowercase().as_str() {
        "buy" => match parts.get(1) {
            Some(index) => {
                if parts.len() > 2 {
                    return Err(format!("mobilize buy: лишние аргументы «{rest}»"));
                }
                MobilizeAction::BuyIndex(parse_u32(index, "mobilize buy")?)
            }
            None => MobilizeAction::Buy,
        },
        "delete" => MobilizeAction::Delete,
        "done" => MobilizeAction::Done,
        "cancel" => MobilizeAction::Cancel,
        "step" => {
            let value = parts
                .get(1)
                .ok_or_else(|| "mobilize step: требуется число".to_string())?;

            MobilizeAction::Step(parse_i32(value, "mobilize step")?)
        }
        "mode" => match parts.get(1).map(|part| part.to_ascii_lowercase()) {
            Some(word) if word == "buy" || word == "purchase" => MobilizeAction::Mode(true),
            Some(word) if word == "upgrade" || word == "upgrades" => MobilizeAction::Mode(false),
            _ => {
                return Err(format!(
                    "mobilize mode: ожидалось buy|upgrade, получено «{rest}»"
                ))
            }
        },
        "filter" => {
            let name = parts
                .get(1)
                .and_then(|part| FilterName::parse(part))
                .ok_or_else(|| {
                    format!(
                        "mobilize filter: ожидалось ground|air|sea|building|combat, получено «{rest}»"
                    )
                })?;
            MobilizeAction::Filter(name)
        }
        "select" => MobilizeAction::Select(parse_u32(
            parts
                .get(1)
                .ok_or_else(|| "mobilize select: требуется индекс".to_string())?,
            "mobilize select",
        )?),
        "loadout" => MobilizeAction::Loadout(parse_u32(
            parts
                .get(1)
                .ok_or_else(|| "mobilize loadout: требуется индекс".to_string())?,
            "mobilize loadout",
        )?),
        "row" => {
            if parts.len() != 3 {
                return Err(format!(
                    "mobilize row: ожидалось «mobilize row N up|down», получено «{rest}»"
                ));
            }
            let row = parse_u32(parts[1], "mobilize row")?;
            let increase = match parts[2].to_ascii_lowercase().as_str() {
                "up" | "increase" | "+" => true,
                "down" | "decrease" | "-" => false,
                other => {
                    return Err(format!(
                        "mobilize row: ожидалось up|down, получено «{other}»"
                    ))
                }
            };
            MobilizeAction::Adjust { row, increase }
        }
        "cargo" => MobilizeAction::Cargo(parse_u32(
            parts
                .get(1)
                .ok_or_else(|| "mobilize cargo: требуется число блоков".to_string())?,
            "mobilize cargo",
        )?),
        other => {
            return Err(format!(
                "mobilize: ожидалось buy [N]|delete|step N|mode buy|upgrade|filter NAME|select N|loadout N|row N up|down|cargo N|done|cancel, получено «{other}»"
            ))
        }
    };

    Ok(Command::Mobilize(action))
}

pub(crate) fn parse_landing(rest: &str) -> Result<Command, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();

    if parts.is_empty() {
        return Err("landing: требуется действие".to_string());
    }

    let command = match parts[0].to_ascii_lowercase().as_str() {
        "click" => {
            if parts.len() != 3 {
                return Err(format!(
                    "landing click: ожидалось «landing click X Y», получено «{rest}»"
                ));
            }

            LandingCommand::Click(
                parse_i32(parts[1], "landing click X")?,
                parse_i32(parts[2], "landing click Y")?,
            )
        }
        "grid" => {
            if parts.len() != 3 {
                return Err(format!(
                    "landing grid: ожидалось «landing grid X Y», получено «{rest}»"
                ));
            }

            let x = parse_i32(parts[1], "landing grid X")?;
            let y = parse_i32(parts[2], "landing grid Y")?;

            if !(0..112).contains(&x) || !(0..112).contains(&y) {
                return Err(format!("landing grid: клетка ({x}, {y}) вне карты 112×112"));
            }

            LandingCommand::Grid(x as i16, y as i16)
        }
        "done" => LandingCommand::Done,
        "cancel" => LandingCommand::Cancel,
        other => {
            return Err(format!(
                "landing: неизвестное действие «{other}» (click|grid|done|cancel)"
            ))
        }
    };

    Ok(Command::Landing(command))
}
