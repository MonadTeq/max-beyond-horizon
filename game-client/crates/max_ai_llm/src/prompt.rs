//! The prompt compactor: `PlayerView` + event journal → a compact text texture (§5.1).
//!
//! The design's goal is "the minimum number of tokens that still carries the deciding
//! facts". The texture therefore has a fixed section order and a fixed grammar, and the
//! budget is enforced by a **fixed trim ladder** — events first, then the distant units,
//! then the rings of the map — exactly the priority §5.1 names:
//!
//! ```text
//!   # M.A.X. — turn 7 (turn-based), team RED, phase TurnStart, victory: duration (43 left)
//!   ## Map (112x112, RLE) legend …
//!   ## Own units (3)
//!   ## Visible enemy (1)
//!   ## Economy
//!   ## Research
//!   ## Recent events
//!   ## Available actions
//! ```
//!
//! # What goes in (and what can never go in)
//!
//! Only the fields of the [`PlayerView`] projection (§4.2): terrain (the original draws
//! the whole map), resources **the slot has explored**, own units in full, other teams'
//! units only where the fog exposes them, the own economy and research. Type names are
//! canonical tokens ([`UnitType::tag`]); there is no user-defined string anywhere except
//! the sanitized chat/industry text of the event journal, which is escaped, stripped of
//! control characters and length-bounded (§5.5).
//!
//! # Token accounting
//!
//! [`estimate_tokens`] is a deliberate, dependency-free heuristic (≈4 ASCII characters
//! per token, a non-ASCII character counting triple). It is used for the budget, not for
//! billing: the client also reports the provider's own `usage`, and the driver exposes
//! both ([`crate::driver::LlmStats`]) — the design's "замер стоимости" gate wants the
//! real numbers, the budget wants a cheap local estimate.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use max_core::enums::{unit_flags, PlayMode, UnitOrder, VictoryType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::ResourceKind;
use max_core::observer::events::{AiVisibleEvent, ViewPhaseKind};
use max_core::observer::{PlayerView, ViewEnemyUnit, ViewUnit};
use max_types::enums::UnitType;

use crate::config::PromptSettings;
use crate::tools::{prompt_lines, token_of};

/// Roughly how many characters make one token (English text, no tokenizer dependency).
pub const CHARS_PER_TOKEN: usize = 4;

/// A conservative token estimate of `text` (≥ 1).
pub fn estimate_tokens(text: &str) -> usize {
    let mut units = 0usize;

    for character in text.chars() {
        units += if (character as u32) < 128 { 1 } else { 3 };
    }

    units.div_ceil(CHARS_PER_TOKEN).max(1)
}

/// How the texture is shaped and trimmed (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactOptions {
    /// Maximum estimated input tokens of the texture.
    pub max_input_tokens: usize,
    /// Map detail radius around the own units.
    pub map_window_radius: i16,
    /// Smallest radius the trim ladder may shrink the window to.
    pub min_map_window_radius: i16,
    /// Journal lines of the "recent events" section.
    pub max_event_lines: usize,
}

impl Default for CompactOptions {
    fn default() -> Self {
        Self::from_settings(&PromptSettings::default())
    }
}

impl CompactOptions {
    /// The options of one slot's prompt settings.
    pub fn from_settings(settings: &PromptSettings) -> Self {
        Self {
            max_input_tokens: settings.max_input_tokens,
            map_window_radius: settings.map_window_radius.max(0),
            min_map_window_radius: settings.min_map_window_radius.max(0),
            max_event_lines: settings.max_event_lines,
        }
    }
}

/// One step of the trim ladder, in the priority order of §5.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrimStep {
    /// Oldest journal lines dropped ("сначала события").
    DropOldestEvents,
    /// Distant units dropped ("потом дальние юниты").
    DropDistantUnits,
    /// The map window shrunk ("потом кольца карты").
    ShrinkMapWindow,
}

