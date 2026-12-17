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
| `src/bt/blackboard.rs` | `crate::bt::blackboard` | The driver's blackboard (`W`): observation, event journal, resync history and threat map. |
| `src/bt/blackboard/value.rs` | `crate::bt::blackboard::value` | The value function: weights, integer features, lazy `V(c)` cache and target action value. |
| `src/bt/driver.rs` | `crate::bt::driver` | `BtDriver`/`SyncBtDriver` and the reference/training tree builders. |
| `src/bt/heuristics.rs` | `crate::bt::heuristics` | Chebyshev heuristics of the training tree — metric, sites and targets. |
| `src/bt/heuristics/geometry.rs` | `crate::bt::heuristics::geometry` | Chebyshev metric, cell sets, static unit data and map queries. |
| `src/bt/heuristics/scoring.rs` | `crate::bt::heuristics::scoring` | Site and target scoring, and the tree's small unit predicates. |
| `src/bt/mod.rs` | `crate::bt::mod` | The reference behavior-tree driver: re-exports and the driver factories. |
| `src/bt/profile.rs` | `crate::bt::profile` | The strategies of the original as data — profile types and constants. |
| `src/bt/profile/strategy.rs` | `crate::bt::profile::strategy` | Profile construction, the cycle cuts and the settings resolution. |
| `src/bt/profile/tables.rs` | `crate::bt::profile::tables` | The §2.1 weight, upgrade, plant and defense tables of the ten strategies. |
| `src/bt/tree.rs` | `crate::bt::tree` | Behavior-tree engine: node, operation budget and shared leaf helpers. |
| `src/bt/tree/actions.rs` | `crate::bt::tree::actions` | Action catalogue, its dispatch and the basic leaf orders. |
| `src/bt/tree/combat.rs` | `crate::bt::tree::combat` | Combat branches: engagement demand, approach and firing-ring movement. |
| `src/bt/tree/conditions.rs` | `crate::bt::tree::conditions` | Condition catalogue and its evaluation against the blackboard. |
| `src/bt/tree/construction.rs` | `crate::bt::tree::construction` | Construction branches: building sites, exits and finished work. |
| `src/bt/tree/economy.rs` | `crate::bt::tree::economy` | Economy branches: mining, production, upgrades, surveyors and scouts. |
| `src/bt/tree/endgame.rs` | `crate::bt::tree::endgame` | Finish-off branch: target choice and army concentration. |
| `src/bt/utility.rs` | `crate::bt::utility` | Playact `UtilitySelector` ranking of the tactical choices over the value function. |
| `src/driver.rs` | `crate::driver` | The driver contract (`PlayerDriver`) and its value types. |
| `src/event/channel.rs` | `crate::event::channel` | The bounded, non-blocking driver channel. |
| `src/event/host.rs` | `crate::event::host` | The host-side adapter that runs an engine on a driver thread. |
| `src/event/mod.rs` | `crate::event::mod` | The event-driven driver adapter: threads, channels and resync. |
| `src/host.rs` | `crate::host` | `DriverHost`: one driver per slot, budgets, timeout and fallback. |
| `src/lib.rs` | `crate` | `max_drivers` — swappable order sources (player drivers) for M.A.X. BRH. |
| `src/manifest.rs` | `crate::manifest` | The driver manifest: identity, version, capabilities and fairness. |
| `src/ownership.rs` | `crate::ownership` | The ownership filter — the honesty gate between a driver and the simulation. |
| `src/rng.rs` | `crate::rng` | The driver's own deterministic RNG. |
| `src/scripted.rs` | `crate::scripted` | The scripted demo driver: a deterministic, dependency-free `PlayerDriver`. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/bt/blackboard_tests.rs`, `src/bt/profile_tests.rs`, `src/host_tests.rs`,
`src/ownership_tests.rs`, `src/rng_tests.rs`, `src/scripted_tests.rs`.
