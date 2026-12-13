use crate::contracts::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delegation {
    pub work: bool,
    pub essentials: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Controller {
    Ai,
    Human {
        player_id: String,
        online: bool,
        delegation: Delegation,
    },
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Citizen {
    pub controller: Controller,
    pub household: HouseholdId,
    pub employer: Option<BusinessId>,
    pub last_meal: Option<Tick>,
    pub last_work: Option<Tick>,
}

impl Citizen {
    pub fn works(&self) -> bool {
        match &self.controller {
            Controller::Ai => true,
            Controller::Human {
                online, delegation, ..
            } => !online && delegation.work,
        }
    }

    pub fn delegates_essentials(&self) -> bool {
        match &self.controller {
            Controller::Ai => true,
            Controller::Human {
                online, delegation, ..
            } => !online && delegation.essentials,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Household {
    pub members: Vec<CitizenId>,
    pub account: AccountId,
    pub pantry: u32,
    pub meals_eaten: u64,
    pub meals_missed: u64,
    pub property: Option<PropertyId>,
    pub owns_home: bool,
    pub rent_arrears: i128,
    pub bill_arrears: i128,
    pub missed_rent: u32,
    pub evicted: bool,
}

impl Household {
    pub fn living_index(&self, checking: Money, savings: Money) -> u32 {
        let housing = if self.property.is_some() { 35 } else { 0 };
        let liquidity = ((i128::from(checking) + i128::from(savings)) / 10_000).min(30) as u32;
        let days = self.meals_eaten.saturating_add(self.meals_missed);
        let nourishment = if days == 0 {
            35
        } else {
            (u128::from(self.meals_eaten) * 35 / u128::from(days)) as u32
        };
        housing + liquidity + nourishment
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum PropertyUse {
    Residential,
    Commercial,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Property {
    pub usage: PropertyUse,
    pub district: &'static str,
    pub owner: AccountId,
    pub tenant: Option<AccountId>,
    pub monthly_rent: Money,
}
