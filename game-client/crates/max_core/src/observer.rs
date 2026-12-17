//! Observation: the `PlayerView` projection a driver (or any external order
//! source) is allowed to see.
//!
//! Oracle/design: `docs/architecture/ai-plugin-design.md` §4.2 (decision
//! D4, owner decisions 2026-12-01 in §9.0). [`PlayerView`] is a **pure projection**
//! of [`StateRef`]: serializable (serde), read-only, and limited to what the player
//! of one slot can see in the game itself.
//!
//! # What the view is
//!
//! * the phase block (`game_state`, `turn_counter`, `play_mode`,
//!   `active_turn_team`, victory/mission settings) — the turn timer is **not**
//!   here: it is a host setting (`settings["endturn"]`), not simulation state
//!   (N9: the core has no clock);
//! * the map surface (the terrain is known to every player, as the original
//!   draws it) and the **resources visible to the observer's team**
//!   (`ResourceMapEntry::is_visible_to`);
//! * the observer's own units with the full simulation (`S`) projection — orders,
//!   route, cargo, build queue, mining allocation, combat state;
//! * other teams' units **only where `UnitInfo::visible_to_team[team]`** (fog of
//!   war, gate G3), with what the game shows about them: type, cell, and — once
//!   the unit is spotted — hits and order;
//! * the observer's own economy: gold, complexes, research topics, team counters.
//!
//! # What the view never contains (§4.2)
//!
//! `AiState` of the built-in AI (tasks, weight tables, heat maps, `info_map`),
//! the simulation `Randomizer`, other teams' `TeamUnits`/research, and every UI
//! (`U`) field of `state-model.md` §6.4. A driver cannot ask for them: the type
//! does not have the fields.
//!
//! # Modes
//!
//! [`Visibility::FogOfWar`] is the default and the only mode available in a
//! release build. [`Visibility::Full`] (all units, all resources) exists **only
//! under the `dev-unfair-observer` cargo feature** (owner decision 2026-12-01:
//! dev/debug/training only, marked "the AI sees everything" in the UI), so
//! [`PlayerView::observe`] returns [`ObserveError::UnfairModeUnavailable`] in a
//! build without it (gate G5).
//!
//! # Leak-free by construction
//!
//! The projection is built from [`StateRef`], which is a read-only borrow: the
//! view cannot mutate the simulation, and `observe` is not a state version (it
//! does not touch `seq`), so taking a view cannot shift the snapshot/CRC (N2).

use serde::{Deserialize, Serialize};

use crate::classification::UnitTypeClassify;
use crate::enums::TeamClan;
use crate::enums::{GameStateType, PlayMode, UnitOrder, UnitOrderState};
use crate::geo::Point;
use crate::map::ResourceKind;
use crate::team::{Complex, ResearchTopicInfo, TeamId};
use crate::unit::UnitId;
use crate::unit_values::UnitValues;
use crate::universe::StateRef;
use max_types::enums::{ResearchTopic, UnitType, RESEARCH_TOPIC_COUNT};
use max_types::victory::MissionCategory;

pub mod events;

pub use events::{
    filter_for_ai, ticks_for_millis, AiEventFilterReport, AiEventStream, AiVisibleEvent,
    AiVisibleEventKind, DroppedAiEvent, OrderRejectReason, ViewAttackHistory, ViewEnemyComposition,
    ViewHistory, ViewPhaseKind, ViewResourceHistory, AI_EVENT_SCHEMA_VERSION,
    DEFAULT_HISTORY_WINDOW_TICKS, DEFAULT_WATCHDOG_MILLIS,
};

/// Version of the [`PlayerView`] schema (`DriverApiVersion` companion, N10).
///
/// Bumped whenever a field is removed or its meaning changes; additive fields do
/// not bump it (serde ignores unknown fields in a consumer).
///
/// `2`: the unit lists carry [`ObjectKind::Unit`](crate::classification::ObjectKind)
/// objects only — effects (rubble, explosions, projectiles, trails), decorations and
/// plot props are not projected as units.
pub const PLAYER_VIEW_VERSION: u16 = 2;

