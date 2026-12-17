//! The playact event surface of the driver (`playact-adoption.md` §1.4, phase 4).
//!
//! The `AiVisibleEvent` journal stays the driver's history (the resync/history source,
//! `AiBlackboard::journal`); the tree consumes the same facts through typed playact
//! `EventKey<AiVisibleEvent>` queues. Every event kind has its own bounded
//! [`playact::EventKey`], so a branch can wait for exactly the facts it reacts to
//! (`OnEvent`/`WaitForEvent`/`OnBroadcastEvent`) instead of scanning the journal every
//! tick. The driver publishes each event into its kind queue and into the broadcast bus
//! when it observes the event; the queues are drained by the branches, and a resync
//! clears the unread tail together with the journal.
//!
//! The event order is the journal order: the driver publishes `push_event` calls in
//! the order the host delivered them, so the fold over `(seed, view, events)` stays
//! deterministic.

use max_core::observer::{AiVisibleEvent, AiVisibleEventKind};
use playact::{BroadcastEventKey, Context, EventKey};

macro_rules! event_queue {
    ($key:ident, $name:literal) => {
        /// The playact event queue of one `AiVisibleEvent` kind.
        pub static $key: EventKey<AiVisibleEvent> = playact::event_key!($name);
    };
}

event_queue!(PHASE_EVENTS, "phase");
event_queue!(ENEMY_SPOTTED_EVENTS, "enemy_spotted");
event_queue!(ENEMY_LOST_EVENTS, "enemy_lost");
event_queue!(UNIT_ATTACKED_EVENTS, "unit_attacked");
event_queue!(UNIT_DESTROYED_EVENTS, "unit_destroyed");
event_queue!(SABOTAGE_EVENTS, "sabotage");
event_queue!(PRODUCTION_EVENTS, "production");
event_queue!(RESEARCH_EVENTS, "research");
event_queue!(INDUSTRY_EVENTS, "industry");
event_queue!(MINEFIELD_SPOTTED_EVENTS, "minefield_spotted");
event_queue!(CHAT_EVENTS, "chat");
event_queue!(ORDER_REJECTED_EVENTS, "order_rejected");
event_queue!(ATTACK_AGGREGATE_EVENTS, "attack_aggregate");
event_queue!(RESOURCE_OPEN_AGGREGATE_EVENTS, "resource_open_aggregate");
event_queue!(
    ENEMY_COMPOSITION_AGGREGATE_EVENTS,
    "enemy_composition_aggregate"
);

/// The non-competing broadcast stream of every visible event (`OnBroadcastEvent` /
/// `WaitForBroadcastEvent`). Several observers can subscribe without consuming each
/// other's events; the kind queues above are the competing, one-consumer triggers.
pub static VISIBLE_EVENT_BUS: BroadcastEventKey<AiVisibleEvent> =
    BroadcastEventKey::new("ai.visible_event_bus");

/// The typed queue of one event kind (`AiVisibleEventKind` → `EventKey<AiVisibleEvent>`).
#[must_use]
pub fn event_key(kind: AiVisibleEventKind) -> EventKey<AiVisibleEvent> {
    match kind {
        AiVisibleEventKind::Phase => PHASE_EVENTS,
        AiVisibleEventKind::EnemySpotted => ENEMY_SPOTTED_EVENTS,
        AiVisibleEventKind::EnemyLost => ENEMY_LOST_EVENTS,
        AiVisibleEventKind::UnitAttacked => UNIT_ATTACKED_EVENTS,
        AiVisibleEventKind::UnitDestroyed => UNIT_DESTROYED_EVENTS,
        AiVisibleEventKind::Sabotage => SABOTAGE_EVENTS,
        AiVisibleEventKind::Production => PRODUCTION_EVENTS,
        AiVisibleEventKind::Research => RESEARCH_EVENTS,
        AiVisibleEventKind::Industry => INDUSTRY_EVENTS,
        AiVisibleEventKind::MinefieldSpotted => MINEFIELD_SPOTTED_EVENTS,
        AiVisibleEventKind::Chat => CHAT_EVENTS,
        AiVisibleEventKind::OrderRejected => ORDER_REJECTED_EVENTS,
        AiVisibleEventKind::AttackAggregate => ATTACK_AGGREGATE_EVENTS,
        AiVisibleEventKind::ResourceOpenAggregate => RESOURCE_OPEN_AGGREGATE_EVENTS,
        AiVisibleEventKind::EnemyCompositionAggregate => ENEMY_COMPOSITION_AGGREGATE_EVENTS,
    }
}

/// Every kind queue, in the `AiVisibleEventKind` order.
#[must_use]
pub fn event_keys() -> [EventKey<AiVisibleEvent>; 15] {
    [
        PHASE_EVENTS,
        ENEMY_SPOTTED_EVENTS,
        ENEMY_LOST_EVENTS,
        UNIT_ATTACKED_EVENTS,
        UNIT_DESTROYED_EVENTS,
        SABOTAGE_EVENTS,
        PRODUCTION_EVENTS,
        RESEARCH_EVENTS,
        INDUSTRY_EVENTS,
        MINEFIELD_SPOTTED_EVENTS,
        CHAT_EVENTS,
        ORDER_REJECTED_EVENTS,
        ATTACK_AGGREGATE_EVENTS,
        RESOURCE_OPEN_AGGREGATE_EVENTS,
        ENEMY_COMPOSITION_AGGREGATE_EVENTS,
    ]
}

/// Creates the bounded event queues on a fresh tree blackboard.
pub fn initialize_event_queues<W>(context: &mut Context<'_, W>, capacity: usize) {
    for key in event_keys() {
        key.init_bounded(context, capacity);
    }

    VISIBLE_EVENT_BUS.init_bounded(context, capacity);
}

/// Drops the unread event tail (the resync repair of the event queues).
pub fn clear_event_queues<W>(context: &mut Context<'_, W>) {
    for key in event_keys() {
        key.clear(context);
    }

    VISIBLE_EVENT_BUS.clear(context);
}

/// Publishes one observed event: its kind queue (FIFO, bounded) and the broadcast bus.
///
/// The caller holds the tree's playact blackboard, so the push lands on the same typed
/// store the `OnEvent`/`WaitForEvent`/`OnBroadcastEvent` nodes read.
pub fn publish_visible_event<W>(context: &mut Context<'_, W>, event: AiVisibleEvent) {
    let kind = event.kind();
    let broadcast = event.clone();

    event_key(kind).push(context, event);
    VISIBLE_EVENT_BUS.publish(context, broadcast);
}
