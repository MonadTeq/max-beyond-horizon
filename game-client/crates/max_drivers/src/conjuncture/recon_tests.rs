//! Unit tests of the proactive reconnaissance (`defense-conjuncture-strategy.md`
//! §4): the per-type probe weight, the anchor → suspicion → frontier target
//! selection, the integer gains and the declaration-order tie-break.
//!
//! The selection is pure and integer-only; these tests pin the zero-knowledge
//! guarantee (every type is searched for even when nothing is visible), the
//! radar-blind infiltration probe and the deterministic ranking.

use max_core::geo::Point;
use max_core::UnitType as U;

use super::*;

fn state() -> ThreatConjuncture {
    ThreatConjuncture::default()
}

/// The initial gains are the §4 tunables: the base probe runs at zero
/// knowledge, the frontier is the weakest candidate and the cap bounds the
/// weight.
#[test]
fn the_recon_gains_are_the_documented_tunables() {
    assert_eq!(RECON_BASE, 1);
    assert_eq!(RECON_ANCHOR_GAIN, 2);
    assert_eq!(RECON_SUSPICION_GAIN, 1);
    assert_eq!(RECON_THREAT_GAIN, 2);
    assert_eq!(RECON_DOMAIN_GAIN, 1);
    assert_eq!(RECON_CAP, 32);
}

/// With no suspicion and no threat the weight is the base, and every probe is
/// the unknown-domain frontier: the recon searches for every type proactively.
#[test]
fn zero_knowledge_probes_every_type_on_the_frontier() {
    let state = state();
    let probes = proactive_recon_probes(&state);

    assert_eq!(probes.len(), ThreatType::COUNT);

    for (index, probe) in probes.into_iter().enumerate() {
        let threat_type = ThreatType::ALL[index];
        let profile = &THREAT_PROFILES[threat_type.index()];

        assert_eq!(probe.threat_type, threat_type);
        assert_eq!(probe.searcher, profile.searchers[0]);
        assert_eq!(probe.domain, ReconDomain::Frontier);
        assert_eq!(probe.weight, RECON_BASE);
        assert_eq!(probe.search_domain(), profile.search_domain);
        assert_eq!(probe.searchers(), profile.searchers);
        assert_eq!(probe.weight, recon_weight(&state, threat_type));
    }

    assert_eq!(recon_weights(&state), [RECON_BASE; ThreatType::COUNT]);
}

/// The weight adds the per-type suspicion and threat terms and ignores the
/// other types.
#[test]
fn the_probe_weight_sums_suspicion_and_threat_of_its_own_type() {
    let mut state = state();
    let naval = ThreatType::Naval.index();
    state.suspicion[naval] = 3;
    state.threat[naval] = 4;

    let expected = RECON_BASE + 3 * RECON_SUSPICION_GAIN + 4 * RECON_THREAT_GAIN;

    assert_eq!(recon_weight(&state, ThreatType::Naval), expected);
    assert_eq!(recon_weight_of(3, 4), expected);
    assert_eq!(recon_weight(&state, ThreatType::Air), RECON_BASE);
    assert_eq!(recon_weight(&state, ThreatType::Ground), RECON_BASE);
    assert_eq!(recon_weight(&state, ThreatType::Infiltration), RECON_BASE);

    let weights = recon_weights(&state);

    assert_eq!(weights[naval], expected);
    assert_eq!(weights[ThreatType::Air.index()], RECON_BASE);
}

/// The weight saturates and is clamped to `[0, RECON_CAP]`.
#[test]
fn the_probe_weight_saturates_and_caps() {
    let mut state = state();

    state.suspicion = [i32::MAX; ThreatType::COUNT];
    state.threat = [i32::MAX; ThreatType::COUNT];

    for threat_type in ThreatType::ALL {
        assert_eq!(recon_weight(&state, threat_type), RECON_CAP);
    }

    assert_eq!(recon_weight_of(i32::MAX, i32::MAX), RECON_CAP);
    assert_eq!(recon_weight_of(i32::MIN, i32::MIN), 0);
    assert_eq!(recon_weight_of(-5, 0), 0);
}

