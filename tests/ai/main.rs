//! Category: ai
//!
//! AI-layer scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4):
//! the driver/LLM/strategy seams before the strategic layer lands.
//!
//! The `evaluate_strategy` contract of `telemetry-catalog.md` §4 and
//! `docs/ai/strategic-layer-design.md` §4 (D7) is not implemented yet; this
//! module pins the contract with a `PlayerView`-shaped mock (`PR-A-006`,
//! `docs/qa/property-registry.md` §5.1): the decision is a pure read of the
//! projected view, with no access to the canonical state.

mod mock_player_view;
