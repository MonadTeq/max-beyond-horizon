//! The Multiplayer Setup Menu input (`NetworkMenu`, `networkmenu.cpp`).
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;
use crate::networkmenu::{LobbyAttachment, NetworkField, NetworkMenuAction, NetworkMenuMode};
use crate::setup::ClanControl;

/// The Multiplayer Setup Menu of the requested mode, seeded from the client settings.
///
/// The original reads `player_name`/`player_clan` from the settings file
/// (`networkmenu.cpp:291,316`) and the party values from the game setup INI
/// (`ReadIniSettings`); here the name comes from the preferences, the clan from the
/// local setup defaults and the party from the packet-30 settings block
/// ([`networkmenu::default_party_settings`]). The join mode fills the host list from
/// the lobby client (the Horizon `ListGames` table is the port's discovery source;
/// the P2P equivalent is the packet-28/44 exchange of the transport lobby).
pub(crate) fn open_network_menu(ctx: &mut UiContext, host: bool) -> Screen {
    let name = ctx.preferences.player_name.clone();
    let clan = u8::from(LocalSetup::default().team_clans[0]);
    let settings = networkmenu::default_party_settings();
    let mut form = if host {
        networkmenu::NetworkMenuForm::host(name, clan, settings)
    } else {
        networkmenu::NetworkMenuForm::join(name, clan, settings)
    };

    if host {
        ctx.status = "Host: set the party, Start creates it".to_string();
    } else {
        match ctx.client.list_games() {
            Ok(games) => {
                let hosts: Vec<networkmenu::LobbyHost> = games
                    .iter()
                    .map(networkmenu::LobbyHost::from_game)
                    .collect();

                ctx.status = if hosts.is_empty() {
                    "Join: no hosts found".to_string()
                } else {
                    format!("Join: {} host(s) — click a host", hosts.len())
                };
                form.replace_hosts(hosts);
            }
            Err(error) => ctx.status = format!("List games failed: {error}"),
        }
    }

    Screen::NetworkMenu(Box::new(form))
}

impl Screen {
    /// `NetworkMenu` buttons as GNW control tokens: the oracle control indices
    /// (`MENU_CONTROL_*`, `networkmenu.cpp:47-63`), so a press and the release over the
    /// same control produce the same token.
    pub(crate) fn network_menu_control_at(&self, x: i32, y: i32) -> Option<u32> {
        match self {
            Self::NetworkMenu(form) => form.action_at(x, y).map(|action| action.index() + 1000),
            _ => None,
        }
    }

    /// Input on the Multiplayer Setup Menu (`NetworkMenu_MenuLoop`,
    /// `networkmenu.cpp:65-203`).
    ///
    /// `Cancel`/Esc returns to `Multiplayer Menu`; `Start` (host) creates the party in
    /// the current transport and enters it; `Ready` (join) enters the joined host's
    /// session. The text editors consume printable keys, `Backspace` and `Enter`
    /// first, exactly like `TextEdit::ProcessKeyPress` inside the C++ loop.
    pub(crate) fn handle_network_menu(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let Self::NetworkMenu(form) = self else {
            return Transition::None;
        };

        match event {
            InputEvent::MouseMove(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..) => Transition::None,
            InputEvent::MouseClick(x, y) => {
                let Some(action) = form.action_at(x, y) else {
                    // A click outside the controls closes the editor
                    // (`LeaveEditField` on the next key in the original).
                    form.cancel_edit();

                    return Transition::None;
                };

                ctx.click();
                self.apply_network_menu_action(ctx, action)
            }
            InputEvent::Key(key) => {
                if form.field.is_some() {
                    return self.network_menu_edit_key(ctx, key);
                }

                match key {
                    Key::Escape => self.apply_network_menu_action(ctx, NetworkMenuAction::Cancel),
                    Key::Enter => match form.mode {
                        NetworkMenuMode::Host => {
                            self.apply_network_menu_action(ctx, NetworkMenuAction::Start)
                        }
                        NetworkMenuMode::Join => {
                            self.apply_network_menu_action(ctx, NetworkMenuAction::Ready)
                        }
                    },
                    Key::Char('?') => self.apply_network_menu_action(ctx, NetworkMenuAction::Help),
                    Key::Backspace
                    | Key::Char(_)
                    | Key::Tab
                    | Key::Up
                    | Key::Down
                    | Key::Left
                    | Key::Right
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Alt(_)
                    | Key::Other
                    | Key::F1 => Transition::None,
                }
            }
        }
    }

