//! Human-readable rendering of events: the settlement's chronicle.

use crate::format_money;
use crate::narratives::events::{EventKind, WorldEvent};
use crate::world::World;

pub fn describe(w: &World, e: &WorldEvent) -> String {
    let n = |c: crate::ids::CitizenId| w.citizens[c.idx()].full_name();
    let b = |b: crate::ids::BusinessId| w.businesses[b.idx()].name.clone();
    let h =
        |h: crate::ids::HouseholdId| format!("the {} household", w.households[h.idx()].family_name);
    let text = match &e.kind {
        EventKind::Hired { citizen, business } => {
            format!("{} was hired at {}.", n(*citizen), b(*business))
        }
        EventKind::LaidOff {
            citizen,
            business,
            by,
        } => match by {
            Some(o) => format!(
                "{} was laid off from {} by {}.",
                n(*citizen),
                b(*business),
                n(*o)
            ),
            None => format!("{} lost their job at {}.", n(*citizen), b(*business)),
        },
        EventKind::Quit { citizen, business } => format!("{} quit {}.", n(*citizen), b(*business)),
        EventKind::BusinessFounded {
            business,
            owner,
            kind,
        } => format!(
            "{} opened {}, a new {}.",
            n(*owner),
            b(*business),
            kind.label()
        ),
        EventKind::BusinessClosed {
            business, reason, ..
        } => format!("{} closed its doors ({reason}).", b(*business)),
        EventKind::PayrollMissed { business, .. } => format!(
            "{} could not pay its staff in full this week.",
            b(*business)
        ),
        EventKind::BecameFriends { a, b: c } => format!("{} and {} became friends.", n(*a), n(*c)),
        EventKind::Argument { a, b: c } => {
            format!("{} and {} had a heated argument.", n(*a), n(*c))
        }
        EventKind::StartedDating { a, b: c } => {
            format!("{} and {} started seeing each other.", n(*a), n(*c))
        }
        EventKind::BrokeUp { a, b: c } => format!("{} and {} broke up.", n(*a), n(*c)),
        EventKind::Married { a, b: c } => format!("{} and {} were married.", n(*a), n(*c)),
        EventKind::MovedIn { citizen, household } => {
            format!("{} moved in with {}.", n(*citizen), h(*household))
        }
        EventKind::RentArrears { household, months } => {
            format!("{} is {months} month(s) behind on rent.", h(*household))
        }
        EventKind::Evicted { household, .. } => format!(
            "{} was evicted and moved into public housing.",
            h(*household)
        ),
        EventKind::WentHungry { citizen } => format!("{} went hungry.", n(*citizen)),
        EventKind::ComingOfAge { citizen } => format!("{} came of age.", n(*citizen)),
        EventKind::TaxRateChanged {
            old_percent,
            new_percent,
        } => format!(
            "The municipal council changed income tax from {old_percent}% to {new_percent}%."
        ),
        EventKind::Gift { from, to, amount } => {
            format!("{} gave {} {}.", n(*from), n(*to), format_money(*amount))
        }
    };
    format!("[{}] {}", e.tick, text)
}

/// The most important events, oldest first.
pub fn notable(w: &World, min_importance: f64, limit: usize) -> Vec<String> {
    let mut picked: Vec<&WorldEvent> = w
        .events
        .events
        .iter()
        .filter(|e| e.importance >= min_importance)
        .collect();
    if picked.len() > limit {
        let step = picked.len() as f64 / limit as f64;
        picked = (0..limit)
            .map(|i| picked[(i as f64 * step) as usize])
            .collect();
    }
    picked.into_iter().map(|e| describe(w, e)).collect()
}