/// Cargo feature that unlocks the unfair [`Visibility::Full`] mode.
pub const DEV_UNFAIR_OBSERVER_FEATURE: &str = "dev-unfair-observer";

/// Whether this build carries the dev-only [`Visibility::Full`] mode.
///
/// `false` in every release build (gate G5); the mode is compiled in only with
/// `--features dev-unfair-observer`.
pub const fn full_visibility_available() -> bool {
    cfg!(feature = "dev-unfair-observer")
}

/// Observation mode (decision D4, `ai-plugin-design.md` §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum Visibility {
    /// Honest projection: exactly what the human player of the slot sees.
    #[default]
    FogOfWar,
    /// No fog of war — **dev builds only** (unfair AI, debugging, training).
    Full,
}

/// Why a [`PlayerView`] could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserveError {
    /// The dev-only [`Visibility::Full`] mode was asked of a release build.
    UnfairModeUnavailable,
    /// The observer is not one of the four playable teams
    /// (`PLAYER_TEAM_MAX`, C++ `Remote_IsValidTeamIndex`).
    UnknownTeam,
}

impl std::fmt::Display for ObserveError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnfairModeUnavailable => formatter
                .write_str("Full visibility is a dev-only mode (build with `dev-unfair-observer`)"),
            Self::UnknownTeam => formatter.write_str("observer is not a playable team"),
        }
    }
}

impl std::error::Error for ObserveError {}

/// The observer's turn/phase facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewPhase {
    /// `GameManager_GameState`.
    pub game_state: GameStateType,
    /// `GameManager_TurnCounter`.
    pub turn_counter: i32,
    /// `GameManager_PlayMode` (turn based / simultaneous moves).
    pub play_mode: PlayMode,
    /// `GameManager_ActiveTurnTeam`.
    pub active_turn_team: TeamId,
    /// `ini_setting_victory_type`.
    pub victory_type: crate::enums::VictoryType,
    /// `ini_setting_victory_limit`.
    pub victory_limit: i32,
    /// Mission category (`MISSION_CATEGORY_*`).
    pub mission_category: MissionCategory,
}

/// A resource cell the observer's team has explored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewResource {
    /// Cell X.
    pub x: i16,
    /// Cell Y.
    pub y: i16,
    /// Resource kind (`Raw`/`Fuel`/`Gold`).
    pub kind: ResourceKind,
    /// Amount level (`ResourceMapEntry::amount`, 0..=31).
    pub amount: u8,
}

/// The observer's map: terrain everywhere, resources only where explored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewMap {
    /// Map width in cells (`MAP_WIDTH`).
    pub width: i16,
    /// Map height in cells (`MAP_HEIGHT`).
    pub height: i16,
    /// `SurfaceMap::to_bytes` row-major (`MAP_WIDTH * MAP_HEIGHT` bytes).
    ///
    /// Terrain is not fogged: the original draws the whole 112×112 map, so the
    /// projection carries it as is. Only units and resource cells are hidden.
    pub surface: Vec<u8>,
    /// Resource cells visible to the observer, row-major.
    pub resources: Vec<ViewResource>,
}

