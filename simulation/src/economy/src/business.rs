use crate::contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusinessKind {
    Restaurant,
    RetailStore,
    Construction,
    Farm,
    Factory,
    Logistics,
    ProfessionalServices,
    Technology,
    Media,
    Hotel,
    FinancialInstitution,
    PropertyDevelopment,
}

impl BusinessKind {
    pub(crate) fn sells_groceries(self) -> bool {
        matches!(self, Self::Farm | Self::RetailStore)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ownership {
    SoleProprietor,
    FamilyPartnership,
    GrowerCooperative,
    WorkerLed,
    FounderAndEmployeeTrust,
    PrivatelyHeld,
    StaffAndFounders,
    MemberOwned,
    InvestorPartnership,
    SubscriberSupported,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinancialStatement {
    pub through: Tick,
    pub revenue: i128,
    pub payroll: i128,
    pub supplies: i128,
    pub rent: i128,
    pub taxes: i128,
    pub closing_cash: Money,
    pub debt: i128,
    pub operating_arrears: i128,
    pub net_operating_cash_flow: i128,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Business {
    pub name: String,
    pub kind: BusinessKind,
    pub ownership: Ownership,
    pub manager: CitizenId,
    pub account: AccountId,
    pub premises: Option<PropertyId>,
    pub employees: BTreeSet<CitizenId>,
    pub applicants: BTreeSet<CitizenId>,
    pub capacity: usize,
    pub hourly_wage: Money,
    pub price: Money,
    pub inventory: u32,
    pub open: bool,
    pub wages_due: BTreeMap<CitizenId, i128>,
    pub lease_arrears: i128,
    pub tax_arrears: i128,
    pub missed_settlements: u32,
    pub week_sales: u64,
    pub week_unfilled: u64,
    pub statements: Vec<FinancialStatement>,
}

impl Business {
    pub fn new(name: String, kind: BusinessKind, manager: CitizenId, account: AccountId) -> Self {
        Self {
            name,
            kind,
            manager,
            account,
            ownership: Ownership::SoleProprietor,
            premises: None,
            employees: BTreeSet::new(),
            applicants: BTreeSet::new(),
            capacity: 6,
            hourly_wage: 550,
            price: if kind.sells_groceries() { 240 } else { 7_000 },
            inventory: 0,
            open: true,
            wages_due: BTreeMap::new(),
            lease_arrears: 0,
            tax_arrears: 0,
            missed_settlements: 0,
            week_sales: 0,
            week_unfilled: 0,
            statements: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct SeedFirm {
    pub name: &'static str,
    pub kind: BusinessKind,
    pub ownership: Ownership,
    pub district: &'static str,
}

use BusinessKind::*;
use Ownership::*;

pub(crate) const SEED_FIRMS: &[SeedFirm] = &[
    SeedFirm {
        name: "Firstfurrow Growers Cooperative",
        kind: Farm,
        ownership: GrowerCooperative,
        district: "district_veyrak_ford",
    },
    SeedFirm {
        name: "Hearthweft Café & Kitchen",
        kind: Restaurant,
        ownership: FamilyPartnership,
        district: "district_reedwall",
    },
    SeedFirm {
        name: "Milethread Dispatch",
        kind: Logistics,
        ownership: WorkerLed,
        district: "district_siltworks",
    },
    SeedFirm {
        name: "Rivetchord Fabrication",
        kind: Factory,
        ownership: FounderAndEmployeeTrust,
        district: "district_siltworks",
    },
    SeedFirm {
        name: "Plinthspan Works",
        kind: Construction,
        ownership: PrivatelyHeld,
        district: "district_ledger_rise",
    },
    SeedFirm {
        name: "Courtyard Relay Systems",
        kind: Technology,
        ownership: StaffAndFounders,
        district: "district_ledger_rise",
    },
    SeedFirm {
        name: "Veltic Mutual Bank",
        kind: FinancialInstitution,
        ownership: MemberOwned,
        district: "district_ledger_rise",
    },
    SeedFirm {
        name: "Lumenyard Events",
        kind: ProfessionalServices,
        ownership: InvestorPartnership,
        district: "district_lantern_fields",
    },
    SeedFirm {
        name: "Bricklark Rooms",
        kind: Hotel,
        ownership: SoleProprietor,
        district: "district_ledger_rise",
    },
    SeedFirm {
        name: "The Crossing Post",
        kind: Media,
        ownership: SubscriberSupported,
        district: "district_reedwall",
    },
];
