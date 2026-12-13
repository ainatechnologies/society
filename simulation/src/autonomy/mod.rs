//! Citizen autonomy: each hour every citizen updates needs and chooses an activity
//! from their needs, obligations, personality, money and relationships. Online human
//! characters are never moved by the engine; offline ones follow their delegation.

mod choices;
mod fidelity;
pub mod social;
mod utility;

#[cfg(test)]
mod tests;

use crate::citizens::{
    Activity, AutonomyMode, Citizen, Location, OfflineDelegation, PartnerStatus, Role, RoutinePhase,
};
use crate::commands::{self, Command, Issuer, Outcome};
use crate::economy::{labor, market, BusinessKind};
use crate::ids::{BusinessId, CitizenId};
use crate::narratives::events::{EventKind, Visibility};
use crate::narratives::memory;
use crate::time::DAYS_PER_YEAR;
use crate::world::social::Tie;
use crate::world::World;
use rand::Rng;

pub(crate) const MAX_WEEKLY_HOURS: u32 = 54;

fn update_needs(w: &mut World) {
    let day = w.tick.day_index();
    for c in &mut w.citizens {
        if !c.is_resident() {
            continue;
        }
        let asleep = c.activity == Activity::Sleeping;
        if asleep {
            c.needs.energy -= 0.12;
            c.needs.hunger += 0.02;
        } else {
            c.needs.energy += 0.055;
            c.needs.hunger += 0.06;
        }
        c.needs.social += 0.004 + 0.012 * c.personality.extraversion;
        c.needs.energy = c.needs.energy.clamp(0.0, 1.0);
        c.needs.social = c.needs.social.clamp(0.0, 1.0);
        c.needs.hunger = c.needs.hunger.clamp(0.0, 1.0);
        if c.needs.hunger >= 1.0 {
            c.stats.hungry_hours += 1;
            if c.stats.last_hungry_event_day != Some(day) {
                w.today.hungry_citizens += 1;
            }
        }
        let employed_or_content = c.employment.is_some() || !c.seeks_work;
        let target = 0.35 - c.needs.hunger * 0.5 - c.needs.energy * 0.15 - c.needs.social * 0.2
            + if employed_or_content { 0.1 } else { -0.1 }
            - c.personality.neuroticism * 0.1;
        c.mood += (target - c.mood) * 0.02;
        c.mood = c.mood.clamp(-1.0, 1.0);
    }
}

fn record_hunger(w: &mut World, c: CitizenId) {
    let day = w.tick.day_index();
    let cit = &mut w.citizens[c.idx()];
    if cit.needs.hunger < 1.0 {
        return;
    }
    let last = cit.stats.last_hungry_event_day;
    cit.stats.last_hungry_event_day = Some(day);
    if last.is_none_or(|d| day >= d + 7) {
        let hh = cit.household;
        w.record_event(
            EventKind::WentHungry { citizen: c },
            Visibility::Household(hh),
            0.3,
        );
    }
}

fn eat_at_home(w: &mut World, c: CitizenId) -> bool {
    let hh = w.citizens[c.idx()].household;
    if w.households[hh.idx()].food == 0 {
        return false;
    }
    w.households[hh.idx()].food -= 1;
    let cit = &mut w.citizens[c.idx()];
    cit.needs.hunger = (cit.needs.hunger - 0.6).max(0.0);
    cit.stats.meals_eaten += 1;
    true
}

fn buy_groceries(w: &mut World, c: CitizenId, full: bool) -> bool {
    if full {
        commands::apply(w, &Issuer::Ai, Command::BuyGroceries { citizen: c }).is_ok()
    } else {
        let home = w.citizen(c).household;
        market::buy_food(w, c, home) > 0
    }
}

fn set(w: &mut World, c: CitizenId, activity: Activity, location: Location) {
    let cit = &mut w.citizens[c.idx()];
    cit.activity = activity;
    cit.location = location;
}

fn available_worker(citizen: &Citizen) -> Option<BusinessId> {
    let employment = citizen.employment.as_ref()?;
    (employment.hours_this_week < MAX_WEEKLY_HOURS && citizen.needs.energy <= 0.95)
        .then_some(employment.business)
}

