//! The driver-side continent projection (CG-5) — the geography half of the strategy
//! scores (`docs/ai/strategic-layer-gaps.md` §2 CG-5, `strategic-layer-design.md` §3.4).
//!
//! The oracle scores the strategies from `Continent` objects it builds over the whole
//! map (`aiplayer.cpp:3727-3830`). A driver may not read that state (`AiState` never
//! enters the observation, §4.2), and the core must not precompute it for the AI (N9),
//! so the layer recomputes the same geography from the **public** `ViewMap.surface`
//! bytes: terrain is not fogged (`observer.rs:152-166`), which makes the computation
//! fair by construction (N12).
//!
//! The rules are the oracle's, translated onto the view:
//!
//! * **continent** — an 8-connected mass of land cells (`MAXFloodFill` with diagonal
//!   expansion, `aiplayer.cpp:3746-3757`);
//! * **viable** — a continent that contains a flat 4×4 landing site
//!   (`Continent::IsViableContinent(false, team)`, `continent.cpp:121-133`); a mass
//!   without one is not a continent at all, exactly like the oracle's constructor;
//! * **close** — a **size** test of the bounding box, both sides within
//!   `2 × proximity_range` (`Continent::IsCloseProximity`, `continent.cpp:113-119`) —
//!   not enemy proximity;
//! * **isolated** — a close-proximity continent that the cost-limited 8-direction
//!   flood of `Continent::TestIsolated` (`continent.cpp:146-...`) cannot reach another
//!   continent from.
//!
//! `proximity_range` is a mission setting the driver does not receive (CG-4 is the
//! driver-configuration gap; the same class of missing input). The layer uses the
//! mission default [`DEFAULT_PROXIMITY_RANGE`] (14, `max_core/src/ai/mod.rs:166`) and
//! documents the substitution: a mission that overrides the value would shift the
//! Air/Sea thresholds, which the training harness will measure before the layer ships.

use max_core::enums::Surface;
use max_core::observer::PlayerView;

/// The mission default of `proximity_range` (cells) — the one the port's `AiSettings`
/// uses (`max_core/src/ai/mod.rs:143-166`).
pub const DEFAULT_PROXIMITY_RANGE: i32 = 14;

/// The landing-site side of `Continent::IsViableSite` (`continent.cpp:52-66`).
pub const VIABLE_SITE_SIDE: i32 = 4;

/// One viable continent of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinentShape {
    /// Number of land cells of the mass (`Continent::continent_size`).
    pub size: i32,
    /// `(ulx, uly, lrx, lry)` with exclusive `lrx`/`lry` (`MAXFloodFill::GetBounds`).
    pub bounds: (i32, i32, i32, i32),
    /// `Continent::is_isolated` after [`Geography::build`].
    pub isolated: bool,
}

impl ContinentShape {
    /// `Continent::IsCloseProximity` (`continent.cpp:113`): a bounding-box size test.
    pub fn is_close(&self, proximity_range: i32) -> bool {
        let limit = proximity_range.max(1) * 2;
        let (ulx, uly, lrx, lry) = self.bounds;

        (lrx - ulx) <= limit && (lry - uly) <= limit
    }
}

/// The continent projection of one view — the visible analog of the oracle's
/// `SmartArray<Continent>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geography {
    /// The viable continents in scan order (x outer, y inner — the oracle's order).
    pub continents: Vec<ContinentShape>,
}

impl Geography {
    /// Recomputes the continents from the view's surface bytes.
    ///
    /// A missing or malformed view (no map, a truncated surface) is an empty geography:
    /// the affected score rules then return `0` (missing data degrades a score, never
    /// correctness, `strategic-layer-design.md` §5).
    pub fn from_view(view: Option<&PlayerView>) -> Self {
        let Some(view) = view else {
            return Self::default();
        };

        let width = i32::from(view.map.width);
        let height = i32::from(view.map.height);
        let cells = usize::try_from(width.max(0) * height.max(0)).unwrap_or(0);

        if width <= 0 || height <= 0 || view.map.surface.len() < cells {
            return Self::default();
        }

        let land = |x: i32, y: i32| -> bool {
            if x < 0 || y < 0 || x >= width || y >= height {
                return false;
            }

            let index = (y * width + x) as usize;

            view.map.surface[index] & Surface::LAND.bits() != 0
        };

        let mut filler_at = vec![0u16; cells];
        let mut visited = vec![false; cells];
        let mut geography = Self::default();

        for x in 0..width {
            for y in 0..height {
                let start_index = (y * width + x) as usize;

                if visited[start_index] || !land(x, y) {
                    continue;
                }

                let mut queue = vec![(x, y)];
                let mut head = 0;
                let mut component: Vec<(i32, i32)> = Vec::new();
                let (mut ulx, mut uly, mut lrx, mut lry) = (x, y, x + 1, y + 1);

                visited[start_index] = true;

                while head < queue.len() {
                    let (site_x, site_y) = queue[head];
                    head += 1;
                    component.push((site_x, site_y));

                    ulx = ulx.min(site_x);
                    uly = uly.min(site_y);
                    lrx = lrx.max(site_x + 1);
                    lry = lry.max(site_y + 1);

                    for (dx, dy) in DIRECTION_OFFSETS {
                        let next_x = site_x + dx;
                        let next_y = site_y + dy;

                        if !land(next_x, next_y) {
                            continue;
                        }

                        let next_index = (next_y * width + next_x) as usize;

                        if visited[next_index] {
                            continue;
                        }

                        visited[next_index] = true;
                        queue.push((next_x, next_y));
                    }
                }

                let filler = u16::try_from(geography.continents.len()).unwrap_or(u16::MAX) + 3;

                for (site_x, site_y) in &component {
                    filler_at[(site_y * width + site_x) as usize] = filler;
                }

                let bounds = (ulx, uly, lrx, lry);

                if has_viable_site(&filler_at, width, filler, bounds) {
                    geography.continents.push(ContinentShape {
                        size: component.len() as i32,
                        bounds,
                        isolated: false,
                    });
                } else {
                    // `~Continent` clears the filler of a mass without a landing site, so
                    // a later mass never inherits those cells (`continent.cpp:77`).
                    for (site_x, site_y) in &component {
                        filler_at[(site_y * width + site_x) as usize] = 0;
                    }
                }
            }
        }

        let proximity = DEFAULT_PROXIMITY_RANGE;

        for index in 0..geography.continents.len() {
            let isolated = test_isolated(
                &geography.continents,
                &filler_at,
                width,
                height,
                index,
                proximity,
            );

            geography.continents[index].isolated = isolated;
        }

        geography
    }