/// Size of one rendered section, in estimated tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionStat {
    /// Section name as the texture prints it.
    pub name: &'static str,
    /// Estimated tokens of the section (name and body).
    pub tokens: usize,
}

/// What [`PromptCompactor::compact`] measured.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompactStats {
    /// Estimated tokens of the whole texture.
    pub estimated_tokens: usize,
    /// The trim steps that were applied, in order.
    pub trims: Vec<TrimStep>,
    /// The texture is still over the budget after the whole ladder: the caller must not
    /// send it (the driver turns the turn into a `Pass`, §5.3).
    pub over_budget: bool,
    /// Own units rendered / owned.
    pub own_units: usize,
    /// Visible enemies rendered.
    pub visible_units: usize,
    /// Event lines rendered.
    pub event_lines: usize,
    /// Map cells rendered.
    pub map_cells: usize,
    /// Map radius that was actually used.
    pub map_radius: i16,
    /// Per-section token sizes, in the texture order.
    pub sections: Vec<SectionStat>,
}

impl CompactStats {
    /// Tokens of one section.
    pub fn section_tokens(&self, name: &str) -> usize {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .map(|section| section.tokens)
            .unwrap_or(0)
    }
}

/// The texture and its accounting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactPrompt {
    /// The text handed to the model (inside the user message).
    pub texture: String,
    /// Tokens/trims of this texture.
    pub stats: CompactStats,
}

impl CompactPrompt {
    /// `true` when the texture fits the budget and may be sent.
    pub const fn is_sendable(&self) -> bool {
        !self.stats.over_budget
    }
}

/// The state of one render of the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RenderState {
    event_limit: usize,
    unit_limit: usize,
    radius: i16,
}

/// The prompt compactor of one slot (§5.1).
#[derive(Debug, Clone, Default)]
pub struct PromptCompactor {
    options: CompactOptions,
}

impl PromptCompactor {
    /// A compactor with the §5.1 defaults (≈8K input tokens, radius 24, 12 events).
    pub fn new() -> Self {
        Self::default()
    }

    /// A compactor with explicit options.
    pub fn with_options(options: CompactOptions) -> Self {
        Self { options }
    }

    /// The options this compactor uses.
    pub const fn options(&self) -> CompactOptions {
        self.options
    }

    /// Compacts one observation plus the slot's recent events.
    ///
    /// `events` is the per-slot journal (`AiVisibleEvent`, §4.6.2) in `seq` order; only
    /// the newest [`CompactOptions::max_event_lines`] lines are rendered.
    pub fn compact(&self, view: &PlayerView, events: &[AiVisibleEvent]) -> CompactPrompt {
        let own_units = view.own_units.len();
        let event_limit = self.options.max_event_lines.min(events.len());
        let initial = RenderState {
            event_limit,
            unit_limit: usize::MAX,
            radius: self.options.map_window_radius,
        };

        let ladder = render_ladder(initial, own_units, &self.options);
        let mut last: Option<(String, CompactStats)> = None;
        let mut applied: Vec<TrimStep> = Vec::new();
        let mut previous = initial;

        for state in ladder {
            for step in transitions(previous, state) {
                applied.push(step);
            }
            previous = state;

            let (texture, mut stats) = self.render(view, events, state, &applied);
            stats.estimated_tokens = estimate_tokens(&texture);

            if stats.estimated_tokens <= self.options.max_input_tokens {
                stats.over_budget = false;

                return CompactPrompt { texture, stats };
            }

            stats.over_budget = true;
            last = Some((texture, stats));
        }

        // The ladder is exhausted: return the most trimmed texture, flagged so that the
        // caller does not spend tokens on a prompt it cannot afford (§5.3).
        let (texture, mut stats) = last.unwrap_or_else(|| {
            let (texture, mut stats) = self.render(view, events, previous, &applied);
            stats.estimated_tokens = estimate_tokens(&texture);
            stats.over_budget = true;

            (texture, stats)
        });
        stats.over_budget = true;

        CompactPrompt { texture, stats }
    }