    /// A key while the name or the chat editor is open.
    fn network_menu_edit_key(&mut self, ctx: &mut UiContext, key: Key) -> Transition {
        let Self::NetworkMenu(form) = self else {
            return Transition::None;
        };

        match key {
            Key::Escape => form.cancel_edit(),
            Key::Enter => {
                let field = form.field;
                let chat = field == Some(NetworkField::Chat);

                if chat {
                    form.send_chat();
                } else {
                    form.commit_edit();
                    // `LeaveEditField` stores `player_name` in the settings; the menu
                    // only reports it (rule C3 — the driver writes the file).
                    ctx.player_name = form.player_name.clone();
                    ctx.preferences.player_name = form.player_name.clone();
                }
            }
            Key::Backspace => form.backspace(),
            Key::Char(character) => form.push_char(character),
            Key::Tab
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::PageUp
            | Key::PageDown
            | Key::Alt(_)
            | Key::Other
            | Key::F1 => {}
        }

        Transition::None
    }

    /// Runs one control of the screen (`network_menu_controls[*].event_handler`).
    pub(crate) fn apply_network_menu_action(
        &mut self,
        ctx: &mut UiContext,
        action: NetworkMenuAction,
    ) -> Transition {
        match action {
            NetworkMenuAction::Name => {
                if let Self::NetworkMenu(form) = self {
                    form.begin_edit(NetworkField::Name);
                }
                Transition::None
            }
            NetworkMenuAction::Clan => {
                // `EventSelectClan` (`networkmenu.cpp:388-393`): the button does not
                // cycle the emblem, it opens `ClanSelectMenu`
                // (`menu_clan_select_menu_loop(0)`); `Done`/`Random` commit the pick.
                let selection = match self {
                    Self::NetworkMenu(form) => form.clan(),
                    _ => return Transition::None,
                };
                let inner = std::mem::replace(self, Self::MainMenu);

                *self = Self::ClanSelect {
                    screen: Box::new(inner),
                    selection,
                };
                Transition::None
            }
            NetworkMenuAction::TextRow(row) => {
                if let Self::NetworkMenu(form) = self {
                    // `EventTextWindow`: the client registers at the host and the party
                    // view (settings window + jars) replaces the host list.
                    form.join_host(row);
                }
                Transition::None
            }
            NetworkMenuAction::Map => {
                if let Self::NetworkMenu(form) = self {
                    form.cycle_world();
                }
                Transition::None
            }
            NetworkMenuAction::Load | NetworkMenuAction::Scenario | NetworkMenuAction::Options => {
                if let Self::NetworkMenu(form) = self {
                    let what = match action {
                        NetworkMenuAction::Load => "Load",
                        NetworkMenuAction::Scenario => "Scenarios",
                        _ => "Options",
                    };

                    form.status = format!("{what}: the party sub-screen is not wired yet (P4)");
                }
                Transition::None
            }
            NetworkMenuAction::Jar(slot) => {
                if let Self::NetworkMenu(form) = self {
                    form.seat(slot);
                }
                Transition::None
            }
            NetworkMenuAction::Chat => {
                if let Self::NetworkMenu(form) = self {
                    if form.field == Some(NetworkField::Name) {
                        form.commit_edit();
                        ctx.player_name = form.player_name.clone();
                        ctx.preferences.player_name = form.player_name.clone();
                    }
                    form.begin_edit(NetworkField::Chat);
                }
                Transition::None
            }
            NetworkMenuAction::Cancel => {
                *self = Self::MultiplayerMenu;
                ctx.status = "Multiplayer: Host, Join or Hot Seat Game".to_string();
                Transition::None
            }
            NetworkMenuAction::Help => {
                let section = match self {
                    Self::NetworkMenu(form) if form.mode == NetworkMenuMode::Join => {
                        helpmenu::HelpSection::MultiPlayerSetupClient
                    }
                    _ => helpmenu::HelpSection::MultiPlayerSetup,
                };
                let inner = std::mem::replace(self, Self::MainMenu);

                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(section, HelpPlacement::Menu),
                };
                Transition::None
            }
            NetworkMenuAction::Ready => self.submit_network_ready(ctx),
            NetworkMenuAction::Start => self.submit_network_start(ctx),
        }
    }

    /// Input on the `ClanSelectMenu` (`menu_clan_select_menu_loop`,
    /// `menu.cpp:1669-1726`): the cards only move the selection, `Done`/`Random`
    /// commit it, `Cancel`/Esc discards it, `?` opens `CLAN_SETUP`.
    pub(crate) fn handle_clan_select(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        match event {
            InputEvent::MouseClick(x, y) => {
                let Some(control) = crate::setup::clan_control_at(x, y) else {
                    return Transition::None;
                };
                ctx.click();
                self.apply_clan_control(control)
            }
            InputEvent::Key(Key::Escape) => self.close_clan_select(),
            InputEvent::Key(Key::Enter) => self.commit_clan_select(),
            InputEvent::Key(Key::Char('?')) => self.open_clan_help(),
            InputEvent::MouseMove(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..)
            | InputEvent::Key(_) => Transition::None,
        }
    }

    /// One control of the clan screen (`clan_select_menu_controls[i].event_handler`).
    fn apply_clan_control(&mut self, control: ClanControl) -> Transition {
        match control {
            ClanControl::Card(index) => {
                if let Self::ClanSelect { selection, .. } = self {
                    *selection = crate::setup::clan_from_index(index);
                }
                Transition::None
            }
            ClanControl::Random => {
                if let Self::ClanSelect { selection, .. } = self {
                    *selection = max_core::enums::TeamClan::Random;
                }
                self.commit_clan_select()
            }
            ClanControl::Cancel => self.close_clan_select(),
            ClanControl::Help => self.open_clan_help(),
            ClanControl::Done => self.commit_clan_select(),
        }
    }

    /// `ClanSelectMenu::EventDone`: `NetworkMenu::SetClans` receives the pick.
    fn commit_clan_select(&mut self) -> Transition {
        let Self::ClanSelect { screen, selection } = std::mem::replace(self, Self::MainMenu) else {
            return Transition::None;
        };
        let mut screen = screen;

        if let Self::NetworkMenu(form) = screen.as_mut() {
            form.apply_clan(selection);
        }
        *self = *screen;

        Transition::None
    }

    /// `ClanSelectMenu::EventCancel`: `team_clan` stays as it was read in `Init`.
    fn close_clan_select(&mut self) -> Transition {
        let Self::ClanSelect { screen, .. } = std::mem::replace(self, Self::MainMenu) else {
            return Transition::None;
        };

        *self = *screen;

        Transition::None
    }

    /// `ClanSelectMenu::EventHelp` → `HelpMenu_Menu("CLAN_SETUP")`.
    fn open_clan_help(&mut self) -> Transition {
        let inner = std::mem::replace(self, Self::MainMenu);

        *self = Self::Help {
            screen: Box::new(inner),
            help: None,
            mode: helpmenu::HelpMode::new(helpmenu::HelpSection::Clan, HelpPlacement::Menu),
        };

        Transition::None
    }

    /// `EventStart` (`networkmenu.cpp:986-990`): the host starts the party.
    ///
    /// The Horizon transport creates the party from the settings window and enters it;
    /// the P2P host lobby (`LobbyAttachment::Live`) is started by its own driver, so
    /// here it only reports the gate.
    pub(crate) fn submit_network_start(&mut self, ctx: &mut UiContext) -> Transition {
        let params = match self {
            Self::NetworkMenu(form) => {
                if !form.start_enabled() {
                    form.status = "Start needs two players in the team jars".to_string();
                    return Transition::None;
                }
                if form.attachment == LobbyAttachment::Live {
                    form.status =
                        "Start: the live host lobby is started by its transport".to_string();
                    return Transition::None;
                }

                form.create_params()
            }
            _ => return Transition::None,
        };

        match ctx.client.create_game(params) {
            Ok(game) => {
                let request = SessionRequest {
                    game_id: game.id.clone(),
                    password: None,
                };

                ctx.status = format!("Created \"{}\" ({})", game.name, game.id);
                *self = Self::InSession {
                    request: request.clone(),
                };
                Transition::StartSession(request)
            }
            Err(error) => {
                if let Self::NetworkMenu(form) = self {
                    form.status = format!("Create failed: {error}");
                }
                Transition::None
            }
        }
    }

    /// `EventReady` (`networkmenu.cpp:582-587`): the joined client enters the host's
    /// session (`client_state = 2`).
    pub(crate) fn submit_network_ready(&mut self, ctx: &mut UiContext) -> Transition {
        let request = match self {
            Self::NetworkMenu(form) => {
                if !form.ready_enabled() {
                    form.status = "Ready: join a host first".to_string();
                    return Transition::None;
                }
                form.ready_sent = true;
                form.request.clone()
            }
            _ => return Transition::None,
        };

        match request {
            Some(request) => {
                ctx.status = "Joining the host".to_string();
                *self = Self::InSession {
                    request: request.clone(),
                };
                Transition::StartSession(request)
            }
            None => {
                if let Self::NetworkMenu(form) = self {
                    form.status = "Ready: waiting for the host to start the game".to_string();
                }
                Transition::None
            }
        }
    }
}