fn record_on_shift(w: &mut World, b: BusinessId) {
    let tick = w.tick.0;
    let stats = &mut w.businesses[b.idx()].stats;
    if stats.on_shift_hour != tick {
        stats.on_shift_hour = tick;
        stats.on_shift = 0;
    }
    stats.on_shift += 1;
}

pub(crate) fn perform_work_hour(w: &mut World, c: CitizenId, b: BusinessId) {
    let kind = w.businesses[b.idx()].kind;
    let tick = w.tick;
    let cit = &mut w.citizens[c.idx()];
    let emp = cit.employment.as_mut().unwrap();
    emp.hours_this_week += 1;
    emp.last_worked_tick = Some(tick);
    cit.skills.add(kind.key_skill(), 0.01);
    cit.activity = Activity::Working;
    cit.location = Location::Business(b);
    record_on_shift(w, b);
    if matches!(kind, BusinessKind::Farm | BusinessKind::Workshop) {
        market::produce(w, b, c);
    }
}

/// Phase 1: who is at work this hour. Returns true if the citizen is working.
fn try_work(w: &mut World, c: CitizenId) -> bool {
    if let Some(b) = w.citizen(c).employment.as_ref().and_then(|emp| {
        (emp.last_worked_tick == Some(w.tick)
            && w.businesses[emp.business.idx()].is_open_at(w.tick))
        .then_some(emp.business)
    }) {
        w.businesses[b.idx()].stats.on_shift += 1;
        return true;
    }
    let cit = w.citizen(c);
    let Some(b) = available_worker(cit) else {
        return false;
    };
    if !w.businesses[b.idx()].is_open_at(w.tick) {
        return false;
    }
    if cit.needs.hunger > 0.7 {
        eat_at_home(w, c);
    }
    perform_work_hour(w, c, b);
    true
}

fn school(w: &World) -> Option<BusinessId> {
    w.businesses
        .iter()
        .find(|b| b.kind == BusinessKind::School && b.is_operating())
        .map(|b| b.id)
}

fn routine(w: &World, c: CitizenId, may_work: bool) -> RoutinePhase {
    let shift = available_worker(w.citizen(c))
        .filter(|_| may_work)
        .and_then(|id| {
            let business = &w.businesses[id.idx()];
            (business.is_operating() && (w.tick.is_workday() || business.kind.opens_on_rest_day()))
                .then(|| business.kind.hours())
        });
    RoutinePhase::at(w.tick, shift)
}

