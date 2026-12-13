//! Households: the unit that shares a home, money and a food store.

use crate::ids::{AccountId, CitizenId, HouseholdId, PropertyId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Household {
    pub id: HouseholdId,
    pub family_name: String,
    pub members: Vec<CitizenId>,
    pub residence: PropertyId,
    pub account: AccountId,
    /// Food units in the pantry.
    pub food: u32,
    /// 0..1 material comfort; decays daily and is restored by buying goods.
    pub comfort: f64,
    pub rent_arrears_months: u32,
    pub last_shop_day: Option<u64>,
    pub dissolved: bool,
}

impl Household {
    pub fn food_target(&self) -> u32 {
        self.members.len() as u32 * 3 * 4
    }
    pub fn needs_food(&self) -> bool {
        !self.dissolved && self.food < self.members.len() as u32 * 3 * 2
    }
}
