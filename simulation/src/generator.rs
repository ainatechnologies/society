//! Procedural generation of a starting settlement: families, homes, savings,
//! businesses with staff, and pre-existing family and friendship ties.

use crate::citizens::*;
use crate::config::SimConfig;
use crate::economy::business::{Business, BusinessKind, BusinessStats, BusinessStatus};
use crate::economy::housing::{Occupant, Property, PropertyKind, PropertyOwner};
use crate::economy::labor;
use crate::economy::ledger::{AccountOwner, Ledger, TxReason, EXTERNAL, MUNICIPALITY};
use crate::ids::*;
use crate::institutions::Municipality;
use crate::metrics::MetricsLog;
use crate::names;
use crate::narratives::events::EventLog;
use crate::time::{Tick, DAYS_PER_YEAR};
use crate::world::social::{SocialGraph, Tie};
use crate::world::{DailyCounters, ExternalMarket, Household, World};
use crate::{sikka, Money};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

fn trait_value(rng: &mut impl Rng) -> f64 {
    (rng.gen::<f64>() + rng.gen::<f64>() + rng.gen::<f64>()) / 3.0
}

fn std_normal(rng: &mut impl Rng) -> f64 {
    (0..6).map(|_| rng.gen::<f64>()).sum::<f64>() - 3.0
}

pub fn personality(rng: &mut impl Rng) -> Personality {
    Personality {
        openness: trait_value(rng),
        conscientiousness: trait_value(rng),
        extraversion: trait_value(rng),
        agreeableness: trait_value(rng),
        neuroticism: trait_value(rng),
    }
}

pub fn adult_education(rng: &mut impl Rng) -> Education {
    match rng.gen::<f64>() {
        r if r < 0.15 => Education::None,
        r if r < 0.45 => Education::Primary,
        r if r < 0.85 => Education::Secondary,
        _ => Education::University,
    }
}

pub fn skills_for_age(rng: &mut impl Rng, age: u32) -> Skills {
    let mut s = [0.0; 6];
    if age >= 16 {
        for v in &mut s {
            *v = rng.gen_range(5.0..35.0);
        }
        let best = rng.gen_range(0..6);
        s[best] = rng.gen_range(35.0..70.0);
    }
    Skills(s)
}

#[allow(clippy::too_many_arguments)]
pub fn new_citizen(
    w: &mut World,
    household: HouseholdId,
    given: String,
    family: String,
    sex: Sex,
    age: u32,
    controller: Controller,
) -> CitizenId {
    let id = CitizenId(w.citizens.len() as u32);
    let rng = &mut w.rng;
    let birth_day = w.tick.day_index() as i64
        - age as i64 * DAYS_PER_YEAR as i64
        - rng.gen_range(1..DAYS_PER_YEAR as i64);
    let education = if age >= 18 {
        adult_education(rng)
    } else {
        Education::None
    };
    let fidelity = if matches!(controller, Controller::Human { .. }) {
        Fidelity::Human
    } else if age >= 18 {
        Fidelity::Persistent
    } else {
        Fidelity::Ambient
    };
    let c = Citizen {
        id,
        given_name: given,
        family_name: family,
        sex,
        birth_day,
        household,
        personality: personality(rng),
        ambition: *Ambition::ALL.choose(rng).unwrap(),
        skills: skills_for_age(rng, age),
        education,
        education_hours: if age < 18 {
            age.saturating_sub(5) * 180
        } else {
            0
        },
        needs: Needs {
            hunger: rng.gen_range(0.0..0.3),
            energy: rng.gen_range(0.0..0.3),
            social: rng.gen_range(0.0..0.5),
        },
        mood: 0.2,
        activity: Activity::Sleeping,
        location: Location::Home(household),
        employment: None,
        unemployed_since: None,
        seeks_work: false,
        controller,
        fidelity,
        memories: Vec::new(),
        partner: None,
        applications_today: 0,
        stats: CitizenStats::default(),
        population: population::LifeHistory {
            frozen_age: (w.config.population_dynamics && fidelity == Fidelity::Human)
                .then_some(age),
            ..Default::default()
        },
    };
    w.citizens.push(c);
    w.households[household.idx()].members.push(id);
    id
}

