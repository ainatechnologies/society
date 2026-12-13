//! Conversations between co-located citizens: relationship change, friendship,
//! romance, arguments and the spread of news (gossip).

use crate::citizens::{Activity, Location, Partner, PartnerStatus};
use crate::ids::CitizenId;
use crate::narratives::events::{EventKind, Visibility};
use crate::narratives::memory::{self, KnowledgeSource, Memory};
use crate::world::social::Tie;
use crate::world::World;
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::BTreeMap;

pub fn conversations(w: &mut World) {
    let mut groups: BTreeMap<Location, Vec<CitizenId>> = BTreeMap::new();
    for c in &w.citizens {
        if !c.is_resident()
            || !c.is_ai()
            || matches!(c.activity, Activity::Sleeping | Activity::JobSeeking)
            || matches!(
                c.stats.life.routine,
                crate::citizens::RoutinePhase::CommuteToWork
                    | crate::citizens::RoutinePhase::CommuteHome
            )
        {
            continue;
        }
        groups.entry(c.location).or_default().push(c.id);
    }
    for (loc, mut members) in groups {
        if members.len() < 2 {
            continue;
        }
        members.shuffle(&mut w.rng);
        for i in (0..members.len() - 1).step_by(2) {
            let (a, b) = (members[i], members[i + 1]);
            let known = w.social.get(a, b).is_some_and(|x| x.familiarity > 0.1);
            let p = match loc {
                Location::Home(_) => 0.35,
                Location::Business(_) => {
                    if w.citizens[a.idx()].activity == Activity::Working {
                        0.25
                    } else {
                        0.6
                    }
                }
                Location::Square => 0.7,
            } * if known { 1.0 } else { 0.35 };
            if w.rng.gen::<f64>() < p {
                talk(w, a, b);
            }
        }
    }
}

/// One conversation between `a` and `b`. Also used by the `Talk` command.
pub fn talk(w: &mut World, a: CitizenId, b: CitizenId) -> bool {
    let t = w.tick;
    let (pa, pb) = (
        &w.citizens[a.idx()].personality,
        &w.citizens[b.idx()].personality,
    );
    let compat = 1.0
        - ((pa.extraversion - pb.extraversion).abs()
            + (pa.agreeableness - pb.agreeableness).abs()
            + (pa.openness - pb.openness).abs())
            / 3.0;
    let agree = (pa.agreeableness + pb.agreeableness) / 2.0;
    let neuro = (pa.neuroticism + pb.neuroticism) / 2.0;
    let existing = (w.social.affection(a, b) + w.social.affection(b, a)) / 2.0;
    let moods = (w.citizens[a.idx()].mood + w.citizens[b.idx()].mood) / 2.0;
    let p_pos =
        (0.2 + 0.4 * compat + 0.2 * agree + 0.25 * existing + 0.1 * moods).clamp(0.05, 0.95);
    let positive = w.rng.gen::<f64>() < p_pos;
    for (x, y) in [(a, b), (b, a)] {
        let bond = w.social.bond_mut(x, y, t);
        bond.familiarity = (bond.familiarity + 0.06).min(1.0);
        bond.last_interaction = t;
        bond.interactions += 1;
        if positive {
            bond.nudge(0.05 * (0.5 + compat), 0.02, 0.0);
        } else {
            bond.nudge(-0.07, -0.02, 0.0);
        }
        let c = &mut w.citizens[x.idx()];
        c.needs.social = (c.needs.social - 0.35).max(0.0);
    }
    w.today.conversations += 1;
    let both_working_same = match (
        w.citizens[a.idx()].employer(),
        w.citizens[b.idx()].employer(),
    ) {
        (Some(x), Some(y)) => x == y && w.citizens[a.idx()].activity == Activity::Working,
        _ => false,
    };
    if both_working_same && !w.social.has_tie(a, b, Tie::Coworker) {
        w.social.add_tie_pair(a, b, Tie::Coworker, Tie::Coworker, t);
    }
    if !positive {
        if neuro > 0.55 && existing < 0.0 && w.rng.gen::<f64>() < 0.15 {
            if w.social.affection(a, b) < -0.4
                && w.social.affection(b, a) < -0.4
                && !w.social.has_tie(a, b, Tie::Rival)
            {
                w.social.add_tie_pair(a, b, Tie::Rival, Tie::Rival, t);
            }
            w.record_event(EventKind::Argument { a, b }, Visibility::Participants, 0.35);
        }
        return false;
    }
    gossip(w, a, b);
    gossip(w, b, a);
    let fam =
        |w: &World, x: CitizenId, y: CitizenId| w.social.get(x, y).map_or(0.0, |b| b.familiarity);
    if !w.social.has_tie(a, b, Tie::Friend)
        && w.social.affection(a, b) >= 0.3
        && w.social.affection(b, a) >= 0.3
        && fam(w, a, b) >= 0.35
        && fam(w, b, a) >= 0.35
    {
        w.social.add_tie_pair(a, b, Tie::Friend, Tie::Friend, t);
        w.record_event(
            EventKind::BecameFriends { a, b },
            Visibility::Participants,
            0.4,
        );
    }
    let (ca, cb) = (&w.citizens[a.idx()], &w.citizens[b.idx()]);
    let eligible = ca.is_adult(t)
        && cb.is_adult(t)
        && ca.partner.is_none()
        && cb.partner.is_none()
        && ca.age_years(t).abs_diff(cb.age_years(t)) <= 12
        && !related_for_dating(w, a, b);
    if eligible
        && w.social.affection(a, b) >= 0.45
        && w.social.affection(b, a) >= 0.45
        && fam(w, a, b) >= 0.45
        && w.rng.gen::<f64>() < 0.08
    {
        let status = PartnerStatus::Dating { since: t };
        w.citizens[a.idx()].partner = Some(Partner { citizen: b, status });
        w.citizens[b.idx()].partner = Some(Partner { citizen: a, status });
        w.social.add_tie_pair(a, b, Tie::Partner, Tie::Partner, t);
        w.record_event(
            EventKind::StartedDating { a, b },
            Visibility::Participants,
            0.6,
        );
    }
    true
}