    /// Renders one state of the ladder.
    fn render(
        &self,
        view: &PlayerView,
        events: &[AiVisibleEvent],
        state: RenderState,
        trims: &[TrimStep],
    ) -> (String, CompactStats) {
        let mut texture = String::new();
        let mut sections = Vec::new();

        // 1. Header.
        let mut header = String::new();
        self.render_header(view, &mut header);
        sections.push(SectionStat {
            name: "header",
            tokens: estimate_tokens(&header),
        });
        texture.push_str(&header);

        // 2. Map.
        let mut map = String::new();
        let map_cells = self.render_map(view, state.radius, &mut map);
        sections.push(SectionStat {
            name: "map",
            tokens: estimate_tokens(&map),
        });
        texture.push_str(&map);

        // 3. Own units (nearest first when the unit budget trims the list).
        let mut own = String::new();
        let rendered_units = self.render_own_units(view, state.unit_limit, &mut own);
        sections.push(SectionStat {
            name: "own_units",
            tokens: estimate_tokens(&own),
        });
        texture.push_str(&own);

        // 4. Visible enemy.
        let mut enemy = String::new();
        self.render_enemy_units(view, &mut enemy);
        sections.push(SectionStat {
            name: "enemy",
            tokens: estimate_tokens(&enemy),
        });
        texture.push_str(&enemy);

        // 5. Economy.
        let mut economy = String::new();
        self.render_economy(view, &mut economy);
        sections.push(SectionStat {
            name: "economy",
            tokens: estimate_tokens(&economy),
        });
        texture.push_str(&economy);

        // 6. Research.
        let mut research = String::new();
        self.render_research(view, &mut research);
        sections.push(SectionStat {
            name: "research",
            tokens: estimate_tokens(&research),
        });
        texture.push_str(&research);

        // 7. Recent events.
        let mut recent = String::new();
        let event_lines = self.render_events(events, state.event_limit, &mut recent);
        sections.push(SectionStat {
            name: "events",
            tokens: estimate_tokens(&recent),
        });
        texture.push_str(&recent);

        // 8. Available actions (the tool schema, §5.2).
        let mut actions = String::new();
        let _ = writeln!(actions, "## Available actions (tool calls, JSON)");
        let _ = writeln!(actions, "{}", prompt_lines());
        sections.push(SectionStat {
            name: "actions",
            tokens: estimate_tokens(&actions),
        });
        texture.push_str(&actions);

        let stats = CompactStats {
            estimated_tokens: 0,
            trims: trims.to_vec(),
            over_budget: false,
            own_units: rendered_units,
            visible_units: view.visible_units.len(),
            event_lines,
            map_cells,
            map_radius: state.radius,
            sections,
        };

        (texture, stats)
    }

    fn render_header(&self, view: &PlayerView, out: &mut String) {
        let phase = ViewPhaseKind::of_view(view);
        let turns_left = view.phase.victory_limit - view.phase.turn_counter;

        let _ = writeln!(
            out,
            "# M.A.X. — turn {} ({}, mode {}), team {}, phase {:?}, victory: {} ({} left)",
            view.phase.turn_counter,
            play_mode_name(view.phase.play_mode),
            if view.phase.play_mode == PlayMode::SimultaneousMoves {
                "RT"
            } else {
                "TB"
            },
            slot_label(view.observer),
            phase,
            victory_name(view.phase.victory_type),
            turns_left.max(0),
        );
    }