/// Phase 2: everyone not at work.
fn decide(w: &mut World, c: CitizenId, mode: &AutonomyMode, school: Option<BusinessId>) {
    let t = w.tick;
    let h = t.hour();
    let cit = &w.citizens[c.idx()];
    let home = Location::Home(cit.household);
    let age = cit.age_years(t);
    let phase = cit.stats.life.routine;
    let full = matches!(mode, AutonomyMode::Full);
    let delegation = match mode {
        AutonomyMode::Delegated(d) => d.clone(),
        _ => OfflineDelegation {
            attend_work: true,
            buy_essentials: true,
        },
    };
    if phase == RoutinePhase::Sleep || cit.needs.energy > 0.9 {
        set(w, c, Activity::Sleeping, home);
        return;
    }
    if matches!(
        phase,
        RoutinePhase::CommuteToWork | RoutinePhase::CommuteHome
    ) {
        let location = if phase == RoutinePhase::CommuteToWork {
            Location::Square
        } else {
            home
        };
        set(w, c, Activity::Leisure, location);
        return;
    }
    if (5..18).contains(&age) && t.is_workday() && (8..14).contains(&h) {
        if let Some(s) = school.filter(|&s| w.businesses[s.idx()].stats.on_shift > 0) {
            w.citizens[c.idx()].education_hours += 1;
            set(w, c, Activity::Studying, Location::Business(s));
            return;
        }
    }
    let hh = w.citizens[c.idx()].household;
    let adult = age >= 18;
    let hunger = w.citizen(c).needs.hunger;
    if hunger > 0.45 || (phase == RoutinePhase::Meal && hunger > 0.25) {
        if full && adult {
            if let Ok(Outcome::Ate { at_cafe }) =
                commands::apply(w, &Issuer::Ai, Command::EatMeal { citizen: c })
            {
                if at_cafe.is_some() {
                    let needs = &mut w.citizens[c.idx()].needs;
                    needs.social = (needs.social - 0.1).max(0.0);
                }
                set(
                    w,
                    c,
                    Activity::Eating,
                    at_cafe.map_or(home, Location::Business),
                );
                return;
            }
        } else if eat_at_home(w, c) {
            set(w, c, Activity::Eating, home);
            return;
        }
        if adult && delegation.buy_essentials {
            if buy_groceries(w, c, full) {
                w.households[hh.idx()].last_shop_day = Some(t.day_index());
                eat_at_home(w, c);
                set(w, c, Activity::Shopping, home);
                return;
            }
            if w.citizens[c.idx()].needs.hunger > 0.8 && market::buy_food_direct(w, hh) > 0 {
                eat_at_home(w, c);
                set(w, c, Activity::Eating, home);
                return;
            }
        }
        record_hunger(w, c);
    }
    if adult
        && delegation.buy_essentials
        && w.households[hh.idx()].needs_food()
        && w.households[hh.idx()].last_shop_day != Some(t.day_index())
        && buy_groceries(w, c, full)
    {
        {
            w.households[hh.idx()].last_shop_day = Some(t.day_index());
            let members = w.households[hh.idx()].members.len() as i64;
            let (comfort, cash) = (w.households[hh.idx()].comfort, w.household_cash(hh));
            let wants = (comfort < 0.4 && cash > members * crate::sikka(1500))
                || (comfort < 0.8 && cash > members * crate::sikka(8000));
            if full && wants {
                market::buy_goods(w, c, hh);
            }
            set(w, c, Activity::Shopping, Location::Square);
            return;
        }
    }
    if !full {
        set(w, c, Activity::Leisure, home);
        return;
    }
    if choices::deliberate(w, c, school) {
        return;
    }
    let cit = &w.citizens[c.idx()];
    let evening = (17..23).contains(&h) || (!t.is_workday() && (10..23).contains(&h));
    if cit.needs.social > 0.5 && evening && adult {
        let rich =
            w.household_cash(hh) > w.households[hh.idx()].members.len() as i64 * crate::sikka(5000);
        if w.rng.gen::<f64>() < if rich { 0.7 } else { 0.4 } {
            if let Some(cafe) = market::buy_meal(w, c) {
                let cit = &mut w.citizens[c.idx()];
                cit.needs.hunger = (cit.needs.hunger - 0.6).max(0.0);
                cit.stats.meals_eaten += 1;
                set(w, c, Activity::Socializing, Location::Business(cafe));
                return;
            }
        }
        set(w, c, Activity::Socializing, Location::Square);
        return;
    }
    if age < 18 && cit.needs.social > 0.5 && (15..20).contains(&h) {
        set(w, c, Activity::Socializing, Location::Square);
        return;
    }
    set(w, c, Activity::Leisure, home);
}

pub fn hourly(w: &mut World) {
    let tick = w.tick.0;
    for b in &mut w.businesses {
        b.stats.on_shift = 0;
        b.stats.on_shift_hour = tick;
    }
    update_needs(w);
    fidelity::refresh(w);
    let n = w.citizens.len();
    if n == 0 {
        return;
    }
    // Rotate the starting citizen each hour so nobody is always first in queues.
    let start = (w.tick.0 as usize * 7919) % n;
    let order: Vec<CitizenId> = (0..n)
        .map(|i| CitizenId(((start + i) % n) as u32))
        .filter(|id| w.citizen(*id).is_resident())
        .collect();
    let mut working = vec![false; n];
    for &c in &order {
        let mode = w.citizens[c.idx()].autonomy();
        let may_work = match &mode {
            AutonomyMode::Full => true,
            AutonomyMode::Delegated(d) => d.attend_work,
            AutonomyMode::None => false,
        };
        if matches!(mode, AutonomyMode::None) {
            if let Some(emp) = &w.citizens[c.idx()].employment {
                let b = emp.business;
                if emp.last_worked_tick == Some(w.tick) && w.businesses[b.idx()].is_open_at(w.tick)
                {
                    w.businesses[b.idx()].stats.on_shift += 1;
                    working[c.idx()] = true;
                }
            }
            continue;
        }
        let phase = routine(w, c, may_work);
        w.citizens[c.idx()].stats.life.routine = phase;
        if phase == RoutinePhase::Work && try_work(w, c) {
            working[c.idx()] = true;
        }
    }
    let school = school(w);
    for &c in &order {
        if working[c.idx()] {
            continue;
        }
        let mode = w.citizens[c.idx()].autonomy();
        if matches!(mode, AutonomyMode::None) {
            continue;
        }
        decide(w, c, &mode, school);
    }
    social::conversations(w);
}

