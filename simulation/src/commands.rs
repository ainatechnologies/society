//! The only way clients, services and AI orchestration change the world. Every command
//! is validated against current state and either applied atomically or rejected.

use crate::citizens::{Activity, Ambition, Controller, Location, OfflineDelegation, Role, Sex};
use crate::economy::housing::{PropertyKind, PropertyOwner};
use crate::economy::ledger::{TxReason, EXTERNAL};
use crate::economy::{labor, market, BusinessKind};
use crate::ids::{BusinessId, CitizenId, HouseholdId};
use crate::narratives::events::{EventKind, Visibility};
use crate::world::World;
use crate::{sikka, Money};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Command {
    CreateCharacter {
        player_id: String,
        given_name: String,
        family_name: String,
        sex: Sex,
        age_years: u32,
        ambition: Ambition,
    },
    SetPresence {
        citizen: CitizenId,
        online: bool,
    },
    SetDelegation {
        citizen: CitizenId,
        delegation: OfflineDelegation,
    },
    Move {
        citizen: CitizenId,
        location: Location,
    },
    WorkShift {
        citizen: CitizenId,
    },
    ApplyForJob {
        citizen: CitizenId,
        business: BusinessId,
    },
    QuitJob {
        citizen: CitizenId,
    },
    Hire {
        owner: CitizenId,
        business: BusinessId,
        applicant: CitizenId,
    },
    LayOff {
        owner: CitizenId,
        business: BusinessId,
        employee: CitizenId,
    },
    SetWage {
        owner: CitizenId,
        business: BusinessId,
        hourly_wage: Money,
    },
    SetPrice {
        owner: CitizenId,
        business: BusinessId,
        price: Money,
    },
    FoundBusiness {
        citizen: CitizenId,
        kind: BusinessKind,
        name: String,
    },
    BuyGroceries {
        citizen: CitizenId,
    },
    EatMeal {
        citizen: CitizenId,
    },
    Talk {
        citizen: CitizenId,
        target: CitizenId,
    },
    GiveMoney {
        from: CitizenId,
        to: CitizenId,
        amount: Money,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Issuer {
    /// A connected player; may act only as citizens bound to this player id.
    Player { player_id: String },
    /// AI orchestration; may act only for AI-controlled citizens.
    Ai,
    /// Admin tools and tests.
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Outcome {
    Done,
    CharacterCreated {
        citizen: CitizenId,
        household: HouseholdId,
    },
    BusinessFounded {
        business: BusinessId,
    },
    Talked {
        positive: bool,
    },
    BoughtFood {
        units: u32,
    },
    Ate {
        at_cafe: Option<BusinessId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum CommandError {
    UnknownCitizen(CitizenId),
    UnknownBusiness(BusinessId),
    NotAuthorized,
    NotOwner,
    InvalidArgument(String),
    NotEmployed,
    NotApplicant,
    NotEmployee,
    BusinessClosed,
    NoVacancy,
    NotQualified,
    InsufficientFunds,
    NoPremises,
    NoHousing,
    AlreadyOwnsBusiness,
    Unavailable(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

fn citizen(w: &World, c: CitizenId) -> Result<(), CommandError> {
    if w.citizens.get(c.idx()).is_some_and(|c| c.is_resident()) {
        Ok(())
    } else {
        Err(CommandError::UnknownCitizen(c))
    }
}

fn business(w: &World, b: BusinessId) -> Result<(), CommandError> {
    if b.idx() >= w.businesses.len() {
        return Err(CommandError::UnknownBusiness(b));
    }
    if !w.businesses[b.idx()].is_operating() {
        return Err(CommandError::BusinessClosed);
    }
    Ok(())
}

pub(crate) fn authorize(w: &World, issuer: &Issuer, c: CitizenId) -> Result<(), CommandError> {
    citizen(w, c)?;
    match (issuer, &w.citizens[c.idx()].controller) {
        (Issuer::System, _) => Ok(()),
        (Issuer::Ai, Controller::Ai) => Ok(()),
        (Issuer::Player { player_id }, Controller::Human { player_id: p, .. })
            if p == player_id =>
        {
            Ok(())
        }
        _ => Err(CommandError::NotAuthorized),
    }
}

fn owner_of(w: &World, owner: CitizenId, b: BusinessId) -> Result<(), CommandError> {
    business(w, b)?;
    if w.businesses[b.idx()].owner == Some(owner) {
        Ok(())
    } else {
        Err(CommandError::NotOwner)
    }
}

pub fn apply(w: &mut World, issuer: &Issuer, cmd: Command) -> Result<Outcome, CommandError> {
    match cmd {
        Command::CreateCharacter {
            player_id,
            given_name,
            family_name,
            sex,
            age_years,
            ambition,
        } => {
            if !matches!(issuer, Issuer::System)
                && *issuer
                    != (Issuer::Player {
                        player_id: player_id.clone(),
                    })
            {
                return Err(CommandError::NotAuthorized);
            }
            if !(18..=70).contains(&age_years) {
                return Err(CommandError::InvalidArgument(
                    "age_years must be 18..=70".into(),
                ));
            }
            for (field, v) in [("given_name", &given_name), ("family_name", &family_name)] {
                if v.trim().is_empty() || v.chars().count() > 40 {
                    return Err(CommandError::InvalidArgument(format!(
                        "{field} must be 1..=40 characters"
                    )));
                }
            }
            if player_id.trim().is_empty() {
                return Err(CommandError::InvalidArgument(
                    "player_id must not be empty".into(),
                ));
            }
            let home = w
                .properties
                .iter()
                .filter(|p| {
                    p.is_vacant()
                        && p.owner == PropertyOwner::Municipality
                        && matches!(p.kind, PropertyKind::Residential { .. })
                })
                .min_by_key(|p| (p.monthly_rent, p.id))
                .map(|p| p.id)
                .ok_or(CommandError::NoHousing)?;
            let hh = crate::generator::new_household(w, family_name.clone(), home, 9);
            let controller = Controller::Human {
                player_id,
                online: true,
                delegation: OfflineDelegation::default(),
            };
            let c = crate::generator::new_citizen(
                w,
                hh,
                given_name,
                family_name,
                sex,
                age_years,
                controller,
            );
            let cit = &mut w.citizens[c.idx()];
            cit.ambition = ambition;
            cit.activity = Activity::Leisure;
            cit.seeks_work = age_years < 65;
            cit.unemployed_since = if cit.seeks_work { Some(w.tick) } else { None };
            let acct = w.households[hh.idx()].account;
            w.ledger
                .transfer(
                    w.tick,
                    EXTERNAL,
                    acct,
                    sikka(5000),
                    TxReason::InitialEndowment,
                )
                .expect("external pays");
            w.record_event(
                EventKind::MovedIn {
                    citizen: c,
                    household: hh,
                },
                Visibility::Public,
                0.5,
            );
            Ok(Outcome::CharacterCreated {
                citizen: c,
                household: hh,
            })
        }
        Command::SetPresence { citizen: c, online } => {
            authorize(w, issuer, c)?;
            match &mut w.citizens[c.idx()].controller {
                Controller::Human { online: o, .. } => *o = online,
                Controller::Ai => {
                    return Err(CommandError::InvalidArgument(
                        "AI citizens have no presence".into(),
                    ))
                }
            }
            Ok(Outcome::Done)
        }
        Command::SetDelegation {
            citizen: c,
            delegation,
        } => {
            authorize(w, issuer, c)?;
            match &mut w.citizens[c.idx()].controller {
                Controller::Human { delegation: d, .. } => *d = delegation,
                Controller::Ai => {
                    return Err(CommandError::InvalidArgument(
                        "AI citizens have no delegation".into(),
                    ))
                }
            }
            Ok(Outcome::Done)
        }
        Command::Move {
            citizen: c,
            location,
        } => {
            authorize(w, issuer, c)?;
            match location {
                Location::Home(hh) => {
                    if hh.idx() >= w.households.len() || w.households[hh.idx()].dissolved {
                        return Err(CommandError::InvalidArgument(
                            "unknown or dissolved household".into(),
                        ));
                    }
                }
                Location::Business(b) => {
                    business(w, b)?;
                }
                Location::Square => {}
            }
            let cit = &mut w.citizens[c.idx()];
            let moved = cit.location != location;
            cit.location = location;
            if moved || cit.activity == Activity::Sleeping {
                cit.activity = Activity::Leisure;
            }
            Ok(Outcome::Done)
        }
        Command::WorkShift { citizen: c } => {
            authorize(w, issuer, c)?;
            let emp = w.citizens[c.idx()]
                .employment
                .clone()
                .ok_or(CommandError::NotEmployed)?;
            business(w, emp.business)?;
            if !w.businesses[emp.business.idx()].is_open_at(w.tick) {
                return Err(CommandError::Unavailable(
                    "workplace is closed right now".into(),
                ));
            }
            if emp.last_worked_tick == Some(w.tick) {
                return Err(CommandError::Unavailable("already worked this hour".into()));
            }
            if emp.hours_this_week >= crate::autonomy::MAX_WEEKLY_HOURS {
                return Err(CommandError::Unavailable(
                    "weekly work hour limit reached".into(),
                ));
            }
            if w.citizens[c.idx()].needs.energy > 0.95 {
                return Err(CommandError::Unavailable("too exhausted to work".into()));
            }
            crate::autonomy::perform_work_hour(w, c, emp.business);
            Ok(Outcome::Done)
        }
        Command::ApplyForJob {
            citizen: c,
            business: b,
        } => {
            authorize(w, issuer, c)?;
            business(w, b)?;
            if !w.citizens[c.idx()].is_working_age(w.tick) || !labor::qualifies(w, c, b) {
                return Err(CommandError::NotQualified);
            }
            if w.businesses[b.idx()].openings == 0 {
                return Err(CommandError::NoVacancy);
            }
            if !w.businesses[b.idx()].applicants.contains(&c) {
                w.businesses[b.idx()].applicants.push(c);
            }
            w.citizens[c.idx()].seeks_work = true;
            Ok(Outcome::Done)
        }
        Command::QuitJob { citizen: c } => {
            authorize(w, issuer, c)?;
            let emp = w.citizens[c.idx()]
                .employment
                .clone()
                .ok_or(CommandError::NotEmployed)?;
            if emp.role == Role::Owner {
                return Err(CommandError::InvalidArgument(
                    "owners close their business instead".into(),
                ));
            }
            labor::quit(w, c, emp.business, true);
            Ok(Outcome::Done)
        }
        Command::Hire {
            owner,
            business: b,
            applicant,
        } => {
            authorize(w, issuer, owner)?;
            owner_of(w, owner, b)?;
            citizen(w, applicant)?;
            if !w.businesses[b.idx()].applicants.contains(&applicant) {
                return Err(CommandError::NotApplicant);
            }
            if !w.citizens[applicant.idx()].is_working_age(w.tick)
                || !labor::qualifies(w, applicant, b)
            {
                return Err(CommandError::NotQualified);
            }
            if w.businesses[b.idx()].employees.len() as u32
                >= w.businesses[b.idx()].kind.max_staff()
            {
                return Err(CommandError::NoVacancy);
            }
            w.businesses[b.idx()].applicants.retain(|&a| a != applicant);
            w.businesses[b.idx()].openings = w.businesses[b.idx()].openings.max(1);
            labor::hire(w, applicant, b);
            Ok(Outcome::Done)
        }
        Command::LayOff {
            owner,
            business: b,
            employee,
        } => {
            authorize(w, issuer, owner)?;
            owner_of(w, owner, b)?;
            citizen(w, employee)?;
            if !w.businesses[b.idx()].employees.contains(&employee) {
                return Err(CommandError::NotEmployee);
            }
            labor::lay_off(w, employee, b);
            Ok(Outcome::Done)
        }
        Command::SetWage {
            owner,
            business: b,
            hourly_wage,
        } => {
            authorize(w, issuer, owner)?;
            owner_of(w, owner, b)?;
            if !(100..=100_000).contains(&hourly_wage) {
                return Err(CommandError::InvalidArgument(
                    "hourly_wage must be 100..=100000 paisa".into(),
                ));
            }
            w.businesses[b.idx()].hourly_wage = hourly_wage;
            Ok(Outcome::Done)
        }
        Command::SetPrice {
            owner,
            business: b,
            price,
        } => {
            authorize(w, issuer, owner)?;
            owner_of(w, owner, b)?;
            if !(1..=10_000_000).contains(&price) {
                return Err(CommandError::InvalidArgument(
                    "price must be 1..=10000000 paisa".into(),
                ));
            }
            w.businesses[b.idx()].price = price;
            Ok(Outcome::Done)
        }
        Command::FoundBusiness {
            citizen: c,
            kind,
            name,
        } => {
            authorize(w, issuer, c)?;
            if name.trim().is_empty() || name.chars().count() > 60 {
                return Err(CommandError::InvalidArgument(
                    "name must be 1..=60 characters".into(),
                ));
            }
            if !w.citizens[c.idx()].is_adult(w.tick) {
                return Err(CommandError::NotQualified);
            }
            labor::found_business(w, c, kind, name)
                .map(|business| Outcome::BusinessFounded { business })
                .map_err(|e| match e {
                    labor::FoundError::PublicKind => CommandError::InvalidArgument(
                        "public institutions cannot be founded".into(),
                    ),
                    labor::FoundError::NoPremises => CommandError::NoPremises,
                    labor::FoundError::InsufficientCapital => CommandError::InsufficientFunds,
                    labor::FoundError::AlreadyOwner => CommandError::AlreadyOwnsBusiness,
                })
        }
        Command::BuyGroceries { citizen: c } => {
            authorize(w, issuer, c)?;
            let hh = w.citizens[c.idx()].household;
            let units = market::buy_food(w, c, hh);
            if units == 0 {
                return Err(CommandError::Unavailable(
                    "no grocer could serve (closed, sold out, busy, or pantry full / no money)"
                        .into(),
                ));
            }
            Ok(Outcome::BoughtFood { units })
        }
        Command::EatMeal { citizen: c } => {
            authorize(w, issuer, c)?;
            let hh = w.citizens[c.idx()].household;
            if w.households[hh.idx()].food > 0 {
                w.households[hh.idx()].food -= 1;
                let cit = &mut w.citizens[c.idx()];
                cit.needs.hunger = (cit.needs.hunger - 0.6).max(0.0);
                cit.stats.meals_eaten += 1;
                return Ok(Outcome::Ate { at_cafe: None });
            }
            let cafe = market::buy_meal(w, c).ok_or_else(|| {
                CommandError::Unavailable("no food at home and no cafe could serve".into())
            })?;
            let cit = &mut w.citizens[c.idx()];
            cit.needs.hunger = (cit.needs.hunger - 0.6).max(0.0);
            cit.stats.meals_eaten += 1;
            Ok(Outcome::Ate {
                at_cafe: Some(cafe),
            })
        }
        Command::Talk { citizen: c, target } => {
            authorize(w, issuer, c)?;
            citizen(w, target)?;
            if c == target {
                return Err(CommandError::InvalidArgument(
                    "cannot talk to oneself".into(),
                ));
            }
            if w.citizens[c.idx()].location != w.citizens[target.idx()].location
                || w.citizens[target.idx()].activity == crate::citizens::Activity::Sleeping
            {
                return Err(CommandError::Unavailable(
                    "target is not here or is asleep".into(),
                ));
            }
            Ok(Outcome::Talked {
                positive: crate::autonomy::social::talk(w, c, target),
            })
        }
        Command::GiveMoney { from, to, amount } => {
            authorize(w, issuer, from)?;
            citizen(w, to)?;
            if amount <= 0 {
                return Err(CommandError::InvalidArgument(
                    "amount must be positive".into(),
                ));
            }
            let (fh, th) = (
                w.citizens[from.idx()].household,
                w.citizens[to.idx()].household,
            );
            if fh == th {
                return Err(CommandError::InvalidArgument("same household".into()));
            }
            let (fa, ta) = (
                w.households[fh.idx()].account,
                w.households[th.idx()].account,
            );
            w.ledger
                .transfer(w.tick, fa, ta, amount, TxReason::Gift)
                .map_err(|_| CommandError::InsufficientFunds)?;
            let t = w.tick;
            w.social.bond_mut(to, from, t).nudge(0.1, 0.05, 0.0);
            w.record_event(
                EventKind::Gift { from, to, amount },
                Visibility::Participants,
                0.4,
            );
            Ok(Outcome::Done)
        }
    }
}