    /// Renders the map section; returns the number of rendered cells.
    fn render_map(&self, view: &PlayerView, radius: i16, out: &mut String) -> usize {
        let center = own_centroid(view);
        let (x0, y0, x1, y1) = window(center, radius);

        let _ = writeln!(
            out,
            "## Map ({MAP_WIDTH}x{MAP_HEIGHT}, window x{x0}..{x1} y{y0}..{y1})"
        );
        let _ = writeln!(
            out,
            "legend: surface RLE rows '/', run 'count:hex' (surface byte); res[kind]=x,y=amount (explored only)"
        );

        let mut census: BTreeMap<u8, usize> = BTreeMap::new();
        for byte in &view.map.surface {
            *census.entry(*byte).or_default() += 1;
        }
        let census = census
            .iter()
            .map(|(byte, count)| format!("{byte:x}={count}"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(out, "surface={census}");

        let width = view.map.width.max(0) as usize;
        let height = view.map.height.max(0) as usize;
        let mut cells = 0usize;
        let mut rows = Vec::new();

        for y in y0..=y1 {
            if y < 0 || usize::from(y as u16) >= height {
                continue;
            }

            let mut row = String::new();
            let mut run_byte: Option<u8> = None;
            let mut run_len = 0usize;

            for x in x0..=x1 {
                if x < 0 || usize::from(x as u16) >= width {
                    continue;
                }

                let index = usize::from(y as u16) * width + usize::from(x as u16);
                let Some(byte) = view.map.surface.get(index).copied() else {
                    continue;
                };

                cells += 1;

                match run_byte {
                    Some(current) if current == byte => run_len += 1,
                    Some(current) => {
                        let _ = write!(row, "{run_len}:{current:x} ");
                        run_byte = Some(byte);
                        run_len = 1;
                    }
                    None => {
                        run_byte = Some(byte);
                        run_len = 1;
                    }
                }
            }

            if let Some(current) = run_byte {
                let _ = write!(row, "{run_len}:{current:x}");
            }

            rows.push(row);
        }

        let _ = writeln!(out, "{}", rows.join("/"));

        // Visible resources, grouped by kind, nearest first, capped per kind.
        let mut by_kind: BTreeMap<&'static str, Vec<(i32, Point, u8)>> = BTreeMap::new();

        for resource in &view.map.resources {
            let cell = Point::new(resource.x, resource.y);
            let distance = chebyshev(center, cell);
            by_kind
                .entry(resource_kind_name(resource.kind))
                .or_default()
                .push((distance, cell, resource.amount));
        }

        for (kind, mut cells_of_kind) in by_kind {
            cells_of_kind
                .sort_by_key(|(distance, cell, amount)| (*distance, cell.x, cell.y, *amount));

            let listed = cells_of_kind
                .iter()
                .take(MAX_RESOURCES_PER_KIND)
                .map(|(_, cell, amount)| format!("{},{}={amount}", cell.x, cell.y))
                .collect::<Vec<_>>()
                .join(" ");
            let more = cells_of_kind.len().saturating_sub(MAX_RESOURCES_PER_KIND);

            if more > 0 {
                let _ = writeln!(out, "res[{kind}]={listed} (+{more} farther)");
            } else {
                let _ = writeln!(out, "res[{kind}]={listed}");
            }
        }

        cells
    }

    /// Renders the own units; returns how many were rendered.
    fn render_own_units(&self, view: &PlayerView, limit: usize, out: &mut String) -> usize {
        let _ = writeln!(out, "## Own units ({})", view.own_units.len());
        let _ = writeln!(
            out,
            "u<ID> TYPE @x,y hp=… spd=…/… ammo=… ord=ORDER:STATE to=x,y pathSteps=n cargo=… par=… cplx=… mine=raw/fuel/gold/total build=type:n research=topic"
        );

        let units = nearest_units(view, limit);

        for unit in &units {
            let _ = writeln!(out, "{}", own_unit_line(unit));
        }

        if units.len() < view.own_units.len() {
            let _ = writeln!(
                out,
                "(+{} farther units omitted by the token budget)",
                view.own_units.len() - units.len()
            );
        }

        units.len()
    }

    fn render_enemy_units(&self, view: &PlayerView, out: &mut String) {
        let _ = writeln!(out, "## Visible enemy ({})", view.visible_units.len());
        let _ = writeln!(
            out,
            "e<ID> TYPE team=… @x,y spotted=0|1 hp=… ord=… (fog of war only)"
        );

        for enemy in &view.visible_units {
            let _ = writeln!(out, "{}", enemy_unit_line(enemy));
        }
    }

    fn render_economy(&self, view: &PlayerView, out: &mut String) {
        let economy = &view.economy;

        let _ = writeln!(out, "## Economy");
        let _ = writeln!(
            out,
            "gold={} points={} objects={} upgradeGold={} clan={:?}",
            economy.gold,
            economy.team_points,
            economy.number_of_objects_created,
            economy.stats_gold_spent_on_upgrades,
            economy.team_clan,
        );

        for complex in &economy.complexes {
            let _ = writeln!(
                out,
                "complex {}: raw={} fuel={} gold={} power={} workers={} buildings={}",
                complex.id,
                complex.raw,
                complex.fuel,
                complex.gold,
                complex.power,
                complex.workers,
                complex.buildings,
            );
        }

        // Losses only: `team_unit_counters` is the next production ordinal of each type
        // (it starts at 1 for all 93 types), not a count of live units — printing it
        // would mislead the model, so it stays out of the prompt.
        let losses = non_zero_counters(&economy.casualties);
        if !losses.is_empty() {
            let _ = writeln!(out, "lost: {losses}");
        }
    }

    fn render_research(&self, view: &PlayerView, out: &mut String) {
        let _ = writeln!(out, "## Research (topic level turns alloc)");

        let mut any = false;

        for (index, topic) in view.economy.research.iter().enumerate() {
            if topic.research_level == 0 && topic.allocation == 0 && topic.turns_to_complete == 0 {
                continue;
            }

            any = true;
            let _ = writeln!(
                out,
                "{index}:{} level={} turns={} alloc={}",
                research_topic_name(index),
                topic.research_level,
                topic.turns_remaining(),
                topic.allocation,
            );
        }

        if !any {
            let _ = writeln!(out, "none");
        }
    }

    /// Renders the newest `limit` events; returns how many were rendered.
    fn render_events(&self, events: &[AiVisibleEvent], limit: usize, out: &mut String) -> usize {
        let _ = writeln!(out, "## Recent events (newest last)");

        if limit == 0 || events.is_empty() {
            let _ = writeln!(out, "none");

            return 0;
        }

        let start = events.len().saturating_sub(limit);

        for event in &events[start..] {
            let _ = writeln!(out, "{}", event_line(event));
        }

        events.len() - start
    }
}

/// How many resource cells of one kind the map section lists (§5.1 budget).
pub const MAX_RESOURCES_PER_KIND: usize = 24;
/// How many non-zero counter entries the economy section lists.
pub const MAX_COUNTER_ENTRIES: usize = 12;

/// The ladder of render states, from the full texture to the most trimmed one.
fn render_ladder(
    initial: RenderState,
    own_units: usize,
    options: &CompactOptions,
) -> Vec<RenderState> {
    let mut states = vec![initial];
    let push = |states: &mut Vec<RenderState>, state: RenderState| {
        if states.last() != Some(&state) {
            states.push(state);
        }
    };

    // 1. Events first (§5.1).
    let mut state = initial;
    state.event_limit /= 2;
    push(&mut states, state);
    state.event_limit = 0;
    push(&mut states, state);

    // 2. Then the distant units.
    for limit in [16usize, 8, 4] {
        let mut state = state;
        state.unit_limit = state.unit_limit.min(limit).min(own_units.max(1));
        push(&mut states, state);
    }

    // 3. Then the rings of the map.
    let mut state = state;
    state.radius = (state.radius / 2).max(options.min_map_window_radius);
    push(&mut states, state);
    state.radius = options.min_map_window_radius;
    push(&mut states, state);

    states
}

/// Which trim steps turn `from` into `to` (at most one, by construction).
fn transitions(from: RenderState, to: RenderState) -> Vec<TrimStep> {
    if to.event_limit < from.event_limit {
        return vec![TrimStep::DropOldestEvents];
    }

    if to.unit_limit < from.unit_limit {
        return vec![TrimStep::DropDistantUnits];
    }

    if to.radius < from.radius {
        return vec![TrimStep::ShrinkMapWindow];
    }

    Vec::new()
}

/// The cell around which the map window is centred: the own-army centroid, else the map
/// centre (a slot with no units still needs the battlefield).
fn own_centroid(view: &PlayerView) -> Point {
    if view.own_units.is_empty() {
        return Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2);
    }

    let mut x = 0i64;
    let mut y = 0i64;

    for unit in &view.own_units {
        x += i64::from(unit.grid.x);
        y += i64::from(unit.grid.y);
    }

    let count = i64::try_from(view.own_units.len()).unwrap_or(1).max(1);

    Point::new((x / count) as i16, (y / count) as i16)
}

/// The clipped window `(x0, y0, x1, y1)` of the map detail.
fn window(center: Point, radius: i16) -> (i16, i16, i16, i16) {
    let radius = radius.max(0);

    (
        (center.x - radius).max(0),
        (center.y - radius).max(0),
        (center.x + radius).min(MAP_WIDTH - 1),
        (center.y + radius).min(MAP_HEIGHT - 1),
    )
}

/// The units nearest to the own centroid first, ties by id (deterministic).
fn nearest_units(view: &PlayerView, limit: usize) -> Vec<&ViewUnit> {
    if limit >= view.own_units.len() {
        return view.own_units.iter().collect();
    }

    let center = own_centroid(view);
    let mut units: Vec<&ViewUnit> = view.own_units.iter().collect();
    units.sort_by_key(|unit| (chebyshev(center, unit.grid), unit.id));
    units.truncate(limit);
    units.sort_by_key(|unit| unit.id);

    units
}

fn chebyshev(a: Point, b: Point) -> i32 {
    let dx = i32::from(a.x) - i32::from(b.x);
    let dy = i32::from(a.y) - i32::from(b.y);

    dx.abs().max(dy.abs())
}

fn play_mode_name(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::TurnBased => "turn-based",
        PlayMode::SimultaneousMoves => "real-time",
        PlayMode::Unknown => "unknown",
    }
}

