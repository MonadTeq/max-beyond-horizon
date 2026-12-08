//! Camera-only script commands: centering the viewport without any input event.
//!
//! `center` moves the map camera and nothing else: no click, no selection, no
//! order, so the frames of a team base are observation only and the simulation
//! state is untouched.

use max_core::classification::UnitTypeClassify;

use super::*;

impl QaRunner {
    /// `center team TEAM` / `center grid X Y` — place the camera on the centroid
    /// of a team's stationary structures (or of all its units when it owns none)
    /// or on an explicit map cell.
    pub(crate) fn center(&mut self, target: CenterTarget) -> Result<Flow, String> {
        match target {
            CenterTarget::Grid(x, y) => {
                self.app.viewport_mut().center_on_grid(x, y);
                self.detail = Some(format!("центр на клетке ({x}, {y})"));
            }
            CenterTarget::Team(slot) => {
                let team = TeamId(slot);
                let (center, count, by_structures) = match self.team_centroid(team, true) {
                    Some((center, count)) => (center, count, true),
                    None => match self.team_centroid(team, false) {
                        Some((center, count)) => (center, count, false),
                        None => {
                            return Err(format!(
                                "center team {}: у команды нет юнитов",
                                hud::team_name(team)
                            ))
                        }
                    },
                };

                self.app.viewport_mut().center_on_grid(center.x, center.y);
                self.detail = Some(format!(
                    "центр базы {}: ({}, {}) по {} {}",
                    hud::team_name(team),
                    center.x,
                    center.y,
                    count,
                    if by_structures {
                        "постройкам"
                    } else {
                        "юнитам"
                    }
                ));
            }
        }

        Ok(Flow::Continue)
    }

    /// Centroid of the team's stationary structures (`structures_only`) or of all
    /// its real units, in map cells. `None` — the team owns no such unit.
    ///
    /// "Structures" is the whole stationary base: 2×2 buildings **and** the 1×1
    /// stationary structures (power generator, storages, turrets). The `BUILDING`
    /// flag alone is the 2×2 layout bit, so a base centroid built on it would sit
    /// on the mine and miss the rest of the base.
    fn team_centroid(&self, team: TeamId, structures_only: bool) -> Option<(Point, usize)> {
        let state = self.app.state_ref();
        let mut count = 0usize;
        let mut sum_x = 0i32;
        let mut sum_y = 0i32;

        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };

            if unit.team != team || unit.hits == 0 || !unit.unit_type.is_unit() {
                continue;
            }
            if structures_only && unit.is_mobile() {
                continue;
            }

            // A 2×2 building is anchored at its top-left cell: its visual centre
            // is one cell further along each axis. The half-cell offset of a 1×1
            // unit is below the cell grid and does not move a base frame.
            let offset = if unit.is_quad() { 1 } else { 0 };

            sum_x += i32::from(unit.grid.x) + offset;
            sum_y += i32::from(unit.grid.y) + offset;
            count += 1;
        }

        if count == 0 {
            return None;
        }

        let max_x = i32::from(max_core::geo::MAP_WIDTH) - 1;
        let max_y = i32::from(max_core::geo::MAP_HEIGHT) - 1;
        let x = (sum_x / count as i32).clamp(0, max_x) as i16;
        let y = (sum_y / count as i32).clamp(0, max_y) as i16;

        Some((Point::new(x, y), count))
    }
}