pub(crate) fn relocate(w: &mut World, id: CitizenId) -> bool {
    let Some(target) = choices::relocation(w, id) else {
        return false;
    };
    w.move_citizen(id, target);
    set(w, id, Activity::Leisure, Location::Home(target));
    true
}

pub fn daily(w: &mut World) {
    let t = w.tick;
    let day = t.day_index() as i64;
    for ci in 0..w.citizens.len() {
        let c = CitizenId(ci as u32);
        let cit = &w.citizens[ci];
        if !cit.is_resident() || cit.population.frozen_age.is_some() {
            continue;
        }
        let days_alive = day - cit.birth_day;
        if days_alive > 0 && days_alive % DAYS_PER_YEAR as i64 == 0 {
            let age = (days_alive / DAYS_PER_YEAR as i64) as u32;
            if age == 18 {
                let roll = w.rng.gen::<f64>();
                let cit = &mut w.citizens[ci];
                cit.education = labor::education_from_hours(
                    cit.education_hours,
                    cit.personality.openness,
                    roll,
                );
                cit.seeks_work = true;
                cit.unemployed_since = Some(t);
                let hh = cit.household;
                w.record_event(
                    EventKind::ComingOfAge { citizen: c },
                    Visibility::Household(hh),
                    0.5,
                );
            } else if age == 65 {
                if let Some(emp) = w.citizens[ci].employment.clone() {
                    if emp.role == Role::Staff {
                        labor::quit(w, c, emp.business, true);
                    }
                }
                let cit = &mut w.citizens[ci];
                cit.seeks_work = false;
                cit.unemployed_since = None;
            }
        }
    }
    for c in &mut w.citizens {
        if c.is_resident() {
            memory::decay(c);
        }
    }
    partnerships(w);
}

fn partnerships(w: &mut World) {
    let t = w.tick;
    for ci in 0..w.citizens.len() {
        let a = CitizenId(ci as u32);
        let Some(p) = w.citizens[ci].partner else {
            continue;
        };
        let b = p.citizen;
        if a > b {
            continue;
        }
        let (ab, ba) = (w.social.affection(a, b), w.social.affection(b, a));
        match p.status {
            PartnerStatus::Dating { since } => {
                if ab < 0.0 || ba < 0.0 {
                    w.citizens[a.idx()].partner = None;
                    w.citizens[b.idx()].partner = None;
                    w.social.remove_tie_pair(a, b, Tie::Partner, Tie::Partner);
                    w.social.bond_mut(a, b, t).nudge(-0.2, -0.1, 0.0);
                    w.social.bond_mut(b, a, t).nudge(-0.2, -0.1, 0.0);
                    w.record_event(EventKind::BrokeUp { a, b }, Visibility::Public, 0.5);
                } else if t.days_since(since) >= 45
                    && ab >= 0.6
                    && ba >= 0.6
                    && w.rng.gen::<f64>() < 0.03
                {
                    let status = PartnerStatus::Married { since: t };
                    w.citizens[a.idx()].partner =
                        Some(crate::citizens::Partner { citizen: b, status });
                    w.citizens[b.idx()].partner =
                        Some(crate::citizens::Partner { citizen: a, status });
                    w.social.remove_tie_pair(a, b, Tie::Partner, Tie::Partner);
                    w.social.add_tie_pair(a, b, Tie::Spouse, Tie::Spouse, t);
                    w.record_event(EventKind::Married { a, b }, Visibility::Public, 0.9);
                    let (ha, hb) = (w.citizens[a.idx()].household, w.citizens[b.idx()].household);
                    if ha != hb {
                        let a_size = w.households[ha.idx()].members.len();
                        let b_size = w.households[hb.idx()].members.len();
                        let a_human = !w.citizens[a.idx()].is_ai();
                        if a_size <= b_size && !a_human {
                            w.move_citizen(a, hb);
                        } else if w.citizens[b.idx()].is_ai() {
                            w.move_citizen(b, ha);
                        }
                    }
                }
            }
            PartnerStatus::Married { .. } => {}
        }
    }
}
