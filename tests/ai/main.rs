//! Category: ai
//!
//! AI-layer scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4): the driver
//! seams and the **strategic layer** of the driver AI (`docs/ai/`).
//!
//! * [`mock_player_view`] — the `PlayerView`-shaped mock contract (`PR-A-006`), the seam
//!   that predates the layer and still pins "the decision is a pure read of the
//!   projection";
//! * [`strategy_layer`] — the oracle scores, the triggers, the hysteresis, the event
//!   queue, the R3 override and the canonical HUD lines (`PR-A-007`–`PR-A-012`,
//!   `PR-A-016`);
//! * [`goal_strategy`] — the goal-weighted strategic choice in the tick path
//!   (`ai-goal-weight-architecture.md` §7.1, phase 6);
//! * [`conjuncture_strategy`] — the conjuncture alarm in the strategic tick
//!   (`defense-conjuncture-strategy.md` §7, phase 6);
//! * [`map_aware_strategy`] — the map signals and the §3.2 map-aware score rules of
//!   `docs/ai/map-aware-strategy.md` (`PR-A-007`, `PR-A-013`, `PR-A-014`);
//! * [`strategy_gates`] — Fair Play, determinism and CRC neutrality (`PR-A-013`–
//!   `PR-A-015`);
//! * [`strategy_live`] — a live `plugin.bt-tree` match with the layer enabled and the
//!   HUD log of switches (`PR-A-017`);
//! * [`support`] — the shared worlds/views/blackboard fixtures.

mod conjuncture_strategy;
mod goal_strategy;
mod map_aware_strategy;
mod mock_player_view;
mod strategy_gates;
mod strategy_layer;
mod strategy_live;
mod support;
