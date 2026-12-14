//! The research screen, its allocation commit and input.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Open research screen; `None` — closed.
    pub fn research_menu(&self) -> Option<&researchmenu::ResearchMenu> {
        self.research_menu.as_ref()
    }
    /// Open research screen for input.
    pub fn research_menu_mut(&mut self) -> Option<&mut researchmenu::ResearchMenu> {
        self.research_menu.as_mut()
    }
    /// Opens the research screen for a selected powered-on
    /// `RESEARCH` center of own team — C++ popup `Research`
    /// (`UnitsManager_Popup_OnClick_Research`, the `resrch` command menu item);
    /// called by the popup item and the `R` key (shortcut).
    pub fn open_research_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team()
            || unit.unit_type != UnitType::ResearchCentre
            || unit.orders != max_core::enums::UnitOrder::PowerOn
        {
            return false;
        }
        let Some(menu) = researchmenu::ResearchMenu::new(self.state_ref(), unit.team) else {
            return false;
        };

        self.research_menu = Some(menu.with_area(self.map_rect()));
        true
    }
    /// Closes the research screen without applying the allocation.
    pub fn close_research_menu(&mut self) {
        self.research_menu = None;
    }
    /// `ResearchMenu_OnClick_Done`: emit packet **09** with the committed research
    /// allocation and close the screen.
    ///
    /// SDL/UI Stage B (B2): the screen is read-only. C++ reassigns the centers inline
    /// and then broadcasts `Remote_SendNetPacket_09` (`researchmenu.cpp:518-560`);
    /// the port puts the committed allocation into `Command::TeamState` — the
    /// `allocation` field of every topic, with the current `research_level`/
    /// `turns_to_complete` and the unchanged gold/spending — and
    /// `events::apply_packet_09` runs the same reassignment loop
    /// (`GameState::set_research_allocation`) on every peer, the owner included.
    /// Closing the screen with released centers still powers them off.
    ///
    /// `channel` mirrors [`Self::commit_upgrade_menu`]: a local match flushes the
    /// queue immediately (`App::flush_orders`), a lockstep session leaves it for the
    /// session driver, which submits it as a broadcast (`net::flush_hud_orders`).
    pub fn commit_research_menu(&mut self, channel: SessionChannel) -> Option<String> {
        let mut menu = self.research_menu.take()?;
        let target = menu.commit();
        let total: u32 = target.iter().sum();

        let team = menu.team;
        let mut research = self
            .state_ref()
            .teams()
            .get(team.0 as usize)
            .map(|info| info.research_topics)
            .unwrap_or_default();

        for (topic, count) in research.iter_mut().zip(target.iter()) {
            topic.allocation = *count;
        }

        let gold = self
            .state_ref()
            .team_units()
            .get(team.0 as usize)
            .map(|units| units.gold)
            .unwrap_or(0);
        let spent = self
            .state_ref()
            .teams()
            .get(team.0 as usize)
            .map(|info| info.stats_gold_spent_on_upgrades)
            .unwrap_or(0);

        self.hud.pending.push(Command::TeamState(Packet09TeamState {
            team,
            gold,
            gold_spent_on_upgrades: spent,
            research,
            name: self.team_state_name(team),
        }));

        if channel.is_local() {
            self.flush_orders();
        }

        Some(format!("Research: {total} center(s) assigned (Done)"))
    }
    /// Input in the open research screen — like `ResearchMenu::Run`.
    pub fn research_menu_input(
        &mut self,
        event: InputEvent,
    ) -> Option<researchmenu::ResearchAction> {
        let mut menu = self.research_menu.take()?;
        let action = menu.input(event);
        self.research_menu = Some(menu);
        Some(action)
    }
    /// Topic selection (keyboard/QA).
    pub fn research_menu_select(&mut self, index: usize) -> bool {
        let Some(menu) = self.research_menu.as_mut() else {
            return false;
        };
        if index >= max_core::enums::RESEARCH_TOPIC_COUNT {
            return false;
        }
        menu.selected = index;
        true
    }
    /// Topic `row` arrow (QA): `+1`/`−1` center, like a click on `UPGRGT`/`UPGLFT`.
    pub fn research_menu_adjust(&mut self, row: usize, increase: bool) -> bool {
        let Some(menu) = self.research_menu.as_mut() else {
            return false;
        };
        menu.adjust(row, increase)
    }
}
