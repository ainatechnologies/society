mod common;
use society_sim::citizens::PartnerStatus;
use society_sim::narratives::memory::KnowledgeSource;
use society_sim::{config, generator, invariants};

#[test]
fn half_year_keeps_invariants_and_society_moves() {
    let mut w = common::world(21, 600);
    for _ in 0..6 {
        w.run_days(30);
        let v = invariants::check(&w);
        assert!(v.is_empty(), "violations: {v:?}");
    }
    assert_eq!(w.ledger.total(), 0);
    let last = w.metrics.daily.last().unwrap();
    assert!(
        last.employed as f64 > last.labour_force as f64 * 0.5,
        "employment collapsed: {} of {}",
        last.employed,
        last.labour_force
    );
    assert!(last.businesses_operating >= 10);
    let c = &w.events.counts;
    for kind in ["Hired", "BecameFriends"] {
        assert!(
            c.get(kind).copied().unwrap_or(0) > 0,
            "no {kind} events: {c:?}"
        );
    }
    // News spreads second-hand.
    let second_hand = w
        .citizens
        .iter()
        .flat_map(|c| &c.memories)
        .filter(|m| !matches!(m.source, KnowledgeSource::Witnessed))
        .count();
    assert!(second_hand > 0);
    // Relationships form and some citizens are partnered.
    assert!(w.citizens.iter().any(|c| matches!(
        c.partner.map(|p| p.status),
        Some(PartnerStatus::Married { .. })
    )));
    assert!(w.citizens.iter().map(|c| c.stats.meals_eaten).sum::<u64>() > 0);
}

#[test]
fn every_scenario_survives_with_invariants() {
    for name in config::SCENARIOS {
        let mut w = generator::generate(config::scenario(name, 4, 300).unwrap());
        w.run_days(150);
        let v = invariants::check(&w);
        assert!(v.is_empty(), "{name}: {v:?}");
        assert_eq!(w.ledger.total(), 0, "{name}");
    }
}
