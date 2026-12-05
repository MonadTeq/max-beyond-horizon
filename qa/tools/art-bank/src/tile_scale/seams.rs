//! The seam metric: adjacent tile pairs, boundary comparison and the report.
//!
//! Split from `tile_scale` under HR-2.2; behaviour-neutral.

use super::*;

/// Axis of an adjacent tile pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeamAxis {
    /// `first` is left of `second`.
    Horizontal,
    /// `first` is above `second`.
    Vertical,
}

impl SeamAxis {
    /// Stable name for reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// One unique adjacent tile pair of a map.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SeamPair {
    /// Planet (`GREEN_1`, …) whose palette the tiles use.
    pub world: String,
    /// Orientation of the adjacency.
    pub axis: SeamAxis,
    /// Left/top tile id.
    pub first: u16,
    /// Right/bottom tile id.
    pub second: u16,
}

impl SeamPair {
    /// Human-readable pair (`GREEN_1 000|001 horizontal`).
    pub fn label(&self) -> String {
        format!(
            "{} {:03}|{:03} {}",
            self.world,
            self.first,
            self.second,
            self.axis.name()
        )
    }
}

/// Result of comparing one adjacent pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PairOutcome {
    /// At least one boundary row changed one of the two colours.
    pub drift: bool,
    /// At least one row changed the equal/different relation of the pair.
    pub relation_drift: bool,
    /// Source rows with a changed boundary colour.
    pub drift_rows: u64,
    /// Source rows with a changed boundary relation.
    pub relation_rows: u64,
    /// Largest per-channel difference observed.
    pub max_delta: u8,
}

/// One boundary sample: `(colour changed, relation changed, max delta)`.
fn boundary_sample(
    source_first: &[u8],
    source_second: &[u8],
    derived_first: &[u8],
    derived_second: &[u8],
) -> (bool, bool, u8) {
    let source_equal = source_first[..3] == source_second[..3];
    let derived_equal = derived_first[..3] == derived_second[..3];
    let mut changed = false;
    let mut max_delta = 0_u8;

    for (expected, actual) in [
        (source_first, derived_first),
        (source_second, derived_second),
    ] {
        for channel in 0..3 {
            max_delta = max_delta.max(expected[channel].abs_diff(actual[channel]));
        }

        if expected[..3] != actual[..3] {
            changed = true;
        }
    }

    (changed, source_equal != derived_equal, max_delta)
}

/// Compares the seam band of one adjacent pair.
///
/// `first`, `second` are the derived `side × side` tiles; `source_first`,
/// `source_second` are the original `source_side × source_side` tiles. `side`
/// must be `source_side · scale`. Both the outer [`SEAM_BAND`] output texels and
/// all `scale` sub-rows of a source row are compared.
#[allow(clippy::too_many_arguments)]
pub fn compare_pair(
    first: &[u8],
    second: &[u8],
    source_first: &[u8],
    source_second: &[u8],
    side: u32,
    source_side: u32,
    axis: SeamAxis,
    scale: u32,
) -> Result<PairOutcome> {
    anyhow::ensure!(
        side == source_side * scale,
        "derived side {side} is not {source_side} x {scale}"
    );
    let expected_derived = (side * side * 4) as usize;
    let expected_source = (source_side * source_side * 4) as usize;

    for (label, buffer) in [("first", first), ("second", second)] {
        anyhow::ensure!(
            buffer.len() == expected_derived,
            "the {label} derived tile is {} bytes, expected {expected_derived}",
            buffer.len()
        );
    }

    for (label, buffer) in [("first", source_first), ("second", source_second)] {
        anyhow::ensure!(
            buffer.len() == expected_source,
            "the {label} source tile is {} bytes, expected {expected_source}",
            buffer.len()
        );
    }

    let band = SEAM_BAND.min(side / 2);
    let source_side = source_side as usize;
    let side_usize = side as usize;
    let scale = scale as usize;
    let mut outcome = PairOutcome::default();

    for r in 0..source_side {
        let mut row_exact = false;
        let mut row_relation = false;

        for offset in 0..band as usize {
            for sub in 0..scale {
                let (source_at_first, source_at_second, derived_at_first, derived_at_second) =
                    match axis {
                        SeamAxis::Horizontal => {
                            let y = r * scale + sub;
                            let source_x = (side_usize - 1 - offset) / scale;
                            let source_second_x = offset / scale;

                            (
                                (r * source_side + source_x) * 4,
                                (r * source_side + source_second_x) * 4,
                                (y * side_usize + side_usize - 1 - offset) * 4,
                                (y * side_usize + offset) * 4,
                            )
                        }
                        SeamAxis::Vertical => {
                            let x = r * scale + sub;
                            let source_y = (side_usize - 1 - offset) / scale;
                            let source_second_y = offset / scale;

                            (
                                (source_y * source_side + r) * 4,
                                (source_second_y * source_side + r) * 4,
                                ((side_usize - 1 - offset) * side_usize + x) * 4,
                                (offset * side_usize + x) * 4,
                            )
                        }
                    };

                let (exact, relation, delta) = boundary_sample(
                    &source_first[source_at_first..source_at_first + 4],
                    &source_second[source_at_second..source_at_second + 4],
                    &first[derived_at_first..derived_at_first + 4],
                    &second[derived_at_second..derived_at_second + 4],
                );

                row_exact |= exact;
                row_relation |= relation;
                outcome.max_delta = outcome.max_delta.max(delta);
            }
        }

        if row_exact {
            outcome.drift = true;
            outcome.drift_rows += 1;
        }

        if row_relation {
            outcome.relation_drift = true;
            outcome.relation_rows += 1;
        }
    }

    Ok(outcome)
}

