//! Setup input: the screen switch, keys, clicks and clamping.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

impl GameSetupForm {
    /// Input (key/click). Mouse coordinates — the original 640×480 screen.
    pub fn handle_input(
        &mut self,
        event: crate::ui::InputEvent,
        _width: u32,
        _height: u32,
    ) -> SetupTransition {
        match event {
            crate::ui::InputEvent::MouseMove(..) => SetupTransition::None,
            // The original has no right-click action on the setup screens; the port
            // uses it for the **driver** of a computer slot (a port-only feature,
            // `ai-plugin-design.md` §6.3), so the 1:1 left-click behaviour and the
            // `CHOSPLYR` art stay exactly as they were.
            crate::ui::InputEvent::RightClick(x, y) => self.right_click(x, y),
            // GNW: the press only arms the picture; the action runs on the release
            // over the pressed button (`button.c:670-760`). Direct callers without a
            // tracked press keep the complete-click behavior.
            crate::ui::InputEvent::MouseClick(x, y) => {
                if crate::press::origin().is_some() {
                    SetupTransition::None
                } else {
                    self.click(x, y)
                }
            }
            crate::ui::InputEvent::MouseRelease(x, y) => {
                if crate::press::origin().is_some() {
                    self.click(x, y)
                } else {
                    SetupTransition::None
                }
            }
            crate::ui::InputEvent::Key(key) => self.key(key),
            crate::ui::InputEvent::MouseDoubleClick(..) => SetupTransition::None,
            crate::ui::InputEvent::MouseWheel(..) => SetupTransition::None,
        }
    }
    /// Right click on the `Players` screen: cycle the **driver** of the `Computer`
    /// slot whose type button (or the driver badge under it) sits under the cursor
    /// (`ai-plugin-design.md` §6.3).
    ///
    /// The original has no plugin AI, so a right click on these screens was a no-op.
    /// The port keeps the three original type buttons (and the `CHOSPLYR` art) for the
    /// left click; the driver is an extra role on top of "Computer", chosen with the
    /// right button. The state is visible on the screen (the badge under the button),
    /// reported in the chrome status line (with `--debug-text`) and in the match log.
    pub(crate) fn right_click(&mut self, x: i32, y: i32) -> SetupTransition {
        if self.screen != SetupScreen::Players {
            return SetupTransition::None;
        }

        for row in 0..LOCAL_TEAM_COUNT {
            if !Self::inside(player_driver_click_rect(row), x, y) {
                continue;
            }

            self.cycle_team_driver(row);
            return SetupTransition::None;
        }

        SetupTransition::None
    }
    pub(crate) fn key(&mut self, key: crate::ui::Key) -> SetupTransition {
        use crate::ui::Key;

        if self.screen == SetupScreen::Clan {
            return self.key_clan(key);
        }

        match key {
            Key::Escape => {
                if self.editing_name {
                    self.editing_name = false;
                    SetupTransition::None
                } else if self.editing_victory.is_some() {
                    self.apply_victory_text();
                    SetupTransition::None
                } else {
                    SetupTransition::Back
                }
            }
            Key::Enter => {
                if self.editing_name {
                    self.editing_name = false;
                    SetupTransition::None
                } else if self.editing_victory.is_some() {
                    self.apply_victory_text();
                    SetupTransition::None
                } else {
                    self.next_screen()
                }
            }
            Key::Backspace => {
                if self.editing_name {
                    self.setup.player_name.pop();
                } else if self.editing_victory.is_some() {
                    self.victory_text.pop();
                }
                SetupTransition::None
            }
            Key::Char(character) => {
                if self.editing_name && (character.is_ascii_graphic() || character == ' ') {
                    if self.setup.player_name.chars().count() < 24 {
                        self.setup.player_name.push(character);
                    }
                } else if self.editing_victory.is_some()
                    && character.is_ascii_digit()
                    && self.victory_text.len() < 5
                {
                    self.victory_text.push(character);
                }
                SetupTransition::None
            }
            Key::Tab
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::PageUp
            | Key::PageDown
            | Key::Alt(_)
            | Key::Other
            | Key::F1 => SetupTransition::None,
        }
    }
    /// Transition to the next screen (Enter without editing).
    pub(crate) fn next_screen(&mut self) -> SetupTransition {
        match self.screen {
            SetupScreen::Options => {
                // A mission carries its own map: only the timers and the players
                // are configured (`GameSetupMenu_Menu`, `menu.cpp:2061-2087`).
                self.screen = if self.scenario_active() {
                    SetupScreen::Players
                } else {
                    SetupScreen::Planet
                };
                SetupTransition::None
            }
            SetupScreen::Planet => {
                self.screen = SetupScreen::Players;
                SetupTransition::None
            }
            SetupScreen::Players => self.done(),
            SetupScreen::Clan => self.apply_clan(),
        }
    }
    pub(crate) fn key_clan(&mut self, key: crate::ui::Key) -> SetupTransition {
        use crate::ui::Key;

        match key {
            Key::Escape => {
                self.screen = SetupScreen::Players;
                self.status.clear();
                SetupTransition::None
            }
            Key::Enter => self.apply_clan(),
            _ => SetupTransition::None,
        }
    }
    /// `ClanSelectMenu::EventDone`: save the chosen clan for the team.
    ///
    /// The clan is only recorded here: the menu has no `GameState` yet, so there
    /// are no team complexes and no unit values to rebuild. The C++ initialization
    /// (`ResourceManager_InitClanUnitValues`: `ClearComplexes()` +
    /// `TeamUnits::Init()` + clan trade-offs) runs at match start
    /// (`GameState::with_setup` / `App::new_game_on_surface`).
    pub(crate) fn apply_clan(&mut self) -> SetupTransition {
        let team = self.clan_team.min(LOCAL_TEAM_COUNT - 1);
        self.setup.team_clans[team] = self.clan_selection;
        self.status = format!("Clan: {}", clan_name(self.clan_selection));
        self.screen = SetupScreen::Players;
        SetupTransition::None
    }
    /// `ClanSelectMenu::EventRandom`.
    pub(crate) fn apply_random_clan(&mut self) -> SetupTransition {
        let team = self.clan_team.min(LOCAL_TEAM_COUNT - 1);
        self.setup.team_clans[team] = max_core::enums::TeamClan::Random;
        self.clan_selection = max_core::enums::TeamClan::Random;
        self.status = "Clan: random (chosen by the computer)".to_string();
        self.screen = SetupScreen::Players;
        SetupTransition::None
    }
    /// `ChoosePlayerMenu::EventDone` + starting the match.
    pub(crate) fn done(&mut self) -> SetupTransition {
        // Mode — part of the match settings (`MISSION_CATEGORY_HOT_SEAT`).
        self.setup.hot_seat = self.hot_seat || self.setup.human_count() > 1;

        if let Err(error) = self.setup.validate() {
            return self.fail(&error);
        }

        match self.setup.play_mode {
            PlayMode::TurnBased | PlayMode::SimultaneousMoves | PlayMode::Unknown => {}
        }

        // A new match gets a fresh seed — C++ `Remote_RngSeed = time(nullptr)` at
        // `GameManager_InitGame` (`game_manager.cpp:2983`; the network host does the
        // same in `networkmenu.cpp:188`). Both the world generator and the
        // simulation RNG are seeded from it, so two matches no longer share one
        // ore/gold/fuel layout (`owner-bugs-2026-12-07.md` §3). Explicit seeds
        // (`--seed`, the QA/soak drivers, a loaded save) never pass through here.
        self.setup.seed = crate::fresh_match_seed();

        SetupTransition::Start(Box::new(self.setup.clone()))
    }
    pub(crate) fn click(&mut self, x: i32, y: i32) -> SetupTransition {
        match self.screen {
            SetupScreen::Options => self.click_options(x, y),
            SetupScreen::Planet => self.click_planet(x, y),
            SetupScreen::Players => self.click_players(x, y),
            SetupScreen::Clan => self.click_clan(x, y),
        }
    }
    pub(crate) fn inside(rect: PixelRect, x: i32, y: i32) -> bool {
        rect.contains(x, y)
    }
}
