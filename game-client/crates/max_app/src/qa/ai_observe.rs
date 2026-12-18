//! Per-round observation data of the QA all-AI GUI lane.
//!
//! The observation is presentation/QA state: it records what the drivers ordered,
//! what the state diffs show (new structures, new mobile units, losses, damage) and
//! where each key-event frame was focused. It never enters the simulation snapshot
//! or CRC.

use std::collections::BTreeMap;

use max_core::enums::{UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, OrderPayload, PayloadP3};
use max_core::team::TeamId;
use max_core::unit::UnitInfo;
use max_core::universe::StateRef;
use max_core::UnitTypeClassify;

use crate::local::LocalSetup;
use crate::qa::trace::{DriverNote, DriverOrder};

/// One state object (real unit or a non-unit effect/decoration).
#[derive(Debug, Clone)]
pub(crate) struct ObjectInfo {
    /// Owning slot.
    pub team: TeamId,
    /// Unit type.
    pub unit_type: UnitType,
    /// Map cell.
    pub grid: Point,
    /// Current hits.
    pub hits: u16,
    /// Real unit or building (`ObjectKind::Unit`).
    pub is_unit: bool,
    /// Mobile real unit (`STATIONARY` cleared).
    pub is_mobile: bool,
    /// Building (2×2 structure or turret).
    pub is_building: bool,
}

impl ObjectInfo {
    fn from_unit(unit: &UnitInfo) -> Self {
        Self {
            team: unit.team,
            unit_type: unit.unit_type,
            grid: unit.grid,
            hits: unit.hits,
            is_unit: unit.unit_type.is_unit(),
            is_mobile: unit.is_mobile(),
            is_building: unit.unit_type.is_building(),
        }
    }
}

/// Captures every live state object by id.
pub(crate) fn capture_objects(state: StateRef<'_>) -> BTreeMap<u32, ObjectInfo> {
    let mut objects = BTreeMap::new();

    for id in state.unit_ids_in_order() {
        if let Some(unit) = state.unit(id) {
            objects.insert(u32::from(id.0), ObjectInfo::from_unit(unit));
        }
    }

    objects
}

/// A unit that appeared or disappeared in one round.
#[derive(Debug, Clone)]
pub(crate) struct UnitChange {
    /// Unit id.
    pub id: u32,
    /// Team.
    pub team: TeamId,
    /// Type.
    pub unit_type: UnitType,
    /// Cell.
    pub grid: Point,
    /// Building (stationary real unit).
    pub is_building: bool,
}

/// A unit whose hits decreased in one round.
#[derive(Debug, Clone)]
pub(crate) struct DamageChange {
    /// Unit id.
    pub id: u32,
    /// Team.
    pub team: TeamId,
    /// Type.
    pub unit_type: UnitType,
    /// Cell.
    pub grid: Point,
    /// Hits before the round.
    pub before: u16,
    /// Hits after the round.
    pub after: u16,
}

/// Key event categories used to choose the observation frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RoundEvent {
    /// A new structure appeared.
    Build,
    /// At least one attack order was issued.
    Attack,
    /// A structure disappeared (lost).
    BuildingLost,
}

impl RoundEvent {
    /// Lower-case label of the event for the log and the frame name.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Attack => "attack",
            Self::BuildingLost => "building-lost",
        }
    }
}

/// One completed round.
#[derive(Debug, Clone)]
pub(crate) struct RoundRecord {
    /// Turn that was completed.
    pub turn: i32,
    /// New structures.
    pub built: Vec<UnitChange>,
    /// New mobile units.
    pub produced: Vec<UnitChange>,
    /// Lost units and structures.
    pub lost: Vec<UnitChange>,
    /// Units that lost hits.
    pub damaged: Vec<DamageChange>,
    /// Key event categories seen in the round.
    pub events: Vec<RoundEvent>,
    /// Accepted driver commands of the round.
    pub orders: Vec<DriverOrder>,
    /// Driver diagnostic lines of the round.
    pub notes: Vec<DriverNote>,
}

/// A rendered observation snapshot (one full frame plus the team base crops).
#[derive(Debug, Clone)]
pub(crate) struct ShotRecord {
    /// Snapshot name (`t005`, `t007-event`).
    pub name: String,
    /// Turn the snapshot documents.
    pub turn: i32,
    /// Key-event snapshot (taken at the start of the next turn).
    pub event: bool,
    /// Relative path of the full frame.
    pub frame: String,
    /// Relative paths of the base crops by team.
    pub bases: Vec<(TeamId, String)>,
}

/// The result of recording one round: what to show and where to focus.
#[derive(Debug, Clone)]
pub(crate) struct RecordedRound {
    /// Event categories of the round.
    pub events: Vec<RoundEvent>,
    /// Map cell the event frame should focus on.
    pub focus: Option<Point>,
}

/// The whole all-AI observation of one match.
pub(crate) struct AiObservation {
    /// Match setup (clone at start).
    pub setup: LocalSetup,
    /// Turn at which the observation started (1).
    pub initial_turn: i32,
    /// Teams that participate in the match.
    pub playing_teams: Vec<TeamId>,
    /// Objects at the start of the next round (the diff baseline).
    pub objects: BTreeMap<u32, ObjectInfo>,
    /// Every object seen so far (attack targets can be destroyed; history keeps them).
    pub history: BTreeMap<u32, ObjectInfo>,
    /// Real units at the start of the observation.
    pub initial_units: Vec<ObjectInfo>,
    /// Completed rounds.
    pub rounds: Vec<RoundRecord>,
    /// Rendered snapshots in capture order.
    pub shots: Vec<ShotRecord>,
}

