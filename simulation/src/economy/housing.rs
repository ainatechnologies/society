//! Residential and commercial property, rent and eviction.

use crate::citizens::population::housing_slots_needed;
use crate::economy::ledger::{TxReason, MUNICIPALITY};
use crate::ids::{BusinessId, HouseholdId, PropertyId};
use crate::narratives::events::{EventKind, Visibility};
use crate::world::World;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PropertyKind {
    Residential { capacity: u32 },
    Commercial,
    Farmland,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PropertyOwner {
    Municipality,
    Household(HouseholdId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Occupant {
    Vacant,
    Household(HouseholdId),
    Business(BusinessId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Property {
    pub id: PropertyId,
    pub address: String,
    pub kind: PropertyKind,
    pub owner: PropertyOwner,
    pub monthly_rent: Money,
    pub occupant: Occupant,
}

impl Property {
    pub fn is_vacant(&self) -> bool {
        self.occupant == Occupant::Vacant
    }
}

/// Account that receives rent for a property.
pub fn rent_payee(w: &World, p: PropertyId) -> crate::ids::AccountId {
    match w.properties[p.idx()].owner {
        PropertyOwner::Municipality => MUNICIPALITY,
        PropertyOwner::Household(h) => w.households[h.idx()].account,
    }
}

/// Monthly rent collection for homes; arrears and eviction to public housing.
pub fn collect_household_rent(w: &mut World) {
    let tick = w.tick;
    for hi in 0..w.households.len() {
        if w.households[hi].dissolved {
            continue;
        }
        let hid = HouseholdId(hi as u32);
        let prop = w.households[hi].residence;
        if w.properties[prop.idx()].owner == PropertyOwner::Household(hid) {
            continue;
        }
        let rent = w.properties[prop.idx()].monthly_rent;
        if rent == 0 {
            continue;
        }
        let payer = w.households[hi].account;
        let payee = rent_payee(w, prop);
        if w.ledger
            .transfer(tick, payer, payee, rent, TxReason::Rent)
            .is_ok()
        {
            w.households[hi].rent_arrears_months = 0;
            continue;
        }
        w.households[hi].rent_arrears_months += 1;
        w.record_event(
            EventKind::RentArrears {
                household: hid,
                months: w.households[hi].rent_arrears_months,
            },
            Visibility::Household(hid),
            0.5,
        );
        if w.households[hi].rent_arrears_months >= 3 {
            evict_to_public_housing(w, hid);
        }
    }
}

fn evict_to_public_housing(w: &mut World, hid: HouseholdId) {
    let current = w.households[hid.idx()].residence;
    let current_rent = w.properties[current.idx()].monthly_rent;
    let slots_needed = housing_slots_needed(w, &w.households[hid.idx()]);
    let target = w
        .properties
        .iter()
        .filter(|p| {
            p.is_vacant()
                && p.owner == PropertyOwner::Municipality
                && matches!(p.kind, PropertyKind::Residential { capacity }
                    if !w.config.population_dynamics || capacity as usize >= slots_needed)
                && p.monthly_rent < current_rent
        })
        .min_by_key(|p| (p.monthly_rent, p.id))
        .map(|p| p.id);
    let Some(target) = target else { return };
    w.properties[current.idx()].occupant = Occupant::Vacant;
    w.properties[target.idx()].occupant = Occupant::Household(hid);
    w.households[hid.idx()].residence = target;
    w.households[hid.idx()].rent_arrears_months = 0;
    w.record_event(
        EventKind::Evicted {
            household: hid,
            from: current,
            to: target,
        },
        Visibility::Public,
        0.7,
    );
}
