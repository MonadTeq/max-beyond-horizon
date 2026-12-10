//! Setup clicks: options, planet, players and clan selection.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

impl GameSetupForm {
    pub(crate) fn click_options(&mut self, x: i32, y: i32) -> SetupTransition {
        // Name: a click on the free field — editing.
        if Self::inside(NAME_FIELD, x, y) {
            self.editing_name = true;
            self.editing_victory = None;
            return SetupTransition::None;
        }
        if self.editing_name || self.editing_victory.is_some() {
            if self.editing_victory.is_some() {
                self.apply_victory_text();
            }
            self.editing_name = false;
            self.editing_victory = None;
        }

        // Difficulty (`game_config_menu_controls[0..6]`).
        for row in 0..6 {
            if Self::inside(CONFIG_ITEMS[7 + row].rect, x, y) {
                self.setup.opponent = row as u8;
                self.status = format!("Opponent: {}", DIFFICULTY_DESCRIPTIONS[row]);
                return SetupTransition::None;
            }
        }

        for (index, value) in TIMER_VALUES.iter().enumerate() {
            if Self::inside(CONFIG_ITEMS[15 + index].rect, x, y) {
                self.setup.timer = *value;
                return SetupTransition::None;
            }
        }
        for (index, value) in ENDTURN_VALUES.iter().enumerate() {
            if Self::inside(CONFIG_ITEMS[22 + index].rect, x, y) {
                self.setup.endturn = *value;
                return SetupTransition::None;
            }
        }

        if Self::inside(CONFIG_ITEMS[29].rect, x, y) {
            self.setup.play_mode = PlayMode::TurnBased;
            return SetupTransition::None;
        }
        if Self::inside(CONFIG_ITEMS[30].rect, x, y) {
            self.setup.play_mode = PlayMode::SimultaneousMoves;
            return SetupTransition::None;
        }

        for (index, value) in CREDIT_VALUES.iter().enumerate() {
            if Self::inside(CONFIG_ITEMS[37 + index].rect, x, y) {
                self.setup.start_gold = *value;
                return SetupTransition::None;
            }
        }

        // Resource levels: four rows of three values.
        let resource_rows = [
            (47usize, 0usize), // raw
            (50, 1),           // fuel
            (53, 2),           // gold
            (56, 3),           // alien derelicts
        ];
        for (start, kind) in resource_rows {
            for column in 0..3 {
                if Self::inside(CONFIG_ITEMS[start + column].rect, x, y) {
                    match kind {
                        0 => self.setup.raw = column as u8,
                        1 => self.setup.fuel = column as u8,
                        2 => self.setup.gold = column as u8,
                        _ => self.setup.derelicts = column as u8,
                    }
                    return SetupTransition::None;
                }
            }
        }

        // Victory condition: Duration/Score + six variants.
        for (index, (kind, limit)) in VICTORY_DURATION_VALUES.iter().enumerate() {
            if Self::inside(CONFIG_ITEMS[61 + index].rect, x, y) {
                self.setup.victory_type = *kind;
                self.setup.victory_limit = *limit;
                return SetupTransition::None;
            }
        }
        for (index, (kind, limit)) in VICTORY_SCORE_VALUES.iter().enumerate() {
            if Self::inside(CONFIG_ITEMS[64 + index].rect, x, y) {
                self.setup.victory_type = *kind;
                self.setup.victory_limit = *limit;
                return SetupTransition::None;
            }
        }
        // Limit input fields (rows 67/68): `EventVictoryConditionPrefs`.
        // A click on a field activates the condition type too: 67 — turns, 68 — points
        // (`active_text_edit_index == 46/47`).
        if Self::inside(CONFIG_ITEMS[67].rect, x, y) {
            self.editing_victory = Some(VictoryType::Duration);
            self.victory_text = self.setup.victory_limit.to_string();
            self.status = "Enter turn limit, Enter to apply".to_string();
            return SetupTransition::None;
        }
        if Self::inside(CONFIG_ITEMS[68].rect, x, y) {
            self.editing_victory = Some(VictoryType::Score);
            self.victory_text = self.setup.victory_limit.to_string();
            self.status = "Enter score limit, Enter to apply".to_string();
            return SetupTransition::None;
        }

        // `Cancel`/`?`/`Done` buttons.
        if Self::inside(OPTIONS_CANCEL, x, y) {
            return SetupTransition::Back;
        }
        if Self::inside(OPTIONS_HELP, x, y) {
            // `GameConfigMenu::EventHelp` → `HelpMenu_Menu("OPTIONS_SETUP")`.
            return SetupTransition::Help(crate::helpmenu::HelpSection::Options);
        }
        if Self::inside(OPTIONS_DONE, x, y) {
            // A scenario mission's map comes from its file, so the `Planet`
            // screen is skipped (`GameSetupMenu_Menu`, `menu.cpp:2061-2087`).
            self.screen = if self.scenario_active() {
                SetupScreen::Players
            } else {
                SetupScreen::Planet
            };
            self.status.clear();
        }

        SetupTransition::None
    }
    pub(crate) fn click_planet(&mut self, x: i32, y: i32) -> SetupTransition {
        let first = self.world_group_first();

        for (slot, rect) in PLANET_SLOTS.iter().enumerate() {
            if Self::inside(*rect, x, y) {
                let world = first + slot;
                if world < PLANET_NAMES.len() {
                    // `PlanetSelectMenu::EventPlanet`: `world = group*6 + key`.
                    self.setup.world = world as i64;
                }
                return SetupTransition::None;
            }
        }

        if Self::inside(PLANET_ARROW_LEFT, x, y) {
            // `EventWorld(direction=false)`: group −6, <0 → 18.
            let group = (self.world() / 6) * 6;
            let world = if group < 6 { 18 } else { group - 6 };
            self.setup.world = world as i64;
            return SetupTransition::None;
        }
        if Self::inside(PLANET_ARROW_RIGHT, x, y) {
            let group = (self.world() / 6) * 6;
            let world = if group + 6 > 23 { 0 } else { group + 6 };
            self.setup.world = world as i64;
            return SetupTransition::None;
        }

        for (rect, label, _) in PLANET_BUTTONS {
            if !Self::inside(rect, x, y) {
                continue;
            }
            return match label {
                "Random" => {
                    // `EventRandom`: a random planet and immediately Done.
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|value| value.subsec_nanos())
                        .unwrap_or(0);
                    self.setup.world = i64::from(seed % 24);
                    self.screen = SetupScreen::Players;
                    SetupTransition::None
                }
                "Cancel" => {
                    self.screen = SetupScreen::Options;
                    SetupTransition::None
                }
                "Done" => {
                    self.screen = SetupScreen::Players;
                    SetupTransition::None
                }
                _ => {
                    // `PlanetSelectMenu::EventHelp` → `PLANET_SETUP`.
                    SetupTransition::Help(crate::helpmenu::HelpSection::Planet)
                }
            };
        }

