//! Read-only views for clients (Unreal, web prototype, backend, AI orchestration).
//! Views never expose another citizen's private memories.

use crate::citizens::{
    Activity, Ambition, Controller, Education, Location, Needs, PartnerStatus, Role, Sex, Skill,
};
use crate::economy::BusinessKind;
use crate::ids::{BusinessId, CitizenId, EventId, HouseholdId};
use crate::narratives::chronicle;
use crate::narratives::memory::KnowledgeSource;
use crate::world::social::Tie;
use crate::world::World;
use crate::{format_money, Money};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct WorldSummary {
    pub engine_version: String,
    pub country: String,
    pub settlement: String,
    pub tick: u64,
    pub date: String,
    pub population: u32,
    pub households: u32,
    pub businesses_operating: u32,
    pub employed: u32,
    pub unemployment_rate: f64,
    pub money_in_settlement: String,
    pub municipality_balance: String,
    pub income_tax_percent: u32,
    pub friendships: u32,
    pub couples_married: u32,
    pub events: u64,
    pub state_hash: String,
}

pub fn summary(w: &World) -> WorldSummary {
    let s = crate::metrics::sample(w);
    WorldSummary {
        engine_version: w.engine_version.clone(),
        country: w.config.country_name.clone(),
        settlement: w.config.settlement_name.clone(),
        tick: w.tick.0,
        date: w.tick.to_string(),
        population: s.population,
        households: s.households,
        businesses_operating: s.businesses_operating,
        employed: s.employed,
        unemployment_rate: s.unemployment_rate,
        money_in_settlement: format_money(s.money_in_settlement),
        municipality_balance: format_money(s.municipality_balance),
        income_tax_percent: s.income_tax_percent,
        friendships: s.friendships,
        couples_married: s.couples_married,
        events: s.events_total,
        state_hash: crate::persistence::state_hash(w),
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct RelationView {
    pub citizen: CitizenId,
    pub name: String,
    pub ties: Vec<Tie>,
    pub affection: f64,
    pub trust: f64,
    pub respect: f64,
    pub familiarity: f64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct KnownEventView {
    pub event: EventId,
    pub text: String,
    pub source: KnowledgeSource,
    pub salience: f64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct CitizenView {
    pub id: CitizenId,
    pub name: String,
    pub sex: Sex,
    pub age: u32,
    pub household: HouseholdId,
    pub household_cash: Money,
    pub activity: Activity,
    pub location: Location,
    pub employer: Option<BusinessId>,
    pub role: Option<Role>,
    pub seeking_work: bool,
    pub education: Education,
    pub ambition: Ambition,
    pub skills: Vec<(Skill, f64)>,
    pub needs: Needs,
    pub mood: f64,
    pub partner: Option<(CitizenId, String)>,
    pub is_human: bool,
    pub relationships: Vec<RelationView>,
    /// Present only when the viewer is this citizen (or system/AI context).
    pub known_events: Option<Vec<KnownEventView>>,
}

/// `private` = include the citizen's own memories (only for its controller or AI context).
pub fn citizen(w: &World, id: CitizenId, private: bool) -> Option<CitizenView> {
    let c = w.citizens.get(id.idx())?;
    let mut relationships: Vec<RelationView> = w
        .social
        .outgoing(id)
        .filter(|b| !b.ties.is_empty() || b.familiarity >= 0.3)
        .map(|b| RelationView {
            citizen: b.to,
            name: w.citizens[b.to.idx()].full_name(),
            ties: b.ties.clone(),
            affection: b.affection,
            trust: b.trust,
            respect: b.respect,
            familiarity: b.familiarity,
        })
        .collect();
    relationships.sort_by(|a, b| {
        b.familiarity
            .total_cmp(&a.familiarity)
            .then(a.citizen.cmp(&b.citizen))
    });
    relationships.truncate(30);
    let known_events = private.then(|| {
        let mut v: Vec<KnownEventView> = c
            .memories
            .iter()
            .filter_map(|m| {
                w.events.get(m.event).map(|e| KnownEventView {
                    event: m.event,
                    text: chronicle::describe(w, e),
                    source: m.source,
                    salience: m.salience,
                })
            })
            .collect();
        v.sort_by(|a, b| b.salience.total_cmp(&a.salience));
        v
    });
    Some(CitizenView {
        id,
        name: c.full_name(),
        sex: c.sex,
        age: c.age_years(w.tick),
        household: c.household,
        household_cash: w.household_cash(c.household),
        activity: c.activity,
        location: c.location,
        employer: c.employer(),
        role: c.employment.as_ref().map(|e| e.role),
        seeking_work: c.seeks_work && c.employment.is_none(),
        education: c.education,
        ambition: c.ambition,
        skills: Skill::ALL
            .iter()
            .map(|&s| (s, (c.skills.get(s) * 10.0).round() / 10.0))
            .collect(),
        needs: c.needs.clone(),
        mood: c.mood,
        partner: c.partner.map(|p| {
            let label = match p.status {
                PartnerStatus::Dating { .. } => "dating",
                PartnerStatus::Married { .. } => "married",
            };
            (
                p.citizen,
                format!("{} ({label})", w.citizens[p.citizen.idx()].full_name()),
            )
        }),
        is_human: matches!(c.controller, Controller::Human { .. }),
        relationships,
        known_events,
    })
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct BusinessView {
    pub id: BusinessId,
    pub name: String,
    pub kind: BusinessKind,
    pub owner: Option<(CitizenId, String)>,
    pub operating: bool,
    pub employees: Vec<CitizenId>,
    pub openings: u32,
    pub hourly_wage: Money,
    pub price: Money,
    pub inventory: u32,
    pub cash: Money,
    pub lifetime_revenue: Money,
    pub founded: String,
}

pub fn business(w: &World, id: BusinessId) -> Option<BusinessView> {
    let b = w.businesses.get(id.idx())?;
    Some(BusinessView {
        id,
        name: b.name.clone(),
        kind: b.kind,
        owner: b.owner.map(|o| (o, w.citizens[o.idx()].full_name())),
        operating: b.is_operating(),
        employees: b.employees.clone(),
        openings: b.openings,
        hourly_wage: b.hourly_wage,
        price: b.price,
        inventory: b.inventory,
        cash: w.ledger.balance(b.account),
        lifetime_revenue: b.stats.lifetime_revenue,
        founded: b.founded.to_string(),
    })
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct HouseholdView {
    pub id: HouseholdId,
    pub family_name: String,
    pub members: Vec<CitizenId>,
    pub cash: Money,
    pub food: u32,
    pub comfort: f64,
    pub address: String,
    pub monthly_rent: Money,
    pub rent_arrears_months: u32,
}

pub fn household(w: &World, id: HouseholdId) -> Option<HouseholdView> {
    let h = w.households.get(id.idx())?;
    let p = &w.properties[h.residence.idx()];
    Some(HouseholdView {
        id,
        family_name: h.family_name.clone(),
        members: h.members.clone(),
        cash: w.ledger.balance(h.account),
        food: h.food,
        comfort: h.comfort,
        address: p.address.clone(),
        monthly_rent: p.monthly_rent,
        rent_arrears_months: h.rent_arrears_months,
    })
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct EventView {
    pub id: EventId,
    pub tick: u64,
    pub date: String,
    pub kind: crate::narratives::events::EventKind,
    pub importance: f64,
    pub text: String,
}

pub fn events_since(w: &World, since: EventId, limit: usize) -> Vec<EventView> {
    w.events
        .since(since)
        .iter()
        .take(limit)
        .map(|e| EventView {
            id: e.id,
            tick: e.tick.0,
            date: e.tick.to_string(),
            kind: e.kind.clone(),
            importance: e.importance,
            text: chronicle::describe(w, e),
        })
        .collect()
}
