//! Opt-in demographic transitions; citizen IDs remain valid for history after exit.

use super::{Controller, Fidelity, PartnerStatus, Role, Sex};
use crate::commands::{self, Command, Issuer};
use crate::economy::housing::{Occupant, PropertyKind, PropertyOwner};
use crate::economy::ledger::{TxReason, EXTERNAL, MUNICIPALITY};
use crate::economy::{labor, market};
use crate::generator;
use crate::ids::{CitizenId, HouseholdId};
use crate::time::{Tick, DAYS_PER_YEAR};
use crate::world::social::Tie;
use crate::world::Household;
use crate::{names, sikka, World};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const GESTATION_DAYS: u64 = 270;
const AGE_BANDS: [u32; 8] = [5, 18, 30, 45, 60, 75, 85, 95];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeHistory {
    pub parents: Option<[CitizenId; 2]>,
    pub pregnancy: Option<Pregnancy>,
    pub arrived: Option<Tick>,
    pub exit: Option<Exit>,
    pub frozen_age: Option<u32>,
}

impl LifeHistory {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pregnancy {
    pub other_parent: CitizenId,
    pub due_day: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitKind {
    Death,
    Emigration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exit {
    pub at: Tick,
    pub kind: ExitKind,
}

#[derive(Default)]
pub struct PopulationReport {
    pub births: u32,
    pub deaths: u32,
    pub immigrants: u32,
    pub emigrants: u32,
    /// Under 18, ages 18–34, 35–49, 50–64, and 65+.
    pub age_pyramid: [u32; 5],
}

pub fn report(w: &World, since_day: u64) -> PopulationReport {
    let mut report = PopulationReport::default();
    for c in &w.citizens {
        if c.population.parents.is_some() && c.birth_day >= since_day as i64 {
            report.births += 1;
        }
        if c.population
            .arrived
            .is_some_and(|t| t.day_index() >= since_day)
        {
            report.immigrants += 1;
        }
        if let Some(exit) = c.population.exit {
            if exit.at.day_index() >= since_day {
                match exit.kind {
                    ExitKind::Death => report.deaths += 1,
                    ExitKind::Emigration => report.emigrants += 1,
                }
            }
        } else {
            let age = c.age_years(w.tick);
            let band = [18, 35, 50, 65].partition_point(|&upper| age >= upper);
            report.age_pyramid[band] += 1;
        }
    }
    report
}

pub(crate) fn start_of_day(w: &mut World) {
    if !w.config.population_dynamics {
        return;
    }
    for c in &mut w.citizens {
        if !c.is_ai() && c.population.frozen_age.is_none() {
            c.population.frozen_age = Some(c.age_years(w.tick));
        }
    }
    if w.tick.day_of_month() == 1 && w.tick.day_index() > 0 {
        mortality(w);
        migration(w);
        conceive(w);
    }
    births(w);
    for i in 0..w.households.len() {
        let h = &w.households[i];
        if h.food == 0
            && !h.dissolved
            && h.members.iter().all(|&id| !w.citizen(id).is_adult(w.tick))
        {
            market::buy_food_direct(w, h.id);
        }
    }
}

pub(crate) fn housing_slots_needed(w: &World, h: &Household) -> usize {
    h.members.len()
        + h.members
            .iter()
            .filter(|&&id| w.citizen(id).population.pregnancy.is_some())
            .count()
}

fn conceive(w: &mut World) {
    for i in 0..w.citizens.len() {
        let c = &w.citizens[i];
        if !c.is_resident()
            || !c.is_ai()
            || c.sex != Sex::Female
            || c.population.pregnancy.is_some()
        {
            continue;
        }
        let age = c.age_years(w.tick);
        let Some(partner) = c
            .partner
            .filter(|p| matches!(p.status, PartnerStatus::Married { .. }))
        else {
            continue;
        };
        let other = w.citizen(partner.citizen);
        let h = &w.households[c.household.idx()];
        let home = &w.properties[h.residence.idx()];
        let PropertyKind::Residential { capacity } = home.kind else {
            continue;
        };
        if !(18..46).contains(&age)
            || !other.is_resident()
            || !other.is_ai()
            || other.sex != Sex::Male
            || other.household != h.id
            || !(18..66).contains(&other.age_years(w.tick))
            || housing_slots_needed(w, h) >= capacity as usize
            || h.rent_arrears_months > 0
            || h.members.iter().any(|&id| {
                w.tick.day_index() as i64 - w.citizen(id).birth_day < DAYS_PER_YEAR as i64
            })
        {
            continue;
        }
        let food = w.import_price(w.config.economy.food_import_price);
        let costs = home.monthly_rent as f64 + 90.0 * food as f64 * (h.members.len() + 1) as f64;
        let finances = (w.household_cash(h.id) as f64 / costs.max(1.0)).clamp(0.0, 2.0);
        let fertility = if age < 33 {
            1.0
        } else {
            (46 - age) as f64 / 13.0
        };
        if w.rng.gen_bool(0.05 * fertility * finances) {
            w.citizens[i].population.pregnancy = Some(Pregnancy {
                other_parent: partner.citizen,
                due_day: w.tick.day_index() + GESTATION_DAYS,
            });
        }
    }
}

fn births(w: &mut World) {
    let today = w.tick.day_index();
    for i in 0..w.citizens.len() {
        let c = &w.citizens[i];
        let Some(p) = c.population.pregnancy.filter(|p| p.due_day <= today) else {
            continue;
        };
        let household = c.household;
        let parents = [c.id, p.other_parent];
        let family = w.households[household.idx()].family_name.clone();
        let sex = if w.rng.gen() { Sex::Female } else { Sex::Male };
        let given = names::given_name(&mut w.rng, sex);
        let id = generator::new_citizen(w, household, given, family, sex, 0, Controller::Ai);
        w.citizens[i].population.pregnancy = None;
        let child = &mut w.citizens[id.idx()];
        child.birth_day = today as i64;
        child.population.parents = Some(parents);
        for parent in parents {
            w.social
                .add_tie_pair(id, parent, Tie::Family, Tie::Family, w.tick);
        }
    }
}

fn mortality_chance(band: usize, stressed: bool) -> f64 {
    let base = [
        0.0002, 0.00006, 0.00008, 0.00015, 0.00035, 0.0015, 0.005, 0.016, 0.045,
    ][band];
    base * if stressed { 2.0 } else { 1.0 }
}

fn mortality(w: &mut World) {
    let mut ambient = BTreeMap::<_, Vec<_>>::new();
    let mut deaths = Vec::new();
    for c in &w.citizens {
        if !c.is_resident() || !c.is_ai() {
            continue;
        }
        let band = AGE_BANDS.partition_point(|&upper| c.age_years(w.tick) >= upper);
        let h = &w.households[c.household.idx()];
        let stressed = (c.needs.hunger >= 0.9 && h.food == 0) || h.rent_arrears_months >= 3;
        if c.fidelity == Fidelity::Ambient {
            ambient.entry((band, stressed)).or_default().push(c.id);
        } else if w.rng.gen_bool(mortality_chance(band, stressed)) {
            deaths.push(c.id);
        }
    }
    for ((band, stressed), cohort) in ambient {
        let log_survival = (-mortality_chance(band, stressed)).ln_1p();
        // Geometric skips sample the cohort's casualties without individual rolls.
        let mut next = 0usize;
        while next < cohort.len() {
            let roll: f64 = w.rng.gen();
            let skip = ((-roll).ln_1p() / log_survival) as usize;
            next = next.saturating_add(skip);
            if let Some(&id) = cohort.get(next) {
                deaths.push(id);
                next += 1;
            }
        }
    }
    deaths.sort_unstable();
    for id in deaths {
        depart(w, id, ExitKind::Death);
    }
}

fn migration(w: &mut World) {
    let cost_of_food = 90.0 * w.import_price(w.config.economy.food_import_price) as f64;
    let (slots, wages) = w.businesses.iter().filter(|b| b.is_operating()).fold(
        (0usize, 0.0),
        |(slots, wages), b| {
            (
                slots + b.openings as usize,
                wages + f64::from(b.openings) * b.hourly_wage as f64,
            )
        },
    );
    let seekers = w
        .citizens
        .iter()
        .filter(|c| c.seeks_work && c.employment.is_none())
        .count();
    let average_wage = wages / slots.max(1) as f64;
    let job_pressure = seekers as f64 / (seekers + slots).max(1) as f64;

    for i in 0..w.citizens.len() {
        let c = &w.citizens[i];
        if !c.is_resident()
            || !c.is_ai()
            || !c.is_working_age(w.tick)
            || c.employment.is_some()
            || !c
                .unemployed_since
                .is_some_and(|since| w.tick.days_since(since) >= 90)
        {
            continue;
        }
        let h = &w.households[c.household.idx()];
        if h.members.len() != 1 || c.partner.is_some() || c.population.pregnancy.is_some() {
            continue;
        }
        let rent = w.properties[h.residence.idx()].monthly_rent as f64;
        let cost_pressure =
            (1.0 - w.household_cash(h.id) as f64 / (rent + cost_of_food).max(1.0)).clamp(0.0, 1.0);
        let housing_pressure = f64::from(h.rent_arrears_months.min(3)) / 3.0;
        if w.rng
            .gen_bool(0.1 * job_pressure * (cost_pressure + housing_pressure) / 2.0)
        {
            let id = c.id;
            if !crate::autonomy::relocate(w, id) {
                depart(w, id, ExitKind::Emigration);
            }
        }
    }
    if slots == 0 {
        return;
    }
    let mut available: Vec<_> = w
        .properties
        .iter()
        .filter(|p| {
            p.is_vacant()
                && p.owner == PropertyOwner::Municipality
                && matches!(p.kind, PropertyKind::Residential { capacity: 1.. })
        })
        .map(|p| (p.monthly_rent, p.id))
        .collect();
    available.sort_unstable();
    let room = available.len().saturating_sub(1);
    for (rent, residence) in available.into_iter().take(room.min(slots.div_ceil(4))) {
        let purchasing_power =
            (160.0 * average_wage / (rent as f64 + cost_of_food).max(1.0) - 1.0).clamp(0.0, 1.0);
        if !w
            .rng
            .gen_bool(0.3 * (1.0 - job_pressure) * purchasing_power)
        {
            continue;
        }
        let family = names::family_name(&mut w.rng);
        let sex = if w.rng.gen() { Sex::Female } else { Sex::Male };
        let given = names::given_name(&mut w.rng, sex);
        let age = w.rng.gen_range(19..46);
        let h = generator::new_household(w, family.clone(), residence, 0);
        let id = generator::new_citizen(w, h, given, family, sex, age, Controller::Ai);
        let migrant = &mut w.citizens[id.idx()];
        migrant.population.arrived = Some(w.tick);
        migrant.seeks_work = true;
        migrant.unemployed_since = Some(w.tick);
        let initial_savings = rent.saturating_add(cost_of_food as i64).max(sikka(200));
        w.ledger
            .transfer(
                w.tick,
                EXTERNAL,
                w.households[h.idx()].account,
                initial_savings,
                TxReason::InitialEndowment,
            )
            .expect("external funds immigrant savings");
    }
}

fn depart(w: &mut World, id: CitizenId, kind: ExitKind) {
    let c = w.citizen(id);
    assert!(c.is_resident() && c.is_ai());
    let home = c.household;
    if let Some(e) = &c.employment {
        if e.role == Role::Owner {
            labor::close_business(w, e.business, "owner left the settlement");
        } else {
            commands::apply(w, &Issuer::System, Command::QuitJob { citizen: id })
                .expect("resident staff can quit");
        }
    }
    for b in &mut w.businesses {
        b.applicants.retain(|&applicant| applicant != id);
    }
    if let Some(p) = w.citizen(id).partner {
        w.citizens[p.citizen.idx()].partner = None;
        for tie in [Tie::Partner, Tie::Spouse] {
            w.social.remove_tie_pair(id, p.citizen, tie, tie);
        }
    }
    let c = &mut w.citizens[id.idx()];
    c.partner = None;
    c.seeks_work = false;
    c.unemployed_since = None;
    c.population.pregnancy = None;
    c.population.exit = Some(Exit { at: w.tick, kind });
    w.households[home.idx()]
        .members
        .retain(|&member| member != id);
    if w.households[home.idx()].members.is_empty() {
        settle_estate(w, id, home, kind);
    } else if kind == ExitKind::Death {
        rehome_orphans(w, id, home);
    }
}

fn settle_estate(w: &mut World, id: CitizenId, home: HouseholdId, kind: ExitKind) {
    let heir = (kind == ExitKind::Death)
        .then(|| {
            w.citizens
                .iter()
                .filter(|c| c.is_resident() && c.household != home)
                .filter_map(|c| {
                    let priority = if c
                        .population
                        .parents
                        .is_some_and(|parents| parents.contains(&id))
                    {
                        0
                    } else if w
                        .citizen(id)
                        .population
                        .parents
                        .is_some_and(|parents| parents.contains(&c.id))
                        || w.social.has_tie(id, c.id, Tie::Family)
                    {
                        1
                    } else {
                        return None;
                    };
                    Some((priority, c.id, c.household))
                })
                .min()
                .map(|(_, _, household)| household)
        })
        .flatten();
    let h = &mut w.households[home.idx()];
    let (account, residence) = (h.account, h.residence);
    let food = std::mem::take(&mut h.food);
    h.dissolved = true;
    w.properties[residence.idx()].occupant = Occupant::Vacant;
    let beneficiary = if let Some(heir) = heir {
        let h = &mut w.households[heir.idx()];
        h.food = h.food.saturating_add(food);
        h.account
    } else if kind == ExitKind::Death {
        MUNICIPALITY
    } else {
        EXTERNAL
    };
    let balance = w.ledger.balance(account);
    if balance > 0 {
        w.ledger
            .transfer(w.tick, account, beneficiary, balance, TxReason::Liquidation)
            .expect("estate balance checked");
    }
    for p in &mut w.properties {
        if p.owner == PropertyOwner::Household(home) {
            p.owner = heir.map_or(PropertyOwner::Municipality, PropertyOwner::Household);
        }
    }
}

fn rehome_orphans(w: &mut World, deceased: CitizenId, home: HouseholdId) {
    let members = &w.households[home.idx()].members;
    if members
        .iter()
        .any(|&id| !w.citizen(id).is_ai() || w.citizen(id).is_adult(w.tick))
    {
        return;
    }
    let target = w
        .social
        .outgoing(deceased)
        .filter(|bond| bond.has(Tie::Family))
        .map(|bond| w.citizen(bond.to))
        .filter(|c| c.is_resident() && c.is_adult(w.tick) && c.household != home)
        .map(|c| &w.households[c.household.idx()])
        .filter(|h| {
            h.members.iter().all(|&id| w.citizen(id).is_ai())
                && matches!(w.properties[h.residence.idx()].kind,
                    PropertyKind::Residential { capacity }
                    if h.members.len() + members.len() <= capacity as usize)
        })
        .map(|h| h.id)
        .min();
    if let Some(target) = target {
        let members = members.clone();
        for id in members {
            w.move_citizen(id, target);
            w.citizens[id.idx()].location = super::Location::Home(target);
        }
    }
}

#[cfg(test)]
mod tests;
