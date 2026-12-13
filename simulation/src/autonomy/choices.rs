use super::{
    fidelity::SIGNIFICANT,
    set,
    utility::{rank, Motive},
};
use crate::citizens::{Activity, Ambition, EventOpinion, Fidelity, Location, Opinion, Role, Skill};
use crate::commands::{self, Command, Issuer};
use crate::economy::{housing::PropertyKind, labor};
use crate::ids::{BusinessId, CitizenId, EventId, HouseholdId};
use crate::world::social::Tie;
use crate::World;
use rand::Rng;
use std::cmp::Reverse;

#[derive(Clone, Copy)]
enum Choice {
    Apply(BusinessId),
    Study(BusinessId),
    Reconnect(CitizenId, Location),
    Reflect(EventId, Opinion),
    Volunteer,
    MoveIn(HouseholdId),
}

pub(super) fn deliberate(w: &mut World, id: CitizenId, school: Option<BusinessId>) -> bool {
    let c = w.citizen(id);
    if !c.fidelity.deliberates(id, w.tick) {
        return false;
    }
    let mut options = Vec::new();
    if c.seeks_work && c.is_working_age(w.tick) && w.tick.is_workday() && c.applications_today < 2 {
        let current = c
            .employment
            .as_ref()
            .map(|e| &w.businesses[e.business.idx()]);
        let wants_change = c.employment.as_ref().is_some_and(|e| e.role == Role::Staff)
            && current.is_some_and(|b| {
                b.stats.consecutive_missed_payrolls > 0
                    || b.owner
                        .is_some_and(|owner| w.social.trust(id, owner) < -0.3)
                    || c.ambition == Ambition::Wealth
            });
        if current.is_none() || (wants_change && c.applications_today == 0) {
            let depth = match c.fidelity {
                Fidelity::Ambient => 1,
                Fidelity::Persistent => 4,
                Fidelity::Important => 12,
                Fidelity::Human => 0,
            };
            let mut vacancies: Vec<_> = w
                .businesses
                .iter()
                .filter(|b| {
                    b.openings > 0
                        && !b.applicants.contains(&id)
                        && labor::qualifies(w, id, b.id)
                        && current.is_none_or(|job| b.hourly_wage > job.hourly_wage)
                })
                .map(|b| {
                    (
                        b.id,
                        Motive::Employment {
                            seeking: current.is_none(),
                            wage: b.hourly_wage,
                            aptitude: (c.skills.get(b.kind.key_skill()) / 4.0) as u8,
                        },
                    )
                })
                .collect();
            vacancies.sort_unstable_by_key(|(id, motive)| (Reverse(motive.utility()), *id));
            options.extend(
                vacancies
                    .into_iter()
                    .take(depth)
                    .map(|(id, motive)| (motive, Choice::Apply(id))),
            );
        }
    }
    if c.fidelity >= Fidelity::Persistent {
        let hour = w.tick.hour();
        if c.needs.social > 0.35 && (15..23).contains(&hour) {
            let friend = w
                .social
                .outgoing(id)
                .filter(|bond| bond.has(Tie::Friend))
                .filter(|bond| w.tick.0.saturating_sub(bond.last_interaction.0) >= 8)
                .filter(|bond| {
                    let target = w.citizen(bond.to);
                    target.is_resident()
                        && target.is_ai()
                        && target.activity != Activity::Sleeping
                        && target.activity != Activity::Working
                        && (target.location == c.location || target.location == Location::Square)
                })
                .min_by_key(|bond| (bond.last_interaction, bond.to));
            if let Some(bond) = friend {
                options.push((
                    Motive::Friendship {
                        sociability: percent(c.personality.extraversion),
                        hours_since_contact: w.tick.0 - bond.last_interaction.0,
                    },
                    Choice::Reconnect(bond.to, w.citizen(bond.to).location),
                ));
            }
        }
        let school = school.filter(|s| {
            let b = &w.businesses[s.idx()];
            b.is_open_at(w.tick) && b.stats.on_shift > 0
        });
        if let Some(school) = school {
            if c.is_adult(w.tick)
                && c.ambition == Ambition::Expertise
                && c.skills.get(Skill::Teaching) < 100.0
            {
                options.push((
                    Motive::Education {
                        curiosity: percent(c.personality.openness),
                    },
                    Choice::Study(school),
                ));
            }
        }
        if (17..22).contains(&hour)
            && c.ambition == Ambition::Service
            && c.stats
                .life
                .last_community_visit
                .is_none_or(|last| w.tick.days_since(last) >= 1)
        {
            options.push((
                Motive::Civic {
                    interest: percent(c.personality.agreeableness),
                    institutional_role: c
                        .employment
                        .as_ref()
                        .is_some_and(|e| e.role == Role::Owner),
                },
                Choice::Volunteer,
            ));
        }
        if (17..22).contains(&hour) {
            if let Some(home) = relocation(w, id) {
                options.push((
                    Motive::Relocation {
                        stress: percent(-c.mood),
                    },
                    Choice::MoveIn(home),
                ));
            }
        }
    }
    if c.fidelity == Fidelity::Important {
        if let Some((event, stance)) = unconsidered_event(w, id) {
            options.push((
                Motive::Opinion {
                    interest: percent(c.personality.openness),
                    significant: true,
                },
                Choice::Reflect(event, stance),
            ));
        }
    }
    for choice in rank(options, || w.rng.gen_range(0..=8)) {
        if take(w, id, choice) {
            return true;
        }
    }
    false
}