/// One of the observer's own units — the full simulation (`S`) projection.
///
/// Field set (`state-model.md` §3.9, `ai-plugin-design.md` §4.2): identity, position,
/// order machine, route, cargo, construction queue, combat state and the part of the
/// structure that orders and production depend on. The UI (`U`) fields are absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewUnit {
    /// Unit id.
    pub id: u16,
    /// Unit type (canonical type, never the user-defined name).
    pub unit_type: UnitType,
    /// Owning team (always the observer in this list).
    pub team: TeamId,
    /// `unit_id` — the type sequence number within the team.
    pub unit_id: u8,
    /// Cell.
    pub grid: Point,
    /// Pixel position X (the simulation steps it).
    pub x: u16,
    /// Pixel position Y.
    pub y: u16,
    /// Hull angle 0..7.
    pub angle: u8,
    /// Unit flags (`unit_flags::*`): the classification source.
    pub flags: u32,
    /// Hits (hp).
    pub hits: u16,
    /// Speed left this turn.
    pub speed: u16,
    /// Group speed.
    pub group_speed: u16,
    /// Shots left this turn.
    pub shots: u8,
    /// Move and fire.
    pub move_and_fire: u8,
    /// Ammo.
    pub ammo: u8,
    /// Cargo/experience container (`storage`).
    pub storage: i16,
    /// Experience.
    pub experience: i16,
    /// Transferable cargo (`transfer_cargo` — part of the order payload, `P3`).
    pub transfer_cargo: i16,
    /// Stealth dice roll (`stealth_dice_roll` — part of the order payload, `P3`).
    pub stealth_dice_roll: u8,
    /// Current order.
    pub orders: UnitOrder,
    /// Current order state.
    pub state: UnitOrderState,
    /// Deferred order (restored when the current one finishes).
    pub prior_orders: UnitOrder,
    /// Deferred order state.
    pub prior_state: UnitOrderState,
    /// Target cell (`move_to`).
    pub move_to: Point,
    /// Fire target cell.
    pub fire_on: Point,
    /// Current enemy target.
    pub enemy_unit: Option<u16>,
    /// Parent unit (factory/transport).
    pub parent_unit: Option<u16>,
    /// Complex the unit belongs to.
    pub complex: Option<i16>,
    /// Route end cell, if a route is installed.
    pub path_end: Option<Point>,
    /// Remaining route steps, if a route is installed.
    pub path_steps: Vec<Point>,
    /// Construction progress (`build_time`).
    pub build_time: u8,
    /// Construction speed (`build_rate`).
    pub build_rate: u16,
    /// Factory build queue.
    pub build_list: Vec<UnitType>,
    /// Repeat build.
    pub repeat_build: bool,
    /// Total mining allocation.
    pub total_mining: u8,
    /// Raw material mining allocation.
    pub raw_mining: u8,
    /// Fuel mining allocation.
    pub fuel_mining: u8,
    /// Gold mining allocation.
    pub gold_mining: u8,
    /// Research topic the building works on.
    pub research_topic: ResearchTopic,
    /// Movement counter of this turn.
    pub moved: u8,
    /// Damaged this turn.
    pub damaged_this_turn: bool,
    /// Return fire disabled.
    pub disabled_reaction_fire: bool,
    /// Auto survey.
    pub auto_survey: bool,
    /// Stealth/mine laying state.
    pub laying_state: u8,
    /// Turns the unit stays disabled by a sabotage action
    /// (`UnitInfo::disabled_turns_remaining`) — the player-visible "disabled N turns"
    /// of the HUD; the event stream derives a `Sabotage` disable from it (§4.6.2).
    pub disabled_turns_remaining: u8,
    /// Resource connectors of a building.
    pub connectors: u16,
    /// In transit between cells.
    pub in_transit: bool,
}

