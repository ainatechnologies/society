//! Simulation configuration: world size, seed, economic parameters and scripted shocks
//! used for stress scenarios (recession, shortage, currency flood, ...).

use crate::{sikka, Money};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SimConfig {
    pub seed: u64,
    /// Target number of citizens generated at world creation.
    pub citizens: u32,
    pub country_name: String,
    pub capital_name: String,
    pub settlement_name: String,
    pub economy: EconomyParams,
    #[serde(default)]
    pub shocks: Vec<Shock>,
    /// Enables irreversible AI demographic changes. Off unless the runner opts in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub population_dynamics: bool,
}

impl SimConfig {
    pub fn new(seed: u64, citizens: u32) -> SimConfig {
        SimConfig {
            seed,
            citizens,
            country_name: "Republic of Daryastan".to_string(),
            capital_name: "Nahrabad".to_string(),
            settlement_name: "Purana Pul, Nahrabad".to_string(),
            economy: EconomyParams::default(),
            shocks: Vec::new(),
            population_dynamics: false,
        }
    }
}

/// Tunable economic constants. Prices and wages are starting points; businesses adjust
/// their own prices and wages from market signals as the simulation runs.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EconomyParams {
    /// Price at which the outside economy sells food into the settlement (per unit).
    pub food_import_price: Money,
    /// Price at which the outside economy buys surplus food (per unit).
    pub food_export_price: Money,
    pub food_retail_price: Money,
    pub food_wholesale_price: Money,
    pub meal_price: Money,
    pub goods_retail_price: Money,
    pub goods_export_price: Money,
    pub goods_import_retail_price: Money,
    pub goods_raw_material_cost: Money,
    /// Food units one farm worker produces per hour at skill 50.
    pub food_per_farm_hour: f64,
    pub goods_per_workshop_hour: f64,
    pub meals_per_cafe_staff_hour: u32,
    pub income_tax_rate: f64,
    pub business_tax_rate: f64,
    pub unemployment_benefit_weekly: Money,
    /// Weekly state pension per citizen aged 65+.
    pub pension_weekly: Money,
    pub startup_capital: Money,
    pub max_new_businesses_per_month: u32,
    /// Monthly transfer from the (abstract) national government to the municipality.
    pub national_grant_monthly: Money,
    /// Multiplier applied to farm output (shock lever).
    pub farm_productivity: f64,
}

impl Default for EconomyParams {
    fn default() -> Self {
        EconomyParams {
            food_import_price: sikka(4) + 50,
            food_export_price: sikka(2) + 50,
            food_retail_price: sikka(5),
            food_wholesale_price: sikka(3),
            meal_price: sikka(15),
            goods_retail_price: sikka(40),
            goods_export_price: sikka(25),
            goods_import_retail_price: sikka(60),
            goods_raw_material_cost: sikka(10),
            food_per_farm_hour: 12.0,
            goods_per_workshop_hour: 2.0,
            meals_per_cafe_staff_hour: 10,
            income_tax_rate: 0.10,
            business_tax_rate: 0.15,
            unemployment_benefit_weekly: sikka(200),
            pension_weekly: sikka(250),
            startup_capital: sikka(15_000),
            max_new_businesses_per_month: 3,
            national_grant_monthly: 0,
            farm_productivity: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Shock {
    /// Day index (0-based) at whose start the shock applies.
    pub day: u64,
    pub effect: ShockEffect,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub enum ShockEffect {
    /// Multiply export prices (food and goods). <1.0 models an external recession.
    ExportPriceMultiplier(f64),
    /// Multiply import prices. >1.0 models supply disruption.
    ImportPriceMultiplier(f64),
    FarmProductivityMultiplier(f64),
    /// Every household receives this amount from outside (excess currency creation test).
    CashGrantPerHousehold(Money),
}

/// Named stress scenarios for headless testing (directive section 11.4).
pub fn scenario(name: &str, seed: u64, citizens: u32) -> Option<SimConfig> {
    let mut c = SimConfig::new(seed, citizens);
    match name {
        "baseline" => {}
        "recession" => {
            c.shocks.push(Shock {
                day: 90,
                effect: ShockEffect::ExportPriceMultiplier(0.6),
            });
            c.shocks.push(Shock {
                day: 90,
                effect: ShockEffect::ImportPriceMultiplier(1.2),
            });
        }
        "shortage" => {
            c.shocks.push(Shock {
                day: 60,
                effect: ShockEffect::FarmProductivityMultiplier(0.4),
            });
            c.shocks.push(Shock {
                day: 60,
                effect: ShockEffect::ImportPriceMultiplier(1.6),
            });
        }
        "cash-flood" => {
            c.shocks.push(Shock {
                day: 60,
                effect: ShockEffect::CashGrantPerHousehold(sikka(50_000)),
            });
        }
        "low-population" => {
            c.citizens = citizens.min(60);
        }
        _ => return None,
    }
    Some(c)
}

pub const SCENARIOS: &[&str] = &[
    "baseline",
    "recession",
    "shortage",
    "cash-flood",
    "low-population",
];
