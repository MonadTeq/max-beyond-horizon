//! `Command` constructors вЂ” the single source of packet-08/38 payload assembly.
//!
//! Design: `max-brh-docs/architecture/ai-plugin-design.md` В§3.4, В§4.4, В§5.2 and the
//! owner decision on the hybrid (В§9.5, variant **(c) light**): the menu
//! (`max_app::unitmenu`, `max_app::hud`), the port's own AI path and **external
//! drivers** (`max_drivers`) build their orders with the **same constructors** вЂ”
//! there is exactly one implementation of "which payload level does this order
//! need, and which unit fields fill it".
//!
//! Oracle: `Remote_SendNetPacket_08`/`Remote_OrderProcessor{1..5}_Write`
//! (`remote.cpp:371-724`) and `Remote_SendNetPacket_38`. The level of the payload is
//! chosen by the unit's **new** order ([`PayloadLevel::for_order`]); a payload whose
//! level does not match the order byte is rejected by `events::apply_packet_08` as
//! malformed, and the wire decoder reads a body the encoder never wrote.
//!
//! # Why `OrderSource`
//!
//! The payload fields come from the unit that sends the order. The menu has a
//! [`StateRef`]; a driver has only a [`PlayerView`] (its own units carry the same
//! fields, `ViewUnit`). [`OrderSource`] is that field bundle with two adapters вЂ”
//! [`OrderSource::from_state`] and [`OrderSource::from_view`] вЂ” so both paths feed
//! the **same** assembly code instead of duplicating it.
//!
//! # Paths
//!
//! Two ways to move a unit, both 1:1 with the oracle:
//!
//! * [`move_order`] вЂ” packet **38** with an already computed ground path (the
//!   human's map click: `Paths_RequestPath` runs on the client, `build_move_order`
//!   in the HUD);
//! * [`move_order_from_source`] вЂ” packet **08**/P3 with `ORDER_MOVE`/`INIT`: the
//!   **simulation** builds the path (`UnitsManager_InitUnitPath`,
//!   `units_manager.cpp:4804`), which is how a group leader is ordered and the only
//!   form an external driver can use вЂ” a driver never runs pathfinding itself.

use crate::enums::{UnitOrder, UnitOrderState};
use crate::geo::Point;
use crate::input::{
    Command, MovePathData, OrderPayload, Packet08Order, Packet38Move, PayloadLevel, PayloadP1,
    PayloadP2, PayloadP3, PayloadP4, PayloadP5,
};
use crate::observer::ViewUnit;
use crate::unit::UnitId;
use crate::universe::StateRef;
use crate::UnitType;

/// Longest route a packet 38 may carry.
///
/// The wire format caps `steps_count` (`protocol.md` В§8.4; a longer vector is a
/// `WireError::VectorTooLong` when encoding), so an over-long route is refused
/// already at construction, as the HUD does.
pub const MAX_PATH_STEPS: usize = 1024;

/// The unit fields a packet-08 payload is filled from.
///
/// Collected once per order from either source of truth (the state or the
/// observation) and consumed by the shared assembly functions below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderSource {
    /// Unit type (only for diagnostics; the payload does not carry it).
    pub unit_type: UnitType,
    /// Current order of the unit вЂ” `prior_order` of the new order.
    pub prior_order: UnitOrder,
    /// Current order state of the unit вЂ” `prior_state`.
    pub prior_state: UnitOrderState,
    /// Return fire disabled (`Remote_OrderProcessor1_Write` common field).
    pub disabled_reaction_fire: bool,
    /// Parent unit (factory/transport).
    pub parent_unit: Option<UnitId>,
    /// Experience.
    pub experience: i16,
    /// `move_to_grid_x/y`.
    pub move_to: Point,
    /// `fire_on_grid_x/y`.
    pub fire_on: Point,
    /// Current enemy target.
    pub enemy_unit: Option<UnitId>,
    /// `transfer_cargo`.
    pub transfer_cargo: i16,
    /// `stealth_dice_roll`.
    pub stealth_dice_roll: u8,
    /// Repeat build (`P4`).
    pub repeat_build: bool,
    /// `build_time` (`P4`).
    pub build_time: u8,
    /// `build_rate` (`P4`).
    pub build_rate: u16,
    /// Build queue (`P4`).
    pub build_list: Vec<UnitType>,
    /// `total_mining` (`P5`).
    pub total_mining: u8,
    /// `raw_mining` (`P5`).
    pub raw_mining: u8,
    /// `fuel_mining` (`P5`).
    pub fuel_mining: u8,
    /// `gold_mining` (`P5`).
    pub gold_mining: u8,
}