fn percent(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 100.0) as u8
}

pub(crate) fn relocation(w: &World, id: CitizenId) -> Option<HouseholdId> {
    let c = w.citizen(id);
    let home = &w.households[c.household.idx()];
    if !c.is_adult(w.tick) || home.members.len() != 1 || home.rent_arrears_months == 0 {
        return None;
    }
    let current_rent = w.properties[home.residence.idx()].monthly_rent;
    w.social
        .outgoing(id)
        .filter(|bond| {
            w.citizen(bond.to).is_resident()
                && bond.has(Tie::Family)
                && bond.trust >= 0.4
                && w.social.trust(bond.to, id) >= 0.4
        })
        .map(|bond| &w.households[w.citizen(bond.to).household.idx()])
        .filter(|target| {
            target.id != home.id
                && !target.dissolved
                && target.rent_arrears_months == 0
                && target
                    .members
                    .iter()
                    .all(|&member| w.citizen(member).is_ai())
        })
        .filter_map(|target| {
            let property = &w.properties[target.residence.idx()];
            let PropertyKind::Residential { capacity } = property.kind else {
                return None;
            };
            (target.members.len() < capacity as usize && property.monthly_rent < current_rent)
                .then_some((property.monthly_rent, target.id))
        })
        .min()
        .map(|(_, home)| home)
}

fn unconsidered_event(w: &World, id: CitizenId) -> Option<(EventId, Opinion)> {
    let c = w.citizen(id);
    let memory = c
        .memories
        .iter()
        .filter(|m| w.tick.0.saturating_sub(m.learned_at.0) < 24)
        .filter(|m| {
            !c.stats
                .life
                .opinions
                .iter()
                .any(|opinion| opinion.event == m.event)
        })
        .filter(|m| {
            w.events
                .get(m.event)
                .is_some_and(|event| event.importance >= SIGNIFICANT)
        })
        .max_by_key(|m| (m.learned_at, m.event))?;
    let threshold = if c.ambition == Ambition::Service {
        0.15
    } else {
        0.25
    };
    let stance = if memory.valence < -threshold {
        Opinion::Concerned
    } else if memory.valence > threshold {
        Opinion::Supportive
    } else {
        Opinion::Undecided
    };
    Some((memory.event, stance))
}

fn take(w: &mut World, id: CitizenId, choice: Choice) -> bool {
    let home = w.citizen(id).household;
    match choice {
        Choice::Apply(business) => {
            if commands::apply(
                w,
                &Issuer::Ai,
                Command::ApplyForJob {
                    citizen: id,
                    business,
                },
            )
            .is_err()
            {
                return false;
            }
            w.citizens[id.idx()].applications_today += 1;
            set(w, id, Activity::JobSeeking, Location::Square);
        }
        Choice::Study(school) => {
            let c = &mut w.citizens[id.idx()];
            c.stats.life.training_hours = c.stats.life.training_hours.saturating_add(1);
            c.skills.add(Skill::Teaching, 0.2);
            set(w, id, Activity::Studying, Location::Business(school));
        }
        Choice::Reconnect(target, location) => {
            let before = w.citizen(id).location;
            w.citizens[id.idx()].location = location;
            if commands::apply(
                w,
                &Issuer::Ai,
                Command::Talk {
                    citizen: id,
                    target,
                },
            )
            .is_err()
            {
                w.citizens[id.idx()].location = before;
                return false;
            }
            set(w, id, Activity::Socializing, location);
        }
        Choice::Reflect(event, stance) => {
            let c = &mut w.citizens[id.idx()];
            let cap = c.memory_capacity();
            let opinions = &mut c.stats.life.opinions;
            if opinions.len() == cap {
                opinions.remove(0);
            }
            opinions.push(EventOpinion { event, stance });
            set(w, id, Activity::Leisure, Location::Home(home));
        }
        Choice::Volunteer => {
            let c = &mut w.citizens[id.idx()];
            c.stats.life.community_visits = c.stats.life.community_visits.saturating_add(1);
            c.stats.life.last_community_visit = Some(w.tick);
            c.needs.social = (c.needs.social - 0.15).max(0.0);
            set(w, id, Activity::Socializing, Location::Square);
        }
        Choice::MoveIn(target) => {
            w.move_citizen(id, target);
            set(w, id, Activity::Leisure, Location::Home(target));
        }
    }
    true
}