pub fn new_household(
    w: &mut World,
    family: String,
    residence: PropertyId,
    food: u32,
) -> HouseholdId {
    let id = HouseholdId(w.households.len() as u32);
    let account = w.ledger.open(AccountOwner::Household(id));
    w.households.push(Household {
        id,
        family_name: family,
        members: Vec::new(),
        residence,
        account,
        food,
        comfort: 0.6,
        rent_arrears_months: 0,
        last_shop_day: None,
        dissolved: false,
    });
    w.properties[residence.idx()].occupant = Occupant::Household(id);
    id
}

pub fn new_property(
    w: &mut World,
    kind: PropertyKind,
    owner: PropertyOwner,
    monthly_rent: Money,
) -> PropertyId {
    let id = PropertyId(w.properties.len() as u32);
    let mut address = names::address(&mut w.rng, id.idx() + 1);
    if w.config.population_dynamics {
        let district = ["Purana Pul", "Nahr Kinara", "Shahi Bagh"][id.idx() % 3];
        address = address.replace(", Purana Pul", &format!(", {district}"));
    }
    w.properties.push(Property {
        id,
        address,
        kind,
        owner,
        monthly_rent,
        occupant: Occupant::Vacant,
    });
    id
}

pub fn residential_rent(capacity: u32) -> Money {
    sikka(800 + 350 * capacity as i64)
}

fn family_ties(w: &mut World, a: CitizenId, b: CitizenId, tie: Tie, affection: f64) {
    let t = w.tick;
    w.social.add_tie_pair(a, b, tie, tie, t);
    for (x, y) in [(a, b), (b, a)] {
        let bond = w.social.bond_mut(x, y, t);
        bond.affection = affection;
        bond.trust = affection;
        bond.familiarity = 1.0;
    }
}

pub fn empty_world(config: SimConfig) -> World {
    let e = &config.economy;
    let municipality = Municipality::new(
        e.income_tax_rate,
        e.business_tax_rate,
        e.unemployment_benefit_weekly,
    );
    World {
        engine_version: crate::ENGINE_VERSION.to_string(),
        rng: ChaCha8Rng::seed_from_u64(config.seed),
        config,
        tick: Tick(0),
        citizens: Vec::new(),
        households: Vec::new(),
        businesses: Vec::new(),
        properties: Vec::new(),
        social: SocialGraph::default(),
        ledger: Ledger::new(),
        events: EventLog::default(),
        municipality,
        external: ExternalMarket {
            export_multiplier: 1.0,
            import_multiplier: 1.0,
        },
        today: DailyCounters::default(),
        metrics: MetricsLog::default(),
        founded_this_month: 0,
        shocks_applied: 0,
        first_days: Default::default(),
    }
}

