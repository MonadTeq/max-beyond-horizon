//! The upgrade screen, its commit and input.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Open upgrades screen (P6); `None` — closed.
    pub fn upgrade_menu(&self) -> Option<&upgrademenu::UpgradeMenu> {
        self.upgrade_menu.as_ref()
    }
    /// Open upgrades screen for input.
    pub fn upgrade_menu_mut(&mut self) -> Option<&mut upgrademenu::UpgradeMenu> {
        self.upgrade_menu.as_mut()
    }
    /// Opens the upgrades screen — C++ `UpgradeMenu(team, complex).Run()`
    /// (the `buy upg` item of the command menu, `units_manager.cpp:956`).
    ///
    /// Called by the popup `buy upg` item ([`unitmenu::ItemId::BuyUpgrade`]) and
    /// the `U` key (shortcut) — for a selected unit of own team.
    pub fn open_upgrade_menu(&mut self) -> bool {
        let Some(team) = self.hud.selected.and_then(|id| self.state_ref().unit(id)) else {
            return false;
        };
        let team = team.team;
        if team != self.state_ref().player_team() {
            return false;
        }
        let Some(menu) = upgrademenu::UpgradeMenu::new(self.state_ref(), team) else {
            return false;
        };
        self.upgrade_menu = Some(menu);
        true
    }
    /// Closes the upgrades screen without committing.
    pub fn close_upgrade_menu(&mut self) {
        self.upgrade_menu = None;
    }
    /// Commits the changes (`CommitUpgradeChanges`) and closes the screen.
    ///
    /// SDL/UI Stage B (B2): the menu is read-only; the application turns its records
    /// into the command channel. Packet-**10** records go to
    /// [`hud::HudState::pending`] as `Command::UpgradeUnitType` (the type upgrades),
    /// and the team economy side (`UpgradeMenu::CommitUpgradeChanges`,
    /// `upgrademenu.cpp:94-101`) goes there as packet **09** —
    /// `Command::TeamState` with the absolute `gold` and `gold_spent_on_upgrades`,
    /// exactly the fields the oracle sends (`Remote_SendNetPacket_09`,
    /// `remote.cpp:2067`). In a local/demo match the queue is flushed right away, so
    /// `Done` still shows the new values on the same frame; in a network match the
    /// commands are submitted by the session driver (`net::flush_hud_orders`) as a
    /// broadcast.
    pub fn commit_upgrade_menu(&mut self, channel: SessionChannel) -> Option<String> {
        let mut menu = self.upgrade_menu.take()?;
        let changed = menu.commit();

        for (unit_type, values) in &changed {
            self.hud.pending.push(Command::UpgradeUnitType(
                max_core::Packet10UpgradeUnitType {
                    team: menu.team,
                    unit_type: *unit_type,
                    values: *values,
                },
            ));
        }

        // Team economy (C++ `stats_gold_spent_on_upgrades += start_gold - team_gold`,
        // then `SetGold(team_gold)`, then 09). The packet carries absolute values:
        // the current cumulative spending plus this commit's difference.
        let research = self
            .state_ref()
            .teams()
            .get(menu.team.0 as usize)
            .map(|team| team.research_topics)
            .unwrap_or_default();
        let spent = self
            .state_ref()
            .teams()
            .get(menu.team.0 as usize)
            .map(|team| team.stats_gold_spent_on_upgrades)
            .unwrap_or(0)
            .saturating_add(menu.start_gold.saturating_sub(menu.gold));

        self.hud.pending.push(Command::TeamState(Packet09TeamState {
            team: menu.team,
            gold: menu.gold,
            gold_spent_on_upgrades: spent,
            research,
            name: self.team_state_name(menu.team),
        }));

        if channel.is_local() {
            self.flush_orders();
        }

        let gold = self
            .state_ref()
            .team_units()
            .get(menu.team.0 as usize)
            .map(|units| units.gold)
            .unwrap_or(0);

        Some(if changed.is_empty() {
            format!("Upgrades: no changes (gold {gold})")
        } else {
            format!(
                "Upgrades: {} unit type(s) changed (gold {gold})",
                changed.len()
            )
        })
    }
    /// `menu_team_name_setting[team]` for packet 09 (`remote.cpp:2077-2083`).
    ///
    /// The oracle reads the name from `settings.json` and asserts it is non-empty;
    /// the port keeps the same value in the local match's team names (edited by the
    /// in-game `OptionsMenu`) and falls back to the canonical `menu_team_names[]`
    /// entry. It never returns an empty string, so the `SmartString` on the wire is
    /// always the same shape as the oracle's.
    pub(crate) fn team_state_name(&self, team: TeamId) -> String {
        let name = self
            .local
            .as_ref()
            .map(|local| local.display_name(team))
            .unwrap_or_default();

        if name.is_empty() {
            crate::local::team_name(team).to_string()
        } else {
            name
        }
    }
    /// Input in the open upgrades screen — like `AbstractUpgradeMenu::ProcessKey`.
    pub fn upgrade_menu_input(&mut self, event: InputEvent) -> Option<upgrademenu::UpgradeAction> {
        let mut menu = self.upgrade_menu.take()?;
        let action = match event {
            InputEvent::MouseClick(x, y) => menu.click(self.state_ref(), x, y),
            InputEvent::Key(key) => menu.key(self.state_ref(), key),
            _ => upgrademenu::UpgradeAction::None,
        };
        self.upgrade_menu = Some(menu);
        Some(action)
    }
    /// Selection of a type list row in the open upgrades screen (QA/keyboard).
    pub fn upgrade_menu_select(&mut self, index: usize) -> bool {
        let Some(mut menu) = self.upgrade_menu.take() else {
            return false;
        };
        if index >= menu.unit_types.len() {
            self.upgrade_menu = Some(menu);
            return false;
        }
        menu.selected = index;
        menu.page_min = menu.page_min.min(
            menu.unit_types
                .len()
                .saturating_sub(crate::upgrademenu::LIST_ROWS as usize),
        );
        menu.rebuild_controls(self.state_ref());
        self.upgrade_menu = Some(menu);
        true
    }
    /// Upgrade arrow of row `row` in the open screen (QA).
    pub fn upgrade_menu_adjust(&mut self, row: usize, increase: bool) -> bool {
        let Some(mut menu) = self.upgrade_menu.take() else {
            return false;
        };
        let changed = menu.adjust(self.state_ref(), row, increase);
        self.upgrade_menu = Some(menu);
        changed
    }
}
