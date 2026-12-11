//! The `NetworkMenu` `Scenarios` list (`EventScenarioButton`, `networkmenu.cpp:474-509`).
//!
//! Split from `ui::pre_game` under HR-2.2; behaviour-neutral.

use max_core::save::SaveFile;

use super::*;

impl Screen {
    /// `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, false, false)`
    /// opened by the `NetworkMenu` `Scenarios` button (`EventScenarioButton`,
    /// `networkmenu.cpp:474-509`).
    ///
    /// The list behaves like the `New Game` mission list, but a pick does not start
    /// a match: it applies the mission's party to the Multiplayer Setup Menu and
    /// returns to it (`UpdateSaveSettings`, packet 37).
    pub(crate) fn handle_network_scenario(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let native_frame =
            ctx.width == menu::MENU_WIDTH as u32 && ctx.height == menu::MENU_HEIGHT as u32;
        let mut action = MissionSelectAction::None;

        {
            let Self::NetworkScenario { form, .. } = self else {
                return Transition::None;
            };
            let registry = ctx.missions.as_deref();

            match event {
                InputEvent::MouseMove(..)
                | InputEvent::RightClick(..)
                | InputEvent::MouseRelease(..)
                | InputEvent::MouseDoubleClick(..)
                | InputEvent::MouseWheel(..) => {}
                InputEvent::MouseClick(x, y) if native_frame => {
                    action = gamesetupmenu::mission_select_at(x, y);

                    if let MissionSelectAction::Select(row) = action {
                        if form.select_row(registry, row) {
                            // `EventSelectItem`: a second click on the selected row
                            // starts.
                            action = MissionSelectAction::Start;
                        }
                    }
                }
                InputEvent::Key(Key::Up) => form.step(registry, -1),
                InputEvent::Key(Key::Down) => form.step(registry, 1),
                InputEvent::Key(Key::PageUp) => action = MissionSelectAction::PageUp,
                InputEvent::Key(Key::PageDown) => action = MissionSelectAction::PageDown,
                InputEvent::Key(Key::Enter) => action = MissionSelectAction::Start,
                InputEvent::Key(Key::Escape) => action = MissionSelectAction::Cancel,
                InputEvent::Key(Key::Char('?')) => action = MissionSelectAction::Help,
                InputEvent::Key(_) => {}
                InputEvent::MouseClick(..) => {}
            }

            match action {
                MissionSelectAction::PageUp => form.scroll_page(registry, -1),
                MissionSelectAction::PageDown => form.scroll_page(registry, 1),
                MissionSelectAction::BriefUp => form.scroll_briefing(registry, -1),
                MissionSelectAction::BriefDown => form.scroll_briefing(registry, 1),
                _ => {}
            }
        }

        if action != MissionSelectAction::None {
            ctx.click();
        }

        match action {
            MissionSelectAction::Cancel => {
                let Self::NetworkScenario { screen, .. } = std::mem::replace(self, Self::MainMenu)
                else {
                    return Transition::None;
                };
                *self = *screen;
                ctx.status = "Scenarios: cancelled".to_string();
                Transition::None
            }
            MissionSelectAction::Help => {
                let section = match self {
                    Self::NetworkScenario { form, .. } => form.help_section(),
                    _ => HelpSection::MultiScenarioMenu,
                };
                let inner = std::mem::replace(self, Self::MainMenu);
                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(section, HelpPlacement::Menu),
                };
                Transition::None
            }
            MissionSelectAction::Start => self.start_network_scenario(ctx),
            _ => Transition::None,
        }
    }

    /// Applies the selected multiplayer scenario to the Multiplayer Setup Menu:
    /// `SaveLoad_GetSaveFileInfo(MPS, game_file_number, ..., true)` then
    /// `UpdateSaveSettings`/`NetSync` (`networkmenu.cpp:482-500`).
    fn start_network_scenario(&mut self, ctx: &mut UiContext) -> Transition {
        let (path, hashes, slot) = {
            let Self::NetworkScenario { form, .. } = self else {
                return Transition::None;
            };
            let registry = ctx.missions.as_deref();

            if !form.can_start(registry) {
                ctx.status = form.start_error(registry);
                return Transition::None;
            }

            let Some(descriptor) = form.selected_descriptor(registry) else {
                ctx.status = "No mission selected".to_string();
                return Transition::None;
            };
            let Some(path) = descriptor.mission_path().map(std::path::Path::to_path_buf) else {
                ctx.status = "Scenarios: the mission file is missing".to_string();
                return Transition::None;
            };

            (
                path,
                descriptor.hash.clone(),
                i32::try_from(form.selected + 1).unwrap_or(1),
            )
        };

        let loaded = std::fs::read(&path)
            .map_err(|error| format!("Scenarios: {}: {error}", path.display()))
            .and_then(|bytes| {
                SaveFile::parse(&bytes)
                    .map_err(|error| format!("Scenarios: {}: {error}", path.display()))
            });

        let save = match loaded {
            Ok(save) => save,
            Err(error) => {
                ctx.status = error;
                return Transition::None;
            }
        };

        let Self::NetworkScenario { screen, .. } = std::mem::replace(self, Self::MainMenu) else {
            return Transition::None;
        };

        *self = *screen;
        if let Self::NetworkMenu(form) = self {
            super::network::apply_network_party(
                ctx,
                form,
                &save,
                MissionCategory::MultiPlayerScenario,
                slot,
                hashes,
            );
            ctx.status = form.status.clone();
        }

        Transition::None
    }
}
