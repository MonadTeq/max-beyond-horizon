//! The resource allocator of the map generator.
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// ResourceAllocator — resource_allocator.cpp
// ---------------------------------------------------------------------------

/// `ResourceRange` (`resource_allocator.cpp:29`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResourceRange {
    min: i32,
    max: i32,
}

impl ResourceRange {
    /// `((Generate(max-min+1)+min) + (Generate(max-min+1)+min) + 1) / 2`.
    ///
    /// The order of the two RNG calls in C++ is unspecified (operands of `+`), but both
    /// terms are summed, so the sum does not depend on the order.
    #[inline]
    pub(crate) fn value(self, rng: &mut Randomizer) -> i32 {
        let span = self.max - self.min + 1;
        let first = rng.generate_i32(span) + self.min;
        let second = rng.generate_i32(span) + self.min;

        (first + second + 1) / 2
    }
}

/// `ResourceAllocator` (`resource_allocator.cpp`).
pub(crate) struct ResourceAllocator {
    material_type: u16,
    material_point: Point,
    normal: ResourceRange,
    concentrate: ResourceRange,
    concentrate_seperation: i32,
    concentrate_variance: i32,
    concentrate_diffusion: i32,
    max_resources: i32,
    mixed_resource_seperation: i32,
    mixed_resource_seperation_variance: i32,
}

