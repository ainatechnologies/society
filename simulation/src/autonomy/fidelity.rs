use crate::citizens::{Controller, Fidelity, Role};
use crate::ids::CitizenId;
use crate::time::Tick;
use crate::world::social::Tie;
use crate::World;

const RELEVANCE_HOURS: u64 = 24;
pub(super) const SIGNIFICANT: f64 = 0.7;

impl Fidelity {
    pub fn deliberates(self, id: CitizenId, tick: Tick) -> bool {
        let interval = match self {
            Self::Ambient => 3,
            Self::Persistent => 2,
            Self::Important => 1,
            Self::Human => return false,
        };
        tick.0 % interval == (interval - u64::from(id.0) % interval) % interval
    }
}

pub(super) fn refresh(w: &mut World) {
    let any_online = w.citizens.iter().any(|c| !c.is_ai() && online(w, c.id));
    for index in 0..w.citizens.len() {
        let c = &w.citizens[index];
        if !c.is_resident() {
            continue;
        }
        let tier = if !c.is_ai() {
            Fidelity::Human
        } else {
            let active_player_relevant = any_online
                && (w.households[c.household.idx()]
                    .members
                    .iter()
                    .any(|id| online(w, *id))
                    || w.social.outgoing(c.id).any(|bond| {
                        (bond.has(Tie::Friend)
                            || bond.has(Tie::Family)
                            || bond.has(Tie::Spouse)
                            || bond.has(Tie::Partner))
                            && online(w, bond.to)
                    }));
            let has_significant_experience = c.memories.iter().any(|memory| {
                w.tick.0.saturating_sub(memory.learned_at.0) < RELEVANCE_HOURS
                    && w.events
                        .get(memory.event)
                        .is_some_and(|event| event.importance >= SIGNIFICANT)
            });
            if c.employment.as_ref().is_some_and(|e| e.role == Role::Owner)
                || active_player_relevant
                || has_significant_experience
            {
                Fidelity::Important
            } else if c.is_adult(w.tick) {
                Fidelity::Persistent
            } else {
                Fidelity::Ambient
            }
        };
        let c = &mut w.citizens[index];
        c.fidelity = tier;
        let cap = c.memory_capacity();
        if c.memories.len() > cap {
            c.memories.sort_by(|a, b| {
                b.salience
                    .total_cmp(&a.salience)
                    .then(a.event.cmp(&b.event))
            });
            c.memories.truncate(cap);
            c.memories.sort_by_key(|m| m.event);
        }
    }
}

fn online(w: &World, id: CitizenId) -> bool {
    matches!(
        w.citizen(id).controller,
        Controller::Human { online: true, .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deliberate_less_often_at_lower_fidelity() {
        for (tier, expected) in [
            (Fidelity::Ambient, 8),
            (Fidelity::Persistent, 12),
            (Fidelity::Important, 24),
            (Fidelity::Human, 0),
        ] {
            let count = (0..24)
                .filter(|&hour| tier.deliberates(CitizenId(2), Tick(hour)))
                .count();
            assert_eq!(count, expected);
        }
    }
}