        SetupTransition::None
    }
    pub(crate) fn click_players(&mut self, x: i32, y: i32) -> SetupTransition {
        for row in 0..LOCAL_TEAM_COUNT {
            for column in 0..3 {
                if !Self::inside(player_type_button_rect(row, column), x, y) {
                    continue;
                }
                let kind = match column {
                    0 => TeamKind::Player,
                    1 => TeamKind::Computer,
                    _ => TeamKind::None,
                };
                self.select_team_type(row, kind);
                return SetupTransition::None;
            }

            if Self::inside(player_banner_rect(row), x, y) {
                // `ChoosePlayerMenu::EventSelectClan`: open `ClanSelectMenu`
                // for this team, keeping the current choice.
                self.clan_team = row;
                self.clan_selection = self.setup.team_clans[row];
                self.screen = SetupScreen::Clan;
                self.status.clear();
                return SetupTransition::None;
            }
        }

        for (rect, label, _) in PLAYER_BUTTONS {
            if !Self::inside(rect, x, y) {
                continue;
            }
            return match label {
                "Cancel" => {
                    // A scenario's player screen returns to its options screen (the
                    // `Planet` screen does not exist for a mission).
                    self.screen = if self.scenario_active() {
                        SetupScreen::Options
                    } else {
                        SetupScreen::Planet
                    };
                    SetupTransition::None
                }
                "Done" => self.done(),
                _ => {
                    // `ChoosePlayerMenu::EventHelp`: `NEW_GAME_SETUP` in a single
                    // game and `HOT_SEAT_SETUP` in hot-seat.
                    SetupTransition::Help(if self.hot_seat {
                        crate::helpmenu::HelpSection::HotSeat
                    } else {
                        crate::helpmenu::HelpSection::NewGame
                    })
                }
            };
        }

        SetupTransition::None
    }
    /// `ClanSelectMenu`: eight cards, Random/Cancel/?/Done.
    pub(crate) fn click_clan(&mut self, x: i32, y: i32) -> SetupTransition {
        match clan_control_at(x, y) {
            Some(ClanControl::Card(index)) => {
                self.clan_selection = clan_from_index(index);
                self.status = format!("Clan: {}", CLAN_NAMES[index]);
                SetupTransition::None
            }
            Some(ClanControl::Random) => self.apply_random_clan(),
            Some(ClanControl::Cancel) => {
                self.screen = SetupScreen::Players;
                self.status.clear();
                SetupTransition::None
            }
            Some(ClanControl::Done) => self.apply_clan(),
            Some(ClanControl::Help) => {
                // `ClanSelectMenu::EventHelp` → `CLAN_SETUP`.
                SetupTransition::Help(crate::helpmenu::HelpSection::Clan)
            }
            None => SetupTransition::None,
        }
    }
    /// `ChoosePlayerMenu::EventSelectHuman` for a single game: «Human» on
    /// another slot copies the flag, the previous human gets the new slot's type.
    ///
    /// In hot-seat (`is_single_player = false`) there is no copy: humans can be
    /// chosen as many as desired (`chooseplayermenu.cpp:79`).
    pub fn select_team_type(&mut self, row: usize, kind: TeamKind) {
        if kind == TeamKind::Player && self.is_single_player() {
            let previous = self
                .setup
                .team_types
                .iter()
                .position(|slot| *slot == TeamKind::Player);

            if let Some(previous) = previous {
                if previous != row {
                    self.setup.team_types[previous] = self.setup.team_types[row];
                }
            }
        }

        // A slot that is no longer a computer slot has no driver: the choice belongs
        // to the computer role (`LocalSetup::validate` refuses anything else).
        if kind != TeamKind::Computer {
            self.setup.set_team_driver(TeamId(row as u8), None);
        }

        self.setup.team_types[row] = kind;
        self.status.clear();
    }
}
