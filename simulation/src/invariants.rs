//! World invariants. Checked after load, in tests, and by `society-sim verify`.

use crate::citizens::{PartnerStatus, Role};
use crate::economy::housing::Occupant;
use crate::economy::ledger::EXTERNAL;
use crate::ids::{BusinessId, CitizenId, HouseholdId};
use crate::world::World;
use std::collections::BTreeSet;

pub fn check(w: &World) -> Vec<String> {
    let mut v = Vec::new();
    let mut fail = |s: String| {
        if v.len() < 100 {
            v.push(s)
        }
    };

    for (&player, story) in &w.first_days {
        if !story.valid_for(w, player) {
            fail(format!("invalid First Day scenario for {player}"));
        }
    }

    // Money.
    if w.ledger.total() != 0 {
        fail(format!(
            "ledger does not balance: sum = {}",
            w.ledger.total()
        ));
    }
    for a in &w.ledger.accounts {
        if a.id != EXTERNAL && a.balance < 0 {
            fail(format!("{} has negative balance {}", a.id, a.balance));
        }
    }
    for (i, a) in w.ledger.accounts.iter().enumerate() {
        if a.id.idx() != i {
            fail(format!("account index {i} holds {}", a.id));
        }
    }

    // Ids are dense.
    for (i, c) in w.citizens.iter().enumerate() {
        if c.id != CitizenId(i as u32) {
            fail(format!("citizen index {i} holds {}", c.id));
        }
    }
    for (i, h) in w.households.iter().enumerate() {
        if h.id != HouseholdId(i as u32) {
            fail(format!("household index {i} holds {}", h.id));
        }
    }
    for (i, b) in w.businesses.iter().enumerate() {
        if b.id != BusinessId(i as u32) {
            fail(format!("business index {i} holds {}", b.id));
        }
    }
    for (i, e) in w.events.events.iter().enumerate() {
        if e.id.idx() != i {
            fail(format!("event index {i} holds {}", e.id));
        }
        if e.tick > w.tick {
            fail(format!("{} is in the future", e.id));
        }
    }

    // Households <-> citizens.
    for h in &w.households {
        if h.dissolved != h.members.is_empty() {
            fail(format!(
                "{} dissolved={} with {} members",
                h.id,
                h.dissolved,
                h.members.len()
            ));
        }
        for &m in &h.members {
            if w.citizens
                .get(m.idx())
                .filter(|c| c.is_resident())
                .map(|c| c.household)
                != Some(h.id)
            {
                fail(format!("{} lists {m} who lives elsewhere", h.id));
            }
        }
        if !h.dissolved && w.properties[h.residence.idx()].occupant != Occupant::Household(h.id) {
            fail(format!(
                "{} residence {} is not occupied by it",
                h.id, h.residence
            ));
        }
    }
    for c in &w.citizens {
        if c.is_resident() && !w.households[c.household.idx()].members.contains(&c.id) {
            fail(format!("{} not listed in {}", c.id, c.household));
        }
        if let Some(exit) = c.population.exit {
            if !c.is_ai()
                || exit.at > w.tick
                || c.employment.is_some()
                || c.partner.is_some()
                || c.seeks_work
                || c.population.pregnancy.is_some()
            {
                fail(format!("{} has invalid departure state", c.id));
            }
        }
        if let Some([a, b]) = c.population.parents {
            if a == b
                || [a, b].into_iter().any(|id| {
                    w.citizens
                        .get(id.idx())
                        .is_none_or(|parent| parent.birth_day >= c.birth_day)
                })
            {
                fail(format!("{} has invalid parent links", c.id));
            }
        }
        if let Some(pregnancy) = c.population.pregnancy {
            if pregnancy.other_parent == c.id
                || w.citizens.get(pregnancy.other_parent.idx()).is_none()
            {
                fail(format!("{} has an invalid pregnancy", c.id));
            }
        }
        for (name, x) in [
            ("hunger", c.needs.hunger),
            ("energy", c.needs.energy),
            ("social", c.needs.social),
        ] {
            if !(0.0..=1.0).contains(&x) || x.is_nan() {
                fail(format!("{} {name} out of range: {x}", c.id));
            }
        }
        if !(-1.0..=1.0).contains(&c.mood) {
            fail(format!("{} mood out of range", c.id));
        }
        if c.memories.len() > c.memory_capacity() {
            fail(format!(
                "{} has {} memories over capacity",
                c.id,
                c.memories.len()
            ));
        }
        let mut seen = BTreeSet::new();
        for m in &c.memories {
            if m.event.idx() >= w.events.len() {
                fail(format!("{} remembers unknown {}", c.id, m.event));
            }
            if !seen.insert(m.event) {
                fail(format!("{} remembers {} twice", c.id, m.event));
            }
        }
        // Employment <-> business.
        if let Some(e) = &c.employment {
            let b = &w.businesses[e.business.idx()];
            if !b.is_operating() {
                fail(format!("{} employed at closed {}", c.id, b.id));
            }
            match e.role {
                Role::Owner if b.owner != Some(c.id) => {
                    fail(format!("{} claims to own {}", c.id, b.id))
                }
                Role::Staff if !b.employees.contains(&c.id) => {
                    fail(format!("{} not on {} staff list", c.id, b.id))
                }
                _ => {}
            }
        }
        if let Some(p) = c.partner {
            let other = &w.citizens[p.citizen.idx()];
            let mirrored = other
                .partner
                .is_some_and(|q| q.citizen == c.id && q.status == p.status);
            if !mirrored || p.citizen == c.id {
                fail(format!(
                    "{} partner link to {} is not mutual",
                    c.id, p.citizen
                ));
            }
            if matches!(p.status, PartnerStatus::Married { .. })
                && !w
                    .social
                    .has_tie(c.id, p.citizen, crate::world::social::Tie::Spouse)
            {
                fail(format!(
                    "{} married to {} without spouse tie",
                    c.id, p.citizen
                ));
            }
        }
    }

    // Businesses.
    for b in &w.businesses {
        let unique: BTreeSet<_> = b.employees.iter().collect();
        if unique.len() != b.employees.len() {
            fail(format!("{} has duplicate employees", b.id));
        }
        for &e in &b.employees {
            if w.citizens[e.idx()].employer() != Some(b.id) {
                fail(format!("{} lists {e} who works elsewhere", b.id));
            }
        }
        if b.is_operating() {
            if w.properties[b.premises.idx()].occupant != Occupant::Business(b.id) {
                fail(format!(
                    "{} premises {} not occupied by it",
                    b.id, b.premises
                ));
            }
            if let Some(o) = b.owner {
                if w.citizens[o.idx()].employer() != Some(b.id) {
                    fail(format!("{} owner {o} is not working there", b.id));
                }
            }
        } else if !b.employees.is_empty() {
            fail(format!("closed {} still has staff", b.id));
        }
    }

    // Property occupancy is one-to-one.
    for p in &w.properties {
        match p.occupant {
            Occupant::Household(h)
                if w.households[h.idx()].residence != p.id || w.households[h.idx()].dissolved =>
            {
                fail(format!("{} occupied by {h} who lives elsewhere", p.id))
            }
            Occupant::Business(b)
                if w.businesses[b.idx()].premises != p.id
                    || !w.businesses[b.idx()].is_operating() =>
            {
                fail(format!(
                    "{} occupied by {b} which is elsewhere or closed",
                    p.id
                ))
            }
            _ => {}
        }
    }

    // Social graph.
    for b in w.social.iter() {
        if b.from == b.to {
            fail(format!("self bond on {}", b.from));
        }
        for x in [b.affection, b.trust, b.respect] {
            if !(-1.0..=1.0).contains(&x) {
                fail(format!("bond {}->{} out of range", b.from, b.to));
            }
        }
    }
    v
}
