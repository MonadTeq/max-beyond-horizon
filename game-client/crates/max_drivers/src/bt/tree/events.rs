//! The event-driven leaves of the tree (`playact-adoption.md` §1.4, phase 4).
//!
//! The tree reacts to the typed playact event queues of [`super::super::events`]
//! instead of scanning the `AiBlackboard` journal:
//!
//! * [`event_reaction_leaf`] — a `ReactiveSequence` of the `HasEvent` condition, the
//!   consuming `WaitForEvent` leaf and the reaction branch. The branch is skipped while
//!   its queue is empty, so a queued fact switches the reactive selector to the
//!   event branch without a journal scan;
//! * [`interrupt_on_event_leaf`] / [`interrupt_on_broadcast_leaf`] — the `OnEvent` /
//!   `OnBroadcastEvent` decorators for a branch that stays `Running` across ticks: a
//!   new fact aborts it instead of waiting for the next poll.
//!
//! The reaction functions themselves stay the driver's business logic
//! ([`super::guard_leaf`] wrapping the same action leaves as the condition branches).

use max_core::observer::AiVisibleEvent;
use playact::{BoxedNode, EventKey, ReactiveSequence, WaitForEvent};

use super::*;

/// The `HasEvent` predicate of one typed queue: a fact of this kind is pending.
///
/// A condition leaf, not a journal scan: the playact `EventKey` is the only state it
/// reads, so the branch knows an event exists without touching the history.
pub fn event_pending_leaf(
    name: &'static str,
    key: EventKey<AiVisibleEvent>,
) -> BoxedNode<AiBlackboard> {
    Box::new(playact::Condition::new(name, move |context| {
        !key.is_empty(context)
    }))
}

/// One event-driven branch: skip unless the queue is non-empty, consume one event in
/// FIFO order with `WaitForEvent`, then run `reaction`.
///
/// The event is consumed even when `reaction` fails: the fact was handled (or did not
/// apply to the current state) and the next tick starts from the next event, exactly
/// the FIFO delivery of a playact event queue.
pub fn event_reaction_leaf(
    key: EventKey<AiVisibleEvent>,
    reaction: BoxedNode<AiBlackboard>,
) -> BoxedNode<AiBlackboard> {
    Box::new(ReactiveSequence::new(vec![
        event_pending_leaf("EventPending", key),
        Box::new(WaitForEvent::<AiBlackboard, AiVisibleEvent>::new(key).with_name("WaitForEvent")),
        reaction,
    ]))
}

/// Aborts a running child when a new event of `key` arrives (`OnEvent`).
pub fn interrupt_on_event_leaf(
    key: EventKey<AiVisibleEvent>,
    child: BoxedNode<AiBlackboard>,
) -> BoxedNode<AiBlackboard> {
    Box::new(playact::OnEvent::new(key, child).with_name("OnEvent"))
}

/// Aborts a running child when a new fact is published on the broadcast bus
/// (`OnBroadcastEvent`); several subscribers observe the same stream without
/// consuming each other's copy.
pub fn interrupt_on_broadcast_leaf(child: BoxedNode<AiBlackboard>) -> BoxedNode<AiBlackboard> {
    Box::new(
        playact::OnBroadcastEvent::new(crate::bt::events::VISIBLE_EVENT_BUS, child)
            .with_name("OnBroadcastEvent"),
    )
}

#[cfg(test)]
mod tests {
    use max_core::observer::AiVisibleEventKind;
    use max_core::team::TeamId;
    use playact::{Action, BehaviorTree, Status, Time};

    use super::*;
    use crate::bt::events::{
        initialize_event_queues, publish_visible_event, PHASE_EVENTS, VISIBLE_EVENT_BUS,
    };
    use crate::bt::AiBlackboard;
    use crate::DriverRng;

    fn world() -> AiBlackboard {
        AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32)
    }

    fn phase_event(seq: u64) -> AiVisibleEvent {
        AiVisibleEvent::Phase {
            seq,
            phase: max_core::observer::ViewPhaseKind::TurnStart,
            turn_counter: 1,
            active_turn_team: TeamId::RED,
        }
    }

    /// `HasEvent` + `WaitForEvent`: the branch consumes one event in FIFO order and is
    /// skipped while the queue is empty.
    #[test]
    fn an_event_reaction_consumes_queued_events_in_order() {
        let mut world = world();
        let mut tree = BehaviorTree::new(event_reaction_leaf(
            PHASE_EVENTS,
            Box::new(Action::<AiBlackboard>::new("seen", |_| Status::Success)),
        ));
        let mut context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(0, 1));
        initialize_event_queues(&mut context, 4);
        publish_visible_event(&mut context, phase_event(1));

        assert_eq!(
            tree.tick(&mut world, Time::from_millis(1, 1)),
            Status::Success
        );
        assert_eq!(
            tree.tick(&mut world, Time::from_millis(2, 1)),
            Status::Failure,
            "the queue is empty after the reaction consumed the event"
        );
    }

    /// `OnEvent`: a pending event aborts the running branch and is consumed, so the next
    /// tick re-arms the child (§1.4 `OnEvent` decorator).
    #[test]
    fn on_event_interrupts_a_running_child() {
        let mut world = world();
        let mut tree = BehaviorTree::new(interrupt_on_event_leaf(
            PHASE_EVENTS,
            Box::new(Action::<AiBlackboard>::new("hold", |_| Status::Running)),
        ));
        let mut context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(0, 1));
        initialize_event_queues(&mut context, 4);

        assert_eq!(
            tree.tick(&mut world, Time::from_millis(1, 1)),
            Status::Running
        );

        let mut context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(2, 1));
        publish_visible_event(&mut context, phase_event(2));

        assert_eq!(
            tree.tick(&mut world, Time::from_millis(2, 1)),
            Status::Failure,
            "the event aborts the running child"
        );
        assert_eq!(
            tree.tick(&mut world, Time::from_millis(3, 1)),
            Status::Running,
            "the consumed event re-arms the child"
        );
    }

    /// `OnBroadcastEvent`: the broadcast stream interrupts without competing with the
    /// kind queue (both see the same fact).
    #[test]
    fn on_broadcast_event_interrupts_a_running_child() {
        let mut world = world();
        let mut tree =
            BehaviorTree::new(interrupt_on_broadcast_leaf(Box::new(
                Action::<AiBlackboard>::new("hold", |_| Status::Running),
            )));
        let mut context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(0, 1));
        initialize_event_queues(&mut context, 4);

        assert_eq!(
            tree.tick(&mut world, Time::from_millis(1, 1)),
            Status::Running
        );

        let mut context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(2, 1));
        publish_visible_event(&mut context, phase_event(3));
        drop(context);

        assert_eq!(
            tree.tick(&mut world, Time::from_millis(2, 1)),
            Status::Failure,
            "the broadcast event aborts the running child"
        );

        let context =
            playact::Context::new(&mut world, tree.blackboard_mut(), Time::from_millis(3, 1));
        assert_eq!(
            VISIBLE_EVENT_BUS.retained(&context),
            1,
            "the broadcast copy is retained for other subscribers"
        );
        assert_eq!(
            PHASE_EVENTS.len(&context),
            1,
            "the kind queue is not consumed by the broadcast interrupt"
        );
        assert_eq!(phase_event(3).kind(), AiVisibleEventKind::Phase);
    }
}
