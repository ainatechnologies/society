use crate::contracts::Money;
use serde::{Deserialize, Serialize};

pub const BASIS_POINTS: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketConditions {
    pub trade_demand_basis_points: u32,
    pub resource_supply_basis_points: u32,
}

impl Default for MarketConditions {
    fn default() -> Self {
        Self {
            trade_demand_basis_points: BASIS_POINTS,
            resource_supply_basis_points: BASIS_POINTS,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Market {
    pub conditions: MarketConditions,
    pub gdp: i128,
    pub shortages: u64,
    pub cpi: u64,
    pub previous_month_cpi: u64,
    pub inflation: i128,
    pub basket_base: Money,
}

impl Default for Market {
    fn default() -> Self {
        Self {
            conditions: MarketConditions::default(),
            gdp: 0,
            shortages: 0,
            cpi: u64::from(BASIS_POINTS),
            previous_month_cpi: u64::from(BASIS_POINTS),
            inflation: 0,
            basket_base: 240,
        }
    }
}

impl Market {
    pub fn update_cpi(&mut self, price: Option<Money>) {
        if let Some(price) = price {
            self.cpi = (i128::from(price) * i128::from(BASIS_POINTS) / i128::from(self.basket_base))
                as u64;
        }
    }

    pub fn close_month(&mut self) {
        self.inflation = (i128::from(self.cpi) - i128::from(self.previous_month_cpi))
            * i128::from(BASIS_POINTS)
            / i128::from(self.previous_month_cpi);
        self.previous_month_cpi = self.cpi;
    }
}

pub(crate) fn adjust(value: Money, delta_bps: Money, min: Money, max: Money) -> Money {
    let delta = value * delta_bps / Money::from(BASIS_POINTS);
    let signed_step = if delta == 0 {
        delta_bps.signum()
    } else {
        delta
    };
    (value + signed_step).clamp(min, max)
}
