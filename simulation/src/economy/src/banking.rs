use crate::contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Borrower {
    Household(HouseholdId),
    Business(BusinessId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Collateral {
    Property(PropertyId),
    Equipment(BusinessId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loan {
    pub id: u32,
    pub borrower: Borrower,
    pub principal: Money,
    pub accrued_interest: i128,
    pub annual_rate_basis_points: u32,
    pub monthly_installment: Money,
    #[serde(default)]
    pub(crate) paid_this_month: Money,
    pub collateral: Option<Collateral>,
    pub delinquent_months: u32,
}

impl Loan {
    pub fn outstanding(&self) -> i128 {
        i128::from(self.principal) + self.accrued_interest
    }

    pub(crate) fn accrue(&mut self) {
        self.accrued_interest +=
            i128::from(self.principal) * i128::from(self.annual_rate_basis_points) / 120_000;
    }

    pub(crate) fn apply_payment(&mut self, amount: Money) {
        let interest_paid = self.accrued_interest.min(i128::from(amount));
        self.accrued_interest -= interest_paid;
        self.principal -= amount - interest_paid as Money;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub opened: Tick,
    pub initial_claims: i128,
    pub initial_cash: Money,
    pub recovered: i128,
}

#[derive(Default, Serialize)]
pub(crate) struct Bank {
    pub savings: BTreeMap<HouseholdId, Money>,
    pub loans: Vec<Loan>,
    pub resolution: Option<Resolution>,
}

impl Bank {
    pub fn savings(&self, household: HouseholdId) -> Money {
        self.savings.get(&household).copied().unwrap_or_default()
    }

    pub fn claims(&self) -> i128 {
        self.savings.values().copied().map(i128::from).sum()
    }

    pub fn debt(&self, borrower: Borrower) -> i128 {
        self.loans
            .iter()
            .filter(|loan| loan.borrower == borrower)
            .map(Loan::outstanding)
            .sum()
    }

    pub fn loan_assets(&self) -> i128 {
        self.loans
            .iter()
            .filter(|loan| loan.delinquent_months < 3)
            .map(Loan::outstanding)
            .sum()
    }
}

pub(crate) fn credit_score(cash: Money, debt: i128, reliable_income: bool, secured: bool) -> u32 {
    let liquidity = (cash / 5_000).min(30) as u32;
    let burden = (debt / 5_000).min(40) as u32;
    (40 + liquidity + if reliable_income { 20 } else { 0 } + if secured { 15 } else { 0 })
        .saturating_sub(burden)
}