fn victory_name(victory: VictoryType) -> &'static str {
    match victory {
        VictoryType::Duration => "duration",
        VictoryType::Score => "score",
    }
}

fn slot_label(slot: max_core::team::TeamId) -> String {
    crate::config::slot_name(slot)
        .map(str::to_string)
        .unwrap_or_else(|| format!("TEAM{}", slot.0))
}

fn resource_kind_name(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Raw => "raw",
        ResourceKind::Fuel => "fuel",
        ResourceKind::Gold => "gold",
    }
}

/// Research topic names in `RESEARCH_TOPIC_*` order (the `UnitValues` attributes).
pub const RESEARCH_TOPIC_NAMES: [&str; 8] = [
    "attack", "shots", "range", "armor", "hits", "speed", "scan", "cost",
];

fn research_topic_name(index: usize) -> &'static str {
    RESEARCH_TOPIC_NAMES
        .get(index)
        .copied()
        .unwrap_or("unknown")
}

/// `TANK:2 CONSTRCT:1` — non-zero entries only, capped.
fn non_zero_counters(counters: &[u32]) -> String {
    let mut entries: Vec<String> = Vec::new();

    for (index, count) in counters.iter().enumerate() {
        if *count == 0 {
            continue;
        }

        if entries.len() >= MAX_COUNTER_ENTRIES {
            let more = counters
                .iter()
                .skip(index)
                .filter(|count| **count > 0)
                .count();
            entries.push(format!("+{more}"));

            break;
        }

        let token = UnitType::ALL
            .get(index)
            .map(|unit_type| token_of(*unit_type).to_string())
            .unwrap_or_else(|| format!("#{index}"));
        entries.push(format!("{token}:{count}"));
    }

    entries.join(" ")
}

