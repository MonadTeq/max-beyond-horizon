//! Continents, landing-site viability and the strategy access map.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

/// C++ `class Continent` (`continent.cpp`) — a land mass candidate of `SelectStrategy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Continent {
    /// `filler` — id in the strategy's access map (`3 + index`, as
    /// `continents.GetCount() + 3` in `aiplayer.cpp:3750`).
    pub(super) filler: u16,
    /// `continent_size`.
    pub(super) size: i32,
    /// `bounds` — `(ulx, uly, lrx, lry)`; `lrx`/`lry` are **exclusive**
    /// (`MAXFloodFill::GetBounds` increments the max coordinate).
    pub(super) bounds: (i32, i32, i32, i32),
    /// `is_isolated` — set by [`Continents::test_isolated`].
    pub(super) is_isolated: bool,
}

impl Continent {
    /// `Continent::GetCenter` (`continent.cpp:105`).
    pub(crate) fn center(&self) -> Point {
        let (ulx, uly, lrx, lry) = self.bounds;

        Point::new(((lrx + ulx) / 2) as i16, ((lry + uly) / 2) as i16)
    }
}

/// `Continent::IsCloseProximity` (`continent.cpp:113`).
pub(crate) fn is_close_proximity(bounds: (i32, i32, i32, i32), proximity_range: i32) -> bool {
    let proximity_range = proximity_range * 2;

    (bounds.2 - bounds.0) <= proximity_range && (bounds.3 - bounds.1) <= proximity_range
}

/// Cell value of the strategy access map: a continent filler id, or `0` when the
/// cell is not part of a viable continent (water, or a rejected land mass).
pub(crate) fn filler_at(cells: &[u16], site: Point) -> u16 {
    match crate::map::SurfaceMap::index(site.x, site.y) {
        Some(index) => cells[index],
        None => 0,
    }
}

/// The `4×4` flat-site part of `Continent::IsViableSite` (`continent.cpp:52-66`).
pub(crate) fn is_flat_site(cells: &[u16], filler: u16, site: Point) -> bool {
    if filler_at(cells, site) != filler {
        return false;
    }

    for dy in 0..4 {
        for dx in 0..4 {
            if filler_at(cells, Point::new(site.x + dx, site.y + dy)) != filler {
                return false;
            }
        }
    }

    true
}

/// `Continent::IsDangerousProximity` (`continent.cpp:32`).
///
/// The oracle's trigger for "this team occupies a landing zone" is a non-empty
/// `TeamMissionSupplies[i].units`: the humans' records are filled before the AI
/// loop (`GameManager_PlayerMissionSetup`) and a computer team's units are rolled
/// at the end of its own `SelectStrategy`. The port fills the humans' records from
/// the deployments too, and a computer team that has already selected its strategy
/// carries the point it will land on in `target_location` (its loadout is rolled at
/// the landing, `deploy::ai_mission_supplies`), so both kinds of opponent take part
/// in the ban square — the AI slots do not land on top of each other or of the
/// human (`analysis/glow-clan-landing.md` §3).
pub(crate) fn is_dangerous_proximity(
    world: &GameState,
    grid: Point,
    team: TeamId,
    proximity_range: i32,
) -> bool {
    for other in 0..PLAYER_TEAM_COUNT {
        if TeamId(other as u8) == team {
            continue;
        }

        let position = match world.mission_supplies[other].as_ref() {
            Some(supplies) if !supplies.units.is_empty() => supplies.starting_position,
            _ => {
                // No record yet: an earlier computer slot that already ran its
                // `Ai_SetupStrategy` is the port's equivalent of the oracle's
                // "units rolled" trigger.
                let player = &world.ai.players[other];

                if world.teams[other].team_type != TeamKind::Computer || !player.strategy_selected {
                    continue;
                }

                player.target_location
            }
        };

        let distance_x = i32::from(grid.x) - i32::from(position.x);
        let distance_y = i32::from(grid.y) - i32::from(position.y);

        if distance_x.abs() <= proximity_range && distance_y.abs() <= proximity_range {
            return true;
        }
    }

    false
}