/// Summary of the seam metric over every adjacent pair of a bank or a mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeamReport {
    /// Unique adjacent pairs checked.
    pub pairs: usize,
    /// Source boundary rows compared (`pairs × 64`).
    pub boundary_rows: u64,
    /// Pairs where at least one boundary colour changed.
    pub drift_pairs: usize,
    /// Boundary rows where a colour changed.
    pub drift_rows: u64,
    /// Pairs where the equal/different relation changed.
    pub relation_pairs: usize,
    /// Boundary rows where the relation changed.
    pub relation_rows: u64,
    /// Largest per-channel difference seen.
    pub max_delta: u8,
    /// First few deviating pairs (for the report).
    pub examples: Vec<SeamPair>,
    /// Source texels of the bank that are not map-palette colours.
    pub palette_escapes: u64,
    /// Source texels of the bank whose alpha is not `255`.
    pub alpha_escapes: u64,
}

impl SeamReport {
    /// Maximum number of deviating pairs kept for the report.
    pub const MAX_EXAMPLES: usize = 8;

    /// The hard gate: no colour and no relation drift.
    pub fn passed(&self) -> bool {
        self.drift_pairs == 0 && self.relation_pairs == 0
    }

    /// Adds one pair to the report.
    pub fn add(&mut self, pair: &SeamPair, outcome: PairOutcome) {
        self.pairs += 1;
        self.boundary_rows += u64::from(TILE_SIDE);

        if outcome.drift {
            self.drift_pairs += 1;
        }

        if outcome.relation_drift {
            self.relation_pairs += 1;
        }

        self.drift_rows += outcome.drift_rows;
        self.relation_rows += outcome.relation_rows;
        self.max_delta = self.max_delta.max(outcome.max_delta);

        if (outcome.drift || outcome.relation_drift) && self.examples.len() < Self::MAX_EXAMPLES {
            self.examples.push(pair.clone());
        }
    }
}

/// Where the seam report takes its derived tiles from.
#[derive(Debug, Clone, Copy)]
pub enum SeamSource<'a> {
    /// The PNG sources already on disk (`check`).
    Bank(&'a ArtBank),
    /// A deterministic tile mode computed from `.WRL` (`seams`).
    Mode(TileMode),
}

/// Every unique adjacent tile pair of a map, horizontal and vertical.
pub fn adjacency_pairs(map: &WrlMap, world: &str) -> Vec<SeamPair> {
    let width = map.width() as usize;
    let height = map.height() as usize;
    let count = map.tile_count();
    let cells = map.tile_map();
    let mut pairs = BTreeSet::new();

    for y in 0..height {
        for x in 0..width {
            let id = cells[y * width + x];

            if id >= count {
                continue;
            }

            if x + 1 < width {
                let right = cells[y * width + x + 1];

                if right < count {
                    pairs.insert(SeamPair {
                        world: world.to_string(),
                        axis: SeamAxis::Horizontal,
                        first: id,
                        second: right,
                    });
                }
            }

            if y + 1 < height {
                let below = cells[(y + 1) * width + x];

                if below < count {
                    pairs.insert(SeamPair {
                        world: world.to_string(),
                        axis: SeamAxis::Vertical,
                        first: id,
                        second: below,
                    });
                }
            }
        }
    }

    pairs.into_iter().collect()
}

