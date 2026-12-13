//! Daily metrics for stability evaluation and balancing.

use crate::citizens::PartnerStatus;
use crate::economy::ledger::{AccountOwner, MUNICIPALITY};
use crate::world::social::Tie;
use crate::world::World;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DailySample {
    pub day: u64,
    pub population: u32,
    pub adults: u32,
    pub labour_force: u32,
    pub employed: u32,
    pub unemployment_rate: f64,
    pub households: u32,
    pub median_household_cash: Money,
    pub mean_household_cash: Money,
    pub household_cash_gini: f64,
    pub money_in_settlement: Money,
    pub net_external_inflow: Money,
    pub municipality_balance: Money,
    pub income_tax_percent: u32,
    pub businesses_operating: u32,
    pub business_cash_total: Money,
    pub food_imported: u64,
    pub food_bought_direct: u64,
    pub food_exported: u64,
    pub goods_exported: u64,
    pub goods_imported_direct: u64,
    pub meals_at_cafes: u64,
    pub hungry_citizens: u64,
    pub avg_mood: f64,
    pub avg_hunger: f64,
    pub friendships: u32,
    pub couples_dating: u32,
    pub couples_married: u32,
    pub bonds: u32,
    pub events_total: u64,
    pub conversations: u64,
    pub gossip_shared: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MetricsLog {
    pub daily: Vec<DailySample>,
}

pub fn gini(values: &mut [Money]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort();
    let n = values.len() as f64;
    let total: f64 = values.iter().map(|&v| v.max(0) as f64).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let weighted: f64 = values
        .iter()
        .enumerate()
        .map(|(i, &v)| (i as f64 + 1.0) * v.max(0) as f64)
        .sum();
    (2.0 * weighted) / (n * total) - (n + 1.0) / n
}

pub fn sample(w: &World) -> DailySample {
    let t = w.tick;
    let residents = || w.citizens.iter().filter(|c| c.is_resident());
    let adults = residents().filter(|c| c.is_adult(t)).count() as u32;
    let labour_force = w
        .citizens
        .iter()
        .filter(|c| c.seeks_work && c.is_working_age(t))
        .count() as u32;
    let employed = w.citizens.iter().filter(|c| c.employment.is_some()).count() as u32;
    let mut cash: Vec<Money> = w
        .households
        .iter()
        .filter(|h| !h.dissolved)
        .map(|h| w.ledger.balance(h.account))
        .collect();
    let households = cash.len() as u32;
    let mean = if cash.is_empty() {
        0
    } else {
        cash.iter().sum::<Money>() / cash.len() as Money
    };
    let g = gini(&mut cash);
    let median = cash.get(cash.len() / 2).copied().unwrap_or(0);
    let business_cash_total = w
        .ledger
        .accounts
        .iter()
        .filter(|a| matches!(a.owner, AccountOwner::Business(_)))
        .map(|a| a.balance)
        .sum();
    let population = w.population() as u32;
    let n = population.max(1) as f64;
    let mut dating = 0;
    let mut married = 0;
    for c in &w.citizens {
        if let Some(p) = c.partner {
            if c.id < p.citizen {
                match p.status {
                    PartnerStatus::Dating { .. } => dating += 1,
                    PartnerStatus::Married { .. } => married += 1,
                }
            }
        }
    }
    DailySample {
        day: t.day_index(),
        population,
        adults,
        labour_force,
        employed,
        unemployment_rate: if labour_force == 0 {
            0.0
        } else {
            1.0 - (employed.min(labour_force) as f64 / labour_force as f64)
        },
        households,
        median_household_cash: median,
        mean_household_cash: mean,
        household_cash_gini: g,
        money_in_settlement: w.ledger.net_external_inflow(),
        net_external_inflow: w.ledger.net_external_inflow(),
        municipality_balance: w.ledger.balance(MUNICIPALITY),
        income_tax_percent: (w.municipality.income_tax_rate * 100.0).round() as u32,
        businesses_operating: w.businesses.iter().filter(|b| b.is_operating()).count() as u32,
        business_cash_total,
        food_imported: w.today.food_imported,
        food_bought_direct: w.today.food_bought_direct,
        food_exported: w.today.food_exported,
        goods_exported: w.today.goods_exported,
        goods_imported_direct: w.today.goods_imported_direct,
        meals_at_cafes: w.today.meals_at_cafes,
        hungry_citizens: w.today.hungry_citizens,
        avg_mood: residents().map(|c| c.mood).sum::<f64>() / n,
        avg_hunger: residents().map(|c| c.needs.hunger).sum::<f64>() / n,
        friendships: w
            .social
            .iter()
            .filter(|b| {
                b.from < b.to
                    && b.has(Tie::Friend)
                    && w.citizen(b.from).is_resident()
                    && w.citizen(b.to).is_resident()
                    && w.social.has_tie(b.to, b.from, Tie::Friend)
            })
            .count() as u32,
        couples_dating: dating,
        couples_married: married,
        bonds: w.social.len() as u32,
        events_total: w.events.len() as u64,
        conversations: w.today.conversations,
        gossip_shared: w.today.gossip_shared,
    }
}

pub fn sample_daily(w: &mut World) {
    let s = sample(w);
    w.metrics.daily.push(s);
}
