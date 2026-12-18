# max_drivers — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_drivers` library).

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/bt/blackboard.rs` | `crate::bt::blackboard` | The driver's blackboard (`W`): observation, event journal, resync history, threat map and driver memory on typed playact slots. |
| `src/bt/blackboard/census.rs` | `crate::bt::blackboard::census` | The visible enemy census of the blackboard for the strategic layer. |
| `src/bt/blackboard/conjuncture.rs` | `crate::bt::blackboard::conjuncture` | The conjuncture layer's blackboard state: the threat posture slot, its read accessor, the per-type view projections, the event-fold writer and the alarm record. |
| `src/bt/blackboard/goal.rs` | `crate::bt::blackboard::goal` | The goal layer's blackboard state: weight block, current/last task, fold and resync repair. |
| `src/bt/blackboard/state.rs` | `crate::bt::blackboard::state` | The typed playact key schema of the driver's owned state. |
| `src/bt/blackboard/strategy_state.rs` | `crate::bt::blackboard::strategy_state` | The strategic layer's blackboard state: directive, last decision, anchors and HUD log. |
| `src/bt/blackboard/value.rs` | `crate::bt::blackboard::value` | The value function: weights, integer features, lazy `V(c)` cache and target action value. |
| `src/bt/builder.rs` | `crate::bt::builder` | The reference and training playact trees (strategies as data). |
| `src/bt/driver.rs` | `crate::bt::driver` | `BtDriver`/`SyncBtDriver`: the playact tree tick, the conjuncture fold writer, event publication and strategy adoption. |
| `src/bt/events.rs` | `crate::bt::events` | The playact event surface: typed event queues and publication helpers. |
| `src/bt/heuristics.rs` | `crate::bt::heuristics` | Chebyshev heuristics of the training tree — metric, sites and targets. |
| `src/bt/heuristics/geometry.rs` | `crate::bt::heuristics::geometry` | Chebyshev metric, cell sets, static unit data and map queries. |
| `src/bt/heuristics/scoring.rs` | `crate::bt::heuristics::scoring` | Site and target scoring, and the tree's small unit predicates. |
| `src/bt/mod.rs` | `crate::bt::mod` | The reference behavior-tree driver: re-exports and the driver factories. |
| `src/bt/profile.rs` | `crate::bt::profile` | The strategies of the original as data — profile types and constants. |
| `src/bt/profile/reserve.rs` | `crate::bt::profile::reserve` | The defense-reserve composition tables of the ten strategies. |
| `src/bt/profile/strategy.rs` | `crate::bt::profile::strategy` | Profile construction, the cycle cuts and the settings resolution. |
| `src/bt/profile/tables.rs` | `crate::bt::profile::tables` | The §2.1 weight, upgrade, plant and defense tables of the ten strategies. |
| `src/bt/tree.rs` | `crate::bt::tree` | Shared leaf helpers on playact: leaf constructors, operation accounting and the state the leaves read. |
| `src/bt/tree/actions.rs` | `crate::bt::tree::actions` | Action catalogue and the basic leaf orders as named playact leaves. |
| `src/bt/tree/combat.rs` | `crate::bt::tree::combat` | Combat branches: engagement demand, approach and firing-ring movement. |
| `src/bt/tree/conditions.rs` | `crate::bt::tree::conditions` | Condition catalogue and its evaluation against the blackboard. |
| `src/bt/tree/construction.rs` | `crate::bt::tree::construction` | Construction branches: building sites, exits and finished work. |
| `src/bt/tree/construction/connection.rs` | `crate::bt::tree::construction::connection` | Base connection: detached buildings and the advance connector chain toward construction sites. |
| `src/bt/tree/economy.rs` | `crate::bt::tree::economy` | Economy branches: mining, production, upgrades, surveyors and scouts. |
| `src/bt/tree/economy/builder_pool.rs` | `crate::bt::tree::economy::builder_pool` | Builder-pool branches: the owner's 2-constructor + 3-engineer floor and reproduction. |
| `src/bt/tree/economy/scouting.rs` | `crate::bt::tree::economy::scouting` | Scouting helpers: the unsurveyed deposit edge, the frontier search and the scan demand. |
| `src/bt/tree/economy/storage.rs` | `crate::bt::tree::economy::storage` | Storage branches: add a cargo-kind storage at 80% load. |
| `src/bt/tree/endgame.rs` | `crate::bt::tree::endgame` | Finish-off branch: target choice and army concentration. |
| `src/bt/tree/events.rs` | `crate::bt::tree::events` | Event-driven leaves: `OnEvent`/`WaitForEvent` reactions and interrupts. |
| `src/bt/utility.rs` | `crate::bt::utility` | Playact `UtilitySelector` ranking of the tactical choices over the value function. |
| `src/conjuncture/alarm.rs` | `crate::conjuncture::alarm` | The alarm trigger: the pure threat-threshold predicate (`MultiType`/`TurnDelta`/`Accumulated`, `Force` precedence) and its own cooldown. |
| `src/conjuncture/classify.rs` | `crate::conjuncture::classify` | The enemy unit-type → threat-type mapping: stealth pair, air, sea, ground, turrets and mines. |
| `src/conjuncture/defense.rs` | `crate::conjuncture::defense` | The per-type defense weights: the threat anchors, the ring pressure, the counter-absence term and the dominant type. |
| `src/conjuncture/fold.rs` | `crate::conjuncture::fold` | The event fold: the per-type threat and suspicion, the `Phase` decay and the resync repair. |
| `src/conjuncture/mod.rs` | `crate::conjuncture::mod` | The conjuncture layer: threat types, per-type profiles, proactive recon, defense weights, event fold and the alarm structures. |
| `src/conjuncture/profile.rs` | `crate::conjuncture::profile` | The static per-type threat profiles: searchers, search surface and countermeasures. |
| `src/conjuncture/recon.rs` | `crate::conjuncture::recon` | The proactive reconnaissance: probe weight and the anchor → suspicion → frontier target selection. |
| `src/conjuncture/settings.rs` | `crate::conjuncture::settings` | The conjuncture tunables: alarm thresholds and the alarm defense bias. |
| `src/conjuncture/types.rs` | `crate::conjuncture::types` | The conjuncture value types: threat types, threat state, probes, countermeasures and the alarm signal. |
| `src/driver.rs` | `crate::driver` | The driver contract (`PlayerDriver`) and its value types. |
| `src/event/channel.rs` | `crate::event::channel` | The bounded, non-blocking driver channel. |
| `src/event/host.rs` | `crate::event::host` | The host-side adapter that runs an engine on a driver thread. |
| `src/event/mod.rs` | `crate::event::mod` | The event-driven driver adapter: threads, channels and resync. |
| `src/goal/arbiter.rs` | `crate::goal::arbiter` | The task arbiter: need/threat collection, urgencies (the Defense urgency sums the conjuncture per-type defense weights), the material audit, geography-aware scouting and the every-turn integrity audit. |
| `src/goal/fold.rs` | `crate::goal::fold` | The goal-weight event fold, the `Phase` decay and the resync rebuild. |
| `src/goal/mod.rs` | `crate::goal::mod` | The goal layer: structures, profile tables, fold and arbiter. |
| `src/goal/profile.rs` | `crate::goal::profile` | The goal → profile tables: `Goal::of_view`, `GoalProfile::for_goal` and the difficulty-gated strategy bias. |
| `src/goal/types.rs` | `crate::goal::types` | The goal layer's value types: goal, profile, needs, weights, tasks and decision records. |
| `src/host.rs` | `crate::host` | `DriverHost`: one driver per slot, budgets, timeout and fallback. |
| `src/lib.rs` | `crate` | `max_drivers` — swappable order sources (player drivers) for M.A.X. BRH. |
| `src/manifest.rs` | `crate::manifest` | The driver manifest: identity, version, capabilities and fairness. |
| `src/ownership.rs` | `crate::ownership` | The ownership filter — the honesty gate between a driver and the simulation. |
| `src/rng.rs` | `crate::rng` | The driver's own deterministic RNG. |
| `src/scripted.rs` | `crate::scripted` | The scripted demo driver: a deterministic, dependency-free `PlayerDriver`. |
| `src/strategy/mod.rs` | `crate::strategy::mod` | The strategic layer: scoring, selection, triggers and the directive. |
| `src/strategy/cooldown.rs` | `crate::strategy::cooldown` | The strategy switch cooldown on playact's `Cooldown` decorator. |
| `src/strategy/geography.rs` | `crate::strategy::geography` | The driver-side continent projection from the public map surface. |
| `src/strategy/rules.rs` | `crate::strategy::rules` | The scoring rules of the strategic layer and the single mutation point. |
| `src/strategy/triggers.rs` | `crate::strategy::triggers` | The triggers and hysteresis of the strategy switch, including the conjuncture alarm pass. |
| `src/strategy/types.rs` | `crate::strategy::types` | The strategic layer's value types: strategy, directive, settings and scores. |
| `src/strategy/units.rs` | `crate::strategy::units` | The unit-class identity predicates of the census/event pressure rows (air, armor, hull). |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/bt/blackboard_tests.rs`, `src/bt/profile_tests.rs`,
`src/conjuncture/alarm_tests.rs`, `src/conjuncture/conjuncture_tests.rs`,
`src/conjuncture/defense_tests.rs`, `src/conjuncture/fold_tests.rs`,
`src/conjuncture/recon_tests.rs`,
`src/goal/arbiter_tests.rs`, `src/goal/conjuncture_tests.rs`, `src/goal/fold_tests.rs`,
`src/goal/goal_tests.rs`, `src/goal/profile_tests.rs`, `src/host_tests.rs`,
`src/ownership_tests.rs`,
`src/rng_tests.rs`, `src/scripted_tests.rs`, `src/strategy/strategy_tests.rs`.

## Examples

| File | Purpose |
|---|---|
| `examples/bt_tick_bench.rs` | `BtDriver::tick` micro-benchmark of the playact migration (`docs/development/profiling.md`, phase 6). |