impl OrderSource {
    /// Collects the payload fields of a unit that exists in the state.
    pub fn from_state(state: StateRef<'_>, id: UnitId) -> Option<Self> {
        let unit = state.unit(id)?;
        let data = state.order_data(id);

        Some(Self {
            unit_type: unit.unit_type,
            prior_order: unit.orders,
            prior_state: unit.state,
            disabled_reaction_fire: unit.disabled_reaction_fire,
            parent_unit: unit.parent_unit,
            experience: unit.experience,
            move_to: data.move_to,
            fire_on: data.fire_on,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
            repeat_build: unit.repeat_build,
            build_time: unit.build_time,
            build_rate: unit.build_rate,
            build_list: unit.build_list.clone(),
            total_mining: unit.total_mining,
            raw_mining: unit.raw_mining,
            fuel_mining: unit.fuel_mining,
            gold_mining: unit.gold_mining,
        })
    }

    /// Collects the payload fields of an observed own unit (`PlayerView`).
    ///
    /// The view carries exactly the fields the payload needs (`ai-plugin-design.md`
    /// В§4.2), so a driver builds an order without ever seeing the `GameState`.
    pub fn from_view(unit: &ViewUnit) -> Self {
        Self {
            unit_type: unit.unit_type,
            prior_order: unit.orders,
            prior_state: unit.state,
            disabled_reaction_fire: unit.disabled_reaction_fire,
            parent_unit: unit.parent_unit.map(UnitId),
            experience: unit.experience,
            move_to: unit.move_to,
            fire_on: unit.fire_on,
            enemy_unit: unit.enemy_unit.map(UnitId),
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
            repeat_build: unit.repeat_build,
            build_time: unit.build_time,
            build_rate: unit.build_rate,
            build_list: unit.build_list.clone(),
            total_mining: unit.total_mining,
            raw_mining: unit.raw_mining,
            fuel_mining: unit.fuel_mining,
            gold_mining: unit.gold_mining,
        }
    }

    /// `Remote_OrderProcessor1_Write` fields for a new order.
    fn p1(
        &self,
        order: UnitOrder,
        state: UnitOrderState,
        disabled_reaction_fire: bool,
    ) -> PayloadP1 {
        PayloadP1 {
            order,
            state,
            prior_order: self.prior_order,
            prior_state: self.prior_state,
            disabled_reaction_fire,
        }
    }

    /// `P2` = `P1` + parent/experience.
    fn p2(&self, p1: PayloadP1, parent_unit: Option<UnitId>) -> PayloadP2 {
        PayloadP2 {
            p1,
            parent_unit,
            experience: self.experience,
        }
    }

    /// `P3` = `P2` + move/fire/enemy/cargo/stealth.
    fn p3(&self, p2: PayloadP2, move_to: Point, enemy_unit: Option<UnitId>) -> PayloadP3 {
        PayloadP3 {
            p2,
            move_to,
            fire_on: self.fire_on,
            enemy_unit,
            transfer_cargo: self.transfer_cargo,
            stealth_dice_roll: self.stealth_dice_roll,
        }
    }
}

/// `P1` order (packet 08) вЂ” C++ `Remote_SendNetPacket_08` with processor 1.
///
/// Builds `P1` **regardless of the order's own level**: the caller states the
/// processor it wants (the sentry/manual/self-destruct items of the unit menu ride
/// a `P1` packet).
pub fn p1_order(
    state: StateRef<'_>,
    id: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
) -> Option<Command> {
    let source = OrderSource::from_state(state, id)?;
    Some(p1_order_from_source(
        &source,
        id,
        order,
        order_state,
        source.disabled_reaction_fire,
    ))
}

/// `P1` order from an already collected source (see [`OrderSource`]).
pub fn p1_order_from_source(
    source: &OrderSource,
    unit: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
    disabled_reaction_fire: bool,
) -> Command {
    Command::Order(Packet08Order {
        unit,
        payload: OrderPayload::P1(source.p1(order, order_state, disabled_reaction_fire)),
    })
}

/// `P2` order (packet 08) вЂ” with a parent (`ORDER_REPAIR`/`ORDER_RELOAD`).
pub fn p2_order(
    state: StateRef<'_>,
    id: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
    parent: Option<UnitId>,
) -> Option<Command> {
    let source = OrderSource::from_state(state, id)?;
    let p1 = source.p1(order, order_state, source.disabled_reaction_fire);

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P2(source.p2(p1, parent)),
    }))
}

/// `P3` order (packet 08) вЂ” with a destination cell (`ORDER_AWAIT`/`MOVE_TO_UNIT`).
pub fn p3_order(
    state: StateRef<'_>,
    id: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
    move_to: Point,
    enemy: Option<UnitId>,
) -> Option<Command> {
    let source = OrderSource::from_state(state, id)?;
    let p1 = source.p1(order, order_state, source.disabled_reaction_fire);
    let p2 = source.p2(p1, source.parent_unit);

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(source.p3(p2, move_to, enemy)),
    }))
}

