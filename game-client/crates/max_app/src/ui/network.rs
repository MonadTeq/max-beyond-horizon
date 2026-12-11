//! The Multiplayer Setup Menu input (`NetworkMenu`, `networkmenu.cpp`).
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use std::net::Ipv4Addr;

use super::*;
use crate::host::{LiveHostLobby, LIVE_HOST_START_TIMEOUT};
use crate::networkmenu::{NetworkField, NetworkMenuAction, NetworkMenuMode, NetworkOptionsAction};
use crate::setup::ClanControl;

mod party;
pub(crate) use self::party::apply_network_party;

/// The Multiplayer Setup Menu of the requested mode, seeded from the client settings.
///
/// The original reads `player_name`/`player_clan` from the settings file
/// (`networkmenu.cpp:291,316`) and the party values from the game setup INI
/// (`ReadIniSettings`); here the name comes from the preferences, the clan from the
/// local setup defaults and the party from the packet-30 settings block
/// ([`networkmenu::default_party_settings`]). The join mode fills the host list from
/// the live packet-28 discovery round ([`UiContext::discover_hosts`]): the P2P
/// beacons first, the Horizon `ListGames` table as the fallback.
///
/// The **host** lobby binds the live P2P server on entry, exactly like
/// `Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`
/// (`remote.cpp:928-994`): `Start` is only `Remote_SetupConnection`
/// (`EventStart`, `networkmenu.cpp:986-990`), so a solo host cannot create a lobby
/// with its own `Start` — guests join the server that is already listening. The
/// oracle's `IsAllowedToStartGame` gate keeps `Start` off until the host and at
/// least one ready (or computer) seat are in the jars.
pub(crate) fn open_network_menu(ctx: &mut UiContext, host: bool) -> Screen {
    let name = ctx.preferences.player_name.clone();
    let clan = u8::from(LocalSetup::default().team_clans[0]);
    let mut settings = networkmenu::default_party_settings();
    // The party `Turn Time` starts from the client `Options` (the oracle keeps
    // both in the same `settings["timer"]`, `gameconfigmenu.cpp:273-274`), not
    // from a compiled-in default. The lobby `Options` still overrides it.
    settings.ini_timer = ctx.preferences.turn_timer.max(0);
    let mut form = if host {
        networkmenu::NetworkMenuForm::host(name, clan, settings)
    } else {
        networkmenu::NetworkMenuForm::join(name, clan, settings)
    };

    if host {
        if ctx.live_transport {
            start_host_lobby(ctx, &mut form);
        } else {
            ctx.status = "Host: set the party, Start needs a second player".to_string();
        }
    } else {
        match ctx.discover_hosts() {
            Ok(hosts) => {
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

/// Binds the live P2P host lobby of the host screen (`Remote_Lobby` server mode).
///
/// The party block gets the fresh match seed at creation (`Remote_RngSeed =
/// time(nullptr)` at the match start, `networkmenu.cpp:188`), so the screen and
/// the guests of the lobby share the same packet-30 block. A bind failure keeps
/// the party form (the oracle reports the fatal transport after the menu loop);
/// `Start` then reports that the lobby is not running.
fn start_host_lobby(ctx: &mut UiContext, form: &mut networkmenu::NetworkMenuForm) {
    let bind_ip = ctx
        .host_address
        .parse::<Ipv4Addr>()
        .unwrap_or(Ipv4Addr::LOCALHOST);
    let mut settings = form.settings.clone();

    settings.rng_seed = crate::fresh_match_seed();

    let player_name = form.player_name.clone();

    match LiveHostLobby::start(
        &ctx.config,
        bind_ip,
        ctx.host_port,
        ctx.discovery_port,
        &player_name,
        0,
        settings,
        ctx.preferences.no_fow,
    ) {
        Ok(lobby) => {
            lobby.sync_form(form);
            ctx.status = format!("Hosting on {} — waiting for players", lobby.endpoint());
            if let Some(warning) = lobby.discovery_error() {
                form.status = warning.to_string();
            }
            ctx.live_host = Some(lobby);
        }
        Err(error) => {
            form.status = format!("Host failed: {error:#}");
            ctx.status = "Host: the live lobby is not running".to_string();
        }
    }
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
            | InputEvent::MouseDoubleClick(..)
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

    /// Input on the `GameConfigMenu` opened by the host lobby's `Options`
    /// (`NetworkMenu::EventOptions` → `menu_options_menu_loop`).
    ///
    /// The `GameConfigMenu` buttons are GNW controls, so the action runs on the
    /// release over the pressed control (the same press/release window as the setup
    /// screens); a direct caller without a tracked press acts on the click.
    pub(crate) fn handle_network_options(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let Self::NetworkOptions { options, .. } = self else {
            return Transition::None;
        };

        let click = match event {
            InputEvent::MouseClick(x, y) => crate::press::origin().is_none().then_some((x, y)),
            InputEvent::MouseRelease(x, y) => crate::press::origin().is_some().then_some((x, y)),
            _ => None,
        };

        if let Some((x, y)) = click {
            let action = options.click(x, y);

            match action {
                NetworkOptionsAction::Cancel => {
                    ctx.click();
                    return self.finish_network_options(ctx, false);
                }
                NetworkOptionsAction::Help => {
                    ctx.click();
                    return self.open_network_options_help(ctx);
                }
                NetworkOptionsAction::Done => {
                    ctx.click();
                    return self.finish_network_options(ctx, true);
                }
                NetworkOptionsAction::None => return Transition::None,
            }
        }

        match event {
            InputEvent::Key(Key::Escape) => self.finish_network_options(ctx, false),
            InputEvent::Key(Key::Enter) => {
                if options.editing_victory.is_some() {
                    options.apply_victory_text();
                    Transition::None
                } else {
                    self.finish_network_options(ctx, true)
                }
            }
            InputEvent::Key(Key::Backspace) => {
                options.backspace();
                Transition::None
            }
            InputEvent::Key(Key::Char(character)) => {
                options.push_char(character);
                Transition::None
            }
            InputEvent::MouseMove(..)
            | InputEvent::MouseClick(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..)
            | InputEvent::Key(Key::Tab | Key::Up | Key::Down | Key::Left | Key::Right)
            | InputEvent::Key(Key::PageUp | Key::PageDown | Key::Alt(_) | Key::Other | Key::F1) => {
                Transition::None
            }
        }
    }

    /// `EventDone`/`EventCancel` of `GameConfigMenu`: `Done` writes the block to the
    /// lobby (packet 37 for a live host), `Cancel` keeps the current one.
    fn finish_network_options(&mut self, ctx: &mut UiContext, commit: bool) -> Transition {
        let Self::NetworkOptions {
            screen,
            mut options,
        } = std::mem::replace(self, Self::MainMenu)
        else {
            return Transition::None;
        };
        let mut screen = *screen;

        if commit {
            let settings = options.done();

            if let Self::NetworkMenu(form) = &mut screen {
                form.settings = settings.clone();

                match ctx.live_host.as_mut() {
                    Some(host) => match host.update_settings(settings) {
                        Ok(()) => {
                            form.status = "Options: party settings sent to the lobby".to_string();
                        }
                        Err(error) => {
                            form.status = format!("Options: {error}");
                        }
                    },
                    None => {
                        form.status = "Options: party settings applied".to_string();
                    }
                }
                ctx.status = form.status.clone();
            }
        }

        *self = screen;
        Transition::None
    }

    /// `GameConfigMenu::EventHelp` → `HelpMenu_Menu("OPTIONS_SETUP")` over the
    /// options screen.
    fn open_network_options_help(&mut self, ctx: &mut UiContext) -> Transition {
        let inner = std::mem::replace(self, Self::MainMenu);

        *self = Self::Help {
            screen: Box::new(inner),
            help: None,
            mode: helpmenu::HelpMode::new(helpmenu::HelpSection::Options, HelpPlacement::Menu),
        };
        ctx.click();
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
                    let Some(host) = form.hosts.get(row).cloned() else {
                        return Transition::None;
                    };
                    // A P2P row carries the endpoint: the click runs the packet-28/29/30
                    // round and the host's packet-30 party replaces the list
                    // (`EventTextWindow` → `SetupScenario`/`NetSync`). A Horizon row
                    // enters the session as before.
                    if let Some(endpoint) = host.endpoint.clone() {
                        match ctx.probe_join(&endpoint) {
                            Ok(info) => {
                                let request = SessionRequest {
                                    game_id: endpoint.to_string(),
                                    password: None,
                                    endpoint: Some(endpoint),
                                };
                                let mut joined = networkmenu::NetworkMenuForm::from_lobby_info(
                                    &info,
                                    form.player_name.clone(),
                                    form.clan,
                                );
                                joined.hosts = form.hosts.clone();
                                joined.selected_host = row;
                                joined.request = Some(request);
                                joined.status = format!("Joined {}", host.name);
                                **form = joined;
                            }
                            Err(error) => {
                                form.status = format!("Join {} failed: {error}", host.name);
                            }
                        }
                    } else {
                        form.join_host(row);
                    }
                }
                Transition::None
            }
            NetworkMenuAction::Map => {
                if let Self::NetworkMenu(form) = self {
                    // `EventMapButton` (`networkmenu.cpp:423-438`) opens the planet
                    // select and `UpdateSaveSettings` re-syncs the party (packet 37).
                    // The port cycles the 24 worlds in place (the documented P4
                    // divergence) and applies the block to the live lobby, so the
                    // host can still choose the planet before `Start`.
                    form.cycle_world();

                    match ctx.live_host.as_mut() {
                        Some(host) => match host.update_settings(form.settings.clone()) {
                            Ok(()) => {
                                form.status =
                                    format!("Map: {} (sent to the lobby)", form.world_name());
                            }
                            Err(error) => form.status = format!("Map: {error}"),
                        },
                        None => {
                            form.status = format!("Map: {}", form.world_name());
                        }
                    }
                }
                Transition::None
            }
            NetworkMenuAction::Options => {
                // `EventOptions` (`networkmenu.cpp:561-567`): the host opens
                // `menu_options_menu_loop` over the party block. A client has no
                // `Options` control in the oracle (`DrawTextWindow` creates it only
                // in host mode), so the join screen ignores the click.
                let options = match self {
                    Self::NetworkMenu(form) if form.mode == NetworkMenuMode::Host => {
                        // The roster snapshot fills the panel the oracle hides for
                        // a network party (`gameconfigmenu.cpp:328-343`).
                        crate::networkmenu::NetworkOptionsForm::new_with_party(
                            form.settings.clone(),
                            form.slots.clone(),
                            form.player_team,
                            form.clan,
                        )
                    }
                    _ => return Transition::None,
                };
                let inner = std::mem::replace(self, Self::MainMenu);

                *self = Self::NetworkOptions {
                    screen: Box::new(inner),
                    options: Box::new(options),
                };
                Transition::None
            }
            NetworkMenuAction::Load => {
                // `EventLoadButton` (`networkmenu.cpp:440-472`):
                // `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_MULTI, false)` — the
                // load-only `LOADPIC` window over the network slots. A pick applies
                // the save's party to the lobby (`UpdateSaveSettings`, packet 37);
                // the match is not started.
                let menu = crate::saveload::SaveLoadMenu::new(
                    crate::saveload::SaveLoadMode::Load,
                    MissionCategory::Multiplayer,
                    ctx.save_dir.clone(),
                );
                let origin = Box::new(std::mem::replace(self, Self::MainMenu));

                *self = Self::SaveLoad {
                    menu: Box::new(menu),
                    origin,
                    purpose: SaveLoadPurpose::NetworkParty,
                };
                ctx.status = "Load: choose a network save (Enter/Esc)".to_string();
                Transition::None
            }
            NetworkMenuAction::Scenario => {
                // `EventScenarioButton` (`networkmenu.cpp:474-509`):
                // `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, false,
                // false)` — the multiplayer scenario list over the party screen. A
                // pick applies the scenario's party to the lobby; the match is not
                // started.
                let form = MissionSelectForm::new_mode(MissionCategory::MultiPlayerScenario, false);
                let inner = std::mem::replace(self, Self::MainMenu);

                *self = Self::NetworkScenario {
                    screen: Box::new(inner),
                    form,
                };
                ctx.status = "Scenarios: choose a mission, Enter applies".to_string();
                Transition::None
            }
            NetworkMenuAction::Jar(slot) => {
                if let Self::NetworkMenu(form) = self {
                    if form.player_team == Some(slot) {
                        form.status = "Team: this is your own jar".to_string();
                    } else if let Some(host) = ctx.live_host.as_mut() {
                        // The live server lobby owns the roster, so a human jar
                        // cannot be moved from the screen. A free jar is the
                        // port's computer seat (`CH_CMP_D`): clicking it adds or
                        // removes a computer opponent before `Start`.
                        if host.toggle_computer(slot) {
                            host.sync_form(form);
                            form.status = if form.slot_kind(slot)
                                == crate::networkmenu::TeamSlotKind::Computer
                            {
                                format!("Team {}: computer opponent", slot + 1)
                            } else {
                                format!("Team {}: free jar", slot + 1)
                            };
                        } else {
                            form.status = format!("Team {} is held by a player", slot + 1);
                        }
                    } else {
                        form.seat(slot);
                    }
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
                // A live lobby is closed with the screen: the ENet server and the
                // discovery beacon stop answering.
                ctx.live_host = None;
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
            | InputEvent::MouseDoubleClick(..)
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

    /// `EventStart` (`networkmenu.cpp:986-990`): `Remote_SetupConnection`.
    ///
    /// The live P2P lobby is already bound when the host screen opened
    /// ([`open_network_menu`], the oracle's `Remote_Lobby`), so `Start` only sends
    /// `32`, waits for the guests' `05` and enters the match on `34`. The oracle's
    /// `IsAllowedToStartGame` gate (`networkmenu.cpp:875-887`) keeps the button off
    /// until the host and at least one ready human or computer seat are in the jars:
    /// a solo host cannot start.
    pub(crate) fn submit_network_start(&mut self, ctx: &mut UiContext) -> Transition {
        match self {
            Self::NetworkMenu(form) => {
                if !form.start_enabled() {
                    form.status =
                        "Start: a ready player or a computer seat is required".to_string();
                    return Transition::None;
                }
            }
            _ => return Transition::None,
        }

        let Some(lobby) = ctx.live_host.take() else {
            if let Self::NetworkMenu(form) = self {
                form.status = "Start: the host lobby is not running".to_string();
            }
            return Transition::None;
        };

        match lobby.begin_start(LIVE_HOST_START_TIMEOUT) {
            Ok(game) => {
                ctx.status = "Host: entering the match".to_string();
                ctx.host_game = Some(game);
                // The screen stays the Multiplayer Setup Menu until the first
                // match frame, exactly like the guest's `Ready` path: the
                // session sink clones this screen and replaces it with
                // `InSession` on that frame (`sinks.rs::begin_match_frame`).
                // Entering `Screen::InSession` here would make
                // `WindowPresentation::render_hd` draw the native in-game HD
                // frame over the start phases and lose the landing map, its
                // message and the site marker (only recorded interface
                // pictures survive that path).
                Transition::None
            }
            Err(failure) => {
                let (lobby, error) = *failure;

                ctx.live_host = Some(lobby);
                if let Self::NetworkMenu(form) = self {
                    form.status = error;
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
                // The own name in the host's roster is the one the player sees in
                // the form (packets 35/36) — not the launch configuration (F-a).
                ctx.player_name = form.player_name.clone();
                form.status = "Lobby: waiting for the host to start the match".to_string();
                form.request.clone()
            }
            _ => return Transition::None,
        };

        match request {
            Some(request) => {
                ctx.status = "Joining the host".to_string();
                // The screen stays the Multiplayer Setup Menu: the guest keeps
                // seeing the party while packet 34 is awaited, instead of an
                // empty black session frame (F4). The sink replaces it with
                // `InSession` on the first match frame.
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
