//! Persistent social graph. Bonds are directional and multi-dimensional: A may respect
//! B professionally while disliking B personally (directive section 10).

use crate::citizens::{Citizen, Controller};
use crate::ids::CitizenId;
use crate::narratives::events::{EventKind, Visibility, WorldEvent};
use crate::relationships::{
    CitizenKind, RelationshipKind, RelationshipSimulation, ResolvedVisibility, SocialConsequence,
    SocialError, SocialEvent, SocialSimulationContract, TieStatus,
};
use crate::time::Tick;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Tie {
    Family,
    Spouse,
    Partner,
    Friend,
    Coworker,
    Employer,
    Employee,
    Rival,
}

/// How `from` feels about `to`.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Bond {
    pub from: CitizenId,
    pub to: CitizenId,
    /// Personal liking, -1..1.
    pub affection: f64,
    /// Belief that `to` is reliable/honest, -1..1.
    pub trust: f64,
    /// Professional/competence regard, -1..1.
    pub respect: f64,
    /// How well `from` knows `to`, 0..1.
    pub familiarity: f64,
    pub ties: Vec<Tie>,
    pub last_interaction: Tick,
    pub interactions: u32,
}

impl Bond {
    fn new(from: CitizenId, to: CitizenId, tick: Tick) -> Bond {
        Bond {
            from,
            to,
            affection: 0.0,
            trust: 0.0,
            respect: 0.0,
            familiarity: 0.0,
            ties: Vec::new(),
            last_interaction: tick,
            interactions: 0,
        }
    }
    pub fn has(&self, tie: Tie) -> bool {
        self.ties.binary_search(&tie).is_ok()
    }
    pub fn nudge(&mut self, affection: f64, trust: f64, respect: f64) {
        self.affection = (self.affection + affection).clamp(-1.0, 1.0);
        self.trust = (self.trust + trust).clamp(-1.0, 1.0);
        self.respect = (self.respect + respect).clamp(-1.0, 1.0);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SocialGraph {
    #[serde(serialize_with = "ser_bonds", deserialize_with = "de_bonds")]
    bonds: BTreeMap<(CitizenId, CitizenId), Bond>,
    #[serde(default)]
    relationships: RelationshipSimulation,
}

fn ser_bonds<S: Serializer>(
    m: &BTreeMap<(CitizenId, CitizenId), Bond>,
    s: S,
) -> Result<S::Ok, S::Error> {
    s.collect_seq(m.values())
}

fn de_bonds<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<(CitizenId, CitizenId), Bond>, D::Error> {
    let v: Vec<Bond> = Vec::deserialize(d)?;
    Ok(v.into_iter().map(|b| ((b.from, b.to), b)).collect())
}

impl SocialGraph {
    /// Engine-only persistent memory and relationship history.
    pub fn relationships(&self) -> &RelationshipSimulation {
        &self.relationships
    }

    pub(super) fn register_citizens(&mut self, citizens: &[Citizen], tick: Tick) {
        for citizen in &citizens[self.relationships.registered_citizens()..] {
            let kind = match citizen.controller {
                Controller::Ai => CitizenKind::AiCitizen,
                Controller::Human { .. } => CitizenKind::HumanPlayer,
            };
            self.relationships
                .apply_event(
                    tick,
                    SocialEvent::RegisterCitizen {
                        citizen: citizen.id,
                        kind,
                    },
                )
                .expect("new world citizen registers once");
        }
    }

    pub(super) fn record_world_event(
        &mut self,
        event: &WorldEvent,
        witnesses: BTreeSet<CitizenId>,
        detail: String,
    ) {
        let visibility = match event.visibility {
            Visibility::Participants => ResolvedVisibility::Participants(witnesses),
            Visibility::Household(_) => ResolvedVisibility::Household(witnesses),
            Visibility::Workplace(_) => ResolvedVisibility::Workplace(witnesses),
            Visibility::Public => ResolvedVisibility::Public {
                witnesses,
                broadcast_to: BTreeSet::new(),
            },
        };
        let observed = self
            .relationships
            .apply_event(
                event.tick,
                SocialEvent::ObserveWorldEvent {
                    id: event.id,
                    visibility,
                    topic: event.kind.name().into(),
                    detail,
                    significance: event.importance.clamp(0.0, 1.0) as f32,
                },
            )
            .expect("new world event has valid witnesses and tick");

        let (a, b, ending, starting) = match event.kind {
            EventKind::BecameFriends { a, b } => (a, b, None, Some(RelationshipKind::Friendship)),
            EventKind::StartedDating { a, b } => (a, b, None, Some(RelationshipKind::Romantic)),
            EventKind::BrokeUp { a, b } => (a, b, Some(RelationshipKind::Romantic), None),
            EventKind::Married { a, b } => (
                a,
                b,
                Some(RelationshipKind::Romantic),
                Some(RelationshipKind::Marriage),
            ),
            EventKind::Argument { a, b } => (a, b, None, None),
            _ => return,
        };
        for (from, to) in [(a, b), (b, a)] {
            for (kind, status) in [(ending, TieStatus::Former), (starting, TieStatus::Active)] {
                if let Some(kind) = kind {
                    match self.relationships.apply_event(
                        event.tick,
                        SocialEvent::SetTie {
                            from,
                            to,
                            kind,
                            status,
                        },
                    ) {
                        Ok(_)
                        | Err(
                            SocialError::UnknownTie
                            | SocialError::ConsentRequired
                            | SocialError::PrivacyDenied
                            | SocialError::Blocked,
                        ) => {}
                        Err(error) => panic!("invalid world relationship event: {error:?}"),
                    }
                }
            }
            if let Some(memory) = observed.iter().find_map(|change| match change {
                SocialConsequence::MemoryRecorded { citizen, id } if *citizen == from => Some(*id),
                _ => None,
            }) {
                self.relationships
                    .apply_event(
                        event.tick,
                        SocialEvent::LinkSharedExperience { from, to, memory },
                    )
                    .expect("both participants directly witnessed the world event");
            }
        }
    }

    pub(super) fn tick_daily(&mut self, tick: Tick) {
        self.relationships.tick_daily(tick);
    }

    pub fn get(&self, from: CitizenId, to: CitizenId) -> Option<&Bond> {
        self.bonds.get(&(from, to))
    }
    pub fn bond_mut(&mut self, from: CitizenId, to: CitizenId, tick: Tick) -> &mut Bond {
        debug_assert_ne!(from, to);
        self.bonds
            .entry((from, to))
            .or_insert_with(|| Bond::new(from, to, tick))
    }
    pub fn affection(&self, from: CitizenId, to: CitizenId) -> f64 {
        self.get(from, to).map_or(0.0, |b| b.affection)
    }
    pub fn trust(&self, from: CitizenId, to: CitizenId) -> f64 {
        self.get(from, to).map_or(0.0, |b| b.trust)
    }
    pub fn has_tie(&self, from: CitizenId, to: CitizenId, tie: Tie) -> bool {
        self.get(from, to).is_some_and(|b| b.has(tie))
    }
    /// Adds `tie` from a to b and `reverse` from b to a.
    pub fn add_tie_pair(&mut self, a: CitizenId, b: CitizenId, tie: Tie, reverse: Tie, tick: Tick) {
        for (x, y, t) in [(a, b, tie), (b, a, reverse)] {
            let bond = self.bond_mut(x, y, tick);
            if let Err(pos) = bond.ties.binary_search(&t) {
                bond.ties.insert(pos, t);
            }
        }
    }
    pub fn remove_tie_pair(&mut self, a: CitizenId, b: CitizenId, tie: Tie, reverse: Tie) {
        for (x, y, t) in [(a, b, tie), (b, a, reverse)] {
            if let Some(bond) = self.bonds.get_mut(&(x, y)) {
                bond.ties.retain(|&z| z != t);
            }
        }
    }
    pub fn outgoing(&self, from: CitizenId) -> impl Iterator<Item = &Bond> {
        self.bonds
            .range((from, CitizenId(0))..=(from, CitizenId(u32::MAX)))
            .map(|(_, b)| b)
    }
    pub fn friends_of(&self, c: CitizenId) -> Vec<CitizenId> {
        self.outgoing(c)
            .filter(|b| b.has(Tie::Friend))
            .map(|b| b.to)
            .collect()
    }
    pub fn len(&self) -> usize {
        self.bonds.len()
    }
    pub fn is_empty(&self) -> bool {
        self.bonds.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &Bond> {
        self.bonds.values()
    }
    /// Number of unordered pairs that share `tie` in both directions.
    pub fn mutual_pairs(&self, tie: Tie) -> usize {
        self.bonds
            .values()
            .filter(|b| b.from < b.to && b.has(tie) && self.has_tie(b.to, b.from, tie))
            .count()
    }
    /// Weekly drift: unattended acquaintances fade, strong feelings soften slowly.
    /// Family and spouses do not fade.
    pub fn decay(&mut self, now: Tick) {
        self.relationships.tick_weekly(now);
        for b in self.bonds.values_mut() {
            if b.has(Tie::Family) || b.has(Tie::Spouse) {
                continue;
            }
            if now.days_since(b.last_interaction) > 14 {
                b.familiarity *= 0.9;
                b.affection *= 0.97;
                b.trust *= 0.98;
            }
        }
        // Forget passing acquaintances so the graph stays bounded.
        self.bonds.retain(|_, b| {
            !(b.ties.is_empty()
                && b.familiarity < 0.05
                && b.affection.abs() < 0.1
                && b.trust.abs() < 0.1)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relationships::Dimensions;
    use crate::time::{DAYS_PER_WEEK, HOURS_PER_DAY};

    #[test]
    fn world_weekly_tick_drifts_section_10_relationships() {
        let mut world =
            crate::generator::generate(crate::config::scenario("baseline", 1, 40).unwrap());
        let (from, to) = (CitizenId(0), CitizenId(1));
        world.social.register_citizens(&world.citizens, world.tick);
        world
            .social
            .relationships
            .apply_event(
                world.tick,
                SocialEvent::AdjustRelationship {
                    from,
                    to,
                    delta: Dimensions {
                        resentment: 0.5,
                        ..Dimensions::default()
                    },
                },
            )
            .unwrap();
        world.run_days(DAYS_PER_WEEK);
        let resentment = |graph: &SocialGraph| {
            graph
                .relationships()
                .relationship(from, to)
                .unwrap()
                .dimensions
                .resentment
        };
        assert_eq!(resentment(&world.social), 0.5);
        assert_eq!(world.tick.0, DAYS_PER_WEEK * HOURS_PER_DAY);
        world.step();
        assert_eq!(resentment(&world.social), 0.49);
    }
}