impl ResourceAllocator {
    /// `ResourceAllocator(uint16_t material_type)` constructor.
    pub(crate) fn new(settings: &GenerationSettings, kind: ResourceKind) -> Self {
        let material_point = match kind {
            ResourceKind::Raw => Point::new(0, 0),
            ResourceKind::Gold => Point::new(1, 0),
            ResourceKind::Fuel => Point::new(1, 1),
        };
        let kind_settings = settings.kind(kind);

        Self {
            material_type: kind.cargo_bits(),
            material_point,
            normal: ResourceRange {
                min: kind_settings.normal_low,
                max: kind_settings.normal_high,
            },
            concentrate: ResourceRange {
                min: kind_settings.concentrate_low,
                max: kind_settings.concentrate_high,
            },
            concentrate_seperation: kind_settings.concentrate_seperation,
            concentrate_variance: kind_settings.concentrate_seperation / 5,
            concentrate_diffusion: kind_settings.concentrate_diffusion,
            max_resources: settings.max_resources,
            mixed_resource_seperation: settings.mixed_resource_seperation,
            mixed_resource_seperation_variance: settings.mixed_resource_seperation / 5,
        }
    }
    /// `GetZoneResoureLevel(grid_x, grid_y)` — the sum of `amount` over the 2×2 zone.
    pub(crate) fn zone_resource_level(cargo: &ResourceMap, grid_x: i32, grid_y: i32) -> i32 {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;

        let mut ulx = grid_x;
        let mut uly = grid_y;
        let mut lrx = grid_x + 2;
        let mut lry = grid_y + 2;

        if ulx < 0 {
            ulx = 0;
        }

        if uly < 0 {
            uly = 0;
        }

        if width < lrx {
            lrx = width;
        }

        if height < lry {
            lry = height;
        }

        let mut result = 0;

        for i in ulx..lrx {
            for j in uly..lry {
                result += (cargo.bits_at((width * j + i) as usize) & 0x1F) as i32;
            }
        }

        result
    }
    /// `OptimizeResources(grid_x, grid_y, level_min, level_max)`.
    pub(crate) fn optimize_resources(
        cargo: &ResourceMap,
        grid_x: i32,
        grid_y: i32,
        mut level_min: i32,
        level_max: i32,
    ) -> i32 {
        let zone_resource_level = Self::zone_resource_level(cargo, grid_x, grid_y);

        if (zone_resource_level + level_min) > level_max {
            level_min = level_max - zone_resource_level;
        }

        if level_min < 0 {
            level_min = 0;
        }

        level_min
    }
    /// `Optimize(Point point, resource_level, resource_value)`.
    pub(crate) fn optimize(
        &self,
        cargo: &mut ResourceMap,
        point: Point,
        mut resource_level: i32,
        resource_value: i32,
    ) {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;
        let point_x = (((((point.x as i32) + 1) - self.material_point.x as i32) / 2) * 2)
            + self.material_point.x as i32;
        let point_y = (((((point.y as i32) + 1) - self.material_point.y as i32) / 2) * 2)
            + self.material_point.y as i32;

        // bounds: uly = lry in the C++ Rect structure; here separate local
        // variables so as not to pull the UI type Rect into the simulation.
        let mut bounds_lry = point_y - 4;

        if bounds_lry < 0 {
            bounds_lry = 0;
        }

        bounds_lry = ((bounds_lry / 2) * 2) + self.material_point.y as i32;

        let mut bounds_lrx = point_x - 4;

        if bounds_lrx < 0 {
            bounds_lrx = 0;
        }

        bounds_lrx = ((bounds_lrx / 2) * 2) + self.material_point.x as i32;

        let mut bounds_uly = point_y + 5;

        if bounds_uly > height {
            bounds_uly = height;
        }

        let mut bounds_ulx = point_x + 5;

        if bounds_ulx > width {
            bounds_ulx = width;
        }

        let map_index = point_y * width + point_x;
        let map_resource_amount = if map_index >= 0 && map_index < width * height {
            (cargo.bits_at(map_index as usize) & 0x1F) as i32
        } else {
            0
        };

        if point_x > 0 {
            if point_y > 0 {
                resource_level = Self::optimize_resources(
                    cargo,
                    point_x - 1,
                    point_y - 1,
                    resource_level,
                    resource_value + map_resource_amount,
                );
            }

            if point_y < height - 1 {
                resource_level = Self::optimize_resources(
                    cargo,
                    point_x - 1,
                    point_y,
                    resource_level,
                    resource_value + map_resource_amount,
                );
            }
        }

        if point_x < width - 1 {
            if point_y > 0 {
                resource_level = Self::optimize_resources(
                    cargo,
                    point_x,
                    point_y - 1,
                    resource_level,
                    resource_value + map_resource_amount,
                );
            }

            if point_y < height - 1 {
                resource_level = Self::optimize_resources(
                    cargo,
                    point_x,
                    point_y,
                    resource_level,
                    resource_value + map_resource_amount,
                );
            }
        }

        resource_level *= 100;

        let mut grid_x = bounds_lrx;

        while grid_x < bounds_ulx {
            let mut grid_y = bounds_lry;

            while grid_y < bounds_uly {
                let distance_factor = ((approximate_distance(point_x - grid_x, point_y - grid_y)
                    * 10)
                    / self.concentrate_diffusion)
                    + 10;
                let material_value = resource_level / (distance_factor * distance_factor);
                let index = (grid_y * width + grid_x) as usize;

                if material_value > (cargo.bits_at(index) & 0x1F) as i32 {
                    cargo.set_bits_at(index, (self.material_type as i32 + material_value) as u16);
                }

                grid_y += 2;
            }

            grid_x += 2;
        }
    }
    /// `PopulateCargoMap()` — normal (non-concentrated) deposits.
    pub(crate) fn populate_cargo_map(&self, cargo: &mut ResourceMap, rng: &mut Randomizer) {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;
        let mut i = self.material_point.x as i32;

        while i < width {
            let mut j = self.material_point.y as i32;

            while j < height {
                let value = self.normal.value(rng);
                let index = (width * j + i) as usize;

                cargo.set_bits_at(index, (self.material_type as i32 + value) as u16);

                j += 2;
            }

            i += 2;
        }
    }
    /// `ConcentrateResources()`.
    pub(crate) fn concentrate_resources(&self, cargo: &mut ResourceMap, rng: &mut Randomizer) {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;
        let point1_x = rng.generate_i32((self.concentrate_seperation * 4) / 5 + 1);
        let point1_y = rng.generate_i32(self.concentrate_seperation / 2 + 1);
        let mut flag = false;
        let mut i = point1_x;

        while i < width {
            let mut j = if flag {
                self.concentrate_seperation / 2 + point1_y
            } else {
                point1_y
            };

            while j < height {
                let point2_x = rng.generate_i32(self.concentrate_variance * 2 + 1)
                    - self.concentrate_variance
                    + i;
                let point2_y = rng.generate_i32(self.concentrate_variance * 2 + 1)
                    - self.concentrate_variance
                    + j;

                self.optimize(
                    cargo,
                    Point::new(point2_x as i16, point2_y as i16),
                    self.concentrate.value(rng),
                    self.max_resources,
                );

                j += self.concentrate_seperation;
            }

            flag = !flag;
            i += (self.concentrate_seperation * 4) / 5;
        }
    }
    /// `SeparateResources(ResourceAllocator* allocator)` — separation of
    /// materials and fuel.
    pub(crate) fn separate_resources(
        &self,
        allocator: &Self,
        cargo: &mut ResourceMap,
        rng: &mut Randomizer,
    ) {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;
        let point1_x = rng.generate_i32(((self.mixed_resource_seperation * 4) / 5) + 1);
        let point1_y = rng.generate_i32(self.mixed_resource_seperation / 2 + 1);
        let mut flag = false;
        let mut i = point1_x;

        while i < width {
            let mut j = if flag {
                self.mixed_resource_seperation / 2 + point1_y
            } else {
                point1_y
            };

            while j < height {
                let point2_x = rng.generate_i32(self.mixed_resource_seperation_variance * 2 + 1)
                    - self.mixed_resource_seperation_variance
                    + i;
                let point2_y = rng.generate_i32(self.mixed_resource_seperation_variance * 2 + 1)
                    - self.mixed_resource_seperation_variance
                    + j;
                let point2 = Point::new(point2_x as i16, point2_y as i16);

                self.optimize(cargo, point2, rng.generate_i32(5) + 8, self.max_resources);
                allocator.optimize(
                    cargo,
                    point2,
                    rng.generate_i32(5) + 8,
                    allocator.max_resources,
                );

                j += self.mixed_resource_seperation;
            }

            flag = !flag;
            i += (self.mixed_resource_seperation * 4) / 5;
        }
    }
    /// `SettleMinimumResourceLevels(int32_t min_level)` (static in C++).
    pub(crate) fn settle_minimum_resource_levels(cargo: &mut ResourceMap, min_level: i32) {
        let width = MAP_WIDTH as i32;
        let height = MAP_HEIGHT as i32;

        for i in 0..width {
            for j in 0..height {
                if Self::zone_resource_level(cargo, i - 1, j - 1) < min_level
                    && Self::zone_resource_level(cargo, i - 1, j) < min_level
                    && Self::zone_resource_level(cargo, i, j - 1) < min_level
                    && Self::zone_resource_level(cargo, i, j) < min_level
                {
                    cargo.set_bits_at((width * j + i) as usize, CARGO_MATERIALS as u16);
                }
            }
        }
    }
}

/// `Access_GetApproximateDistance(distance_x, distance_y)` (`access.cpp:386`).
#[inline]
pub fn approximate_distance(distance_x: i32, distance_y: i32) -> i32 {
    // C++: labs(); the map coordinate range is far from i32::MIN.
    let distance_x = distance_x.abs();
    let distance_y = distance_y.abs();

    if distance_x >= distance_y {
        2 * distance_x + distance_y
    } else {
        2 * distance_y + distance_x
    }
}