/// `IsViableContinent(false, team)` (`continent.cpp:121`) for a continent that is
/// not yet in the list — the constructor check (`aiplayer.cpp:3752`).
pub(crate) fn has_viable_site(cells: &[u16], filler: u16, bounds: (i32, i32, i32, i32)) -> bool {
    let (ulx, uly, lrx, lry) = bounds;

    for x in ulx..(lrx - 3) {
        for y in uly..(lry - 3) {
            if is_flat_site(cells, filler, Point::new(x as i16, y as i16)) {
                return true;
            }
        }
    }

    false
}

/// `AccessMap` + `SmartArray<Continent>` of `AiPlayer::SelectStrategy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Continents {
    /// Per-cell filler id: `0` — not part of a viable continent, `3+` — continent id
    /// (the analog of the C++ `AccessMap`: `1` water/coast, `2` land, `3+` fillers).
    pub(super) cells: Vec<u16>,
    /// Viable continents in scan order; the filler of `list[i]` is `i + 3`.
    pub(super) list: Vec<Continent>,
}

impl Continents {
    /// `Continent::IsViableSite` (`continent.cpp:49`).
    pub(crate) fn is_viable_site(
        &self,
        world: &GameState,
        filler: u16,
        test_proximity: bool,
        team: TeamId,
        site: Point,
        proximity_range: i32,
    ) -> bool {
        if filler_at(&self.cells, site) != filler {
            return false;
        }

        if test_proximity && is_dangerous_proximity(world, site, team, proximity_range + 4) {
            return false;
        }

        is_flat_site(&self.cells, filler, site)
    }
    /// `Continent::IsViableContinent` (`continent.cpp:121`).
    pub(crate) fn is_viable_continent(
        &self,
        world: &GameState,
        index: usize,
        test_proximity: bool,
        team: TeamId,
        proximity_range: i32,
    ) -> bool {
        let continent = &self.list[index];
        let (ulx, uly, lrx, lry) = continent.bounds;

        for x in ulx..(lrx - 3) {
            for y in uly..(lry - 3) {
                if self.is_viable_site(
                    world,
                    continent.filler,
                    test_proximity,
                    team,
                    Point::new(x as i16, y as i16),
                    proximity_range,
                ) {
                    return true;
                }
            }
        }

        false
    }
    /// `Continent::TestIsolated` (`continent.cpp:146`).
    ///
    /// A cost-limited 8-direction flood inside the `bounds + 6` zone. The local
    /// `AccessMap` is zero-initialized (`accessmap.cpp:39-42`): own land is `0`,
    /// other zone cells `0x7F`, and everything outside the zone stays `0`
    /// (not enterable). Orthogonal steps cost `4`, diagonal steps `6`; values are
    /// capped at `24` and only cells up to `20` are queued. Reaching another
    /// continent's land (`filler >= 3`) clears the isolated flag; an exhausted
    /// queue sets it.
    pub(crate) fn test_isolated(&mut self, index: usize, proximity_range: i32) {
        let (filler, bounds) = {
            let continent = &self.list[index];
            (continent.filler, continent.bounds)
        };

        if !is_close_proximity(bounds, proximity_range) {
            return;
        }

        let (ulx, uly, lrx, lry) = bounds;
        let zone_ulx = (ulx - 6).max(0);
        let zone_uly = (uly - 6).max(0);
        let zone_lrx = (lrx + 6).min(i32::from(MAP_WIDTH));
        let zone_lry = (lry + 6).min(i32::from(MAP_HEIGHT));

        let mut access_map = vec![0u8; MAP_TILES];
        let mut points: Vec<Point> = Vec::new();

        for x in zone_ulx..zone_lrx {
            for y in zone_uly..zone_lry {
                let site = Point::new(x as i16, y as i16);
                let site_index = site.index();

                if filler_at(&self.cells, site) == filler {
                    points.push(site);
                } else {
                    access_map[site_index] = 0x7F;
                }
            }
        }

        while let Some(position) = points.pop() {
            let position_index = position.index();
            let value = i32::from(access_map[position_index] | 0x01);
            access_map[position_index] = value as u8;

            for (direction, offset) in crate::geo::DIRECTION_OFFSETS.iter().enumerate() {
                let next = Point::new(position.x + offset.x, position.y + offset.y);
                let Some(next_index) = crate::map::SurfaceMap::index(next.x, next.y) else {
                    continue;
                };

                let value2 = if direction & 1 != 0 {
                    value + 6
                } else {
                    value + 4
                };

                if value2 > 24 || value2 >= i32::from(access_map[next_index]) {
                    continue;
                }

                let next_filler = self.cells[next_index];

                if next_filler >= 3 && next_filler != filler {
                    return;
                }

                let value2 = value2 & 0xFE;

                if access_map[next_index] & 0x01 != 0 && value2 <= 20 {
                    points.push(next);
                }

                access_map[next_index] = value2 as u8;
            }
        }

        self.list[index].is_isolated = true;
    }
    /// `Continent::SelectLandingSite` (`continent.cpp:135`) — a random flat `4×4`
    /// site on the continent, avoiding enemy landing zones.
    pub(crate) fn select_landing_site(
        &self,
        world: &mut GameState,
        index: usize,
        team: TeamId,
        proximity_range: i32,
    ) -> Point {
        let (filler, bounds) = {
            let continent = &self.list[index];
            (continent.filler, continent.bounds)
        };
        let (ulx, uly, lrx, lry) = bounds;

        // `Randomizer_Generate(bounds.lrx - bounds.ulx - 4 + 1)`; the value is at
        // least 1 for a continent that passed `IsViableContinent`.
        let width = (lrx - ulx - 3).max(1);
        let height = (lry - uly - 3).max(1);
        debug_assert!(
            lrx - ulx >= 4 && lry - uly >= 4,
            "a viable continent always has a 4×4 site"
        );

        loop {
            let x = ulx + world.rng.generate_i32(width);
            let y = uly + world.rng.generate_i32(height);
            let site = Point::new(x as i16, y as i16);

            if self.is_viable_site(world, filler, true, team, site, proximity_range) {
                return site;
            }
        }
    }
}