/// Builds the seam report of a bank or of a deterministic tile mode at `scale`.
///
/// For a bank it also counts the two source gates of the tile class: every PNG
/// texel must be an exact map-palette colour and fully opaque. The report is
/// computed per planet (the palette is per map): one planet's tile sources stay
/// resident at a time, and a tag is read exactly once per scale.
pub fn seam_report(data: &GameData, scale: u32, source: SeamSource<'_>) -> Result<SeamReport> {
    anyhow::ensure!(
        scale == 2 || scale == 4,
        "the bank only has x2 and x4, not x{scale}"
    );

    let mut report = SeamReport::default();

    for world in data.worlds() {
        let map = data.wrl(world)?;
        let palette = MapPalette::from_wrl(map.palette());
        let pairs = adjacency_pairs(&map, world);

        if pairs.is_empty() {
            continue;
        }

        let occurrences = first_occurrences(&map);
        let mask = palette.color_mask();
        let mut sources: BTreeMap<u16, Vec<u8>> = BTreeMap::new();
        let mut derived: BTreeMap<u16, Vec<u8>> = BTreeMap::new();

        for id in 0..map.tile_count() {
            let raw = map
                .tile_pixels(id)
                .with_context(|| format!("tile {id} is missing from `{world}`"))?;
            let source_rgba = expand_tile(raw, &palette);
            let produced = match source {
                SeamSource::Bank(bank) => {
                    let tag = terrain_tag(world, id, scale);
                    let path = bank.sources(scale).join(format!("{tag}.png"));
                    let (width, height, rgba) = png::read(&path)
                        .with_context(|| format!("cannot read the bank tile {}", path.display()))?;

                    anyhow::ensure!(
                        (width, height) == (TILE_SIDE * scale, TILE_SIDE * scale),
                        "{} is {width}x{height}, expected {}x{}",
                        path.display(),
                        TILE_SIDE * scale,
                        TILE_SIDE * scale
                    );

                    let (palette_escapes, alpha_escapes) = scan_palette(&rgba, &mask);

                    report.palette_escapes += palette_escapes;
                    report.alpha_escapes += alpha_escapes;

                    rgba
                }
                SeamSource::Mode(mode) if mode.uses_sheet() => {
                    let sheet = match occurrences.get(&id) {
                        Some((cx, cy)) => compose_sheet(&map, &palette, DEFAULT_GRID, *cx, *cy)?,
                        None => self_sheet(&source_rgba, DEFAULT_GRID),
                    };

                    scale_sheet_center(&sheet, DEFAULT_GRID, scale, &palette, mode, &source_rgba)?
                }
                SeamSource::Mode(mode) => scale_tile(&source_rgba, scale, &palette, mode)?,
            };

            sources.insert(id, source_rgba);
            derived.insert(id, produced);
        }

        for pair in &pairs {
            let outcome = compare_pair(
                &derived[&pair.first],
                &derived[&pair.second],
                &sources[&pair.first],
                &sources[&pair.second],
                TILE_SIDE * scale,
                TILE_SIDE,
                pair.axis,
                scale,
            )?;

            report.add(pair, outcome);
        }
    }

    Ok(report)
}

/// Counts source texels outside the map palette and texels that are not opaque.
fn scan_palette(rgba: &[u8], mask: &[u8]) -> (u64, u64) {
    let mut palette_escapes = 0_u64;
    let mut alpha_escapes = 0_u64;

    for texel in rgba.chunks_exact(4) {
        if texel[3] != u8::MAX {
            alpha_escapes += 1;
        }

        if !mask_contains(mask, [texel[0], texel[1], texel[2]]) {
            palette_escapes += 1;
        }
    }

    (palette_escapes, alpha_escapes)
}