impl AiObservation {
    /// Starts the observation from the state at match start (turn 1).
    pub(crate) fn new(setup: LocalSetup, state: StateRef<'_>) -> Self {
        let objects = capture_objects(state);
        let initial_units = objects
            .values()
            .filter(|object| object.is_unit)
            .cloned()
            .collect();

        Self {
            playing_teams: setup.playing_teams(),
            initial_turn: state.turn_counter(),
            setup,
            history: objects.clone(),
            objects,
            initial_units,
            rounds: Vec::new(),
            shots: Vec::new(),
        }
    }

    /// Records one completed round and updates the diff baseline.
    pub(crate) fn record_round(
        &mut self,
        turn: i32,
        after: StateRef<'_>,
        orders: Vec<DriverOrder>,
        notes: Vec<DriverNote>,
    ) -> RecordedRound {
        let after_objects = capture_objects(after);
        let mut built = Vec::new();
        let mut produced = Vec::new();
        let mut damaged = Vec::new();

        for (id, m) in &after_objects {
            if !m.is_unit {
                continue;
            }

            match self.objects.get(id) {
                None if m.is_mobile => produced.push(change(*id, m)),
                None => built.push(change(*id, m)),
                Some(old) if old.hits > m.hits => damaged.push(DamageChange {
                    id: *id,
                    team: m.team,
                    unit_type: m.unit_type,
                    grid: m.grid,
                    before: old.hits,
                    after: m.hits,
                }),
                Some(_) => {}
            }
        }

        let mut lost = Vec::new();

        for (id, m) in &self.objects {
            if !m.is_unit || after_objects.contains_key(id) {
                continue;
            }

            lost.push(change(*id, m));
        }

        // Keep every object ever seen, including effects/rubble, so that an attack
        // against a destroyed or non-unit object can still be decoded in the log.
        for (id, m) in &after_objects {
            self.history.insert(*id, m.clone());
        }

        let mut events = Vec::new();

        if !built.is_empty() {
            events.push(RoundEvent::Build);
        }
        if lost.iter().any(|change| change.is_building) {
            events.push(RoundEvent::BuildingLost);
        }
        let attack_cells: Vec<Point> = orders
            .iter()
            .filter_map(|order| attack_focus(&order.command, &self.history))
            .collect();
        if !attack_cells.is_empty() {
            events.push(RoundEvent::Attack);
        }

        let focus = lost
            .iter()
            .find(|change| change.is_building)
            .map(|change| change.grid)
            .or_else(|| attack_cells.first().copied())
            .or_else(|| built.first().map(|change| change.grid))
            .or_else(|| lost.first().map(|change| change.grid))
            .or_else(|| produced.first().map(|change| change.grid));

        let record = RoundRecord {
            turn,
            built,
            produced,
            lost,
            damaged,
            events: events.clone(),
            orders,
            notes,
        };

        self.objects = after_objects;
        self.rounds.push(record);

        RecordedRound { events, focus }
    }
}

fn change(id: u32, object: &ObjectInfo) -> UnitChange {
    UnitChange {
        id,
        team: object.team,
        unit_type: object.unit_type,
        grid: object.grid,
        is_building: object.is_building,
    }
}

/// The map cell an attack command is aimed at, if the command is an attack.
pub(crate) fn attack_focus(
    command: &Command,
    history: &BTreeMap<u32, ObjectInfo>,
) -> Option<Point> {
    match command {
        Command::Order(packet) => {
            let order = packet.payload.order()?;

            if !matches!(order, UnitOrder::MoveToAttack | UnitOrder::Fire) {
                return None;
            }

            match &packet.payload {
                OrderPayload::P3(p3) => Some(target_cell(p3, history)),
                OrderPayload::P4(p4) => Some(target_cell(&p4.p3, history)),
                OrderPayload::P5(p5) => Some(target_cell(&p5.p3, history)),
                OrderPayload::P2(_) | OrderPayload::P1(_) | OrderPayload::Empty => {
                    let object = history.get(&u32::from(packet.unit.0))?;
                    Some(object.grid)
                }
            }
        }
        Command::Move(packet) if matches!(packet.order, UnitOrder::MoveToAttack) => {
            Some(packet.move_to)
        }
        _ => None,
    }
}

/// Whether the command is an attack order.
pub(crate) fn is_attack(command: &Command) -> bool {
    match command {
        Command::Order(packet) => matches!(
            packet.payload.order(),
            Some(UnitOrder::MoveToAttack | UnitOrder::Fire)
        ),
        Command::Move(packet) => matches!(packet.order, UnitOrder::MoveToAttack),
        _ => false,
    }
}

fn target_cell(p3: &PayloadP3, history: &BTreeMap<u32, ObjectInfo>) -> Point {
    if let Some(enemy) = p3.enemy_unit {
        if let Some(object) = history.get(&u32::from(enemy.0)) {
            return object.grid;
        }
    }

    if p3.fire_on.x != 0 || p3.fire_on.y != 0 {
        return p3.fire_on;
    }

    p3.move_to
}