/// Order packet (08) at the payload level the oracle picks for the new order,
/// filled with the unit's current fields.
///
/// The level follows the *new* order (`Remote_Init`, `remote.cpp:661-724`) вЂ”
/// `ORDER_BUILD`/`ORDER_CLEAR`/`ORDER_TRANSFORM`/`ORDER_DISABLE` are P4, `ORDER_AWAIT`
/// is P3, `ORDER_SENTRY` is P1 вЂ” and every higher level is filled from the unit
/// exactly as its write function does. `ORDER_17` has an empty payload, so `None`
/// means the packet cannot be built.
pub fn order_for_unit(
    state: StateRef<'_>,
    id: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
) -> Option<Command> {
    let source = OrderSource::from_state(state, id)?;

    order_from_source(
        &source,
        id,
        order,
        order_state,
        source.disabled_reaction_fire,
    )
}

/// Order packet (08) for an explicit `disabled_reaction_fire`, at the payload level
/// the oracle picks for the new order.
///
/// `disabled_reaction_fire` is part of the common processor-1 fields
/// (`Remote_OrderProcessor1_Write`, `remote.cpp:371-390`), so the `Manual` toggle and
/// the sentry reset reach the peers only inside a packet 08. `ORDER_17` has an empty
/// payload (no common fields), so it cannot carry the flag; `None` means the packet
/// cannot be built.
pub fn order_with_reaction_fire(
    state: StateRef<'_>,
    id: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
    disabled_reaction_fire: bool,
) -> Option<Command> {
    let source = OrderSource::from_state(state, id)?;

    order_from_source(&source, id, order, order_state, disabled_reaction_fire)
}

/// Builds packet 08 from a collected [`OrderSource`] at the level the order needs.
///
/// This is the shared assembly used by the menu ([`order_for_unit`],
/// [`order_with_reaction_fire`]) and by external drivers (which collect the source
/// with [`OrderSource::from_view`]).
pub fn order_from_source(
    source: &OrderSource,
    unit: UnitId,
    order: UnitOrder,
    order_state: UnitOrderState,
    disabled_reaction_fire: bool,
) -> Option<Command> {
    let p1 = source.p1(order, order_state, disabled_reaction_fire);
    let p2 = source.p2(p1, source.parent_unit);
    let p3 = source.p3(p2, source.move_to, source.enemy_unit);

    let payload = match PayloadLevel::for_order(order) {
        PayloadLevel::Empty => return None,
        PayloadLevel::P1 => OrderPayload::P1(p1),
        PayloadLevel::P2 => OrderPayload::P2(p2),
        PayloadLevel::P3 => OrderPayload::P3(p3),
        PayloadLevel::P4 => OrderPayload::P4(PayloadP4 {
            p3,
            repeat_build: source.repeat_build,
            build_time: source.build_time,
            build_rate: source.build_rate,
            build_list: source.build_list.clone(),
        }),
        PayloadLevel::P5 => OrderPayload::P5(PayloadP5 {
            p3,
            total_mining: source.total_mining,
            raw_mining: source.raw_mining,
            fuel_mining: source.fuel_mining,
            gold_mining: source.gold_mining,
        }),
    };

    Some(Command::Order(Packet08Order { unit, payload }))
}

/// Packet 38 вЂ” movement to `destination` with the ground route computed on the
/// device (`Paths_GetGroundPath`), as the human's map click sends it.
///
/// `None` вЂ” no such unit, it is destroyed, it already stands on the target, the
/// destination is outside the map, no route exists or the route is longer than
/// [`MAX_PATH_STEPS`].
pub fn move_order(state: StateRef<'_>, id: UnitId, destination: Point) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= crate::geo::MAP_WIDTH
        || destination.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    let path = state.find_ground_path(
        unit,
        destination,
        crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        0,
    )?;

    if path.steps.is_empty() || path.steps.len() > MAX_PATH_STEPS {
        return None;
    }

    Some(Command::Move(Packet38Move {
        unit: id,
        order: UnitOrder::Move,
        state: UnitOrderState::InProgress,
        grid: unit.grid,
        move_to: destination,
        group_speed: unit.group_speed,
        path: Some(MovePathData::Ground(path.steps)),
    }))
}

/// Packet 08/P3 `ORDER_MOVE`/`INIT` вЂ” "walk to this cell", with the route built by
/// the **simulation** (`UnitsManager_InitUnitPath`), which is the only form an
/// external driver can use: it has no access to the pathfinder (`PlayerView`).
///
/// The group move of the human sends the same packet for its leader
/// (`hud::build_group_move_order`).
pub fn move_order_from_source(
    source: &OrderSource,
    unit: UnitId,
    destination: Point,
) -> Option<Command> {
    if destination.x < 0
        || destination.y < 0
        || destination.x >= crate::geo::MAP_WIDTH
        || destination.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    let p1 = source.p1(
        UnitOrder::Move,
        UnitOrderState::Init,
        source.disabled_reaction_fire,
    );
    let p2 = source.p2(p1, source.parent_unit);

    Some(Command::Order(Packet08Order {
        unit,
        payload: OrderPayload::P3(source.p3(p2, destination, None)),
    }))
}

/// Packet 06 (end of the team's turn) for a driver's own slot.
pub fn finished_turn(team: crate::team::TeamId) -> Command {
    crate::events::command_finished_turn(team)
}

#[cfg(test)]
#[path = "order_build_tests.rs"]
mod tests;