fn related_for_dating(w: &World, a: CitizenId, b: CitizenId) -> bool {
    if w.social.has_tie(a, b, Tie::Family) {
        return true;
    }
    match (
        w.citizen(a).population.parents,
        w.citizen(b).population.parents,
    ) {
        (Some(a), Some(b)) => a.iter().any(|parent| b.contains(parent)),
        (Some(parents), None) => parents.iter().any(|&p| w.social.has_tie(p, b, Tie::Family)),
        (None, Some(parents)) => parents.iter().any(|&p| w.social.has_tie(p, a, Tie::Family)),
        (None, None) => false,
    }
}

/// `teller` may pass on their most salient piece of news that `listener` does not know.
fn gossip(w: &mut World, teller: CitizenId, listener: CitizenId) {
    if w.rng.gen::<f64>() > 0.5 * w.citizens[teller.idx()].personality.extraversion + 0.1 {
        return;
    }
    let candidate = w.citizens[teller.idx()]
        .memories
        .iter()
        .filter(|m| m.salience >= 0.25 && !w.citizens[listener.idx()].knows_event(m.event))
        .max_by(|x, y| {
            x.salience
                .total_cmp(&y.salience)
                .then(y.event.cmp(&x.event))
        })
        .cloned();
    let Some(m) = candidate else { return };
    let ev = w
        .events
        .get(m.event)
        .expect("memories reference recorded events")
        .kind
        .clone();
    let source = match m.source {
        KnowledgeSource::Witnessed => KnowledgeSource::ToldBy(teller),
        _ => KnowledgeSource::Rumour,
    };
    let learned = memory::remember(
        &mut w.citizens[listener.idx()],
        Memory {
            event: m.event,
            learned_at: w.tick,
            salience: m.salience * 0.6,
            source,
            valence: ev.valence_for(listener) * 0.6,
        },
    );
    if !learned {
        return;
    }
    w.today.gossip_shared += 1;
    let t = w.tick;
    match ev {
        EventKind::LaidOff {
            citizen,
            by: Some(owner),
            ..
        } if listener != owner => {
            if w.social.has_tie(listener, citizen, Tie::Friend)
                || w.social.has_tie(listener, citizen, Tie::Family)
            {
                w.social
                    .bond_mut(listener, owner, t)
                    .nudge(-0.12, -0.1, 0.0);
            }
        }
        EventKind::PayrollMissed {
            owner: Some(owner), ..
        } if listener != owner => {
            w.social
                .bond_mut(listener, owner, t)
                .nudge(0.0, -0.05, -0.05);
        }
        EventKind::BusinessFounded { owner, .. } if listener != owner => {
            w.social.bond_mut(listener, owner, t).nudge(0.0, 0.0, 0.05);
        }
        _ => {}
    }
}
