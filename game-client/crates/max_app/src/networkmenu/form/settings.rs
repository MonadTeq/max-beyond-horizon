//! The party settings window lines of the Multiplayer Setup Menu.
//!
//! Split from `networkmenu/form` under HR-2.2; behaviour-neutral.

use super::{derelict_level, resource_level, NetworkMenuForm};

impl NetworkMenuForm {
    /// The lines of the party settings window — `NetworkMenu::DrawTextWindow`
    /// (`networkmenu.cpp:1026-1106`) verbatim.
    pub fn settings_lines(&self) -> Vec<String> {
        let settings = &self.settings;
        let mut lines = Vec::with_capacity(11);

        lines.push("Game Setup:".to_string());
        lines.push(format!("Map: {}", self.world_name()));
        lines.push(format!("File: {}", self.file_name()));
        lines.push(format!(
            "Play Mode: {}",
            if settings.ini_play_mode == 0 {
                "Turn Based"
            } else {
                "Simultaneous"
            }
        ));
        lines.push(format!(
            "Turn Time: {} - End Turn: {}",
            settings.ini_timer, settings.ini_endturn
        ));
        lines.push(format!("Starting Credit: {}", settings.ini_start_gold));
        lines.push(format!(
            "Raw Resources: {}",
            resource_level(settings.ini_raw_resource)
        ));
        lines.push(format!(
            "Fuel Resources: {}",
            resource_level(settings.ini_fuel_resource)
        ));
        lines.push(format!(
            "Gold Resources: {}",
            resource_level(settings.ini_gold_resource)
        ));
        lines.push(format!(
            "Alien Derelicts: {}",
            derelict_level(settings.ini_alien_derelicts)
        ));
        lines.push(format!(
            "Victory: {} {}",
            settings.ini_victory_limit,
            if settings.ini_victory_type != 0 {
                "points"
            } else {
                "turns"
            }
        ));

        // The roster block (name, local clan, READY) in the free lower rows of
        // the window — see [`Self::roster_lines`].
        let roster = self.roster_lines();

        if !roster.is_empty() {
            lines.push("Players:".to_string());
            lines.extend(roster);
        }

        lines
    }
}
