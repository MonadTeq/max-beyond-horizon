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
}

/// How many resource cells of one kind the map section lists (§5.1 budget).
pub const MAX_RESOURCES_PER_KIND: usize = 24;
/// How many non-zero counter entries the economy section lists.
pub const MAX_COUNTER_ENTRIES: usize = 12;

/// Longest free-form string the prompt carries from the game (chat/industry).
pub const MAX_EVENT_TEXT_CHARS: usize = 60;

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

// The `prompt` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::prompt::*` paths are unchanged.
mod compaction;
mod events;
mod render;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::events::event_line;
pub use self::events::neutralise;

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
