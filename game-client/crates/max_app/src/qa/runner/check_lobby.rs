//! The Multiplayer Setup Menu assertions of the QA script runner.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;
use crate::networkmenu::NetworkMenuMode;
use crate::qa::script::{LobbyControl, LobbyControlState};

impl QaRunner {
    /// Control state of the [`Screen::NetworkMenu`] screen (`networkmenu.cpp:864-887`).
    pub(crate) fn check_lobby(&mut self, assertion: Assertion) -> Result<Flow, String> {
        let form = match &self.screen {
            Screen::NetworkMenu(form) => (**form).clone(),
            _ => {
                return Err(format!(
                    "lobby: экран не NetworkMenu (сейчас {})",
                    self.screen_label()
                ))
            }
        };

        match assertion {
            Assertion::LobbyMode(expected) => self.expect(
                form.mode == expected,
                format!("lobby={}", lobby_mode_name(expected)),
                format!("lobby={}", lobby_mode_name(form.mode)),
            ),
            Assertion::LobbyPlayers(cmp, expected) => {
                let actual = i64::try_from(form.seats()).unwrap_or(i64::MAX);

                self.expect(
                    cmp.test(actual, i64::from(expected)),
                    format!("lobby-players{}{expected}", cmp.as_str()),
                    format!("lobby-players={actual}"),
                )
            }
            Assertion::LobbyJar(slot, expected) => {
                let actual = form.slot_kind(slot);

                self.expect(
                    actual == expected,
                    format!("lobby-jar={slot}:{}", lobby_kind_name(expected)),
                    format!(
                        "lobby-jar={slot}:{}{}",
                        lobby_kind_name(actual),
                        match &form.slots.get(slot).map(|slot| slot.name.clone()) {
                            Some(name) if !name.is_empty() => format!(" ({name})"),
                            _ => String::new(),
                        }
                    ),
                )
            }
            Assertion::LobbyControl(control, expected) => {
                let actual = lobby_control_state(&form, control);

                self.expect(
                    actual == expected,
                    format!("lobby-control={}:{}", control.as_str(), expected.as_str()),
                    format!("lobby-control={}:{}", control.as_str(), actual.as_str()),
                )
            }
            Assertion::LobbyClan(expected) => self.expect(
                form.clan == expected,
                format!("lobby-clan={expected}"),
                format!("lobby-clan={}", form.clan),
            ),
            _ => unreachable!("check_lobby: не lobby-проверка"),
        }
    }
}

/// Mode name for the log/error messages.
pub(crate) const fn lobby_mode_name(mode: NetworkMenuMode) -> &'static str {
    match mode {
        NetworkMenuMode::Host => "host",
        NetworkMenuMode::Join => "join",
    }
}

/// Jar type name for the log/error messages.
pub(crate) const fn lobby_kind_name(kind: crate::networkmenu::TeamSlotKind) -> &'static str {
    use crate::networkmenu::TeamSlotKind;

    match kind {
        TeamSlotKind::Closed => "closed",
        TeamSlotKind::Player => "player",
        TeamSlotKind::Remote => "remote",
        TeamSlotKind::Computer => "computer",
    }
}

/// State of the `Start`/`Ready` button: `Absent` when the mode does not have it.
pub(crate) fn lobby_control_state(
    form: &crate::networkmenu::NetworkMenuForm,
    control: LobbyControl,
) -> LobbyControlState {
    match control {
        LobbyControl::Start => match form.mode {
            NetworkMenuMode::Host if form.start_enabled() => LobbyControlState::On,
            NetworkMenuMode::Host => LobbyControlState::Off,
            NetworkMenuMode::Join => LobbyControlState::Absent,
        },
        LobbyControl::Ready => match form.mode {
            NetworkMenuMode::Join if form.ready_enabled() => LobbyControlState::On,
            NetworkMenuMode::Join => LobbyControlState::Off,
            NetworkMenuMode::Host => LobbyControlState::Absent,
        },
    }
}