pub fn generate(config: SimConfig) -> World {
    let target = config.citizens.max(2) as usize;
    let mut w = empty_world(config);
    let pop_f = target as f64;

    // Families.
    while w.citizens.len() < target {
        let size = match w.rng.gen::<f64>() {
            r if r < 0.15 => 1,
            r if r < 0.35 => 2,
            r if r < 0.55 => 3,
            r if r < 0.75 => 4,
            r if r < 0.90 => 5,
            _ => 6,
        }
        .min(target - w.citizens.len());
        let family = names::family_name(&mut w.rng);
        let r = w.rng.gen::<f64>();
        let (owner, rent) = if r < 0.3 {
            (PropertyOwner::Municipality, 0)
        } else {
            (PropertyOwner::Municipality, residential_rent(size as u32))
        };
        let spare_room = u32::from(w.config.population_dynamics && size >= 2);
        let home = new_property(
            &mut w,
            PropertyKind::Residential {
                capacity: (size as u32).max(2) + spare_room,
            },
            owner,
            rent,
        );
        let hh = new_household(&mut w, family.clone(), home, size as u32 * 6);
        if r < 0.3 {
            w.properties[home.idx()].owner = PropertyOwner::Household(hh);
        }
        let head_sex = if w.rng.gen() { Sex::Female } else { Sex::Male };
        let head_age = if size == 1 {
            w.rng.gen_range(19..75)
        } else {
            w.rng.gen_range(24..58)
        };
        let g = names::given_name(&mut w.rng, head_sex);
        let head = new_citizen(
            &mut w,
            hh,
            g,
            family.clone(),
            head_sex,
            head_age,
            Controller::Ai,
        );
        let mut parents = vec![head];
        if size >= 2 && w.rng.gen::<f64>() < 0.85 {
            let sex = if head_sex == Sex::Female {
                Sex::Male
            } else {
                Sex::Female
            };
            let age = (head_age as i32 + w.rng.gen_range(-5..6)).max(20) as u32;
            let g = names::given_name(&mut w.rng, sex);
            let spouse = new_citizen(&mut w, hh, g, family.clone(), sex, age, Controller::Ai);
            family_ties(&mut w, head, spouse, Tie::Spouse, 0.7);
            let since = Tick(0);
            w.citizens[head.idx()].partner = Some(Partner {
                citizen: spouse,
                status: PartnerStatus::Married { since },
            });
            w.citizens[spouse.idx()].partner = Some(Partner {
                citizen: head,
                status: PartnerStatus::Married { since },
            });
            parents.push(spouse);
        }
        let mut children = Vec::new();
        let max_child_age = head_age.saturating_sub(18).min(24);
        while w.households[hh.idx()].members.len() < size {
            if size >= 5
                && w.households[hh.idx()].members.len() == size - 1
                && w.rng.gen::<f64>() < 0.5
            {
                let sex = if w.rng.gen() { Sex::Female } else { Sex::Male };
                let age = w.rng.gen_range(62..82);
                let g = names::given_name(&mut w.rng, sex);
                let elder = new_citizen(&mut w, hh, g, family.clone(), sex, age, Controller::Ai);
                family_ties(&mut w, elder, head, Tie::Family, 0.6);
                break;
            }
            let sex = if w.rng.gen() { Sex::Female } else { Sex::Male };
            let age = w.rng.gen_range(0..=max_child_age);
            let g = names::given_name(&mut w.rng, sex);
            let child = new_citizen(&mut w, hh, g, family.clone(), sex, age, Controller::Ai);
            for &p in &parents {
                family_ties(&mut w, p, child, Tie::Family, 0.65);
            }
            for &s in &children {
                family_ties(&mut w, s, child, Tie::Family, 0.45);
            }
            children.push(child);
        }
        let members = w.households[hh.idx()].members.len() as f64;
        let savings =
            (sikka(4000) as f64 * members.sqrt() * (0.9 * std_normal(&mut w.rng)).exp()) as Money;
        let acct = w.households[hh.idx()].account;
        w.ledger
            .transfer(
                Tick(0),
                EXTERNAL,
                acct,
                savings.max(sikka(200)),
                TxReason::InitialEndowment,
            )
            .unwrap();
    }

    // Landlords: some renting households pay rent to owner-occupier households.
    let landlords: Vec<HouseholdId> = w
        .households
        .iter()
        .filter(|h| w.properties[h.residence.idx()].owner == PropertyOwner::Household(h.id))
        .map(|h| h.id)
        .collect();
    if !landlords.is_empty() {
        for hi in 0..w.households.len() {
            let p = w.households[hi].residence;
            if w.properties[p.idx()].owner == PropertyOwner::Municipality
                && w.rng.gen::<f64>() < 0.45
            {
                let l = *landlords.choose(&mut w.rng).unwrap();
                w.properties[p.idx()].owner = PropertyOwner::Household(l);
            }
        }
    }
    // Spare public housing for evictions and newcomers.
    for i in 0..(w.households.len() / 10 + 2) {
        let cap = 2 + (i % 3) as u32;
        new_property(
            &mut w,
            PropertyKind::Residential { capacity: cap },
            PropertyOwner::Municipality,
            sikka(400 + 150 * cap as i64),
        );
    }
    let commercial = (pop_f / 20.0) as usize + 4;
    for _ in 0..commercial {
        new_property(
            &mut w,
            PropertyKind::Commercial,
            PropertyOwner::Municipality,
            0,
        );
    }
    let farmland = (pop_f / 40.0) as usize + 3;
    for _ in 0..farmland {
        new_property(
            &mut w,
            PropertyKind::Farmland,
            PropertyOwner::Municipality,
            0,
        );
    }

    // Labour participation.
    let t = w.tick;
    for ci in 0..w.citizens.len() {
        let c = &w.citizens[ci];
        let adults = w.households[c.household.idx()]
            .members
            .iter()
            .filter(|&&m| w.citizens[m.idx()].is_working_age(t))
            .count();
        let stays_home = adults >= 2
            && matches!(c.ambition, Ambition::Family | Ambition::Comfort)
            && w.rng.gen::<f64>() < 0.6;
        let working_age = w.citizens[ci].is_working_age(t);
        w.citizens[ci].seeks_work = working_age && !stays_home;
        if w.citizens[ci].seeks_work {
            w.citizens[ci].unemployed_since = Some(t);
        }
    }

    // Municipal treasury.
    let treasury = sikka(150_000) + sikka(300) * target as i64;
    w.ledger
        .transfer(
            t,
            EXTERNAL,
            MUNICIPALITY,
            treasury,
            TxReason::InitialEndowment,
        )
        .unwrap();

    // Businesses.
    let plan = [
        (
            BusinessKind::Farm,
            ((pop_f / 70.0) as usize).max(2),
            7u32,
            250u32,
        ),
        (
            BusinessKind::Grocer,
            ((pop_f / 150.0) as usize).max(1),
            3,
            150,
        ),
        (BusinessKind::Cafe, ((pop_f / 180.0) as usize).max(1), 3, 40),
        (
            BusinessKind::Workshop,
            ((pop_f / 120.0) as usize).max(1),
            7,
            40,
        ),
    ];
    for (kind, count, _, stock) in plan {
        for _ in 0..count {
            let owner = w
                .citizens
                .iter()
                .filter(|c| {
                    c.seeks_work && c.employment.is_none() && (25..60).contains(&c.age_years(t))
                })
                .max_by(|a, b| {
                    let s = |c: &Citizen| {
                        c.skills.get(kind.key_skill())
                            + c.personality.conscientiousness * 30.0
                            + (c.ambition == Ambition::Wealth) as u8 as f64 * 20.0
                    };
                    s(a).total_cmp(&s(b)).then(b.id.cmp(&a.id))
                })
                .map(|c| c.id);
            let Some(owner) = owner else { break };
            let id = seed_business(&mut w, kind, Some(owner), sikka(30_000), stock);
            let cit = &mut w.citizens[owner.idx()];
            cit.employment = Some(Employment {
                business: id,
                role: Role::Owner,
                since: t,
                hours_this_week: 0,
                last_worked_tick: None,
            });
            cit.unemployed_since = None;
        }
    }
    seed_business(&mut w, BusinessKind::MunicipalOffice, None, 0, 0);
    seed_business(&mut w, BusinessKind::School, None, 0, 0);

    // Initial staffing.
    let children = w
        .citizens
        .iter()
        .filter(|c| (5..18).contains(&c.age_years(t)))
        .count() as u32;
    for bi in 0..w.businesses.len() {
        let kind = w.businesses[bi].kind;
        let want = match kind {
            BusinessKind::Farm | BusinessKind::Workshop => 7,
            BusinessKind::Grocer => 3,
            BusinessKind::Cafe => 2,
            BusinessKind::School => children.div_ceil(18).max(1),
            BusinessKind::MunicipalOffice => (target as u32).div_ceil(70).max(1),
        };
        w.businesses[bi].openings = want;
        let b = BusinessId(bi as u32);
        let mut pool: Vec<(f64, CitizenId)> = w
            .citizens
            .iter()
            .filter(|c| {
                c.seeks_work
                    && c.employment.is_none()
                    && c.is_working_age(t)
                    && c.education >= kind.min_education()
            })
            .map(|c| (c.skills.get(kind.key_skill()), c.id))
            .collect();
        pool.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, c) in pool.into_iter().take(want as usize) {
            initial_hire(&mut w, c, b);
        }
        w.businesses[bi].openings = 0;
    }

    // Pre-existing friendships among adults.
    let adults: Vec<CitizenId> = w
        .citizens
        .iter()
        .filter(|c| c.is_adult(t))
        .map(|c| c.id)
        .collect();
    if adults.len() > 3 {
        for &a in &adults {
            for _ in 0..2 {
                let b = *adults.choose(&mut w.rng).unwrap();
                if a == b || w.social.get(a, b).is_some() {
                    continue;
                }
                w.social.add_tie_pair(a, b, Tie::Friend, Tie::Friend, t);
                for (x, y) in [(a, b), (b, a)] {
                    let bond = w.social.bond_mut(x, y, t);
                    bond.affection = 0.4;
                    bond.trust = 0.3;
                    bond.familiarity = 0.5;
                }
            }
        }
    }
    let m = w.ledger.balance(MUNICIPALITY);
    w.municipality.balance_at_month_start = m;
    w
}