/// The three candidate scores follow the documented integer gains.
#[test]
fn the_candidate_scores_follow_the_gains() {
    assert_eq!(recon_anchor_score(10), 10 * RECON_ANCHOR_GAIN);
    assert_eq!(recon_suspicion_score(7), 7 * RECON_SUSPICION_GAIN);
    assert_eq!(recon_anchor_score(i32::MAX), i32::MAX);
    assert_eq!(recon_suspicion_score(i32::MAX), i32::MAX);
    assert_eq!(RECON_DOMAIN_GAIN, 1);
}

/// Every type probes with its profile's primary searcher and search surface.
#[test]
fn each_type_probes_with_its_profile_searcher_and_surface() {
    let state = state();

    for threat_type in ThreatType::ALL {
        let profile = &THREAT_PROFILES[threat_type.index()];
        let probe = select_recon_probe(&state, threat_type, ReconKnowledge::default());

        assert_eq!(probe.threat_type, threat_type);
        assert_eq!(probe.searcher, profile.searchers[0]);
        assert_eq!(probe.searchers(), profile.searchers);
        assert_eq!(probe.search_domain(), profile.search_domain);
        assert_eq!(probe.domain, ReconDomain::Frontier);
        assert_eq!(probe.weight, RECON_BASE);
    }
}

/// The infiltration probe is own infantry/infiltrators on the base perimeter;
/// radar is never a legal searcher.
#[test]
fn the_infiltration_probe_uses_own_infantry_on_the_perimeter() {
    let state = state();
    let probe = select_recon_probe(&state, ThreatType::Infiltration, ReconKnowledge::default());
    let profile = &THREAT_PROFILES[ThreatType::Infiltration.index()];

    assert_eq!(probe.searcher, U::Infiltrator);
    assert!(probe.searchers().contains(&U::Infiltrator));
    assert!(probe.searchers().contains(&U::Infantry));
    assert_eq!(probe.search_domain(), SearchDomain::Perimeter);
    assert_eq!(probe.searchers(), &[U::Infiltrator, U::Infantry]);
    assert_eq!(profile.search_domain, SearchDomain::Perimeter);
    assert_eq!(profile.searchers, &[U::Infiltrator, U::Infantry]);

    for radar in [U::Radar, U::Scanner, U::Awac] {
        assert!(
            !probe.searchers().contains(&radar),
            "{radar:?} must never be an infiltration searcher: radar does not see infiltrators"
        );
    }
}

/// A known anchor outranks both the suspicion and the unknown frontier.
#[test]
fn an_anchor_outranks_suspicion_and_frontier() {
    let mut state = state();
    let air = ThreatType::Air.index();
    state.suspicion[air] = 1;

    let anchor_cell = Point::new(12, 34);
    let suspicion_cell = Point::new(56, 78);
    let knowledge = ReconKnowledge {
        anchor: Some(ReconAnchor {
            cell: anchor_cell,
            weight: 5,
        }),
        suspicion: Some(suspicion_cell),
    };
    let probe = select_recon_probe(&state, ThreatType::Air, knowledge);

    assert_eq!(probe.domain, ReconDomain::Anchor { cell: anchor_cell });
    assert_eq!(probe.searcher, U::Awac);
    assert_eq!(probe.weight, RECON_BASE + RECON_SUSPICION_GAIN);
}

/// With no anchor the suspicion cell outranks the blind frontier.
#[test]
fn suspicion_outranks_the_unknown_frontier() {
    let mut state = state();
    let ground = ThreatType::Ground.index();
    let suspicion_cell = Point::new(7, 8);
    state.suspicion[ground] = 1;

    let probe = select_recon_probe(
        &state,
        ThreatType::Ground,
        ReconKnowledge {
            anchor: None,
            suspicion: Some(suspicion_cell),
        },
    );

    assert_eq!(
        probe.domain,
        ReconDomain::Suspicion {
            cell: suspicion_cell
        }
    );
    assert_eq!(probe.searcher, U::Scout);
}