impl ViewUnit {
    /// Projects one own unit into the driver-visible shape.
    fn from_unit(unit: &crate::unit::UnitInfo, data: crate::game::OrderData) -> Self {
        let (path_end, path_steps) = match &unit.path {
            None => (None, Vec::new()),
            Some(crate::unit::UnitPath::Ground(path)) => (
                Some(Point::new(path.end_x, path.end_y)),
                path.steps
                    .iter()
                    .map(|step| Point::new(i16::from(step.x), i16::from(step.y)))
                    .collect(),
            ),
            Some(crate::unit::UnitPath::Air(path)) => {
                (Some(Point::new(path.end_x, path.end_y)), Vec::new())
            }
            Some(crate::unit::UnitPath::Builder(path)) => (
                Some(Point::new(path.direction_x, path.direction_y)),
                Vec::new(),
            ),
        };

        Self {
            id: unit.id.0,
            unit_type: unit.unit_type,
            team: unit.team,
            unit_id: unit.unit_id,
            grid: unit.grid,
            x: unit.x,
            y: unit.y,
            angle: unit.angle,
            flags: unit.flags,
            hits: unit.hits,
            speed: unit.speed,
            group_speed: unit.group_speed,
            shots: unit.shots,
            move_and_fire: unit.move_and_fire,
            ammo: unit.ammo,
            storage: unit.storage,
            experience: unit.experience,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
            orders: unit.orders,
            state: unit.state,
            prior_orders: unit.prior_orders,
            prior_state: unit.prior_state,
            move_to: data.move_to,
            fire_on: data.fire_on,
            enemy_unit: unit.enemy_unit.map(|id| id.0),
            parent_unit: unit.parent_unit.map(|id| id.0),
            complex: unit.complex.map(|id| id.0),
            path_end,
            path_steps,
            build_time: unit.build_time,
            build_rate: unit.build_rate,
            build_list: unit.build_list.clone(),
            repeat_build: unit.repeat_build,
            total_mining: unit.total_mining,
            raw_mining: unit.raw_mining,
            fuel_mining: unit.fuel_mining,
            gold_mining: unit.gold_mining,
            research_topic: unit.research_topic,
            moved: unit.moved,
            damaged_this_turn: unit.damaged_this_turn,
            disabled_reaction_fire: unit.disabled_reaction_fire,
            auto_survey: unit.auto_survey,
            laying_state: unit.laying_state,
            disabled_turns_remaining: unit.disabled_turns_remaining,
            connectors: unit.connectors,
            in_transit: unit.in_transit,
        }
    }
}

/// Another team's unit as the game shows it (fog of war).
///
/// Only units with `UnitInfo::visible_to_team[team]` reach this list (gate G3). Hits
/// and the current order are carried only once the unit is **spotted**
/// (`UnitInfo::spotted_by_team`): the original draws the hit bar and the order icon
/// of a scanned enemy, not of a merely visible one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewEnemyUnit {
    /// Unit id.
    pub id: u16,
    /// Unit type.
    pub unit_type: UnitType,
    /// Owning team.
    pub team: TeamId,
    /// Cell.
    pub grid: Point,
    /// Spotted by the observer's team (`spotted_by_team`) — hits/order available.
    pub spotted: bool,
    /// Hits, only when [`Self::spotted`].
    pub hits: Option<u16>,
    /// Current order, only when [`Self::spotted`].
    pub orders: Option<UnitOrder>,
}

/// The observer's own economy (`TeamUnits` + `TeamInfo` of one team).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewEconomy {
    /// `TeamUnits::gold`.
    pub gold: u32,
    /// The team's **base** unit attributes (`TeamUnits::base_values`, clan-adjusted).
    ///
    /// Cycle 5: the upgrade screen (`upgradecontrol.cpp`) shows the player the current
    /// value of the team's own unit types and derives the purchase step from the base
    /// value, so both tables are part of the player-visible projection. Only the
    /// observer's own team is projected; packet 10 (`UpgradeUnitType`) needs exactly
    /// this data, and without it a driver cannot buy an attribute upgrade honestly.
    pub base_values: Vec<UnitValues>,
    /// The team's **current** unit attributes (`TeamUnits::current_values`, after
    /// research and purchased upgrades). See [`Self::base_values`].
    pub current_values: Vec<UnitValues>,
    /// Team complexes (raw/fuel/gold/power/workers/buildings), ascending id.
    pub complexes: Vec<Complex>,
    /// Research topics in `RESEARCH_TOPIC_*` order.
    pub research: Vec<ResearchTopicInfo>,
    /// `CTInfo::team_points`.
    pub team_points: u32,
    /// `CTInfo::number_of_objects_created`.
    pub number_of_objects_created: u16,
    /// `CTInfo::stats_gold_spent_on_upgrades`.
    pub stats_gold_spent_on_upgrades: u32,
    /// Per-unit-type counters (`CTInfo::team_unit_counters`), `UNIT_COUNT` entries.
    pub team_unit_counters: Vec<u32>,
    /// Per-unit-type casualties (`CTInfo::casualties`), `UNIT_COUNT` entries.
    pub casualties: Vec<u32>,
    /// Score graph of the match (`CTInfo::score_graph`).
    pub score_graph: Vec<i16>,
    /// Team clan.
    pub team_clan: TeamClan,
}

