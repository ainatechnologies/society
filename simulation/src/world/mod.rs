//! The authoritative world state and its hourly step.

pub mod household;
pub mod social;

use crate::autonomy;
use crate::citizens::Citizen;
use crate::config::{ShockEffect, SimConfig};
use crate::economy::housing::Property;
use crate::economy::{labor, market, Business, Ledger};
use crate::ids::{CitizenId, EventId, HouseholdId};
use crate::institutions::Municipality;
use crate::metrics::MetricsLog;
use crate::narratives::events::{EventKind, EventLog, Visibility, WorldEvent};
use crate::narratives::first_day::{self, FirstDay};
use crate::narratives::memory::{self, KnowledgeSource, Memory};
use crate::time::Tick;
use crate::world::social::SocialGraph;
use crate::Money;
pub use household::Household;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Daily market counters (reset each day after metrics are sampled).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DailyCounters {
    pub food_imported: u64,
    pub food_exported: u64,
    pub goods_exported: u64,
    pub goods_imported_direct: u64,
    pub food_bought_direct: u64,
    pub meals_at_cafes: u64,
    pub grocery_trips: u64,
    pub conversations: u64,
    pub gossip_shared: u64,
    pub hungry_citizens: u64,
}

/// External market multipliers moved by scripted shocks.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExternalMarket {
    pub export_multiplier: f64,
    pub import_multiplier: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub engine_version: String,
    pub config: SimConfig,
    pub tick: Tick,
    pub rng: ChaCha8Rng,
    pub citizens: Vec<Citizen>,
    pub households: Vec<Household>,
    pub businesses: Vec<Business>,
    pub properties: Vec<Property>,
    pub social: SocialGraph,
    pub ledger: Ledger,
    pub events: EventLog,
    pub municipality: Municipality,
    pub external: ExternalMarket,
    pub today: DailyCounters,
    pub metrics: MetricsLog,
    pub founded_this_month: u32,
    pub shocks_applied: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) first_days: BTreeMap<CitizenId, FirstDay>,
}

impl World {
    pub fn citizen(&self, id: CitizenId) -> &Citizen {
        &self.citizens[id.idx()]
    }

    pub fn population(&self) -> usize {
        self.households.iter().map(|h| h.members.len()).sum()
    }

    pub fn household_cash(&self, h: HouseholdId) -> Money {
        self.ledger.balance(self.households[h.idx()].account)
    }

    pub fn citizen_cash(&self, c: CitizenId) -> Money {
        self.household_cash(self.citizens[c.idx()].household)
    }

    pub fn last_event_id(&self) -> EventId {
        EventId(self.events.events.len() as u64)
    }

    /// Appends an event and gives first-hand memories to the citizens who witness it.
    pub fn record_event(
        &mut self,
        kind: EventKind,
        visibility: Visibility,
        importance: f64,
    ) -> EventId {
        let id = EventId(self.events.events.len() as u64);
        let participants = kind.participants();
        let mut witnesses = participants.clone();
        match visibility {
            Visibility::Household(h) => {
                witnesses.extend(self.households[h.idx()].members.iter().copied())
            }
            Visibility::Workplace(b) => {
                witnesses.extend(self.businesses[b.idx()].employees.iter().copied());
                witnesses.extend(self.businesses[b.idx()].owner);
            }
            Visibility::Participants | Visibility::Public => {}
        }
        witnesses.sort();
        witnesses.dedup();
        for &w in &witnesses {
            let involved = participants.contains(&w);
            let m = Memory {
                event: id,
                learned_at: self.tick,
                salience: (importance * if involved { 1.0 } else { 0.7 }).clamp(0.05, 1.0),
                source: KnowledgeSource::Witnessed,
                valence: kind.valence_for(w),
            };
            memory::remember(&mut self.citizens[w.idx()], m);
        }
        *self
            .events
            .counts
            .entry(kind.name().to_string())
            .or_default() += 1;
        let event = WorldEvent {
            id,
            tick: self.tick,
            kind,
            visibility,
            importance,
        };
        self.social.register_citizens(&self.citizens, self.tick);
        let detail = crate::narratives::chronicle::describe(self, &event);
        self.social
            .record_world_event(&event, witnesses.into_iter().collect(), detail);
        self.events.events.push(event);
        id
    }

    /// Advances the world by one in-world hour.
    pub fn step(&mut self) {
        let t = self.tick;
        if t.hour() == 0 {
            self.start_of_day();
        }
        autonomy::hourly(self);
        if t.hour() == 23 {
            self.end_of_day();
        }
        self.tick = Tick(t.0 + 1);
        first_day::advance(self);
    }