fn order_name(order: UnitOrder) -> String {
    format!("{order:?}").to_uppercase()
}

fn own_unit_line(unit: &ViewUnit) -> String {
    let mut line = format!(
        "u{} {} @{},{} hp={} spd={}/{} ammo={} ord={:?}:{:?}",
        unit.id,
        token_of(unit.unit_type),
        unit.grid.x,
        unit.grid.y,
        unit.hits,
        unit.speed,
        unit.group_speed,
        unit.ammo,
        unit.orders,
        unit.state,
    );

    let _ = write!(line, " to={},{}", unit.move_to.x, unit.move_to.y);

    if !unit.path_steps.is_empty() {
        let _ = write!(line, " pathSteps={}", unit.path_steps.len());
    }

    if unit.storage != 0 || unit.transfer_cargo != 0 {
        let _ = write!(line, " cargo={}/{}", unit.storage, unit.transfer_cargo);
    }

    if let Some(parent) = unit.parent_unit {
        let _ = write!(line, " par={parent}");
    }

    if let Some(complex) = unit.complex {
        let _ = write!(line, " cplx={complex}");
    }

    if unit.total_mining != 0 {
        let _ = write!(
            line,
            " mine={}/{}/{}/{}",
            unit.raw_mining, unit.fuel_mining, unit.gold_mining, unit.total_mining
        );
    }

    if !unit.build_list.is_empty() || unit.build_time != 0 {
        let queue = unit
            .build_list
            .iter()
            .map(|unit_type| token_of(*unit_type))
            .collect::<Vec<_>>()
            .join(",");
        let _ = write!(line, " build=[{queue}] t={}", unit.build_time);
    }

    if unit.orders == UnitOrder::Build && unit.repeat_build {
        let _ = write!(line, " repeat");
    }

    if unit.research_topic as usize != 0 {
        let _ = write!(
            line,
            " research={}",
            research_topic_name(unit.research_topic as usize)
        );
    }

    if unit.disabled_turns_remaining != 0 {
        let _ = write!(line, " disabled={}", unit.disabled_turns_remaining);
    }

    if unit.flags & unit_flags::STATIONARY != 0 {
        let _ = write!(line, " static");
    }

    if unit.in_transit {
        let _ = write!(line, " transit");
    }

    line
}