/// The observation of one slot — the only input a `PlayerDriver` gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    /// Schema version ([`PLAYER_VIEW_VERSION`]).
    pub version: u16,
    /// The observing team.
    pub observer: TeamId,
    /// The mode the view was built with.
    pub visibility: Visibility,
    /// Phase/turn facts.
    pub phase: ViewPhase,
    /// Map (terrain + visible resources).
    pub map: ViewMap,
    /// The observer's own units, ascending id (canonical order).
    ///
    /// Only [`ObjectKind::Unit`](crate::classification::ObjectKind::Unit) objects:
    /// effects (projectiles, explosions, rubble, trails), decorations/build sites and
    /// plot props are non-units and never appear here (`object-classifier.md`,
    /// "Non-units").
    pub own_units: Vec<ViewUnit>,
    /// Other teams' units visible to the observer, ascending id.
    ///
    /// Same unit filter as [`Self::own_units`]: an enemy rubble, explosion, slab, tape,
    /// cone or plot prop is not a unit and never appears in the target list.
    pub visible_units: Vec<ViewEnemyUnit>,
    /// The observer's economy.
    pub economy: ViewEconomy,
    /// Aggregated visible history of the slot (§4.6.4 item 3).
    ///
    /// Empty in a plain [`PlayerView::observe`]; [`AiEventStream::with_history`] fills
    /// it, and the host sends that form as the **resync** observation after an event
    /// overflow — the owner decision of 2026-12-02 requires the resync snapshot to
    /// carry the aggregated history of a window at least as long as the watchdog.
    /// Additive (N10): a consumer that does not need it reads an empty history.
    #[serde(default)]
    pub history: ViewHistory,
}

impl PlayerView {
    /// Builds the projection of `team`'s slot.
    ///
    /// * `FogOfWar` (default, release builds) — the honest view: own units in full,
    ///   other teams only where `visible_to_team`, resources only where
    ///   `ResourceMapEntry::is_visible_to`;
    /// * `Full` — **dev builds only** (`dev-unfair-observer`); a release build
    ///   returns [`ObserveError::UnfairModeUnavailable`] (gate G5).
    ///
    /// Not a state version: it borrows [`StateRef`] and changes nothing (N2).
    pub fn observe(
        state: StateRef<'_>,
        team: TeamId,
        visibility: Visibility,
    ) -> Result<Self, ObserveError> {
        if usize::from(team.0) >= crate::game::PLAYER_TEAM_COUNT {
            return Err(ObserveError::UnknownTeam);
        }

        if visibility == Visibility::Full && !full_visibility_available() {
            return Err(ObserveError::UnfairModeUnavailable);
        }

        let all_visible = visibility == Visibility::Full;

        let map = ViewMap::build(state, team, all_visible);
        let (own_units, visible_units) = unit_views(state, team, all_visible);
        let economy = economy_view(state, team);

        Ok(Self {
            version: PLAYER_VIEW_VERSION,
            observer: team,
            visibility,
            phase: ViewPhase {
                game_state: state.game_state(),
                turn_counter: state.turn_counter(),
                play_mode: state.play_mode(),
                active_turn_team: state.active_turn_team(),
                victory_type: state.victory_type(),
                victory_limit: state.victory_limit(),
                mission_category: state.mission_category(),
            },
            map,
            own_units,
            visible_units,
            economy,
            history: ViewHistory::default(),
        })
    }

    /// [`Self::observe`] in the default [`Visibility::FogOfWar`] mode.
    pub fn fog_of_war(state: StateRef<'_>, team: TeamId) -> Result<Self, ObserveError> {
        Self::observe(state, team, Visibility::FogOfWar)
    }

    /// One own unit by id.
    pub fn own_unit(&self, id: UnitId) -> Option<&ViewUnit> {
        self.own_units.iter().find(|unit| unit.id == id.0)
    }
}

