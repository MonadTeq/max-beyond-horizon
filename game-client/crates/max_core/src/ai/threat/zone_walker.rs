//! Walking a distance square — C++ `class ZoneWalker` (`zonewalker.cpp`).
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// ZoneWalker
// ---------------------------------------------------------------------------

/// Walk of all cells in a distance square (`class ZoneWalker`).
///
/// A 1:1 port of `zonewalker.cpp`: row-wise traversal, within a row — `x` from
/// `start.x - range` to the symmetric bound limited by the circle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneWalker {
    start: Point,
    range: i32,
    distance: i32,
    current: Point,
    limit: Point,
}

impl ZoneWalker {
    /// `ZoneWalker::ZoneWalker`.
    pub fn new(position: Point, range: i32) -> Self {
        let mut walker = Self {
            start: position,
            range,
            distance: range * range,
            current: Point::ZERO,
            limit: Point::ZERO,
        };

        walker.limit.y = position.y + range as i16;
        if i32::from(walker.limit.y) > i32::from(MAP_HEIGHT) - 1 {
            walker.limit.y = MAP_HEIGHT - 1;
        }

        walker.init_xy();
        walker
    }
    /// `ZoneWalker::InitXY`.
    pub(crate) fn init_xy(&mut self) {
        self.current.y = self.start.y - self.range as i16;
        if self.current.y < 0 {
            self.current.y = 0;
        }

        self.init_x();
    }
    /// `ZoneWalker::InitX`.
    pub(crate) fn init_x(&mut self) {
        let distance_y =
            i32::from(self.current.y - self.start.y) * i32::from(self.current.y - self.start.y);

        let mut index_x = i32::from(self.start.x) - self.range;
        while index_x <= i32::from(self.start.x) {
            let distance_x =
                (index_x - i32::from(self.start.x)) * (index_x - i32::from(self.start.x));

            if distance_x + distance_y <= self.distance {
                break;
            }

            index_x += 1;
        }

        self.current.x = index_x as i16;
        self.limit.x = (i32::from(self.start.x) * 2 - index_x) as i16;

        if self.current.x < 0 {
            self.current.x = 0;
        }

        if i32::from(self.limit.x) > i32::from(MAP_WIDTH) - 1 {
            self.limit.x = MAP_WIDTH - 1;
        }
    }
    /// `ZoneWalker::GetGridX`.
    pub const fn grid_x(&self) -> i32 {
        self.current.x as i32
    }
    /// `ZoneWalker::GetGridY`.
    pub const fn grid_y(&self) -> i32 {
        self.current.y as i32
    }
    /// `ZoneWalker::GetCurrentLocation`.
    pub const fn current_location(&self) -> Point {
        self.current
    }
    /// `ZoneWalker::FindNext`.
    pub fn find_next(&mut self) -> bool {
        self.current.x += 1;

        if self.current.x <= self.limit.x {
            true
        } else {
            self.current.y += 1;

            if self.current.y <= self.limit.y {
                self.init_x();
                true
            } else {
                false
            }
        }
    }
    /// All walk cells in canonical order (for tests and `do/while` loops).
    pub fn cells(position: Point, range: i32) -> Vec<Point> {
        let mut walker = Self::new(position, range);
        let mut cells = Vec::new();

        loop {
            cells.push(walker.current_location());
            if !walker.find_next() {
                break;
            }
        }

        cells
    }
}