fn enemy_unit_line(enemy: &ViewEnemyUnit) -> String {
    let mut line = format!(
        "e{} {} team={} @{},{} spotted={}",
        enemy.id,
        token_of(enemy.unit_type),
        slot_label(enemy.team),
        enemy.grid.x,
        enemy.grid.y,
        u8::from(enemy.spotted),
    );

    if let Some(hits) = enemy.hits {
        let _ = write!(line, " hp={hits}");
    }

    if let Some(order) = enemy.orders {
        let _ = write!(line, " ord={}", order_name(order));
    }

    line
}

/// One journal line: `seq kind payload` (§5.1 "recent events").
///
/// The line is one line: strings are sanitized and control characters never survive
/// into the prompt (§5.5), whatever the chat or the HUD message contained.
pub fn event_line(event: &AiVisibleEvent) -> String {
    match event {
        AiVisibleEvent::Phase {
            seq,
            phase,
            turn_counter,
            active_turn_team,
        } => format!(
            "{seq} phase {:?} turn={turn_counter} active={}",
            phase,
            slot_label(*active_turn_team)
        ),
        AiVisibleEvent::EnemySpotted {
            seq,
            unit,
            unit_type,
            team,
            grid,
            hits,
            order,
        } => format!(
            "{seq} enemySpotted e{} {} team={} @{},{} hp={} ord={}",
            unit.0,
            token_of(*unit_type),
            slot_label(*team),
            grid.x,
            grid.y,
            hits.map(|hits| hits.to_string())
                .unwrap_or_else(|| "?".to_string()),
            order.map(order_name).unwrap_or_else(|| "?".to_string()),
        ),
        AiVisibleEvent::EnemyLost {
            seq,
            unit,
            unit_type,
            grid,
        } => format!(
            "{seq} enemyLost e{} {} last=@{},{}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::UnitAttacked {
            seq,
            unit,
            unit_type,
            grid,
            hits,
            damage,
        } => format!(
            "{seq} unitAttacked u{} {} @{},{} hp={} dmg={damage}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y,
            hits
        ),
        AiVisibleEvent::UnitDestroyed {
            seq,
            unit,
            unit_type,
            grid,
        } => format!(
            "{seq} unitDestroyed u{} {} @{},{}",
            unit.0,
            token_of(*unit_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::Sabotage {
            seq,
            unit,
            unit_type,
            captured,
            turns,
        } => format!(
            "{seq} sabotage u{} {} captured={} turns={turns}",
            unit.0,
            token_of(*unit_type),
            u8::from(*captured)
        ),
        AiVisibleEvent::Production {
            seq,
            spawned,
            unit_type,
            builder,
            kind,
        } => format!(
            "{seq} production u{} {} builder={} kind={:?}",
            spawned.0,
            token_of(*unit_type),
            builder
                .map(|builder| builder.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            kind
        ),
        AiVisibleEvent::Research { seq, topic, level } => format!(
            "{seq} research {} level={level}",
            research_topic_name(*topic as usize)
        ),
        AiVisibleEvent::Industry {
            seq,
            complex,
            message,
        } => format!(
            "{seq} industry c{complex} '{}'",
            neutralise(message, MAX_EVENT_TEXT_CHARS)
        ),
        AiVisibleEvent::MinefieldSpotted {
            seq,
            grid,
            mine_type,
        } => format!(
            "{seq} minefield {} @{},{}",
            token_of(*mine_type),
            grid.x,
            grid.y
        ),
        AiVisibleEvent::Chat { seq, team, text } => format!(
            "{seq} chat {} '{}'",
            slot_label(*team),
            neutralise(text, MAX_EVENT_TEXT_CHARS)
        ),
        AiVisibleEvent::OrderRejected {
            seq,
            kind,
            unit,
            reason,
        } => format!(
            "{seq} orderRejected {kind:?} unit={} reason={}",
            unit.map(|unit| unit.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            reason.as_str()
        ),
        AiVisibleEvent::AttackAggregate {
            seq,
            enemy,
            unit_type,
            attacks,
            window_ticks,
            ..
        } => format!(
            "{seq} attackAggregate e{} {} attacks={attacks} window={window_ticks}",
            enemy.0,
            token_of(*unit_type)
        ),
        AiVisibleEvent::ResourceOpenAggregate {
            seq,
            grid,
            kind,
            amount,
            opened_seq,
        } => format!(
            "{seq} resourceOpened {} @{},{} amount={amount} at={opened_seq}",
            resource_kind_name(*kind),
            grid.x,
            grid.y
        ),
    }
}

/// Longest free-form string the prompt carries from the game (chat/industry).
pub const MAX_EVENT_TEXT_CHARS: usize = 60;

/// Keeps printable ASCII, drops control characters, collapses the rest and bounds the
/// length — the prompt-injection/control-escape guard of §5.5.
pub fn neutralise(text: &str, limit: usize) -> String {
    let mut out = String::with_capacity(text.len().min(limit));

    for character in text.chars() {
        if out.chars().count() >= limit {
            break;
        }

        if character.is_ascii_graphic() || character == ' ' {
            out.push(character);
        } else if !character.is_control() {
            out.push('?');
        }
    }

    out
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