impl ViewMap {
    fn build(state: StateRef<'_>, team: TeamId, all_visible: bool) -> Self {
        let map = state.map();
        let mut resources = Vec::new();

        for y in 0..crate::geo::MAP_HEIGHT {
            for x in 0..crate::geo::MAP_WIDTH {
                let entry = map.resource_at(x, y);

                if entry.is_empty() {
                    continue;
                }

                if !all_visible && !entry.is_visible_to(team.0) {
                    continue;
                }

                let Some(kind) = entry.resource_type() else {
                    continue;
                };

                resources.push(ViewResource {
                    x,
                    y,
                    kind,
                    amount: entry.amount(),
                });
            }
        }

        Self {
            width: crate::geo::MAP_WIDTH,
            height: crate::geo::MAP_HEIGHT,
            surface: map.surface.to_bytes().to_vec(),
            resources,
        }
    }
}

/// Splits the units into "own" (full projection) and "visible others" (fog-limited).
///
/// The canonical order is [`StateRef::unit_ids_in_order`] (the five unit lists),
/// so two views of the same state are equal — the projection is deterministic.
fn unit_views(
    state: StateRef<'_>,
    team: TeamId,
    all_visible: bool,
) -> (Vec<ViewUnit>, Vec<ViewEnemyUnit>) {
    let mut own = Vec::new();
    let mut others = Vec::new();

    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else { continue };

        // The projection enumerates **units**: effects (rubble, explosions, projectiles,
        // trails), decorations/build sites and plot props share the `UnitType` table but
        // are not units (`object-classifier.md`, "Non-units"; the oracle's AI never
        // spots `GROUND_COVER` objects, `AiPlayer::UnitSpotted`, `aiplayer.cpp:3606`).
        if !unit.unit_type.is_unit() {
            continue;
        }

        if unit.team == team {
            own.push(ViewUnit::from_unit(unit, state.order_data(id)));
            continue;
        }

        let visible = all_visible
            || unit
                .visible_to_team
                .get(usize::from(team.0))
                .copied()
                .unwrap_or(false);

        if !visible {
            continue;
        }

        let spotted = unit
            .spotted_by_team
            .get(usize::from(team.0))
            .copied()
            .unwrap_or(false);

        others.push(ViewEnemyUnit {
            id: unit.id.0,
            unit_type: unit.unit_type,
            team: unit.team,
            grid: unit.grid,
            spotted,
            hits: spotted.then_some(unit.hits),
            orders: spotted.then_some(unit.orders),
        });
    }

    (own, others)
}

fn economy_view(state: StateRef<'_>, team: TeamId) -> ViewEconomy {
    let team_units = state
        .team_units()
        .get(usize::from(team.0))
        .map(|units| {
            (
                units.gold,
                units.complexes.clone(),
                units.base_values.to_vec(),
                units.current_values.to_vec(),
            )
        })
        .unwrap_or((0, Vec::new(), Vec::new(), Vec::new()));
    let info = state.team(team);

    let research = info
        .map(|info| info.research_topics.to_vec())
        .unwrap_or_else(|| vec![ResearchTopicInfo::default(); RESEARCH_TOPIC_COUNT]);

    ViewEconomy {
        gold: team_units.0,
        base_values: team_units.2,
        current_values: team_units.3,
        complexes: team_units.1,
        research,
        team_points: info.map(|info| info.team_points).unwrap_or(0),
        number_of_objects_created: info.map(|info| info.number_of_objects_created).unwrap_or(0),
        stats_gold_spent_on_upgrades: info
            .map(|info| info.stats_gold_spent_on_upgrades)
            .unwrap_or(0),
        team_unit_counters: info
            .map(|info| info.team_unit_counters.to_vec())
            .unwrap_or_default(),
        casualties: info
            .map(|info| info.casualties.to_vec())
            .unwrap_or_default(),
        score_graph: info
            .map(|info| info.score_graph.to_vec())
            .unwrap_or_default(),
        team_clan: info.map(|info| info.team_clan).unwrap_or(TeamClan::Random),
    }
}

#[cfg(test)]
#[path = "observer_tests.rs"]
mod tests;
