//! The proactive reconnaissance of the conjuncture layer
//! (`docs/ai/defense-conjuncture-strategy.md` §4).
//!
//! Every [`ThreatType`] gets one probe: the own **searcher** and **search
//! surface** come from the static [`super::THREAT_PROFILES`] table, and the
//! probe **target** is chosen among three candidate classes — the known anchor,
//! the suspicion cell and the unknown-domain frontier — by an integer score with
//! a declaration-order tie-break (anchor → suspicion → frontier).
//!
//! The probe always exists: [`RECON_DOMAIN_GAIN`] ranks the frontier even when
//! no anchor or suspicion cell is known and the threat state is zero, so the
//! search for a threat type starts **before** anything of that type is visible
//! (`RECON_BASE` keeps the weight positive). The selection is pure, integer
//! only and consumes no RNG; this module is not wired into the driver tick path.
//!
//! **The hard rule.** The Infiltration searcher is own `Infiltrator`/`Infantry`
//! and its surface is the own base perimeter (`SearchDomain::Perimeter`); radar
//! never sees an infiltrator, so a radar searcher is not a legal infiltration
//! probe (§4).

use max_core::enums::UnitType;
use max_core::geo::Point;

use super::{ReconDomain, ReconProbe, ThreatConjuncture, ThreatType, THREAT_PROFILES};

/// The factor of an anchor's weight in the anchor candidate score.
pub const RECON_ANCHOR_GAIN: i32 = 2;
/// The factor of the per-type suspicion in both the suspicion candidate score and
/// the probe weight.
pub const RECON_SUSPICION_GAIN: i32 = 1;
/// The factor of the per-type threat in the probe weight.
pub const RECON_THREAT_GAIN: i32 = 2;
/// The constant score of the unknown-domain frontier candidate.
pub const RECON_DOMAIN_GAIN: i32 = 1;
/// The base probe weight — the probe runs even with zero knowledge.
pub const RECON_BASE: i32 = 1;
/// The upper bound of the probe weight.
pub const RECON_CAP: i32 = 32;

/// The known anchor of one threat type: the last-seen cell and its weight.
///
/// This is the input form of the per-type `ThreatMemory` anchor (§4); the memory
/// layer is not implemented yet, so the caller supplies the record explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconAnchor {
    /// The last-seen cell of the anchor.
    pub cell: Point,
    /// The anchor weight (`ThreatMemory` anchor weight).
    pub weight: i32,
}

/// The target candidates known for one type's proactive probe (§4).
///
/// The frontier candidate is implicit: it always exists on the type's search
/// surface and needs no known cell here. A missing anchor or suspicion cell only
/// removes that candidate from the ranking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReconKnowledge {
    /// The type's strongest known anchor, if any.
    pub anchor: Option<ReconAnchor>,
    /// The suspicion cell of the type, if any.
    pub suspicion: Option<Point>,
}

/// The candidate score of a known anchor: `anchor.weight × RECON_ANCHOR_GAIN`.
///
/// The multiplication saturates; the reference game's anchor weight is a small
/// non-negative integer.
pub fn recon_anchor_score(weight: i32) -> i32 {
    weight.saturating_mul(RECON_ANCHOR_GAIN)
}

/// The candidate score of the per-type suspicion:
/// `suspicion(T) × RECON_SUSPICION_GAIN`.
///
/// The multiplication saturates.
pub fn recon_suspicion_score(suspicion: i32) -> i32 {
    suspicion.saturating_mul(RECON_SUSPICION_GAIN)
}

/// The probe weight of one type:
///
/// ```text
/// RECON_BASE + suspicion(T) × RECON_SUSPICION_GAIN
///            + threat(T) × RECON_THREAT_GAIN
/// ```
///
/// The terms add with saturation and the result is clamped to
/// `[0, RECON_CAP]`; the base keeps the probe alive at zero knowledge, so the
/// type is searched for even when nothing is visible.
pub fn recon_weight_of(suspicion: i32, threat: i32) -> i32 {
    RECON_BASE
        .saturating_add(suspicion.saturating_mul(RECON_SUSPICION_GAIN))
        .saturating_add(threat.saturating_mul(RECON_THREAT_GAIN))
        .clamp(0, RECON_CAP)
}