/// A known suspicion cell whose type has no suspicion weight loses to the
/// frontier; the frontier is the zero-knowledge default.
#[test]
fn zero_suspicion_falls_through_to_the_frontier() {
    let state = state();
    let probe = select_recon_probe(
        &state,
        ThreatType::Ground,
        ReconKnowledge {
            anchor: None,
            suspicion: Some(Point::new(1, 2)),
        },
    );

    assert_eq!(probe.domain, ReconDomain::Frontier);
}

/// Ties keep the candidate priority order: anchor before suspicion before
/// frontier.
#[test]
fn ties_keep_the_anchor_suspicion_frontier_order() {
    let mut state = state();
    let naval = ThreatType::Naval.index();

    // anchor 2 × 2 == suspicion 4 × 1
    state.suspicion[naval] = 4;
    let anchor_cell = Point::new(2, 2);
    let suspicion_cell = Point::new(3, 3);
    let tie = select_recon_probe(
        &state,
        ThreatType::Naval,
        ReconKnowledge {
            anchor: Some(ReconAnchor {
                cell: anchor_cell,
                weight: 2,
            }),
            suspicion: Some(suspicion_cell),
        },
    );

    assert_eq!(tie.domain, ReconDomain::Anchor { cell: anchor_cell });

    // suspicion 1 × 1 == frontier 1: the suspicion wins the tie.
    state.suspicion[naval] = 1;
    let suspicion_wins = select_recon_probe(
        &state,
        ThreatType::Naval,
        ReconKnowledge {
            anchor: None,
            suspicion: Some(suspicion_cell),
        },
    );

    assert_eq!(
        suspicion_wins.domain,
        ReconDomain::Suspicion {
            cell: suspicion_cell
        }
    );
}

/// A zero-weight anchor does not beat the frontier.
#[test]
fn a_zero_weight_anchor_loses_to_the_frontier() {
    let state = state();
    let probe = select_recon_probe(
        &state,
        ThreatType::Naval,
        ReconKnowledge {
            anchor: Some(ReconAnchor {
                cell: Point::new(4, 4),
                weight: 0,
            }),
            suspicion: None,
        },
    );

    assert_eq!(probe.domain, ReconDomain::Frontier);
}

/// The selection of each type reads only its own suspicion weight.
#[test]
fn the_selection_is_per_type() {
    let mut state = state();
    state.suspicion[ThreatType::Naval.index()] = 9;
    state.suspicion[ThreatType::Air.index()] = 2;

    let knowledge = [
        ReconKnowledge::default(),
        ReconKnowledge {
            anchor: None,
            suspicion: Some(Point::new(10, 20)),
        },
        ReconKnowledge::default(),
        ReconKnowledge::default(),
    ];
    let probes = recon_probes(&state, &knowledge);

    assert_eq!(
        probes[ThreatType::Air.index()].domain,
        ReconDomain::Suspicion {
            cell: Point::new(10, 20)
        }
    );
    assert_eq!(
        probes[ThreatType::Naval.index()].domain,
        ReconDomain::Frontier,
        "the naval suspicion weight alone has no naval cell to target"
    );
    assert_eq!(
        probes[ThreatType::Naval.index()].weight,
        RECON_BASE + 9 * RECON_SUSPICION_GAIN
    );
    assert_eq!(
        probes[ThreatType::Air.index()].weight,
        RECON_BASE + 2 * RECON_SUSPICION_GAIN
    );
}

/// The selection is a pure function of its inputs: repeated calls are equal and
/// the knowledge record does not mutate.
#[test]
fn the_selection_is_repeatable() {
    let mut state = state();
    state.threat[ThreatType::Ground.index()] = 6;
    state.suspicion[ThreatType::Ground.index()] = 3;

    let knowledge = ReconKnowledge {
        anchor: Some(ReconAnchor {
            cell: Point::new(11, 22),
            weight: 3,
        }),
        suspicion: Some(Point::new(33, 44)),
    };

    let first = select_recon_probe(&state, ThreatType::Ground, knowledge);
    let second = select_recon_probe(&state, ThreatType::Ground, knowledge);

    assert_eq!(first, second);
    assert_eq!(knowledge.anchor.unwrap().cell, Point::new(11, 22));
    assert_eq!(knowledge.suspicion.unwrap(), Point::new(33, 44));
}