/// Builds the strategy's continent map — `aiplayer.cpp:3727-3757` and the
/// `Continent` constructor (`continent.cpp:77`).
///
/// Land is filled by `MAXFloodFill` with diagonal expansion: vertical runs of
/// adjacent columns connect when their intervals touch diagonally, i.e. the fill
/// is 8-connected. Scan order is `x` (column) outer, `y` inner, exactly like C++;
/// fillers are assigned `3 + list.len()`. A continent without a flat 4×4 site is
/// not inserted and its filler is cleared back to `0` (`~Continent`,
/// `clear_on_destroy`), so later continents never reuse those cells.
pub(crate) fn land_continents(world: &GameState) -> Continents {
    let mut visited = vec![false; MAP_TILES];
    let mut continents = Continents {
        cells: vec![0u16; MAP_TILES],
        list: Vec::new(),
    };

    for x in 0..MAP_WIDTH {
        for y in 0..MAP_HEIGHT {
            let start = Point::new(x, y);
            let start_index = start.index();

            if visited[start_index]
                || crate::access::surface_type(world, start) != crate::access::SURFACE_TYPE_LAND
            {
                continue;
            }

            // BFS with 8-connectivity (`MAXFloodFill` diagonal expansion).
            let mut queue = vec![start];
            let mut head = 0;
            let mut component: Vec<Point> = Vec::new();
            let (mut ulx, mut uly, mut lrx, mut lry) = (x, y, x + 1, y + 1);
            visited[start_index] = true;

            while head < queue.len() {
                let site = queue[head];
                head += 1;
                component.push(site);

                ulx = ulx.min(site.x);
                uly = uly.min(site.y);
                lrx = lrx.max(site.x + 1);
                lry = lry.max(site.y + 1);

                for offset in crate::geo::DIRECTION_OFFSETS.iter() {
                    let next = Point::new(site.x + offset.x, site.y + offset.y);
                    let Some(next_index) = crate::map::SurfaceMap::index(next.x, next.y) else {
                        continue;
                    };

                    if visited[next_index]
                        || crate::access::surface_type(world, next)
                            != crate::access::SURFACE_TYPE_LAND
                    {
                        continue;
                    }

                    visited[next_index] = true;
                    queue.push(next);
                }
            }

            let filler = continents.list.len() as u16 + 3;
            for site in &component {
                continents.cells[site.index()] = filler;
            }

            let bounds = (
                i32::from(ulx),
                i32::from(uly),
                i32::from(lrx),
                i32::from(lry),
            );

            if has_viable_site(&continents.cells, filler, bounds) {
                continents.list.push(Continent {
                    filler,
                    size: component.len() as i32,
                    bounds,
                    is_isolated: false,
                });
            } else {
                for site in &component {
                    continents.cells[site.index()] = 0;
                }
            }
        }
    }

    continents
}