/// The probe weight of `threat_type` from the conjuncture fold.
pub fn recon_weight(state: &ThreatConjuncture, threat_type: ThreatType) -> i32 {
    let index = threat_type.index();

    recon_weight_of(state.suspicion[index], state.threat[index])
}

/// The probe weight of every type, in [`ThreatType::ALL`] order.
pub fn recon_weights(state: &ThreatConjuncture) -> [i32; ThreatType::COUNT] {
    ThreatType::ALL.map(|threat_type| recon_weight(state, threat_type))
}

/// Chooses the probe target of one type among the anchor, suspicion and frontier
/// candidates.
///
/// The candidates are evaluated in priority order — anchor, suspicion, frontier —
/// and the highest integer score wins; an equal score keeps the earlier
/// candidate, so a tie never falls through to the blind frontier while a known
/// candidate is equally strong. The frontier is always present with
/// [`RECON_DOMAIN_GAIN`].
pub fn choose_recon_domain(
    state: &ThreatConjuncture,
    threat_type: ThreatType,
    knowledge: ReconKnowledge,
) -> ReconDomain {
    let index = threat_type.index();
    let mut chosen: Option<(i32, ReconDomain)> = None;

    if let Some(anchor) = knowledge.anchor {
        chosen = Some((
            recon_anchor_score(anchor.weight),
            ReconDomain::Anchor { cell: anchor.cell },
        ));
    }

    if let Some(cell) = knowledge.suspicion {
        let score = recon_suspicion_score(state.suspicion[index]);

        if chosen.is_none_or(|(best, _)| score > best) {
            chosen = Some((score, ReconDomain::Suspicion { cell }));
        }
    }

    if chosen.is_none_or(|(best, _)| RECON_DOMAIN_GAIN > best) {
        Some((RECON_DOMAIN_GAIN, ReconDomain::Frontier))
    } else {
        chosen
    }
    .map_or(ReconDomain::Frontier, |(_, domain)| domain)
}

/// Selects the proactive probe of one type: the profile's primary searcher, the
/// target candidate class and the probe weight.
pub fn select_recon_probe(
    state: &ThreatConjuncture,
    threat_type: ThreatType,
    knowledge: ReconKnowledge,
) -> ReconProbe {
    let profile = &THREAT_PROFILES[threat_type.index()];
    let searcher = profile
        .searchers
        .first()
        .copied()
        .expect("every static threat profile lists at least one searcher");

    ReconProbe {
        threat_type,
        searcher,
        domain: choose_recon_domain(state, threat_type, knowledge),
        weight: recon_weight(state, threat_type),
    }
}

/// Selects the proactive probe of every type, in [`ThreatType::ALL`] order.
pub fn recon_probes(
    state: &ThreatConjuncture,
    knowledge: &[ReconKnowledge; ThreatType::COUNT],
) -> [ReconProbe; ThreatType::COUNT] {
    ThreatType::ALL
        .map(|threat_type| select_recon_probe(state, threat_type, knowledge[threat_type.index()]))
}

/// The zero-knowledge probes of every type: every target is the unknown-domain
/// frontier, so the search runs for every type even when nothing is visible.
pub fn proactive_recon_probes(state: &ThreatConjuncture) -> [ReconProbe; ThreatType::COUNT] {
    recon_probes(state, &[ReconKnowledge::default(); ThreatType::COUNT])
}

impl ReconProbe {
    /// The search surface of the probe's threat type (§4 table).
    pub fn search_domain(&self) -> super::SearchDomain {
        THREAT_PROFILES[self.threat_type.index()].search_domain
    }

    /// The own searcher roster of the probe's threat type, primary first (§4).
    pub fn searchers(&self) -> &'static [UnitType] {
        THREAT_PROFILES[self.threat_type.index()].searchers
    }
}