    pub fn run_hours(&mut self, hours: u64) {
        for _ in 0..hours {
            self.step();
        }
    }

    pub fn run_days(&mut self, days: u64) {
        self.run_hours(days * crate::time::HOURS_PER_DAY);
    }

    fn start_of_day(&mut self) {
        let t = self.tick;
        crate::citizens::population::start_of_day(self);
        self.social.register_citizens(&self.citizens, t);
        self.social.tick_daily(t);
        self.apply_shocks(t.day_index());
        if t.day_index() > 0 && t.weekday() == 0 {
            labor::weekly_payroll(self);
            crate::institutions::weekly(self);
            market::weekly_prices(self);
            market::weekly_discretionary(self);
            labor::weekly_staffing(self);
            self.social.decay(t);
        }
        if t.day_index() > 0 && t.day_of_month() == 1 {
            crate::economy::housing::collect_household_rent(self);
            market::monthly_accounts(self);
            crate::institutions::monthly(self);
            labor::monthly_labour_participation(self);
            labor::entrepreneurship(self);
            self.founded_this_month = 0;
        }
    }

    fn end_of_day(&mut self) {
        labor::process_applications(self);
        market::end_of_day(self);
        autonomy::daily(self);
        crate::metrics::sample_daily(self);
        self.today = DailyCounters::default();
        for c in &mut self.citizens {
            c.applications_today = 0;
        }
    }

    fn apply_shocks(&mut self, day: u64) {
        while self.shocks_applied < self.config.shocks.len()
            && self.config.shocks[self.shocks_applied].day <= day
        {
            let effect = self.config.shocks[self.shocks_applied].effect.clone();
            self.shocks_applied += 1;
            match effect {
                ShockEffect::ExportPriceMultiplier(m) => self.external.export_multiplier *= m,
                ShockEffect::ImportPriceMultiplier(m) => self.external.import_multiplier *= m,
                ShockEffect::FarmProductivityMultiplier(m) => {
                    self.config.economy.farm_productivity *= m
                }
                ShockEffect::CashGrantPerHousehold(amount) => {
                    for hi in 0..self.households.len() {
                        if !self.households[hi].dissolved {
                            let acct = self.households[hi].account;
                            let _ = self.ledger.transfer(
                                self.tick,
                                crate::economy::ledger::EXTERNAL,
                                acct,
                                amount,
                                crate::economy::TxReason::ExternalGrant,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn export_price(&self, base: Money) -> Money {
        ((base as f64) * self.external.export_multiplier)
            .round()
            .max(1.0) as Money
    }

    pub fn import_price(&self, base: Money) -> Money {
        ((base as f64) * self.external.import_multiplier)
            .round()
            .max(1.0) as Money
    }

    /// Moves a citizen into another household, dissolving the old one if it empties
    /// (its money follows the last member).
    pub fn move_citizen(&mut self, c: CitizenId, to: HouseholdId) {
        let from = self.citizens[c.idx()].household;
        if from == to {
            return;
        }
        self.households[from.idx()].members.retain(|&m| m != c);
        self.households[to.idx()].members.push(c);
        self.citizens[c.idx()].household = to;
        if self.households[from.idx()].members.is_empty() {
            let (fa, ta) = (
                self.households[from.idx()].account,
                self.households[to.idx()].account,
            );
            let bal = self.ledger.balance(fa);
            if bal > 0 {
                self.ledger
                    .transfer(
                        self.tick,
                        fa,
                        ta,
                        bal,
                        crate::economy::TxReason::HouseholdMerge,
                    )
                    .expect("balance checked");
            }
            let food = std::mem::take(&mut self.households[from.idx()].food);
            self.households[to.idx()].food += food;
            let home = self.households[from.idx()].residence;
            self.households[from.idx()].dissolved = true;
            if self.config.population_dynamics {
                for property in &mut self.properties {
                    if property.owner == crate::economy::housing::PropertyOwner::Household(from) {
                        property.owner = crate::economy::housing::PropertyOwner::Household(to);
                    }
                }
            }
            if self.properties[home.idx()].occupant
                == crate::economy::housing::Occupant::Household(from)
            {
                self.properties[home.idx()].occupant = crate::economy::housing::Occupant::Vacant;
            }
        }
        self.record_event(
            EventKind::MovedIn {
                citizen: c,
                household: to,
            },
            Visibility::Household(to),
            0.4,
        );
    }
}
