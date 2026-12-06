//! Category: economy
//!
//! Economy scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4) and
//! the `TeamUnits` seam of `docs/qa/property-registry.md` §5.3.
//!
//! `PR-E-001` (gold ore → credits) is the registry row in its `planned` state:
//! the production path lands with the refinery turn. This module pins the two
//! parts that are already canonical — the rate (`Cargo_GetGoldConsumptionRate`,
//! `cargo.cpp:257`, exposed as `cargo_gold_consumption_rate`) and the clamp
//! against the team's available gold — with a `TeamUnits` fixture and a
//! `mockall` ledger. The mock lives here, in the test crate, never in
//! `max_core` (`docs/qa/test-infrastructure-design.md` §6.2).

use max_core::cargo_gold_consumption_rate;
use max_core::enums::UnitType;
use max_core::team::TeamUnits;
use mockall::automock;
use mockall::predicate::eq;

/// The gold ledger of a team: the only surface the exchange touches.
#[automock]
pub trait GoldLedger {
    /// Current team gold.
    fn gold(&self) -> u32;
    /// Removes `amount` gold from the team.
    fn spend(&mut self, amount: u32);
    /// Adds `amount` credits to the team.
    fn credit(&mut self, amount: u32);
}

impl GoldLedger for TeamUnits {
    fn gold(&self) -> u32 {
        TeamUnits::gold(self)
    }

    fn spend(&mut self, amount: u32) {
        self.set_gold(self.gold().saturating_sub(amount));
    }

    fn credit(&mut self, amount: u32) {
        self.set_gold(self.gold().saturating_add(amount));
    }
}

/// What the refinery turn may charge: the rate, clamped to the available gold.
fn clamp_exchange(gold_available: u32, rate: i32) -> u32 {
    let rate = u32::try_from(rate).unwrap_or(0);
    gold_available.min(rate)
}

/// `PR-E-001`: the gold-refinery rate is exactly 5 per turn.
#[test]
fn gold_refinery_rate_is_five_per_turn() {
    assert_eq!(cargo_gold_consumption_rate(UnitType::GoldRefinery), 5);
    assert_eq!(cargo_gold_consumption_rate(UnitType::Tank), 0);
}

/// `PR-E-001`: the exchange charges the rate, clamped to the available gold.
#[test]
fn exchange_rate_clamps_to_the_available_gold_and_the_registry_rate() {
    let rate = cargo_gold_consumption_rate(UnitType::GoldRefinery);

    let mut team = TeamUnits::new();
    team.set_gold(3);
    let charged = clamp_exchange(team.gold(), rate);
    team.spend(charged);
    team.credit(charged);

    assert_eq!(
        charged, 3,
        "the clamp must not charge more gold than the team has"
    );
    assert_eq!(
        team.gold(),
        3,
        "the exchange is value-neutral at the same rate"
    );

    let mut ledger = MockGoldLedger::new();
    ledger.expect_gold().return_const(3u32);
    ledger
        .expect_spend()
        .with(eq(3u32))
        .times(1)
        .return_const(());
    ledger
        .expect_credit()
        .with(eq(3u32))
        .times(1)
        .return_const(());

    let charged = clamp_exchange(ledger.gold(), rate);
    ledger.spend(charged);
    ledger.credit(charged);
}
