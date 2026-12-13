//! Business entities: private firms owned by citizens and municipal employers.

use crate::citizens::{Education, Skill};
use crate::ids::{AccountId, BusinessId, CitizenId, PropertyId};
use crate::time::Tick;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum BusinessKind {
    /// Produces food sold wholesale to retailers or exported.
    Farm,
    /// Kiryana store: buys food wholesale, sells to households.
    Grocer,
    /// Chai khana / cafe: sells meals; a social venue.
    Cafe,
    /// Produces household goods from imported raw materials.
    Workshop,
    /// Municipal office (public employer).
    MunicipalOffice,
    /// Public school (public employer; children study here).
    School,
}

impl BusinessKind {
    pub const PRIVATE: [BusinessKind; 4] = [
        BusinessKind::Farm,
        BusinessKind::Grocer,
        BusinessKind::Cafe,
        BusinessKind::Workshop,
    ];

    pub fn is_public(self) -> bool {
        matches!(self, BusinessKind::MunicipalOffice | BusinessKind::School)
    }
    pub fn key_skill(self) -> Skill {
        match self {
            BusinessKind::Farm => Skill::Farming,
            BusinessKind::Grocer => Skill::Commerce,
            BusinessKind::Cafe => Skill::Cooking,
            BusinessKind::Workshop => Skill::Craft,
            BusinessKind::MunicipalOffice => Skill::Administration,
            BusinessKind::School => Skill::Teaching,
        }
    }
    pub fn min_education(self) -> Education {
        match self {
            BusinessKind::MunicipalOffice => Education::Secondary,
            BusinessKind::School => Education::University,
            _ => Education::None,
        }
    }
    /// Opening hours [start, end).
    pub fn hours(self) -> (u32, u32) {
        match self {
            BusinessKind::Farm => (6, 14),
            BusinessKind::Grocer => (8, 20),
            BusinessKind::Cafe => (10, 23),
            BusinessKind::Workshop => (9, 17),
            BusinessKind::MunicipalOffice => (9, 17),
            BusinessKind::School => (8, 14),
        }
    }
    /// Starting hourly wage in paisa.
    pub fn base_wage(self) -> Money {
        match self {
            BusinessKind::Farm => 1800,
            BusinessKind::Grocer => 1900,
            BusinessKind::Cafe => 1800,
            BusinessKind::Workshop => 2100,
            BusinessKind::MunicipalOffice => 2400,
            BusinessKind::School => 2500,
        }
    }
    /// Maximum staff the premises can hold (owner excluded).
    pub fn max_staff(self) -> u32 {
        match self {
            BusinessKind::Farm => 20,
            BusinessKind::Grocer => 5,
            BusinessKind::Cafe => 6,
            BusinessKind::Workshop => 20,
            BusinessKind::MunicipalOffice => 60,
            BusinessKind::School => 40,
        }
    }
    /// Customers one staff member can serve per hour (retail kinds).
    pub fn service_per_staff_hour(self) -> u32 {
        match self {
            BusinessKind::Grocer => 8,
            BusinessKind::Cafe => 10,
            BusinessKind::Workshop => 6,
            _ => 0,
        }
    }
    /// Open on the weekly rest day.
    pub fn opens_on_rest_day(self) -> bool {
        matches!(self, BusinessKind::Grocer | BusinessKind::Cafe)
    }
    pub fn label(self) -> &'static str {
        match self {
            BusinessKind::Farm => "farm",
            BusinessKind::Grocer => "grocer",
            BusinessKind::Cafe => "cafe",
            BusinessKind::Workshop => "workshop",
            BusinessKind::MunicipalOffice => "municipal office",
            BusinessKind::School => "school",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum BusinessStatus {
    Operating,
    Closed { at: Tick, reason: String },
}

/// Rolling counters reset weekly/monthly; they are the business's market signals.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct BusinessStats {
    pub sold_today: u32,
    pub avg_daily_sales: f64,
    pub revenue_week: Money,
    pub revenue_month: Money,
    pub expenses_month: Money,
    pub payroll_last_week: Money,
    pub stockouts_week: u32,
    pub turned_away_week: u32,
    pub unmet_wholesale_week: u32,
    pub exported_week: u32,
    pub produced_week: u32,
    pub consecutive_missed_payrolls: u32,
    pub consecutive_loss_months: u32,
    pub weeks_with_openings: u32,
    pub served_hour: u64,
    pub served_this_hour: u32,
    #[serde(default)]
    pub on_shift_hour: u64,
    pub on_shift: u32,
    pub lifetime_revenue: Money,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Business {
    pub id: BusinessId,
    pub name: String,
    pub kind: BusinessKind,
    /// None for municipal employers.
    pub owner: Option<CitizenId>,
    pub account: AccountId,
    pub premises: PropertyId,
    pub employees: Vec<CitizenId>,
    pub openings: u32,
    pub applicants: Vec<CitizenId>,
    pub hourly_wage: Money,
    /// Units of the business's stock: food (farm/grocer/cafe) or goods (workshop).
    pub inventory: u32,
    /// Selling price per unit (farm: wholesale; others: retail).
    pub price: Money,
    pub output_carry: f64,
    pub status: BusinessStatus,
    pub founded: Tick,
    pub stats: BusinessStats,
}

impl Business {
    pub fn is_operating(&self) -> bool {
        self.status == BusinessStatus::Operating
    }
    pub fn is_open_at(&self, t: Tick) -> bool {
        let (s, e) = self.kind.hours();
        let h = t.hour();
        self.is_operating() && h >= s && h < e && (t.is_workday() || self.kind.opens_on_rest_day())
    }
    /// Staff currently at work (including the owner).
    pub fn headcount(&self) -> u32 {
        self.employees.len() as u32 + self.owner.is_some() as u32
    }
}