fn initial_hire(w: &mut World, c: CitizenId, b: BusinessId) {
    let t = w.tick;
    w.businesses[b.idx()].employees.push(c);
    let cit = &mut w.citizens[c.idx()];
    cit.employment = Some(Employment {
        business: b,
        role: Role::Staff,
        since: t,
        hours_this_week: 0,
        last_worked_tick: None,
    });
    cit.unemployed_since = None;
    cit.stats.jobs_held += 1;
    if let Some(o) = w.businesses[b.idx()].owner {
        w.social.add_tie_pair(c, o, Tie::Employer, Tie::Employee, t);
    }
}

fn seed_business(
    w: &mut World,
    kind: BusinessKind,
    owner: Option<CitizenId>,
    capital: Money,
    stock: u32,
) -> BusinessId {
    let id = BusinessId(w.businesses.len() as u32);
    let want_farmland = kind == BusinessKind::Farm;
    let premises = w
        .properties
        .iter()
        .find(|p| {
            p.is_vacant()
                && if want_farmland {
                    matches!(p.kind, PropertyKind::Farmland)
                } else {
                    matches!(p.kind, PropertyKind::Commercial)
                }
        })
        .map(|p| p.id)
        .unwrap_or_else(|| {
            let k = if want_farmland {
                PropertyKind::Farmland
            } else {
                PropertyKind::Commercial
            };
            new_property(w, k, PropertyOwner::Municipality, 0)
        });
    w.properties[premises.idx()].occupant = Occupant::Business(id);
    let account = w.ledger.open(AccountOwner::Business(id));
    if capital > 0 {
        w.ledger
            .transfer(
                w.tick,
                EXTERNAL,
                account,
                capital,
                TxReason::InitialEndowment,
            )
            .unwrap();
    }
    let name = match owner {
        Some(o) => names::business_name(w, o, kind),
        None => match kind {
            BusinessKind::School => "Government School Purana Pul".to_string(),
            _ => "Purana Pul Municipal Office".to_string(),
        },
    };
    let price = labor::default_price(w, kind);
    w.businesses.push(Business {
        id,
        name,
        kind,
        owner,
        account,
        premises,
        employees: Vec::new(),
        openings: 0,
        applicants: Vec::new(),
        hourly_wage: kind.base_wage(),
        inventory: stock,
        price,
        output_carry: 0.0,
        status: BusinessStatus::Operating,
        founded: w.tick,
        stats: BusinessStats::default(),
    });
    id
}