    /// The number of viable continents (the oracle's `continents.GetCount()`).
    pub fn viable_count(&self) -> u32 {
        u32::try_from(self.continents.len()).unwrap_or(u32::MAX)
    }

    /// The number of **small** continents (`IsCloseProximity` — the `close` of
    /// `aiplayer.cpp:3833-3843`).
    pub fn close_count(&self, proximity_range: i32) -> u32 {
        u32::try_from(
            self.continents
                .iter()
                .filter(|continent| continent.is_close(proximity_range))
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    /// The number of isolated continents (`TestIsolated`, `aiplayer.cpp:3832-3843`).
    pub fn isolated_count(&self) -> u32 {
        u32::try_from(
            self.continents
                .iter()
                .filter(|continent| continent.isolated)
                .count(),
        )
        .unwrap_or(u32::MAX)
    }
}

/// The 8-neighbourhood of the oracle's `MAXFloodFill` (`DIRECTION_OFFSETS`).
const DIRECTION_OFFSETS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// `Continent::IsViableContinent(false, team)` — a flat 4×4 block of the continent
/// inside its own bounds (`continent.cpp:121-133`).
fn has_viable_site(
    filler_at: &[u16],
    width: i32,
    filler: u16,
    bounds: (i32, i32, i32, i32),
) -> bool {
    let (ulx, uly, lrx, lry) = bounds;

    for x in ulx..(lrx - (VIABLE_SITE_SIDE - 1)) {
        for y in uly..(lry - (VIABLE_SITE_SIDE - 1)) {
            let mut flat = true;

            for dy in 0..VIABLE_SITE_SIDE {
                for dx in 0..VIABLE_SITE_SIDE {
                    let index = ((y + dy) * width + (x + dx)) as usize;

                    if filler_at.get(index).copied() != Some(filler) {
                        flat = false;
                        break;
                    }
                }

                if !flat {
                    break;
                }
            }

            if flat {
                return true;
            }
        }
    }

    false
}

/// `Continent::TestIsolated` (`continent.cpp:146-...`): a cost-limited 8-direction
/// flood inside the `bounds + 6` zone.
///
/// Reaching another continent's land clears the isolated flag; an exhausted queue sets
/// it. A continent that is not in close proximity is never isolated (the oracle returns
/// before the flood, `continent.cpp:150-153`).
fn test_isolated(
    continents: &[ContinentShape],
    filler_at: &[u16],
    width: i32,
    height: i32,
    index: usize,
    proximity_range: i32,
) -> bool {
    let Some(continent) = continents.get(index) else {
        return false;
    };

    if !continent.is_close(proximity_range) {
        return false;
    }

    let filler = u16::try_from(index).unwrap_or(u16::MAX) + 3;
    let (ulx, uly, lrx, lry) = continent.bounds;
    let zone_ulx = (ulx - 6).max(0);
    let zone_uly = (uly - 6).max(0);
    let zone_lrx = (lrx + 6).min(width);
    let zone_lry = (lry + 6).min(height);

    let cells = usize::try_from(width * height).unwrap_or(0);
    let mut access_map = vec![0u8; cells];
    let mut points: Vec<(i32, i32)> = Vec::new();

    for x in zone_ulx..zone_lrx {
        for y in zone_uly..zone_lry {
            let site_index = (y * width + x) as usize;

            if filler_at.get(site_index).copied() == Some(filler) {
                points.push((x, y));
            } else {
                access_map[site_index] = 0x7F;
            }
        }
    }

    while let Some((x, y)) = points.pop() {
        let position_index = (y * width + x) as usize;
        let value = i32::from(access_map[position_index] | 0x01);

        access_map[position_index] = value as u8;

        for (direction, (dx, dy)) in DIRECTION_OFFSETS.iter().enumerate() {
            let next_x = x + dx;
            let next_y = y + dy;

            if next_x < 0 || next_y < 0 || next_x >= width || next_y >= height {
                continue;
            }

            let next_index = (next_y * width + next_x) as usize;
            let step = if direction % 2 != 0 { 6 } else { 4 };
            let value2 = value + step;

            if value2 > 24 || value2 >= i32::from(access_map[next_index]) {
                continue;
            }

            let next_filler = filler_at.get(next_index).copied().unwrap_or(0);

            if next_filler >= 3 && next_filler != filler {
                return false;
            }

            let value2 = value2 & 0xFE;

            if access_map[next_index] & 0x01 != 0 && value2 <= 20 {
                points.push((next_x, next_y));
            }

            access_map[next_index] = value2 as u8;
        }
    }

    true
}
