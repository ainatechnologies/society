//! Public institutions. Phase 0 has one: the municipality of the settlement, which
//! collects taxes and rent on public housing, employs civil servants and teachers,
//! pays unemployment benefit and adjusts its tax rate to keep its budget solvent.

use crate::economy::ledger::{TxReason, EXTERNAL, MUNICIPALITY};
use crate::narratives::events::{EventKind, Visibility};
use crate::world::World;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Municipality {
    pub income_tax_rate: f64,
    pub business_tax_rate: f64,
    pub benefit_weekly: Money,
    pub balance_at_month_start: Money,
    pub last_month_spend: Money,
    pub last_month_income: Money,
    pub spend_this_month: Money,
}

impl Municipality {
    pub fn new(
        income_tax_rate: f64,
        business_tax_rate: f64,
        benefit_weekly: Money,
    ) -> Municipality {
        Municipality {
            income_tax_rate,
            business_tax_rate,
            benefit_weekly,
            balance_at_month_start: 0,
            last_month_spend: 0,
            last_month_income: 0,
            spend_this_month: 0,
        }
    }
}

/// Weekly: unemployment benefit for working-age citizens actively seeking work.
pub fn weekly(w: &mut World) {
    let tick = w.tick;
    let benefit = w.municipality.benefit_weekly;
    let public_payroll: Money = w
        .businesses
        .iter()
        .filter(|b| b.kind.is_public())
        .map(|b| b.stats.payroll_last_week)
        .sum();
    w.municipality.spend_this_month += public_payroll;
    let pension = w.config.economy.pension_weekly;
    if pension > 0 {
        let pensioners: Vec<_> = w
            .citizens
            .iter()
            .filter(|c| c.age_years(tick) >= 65)
            .map(|c| c.household)
            .collect();
        for hh in pensioners {
            let acct = w.households[hh.idx()].account;
            let paid =
                w.ledger
                    .transfer_up_to(tick, MUNICIPALITY, acct, pension, TxReason::Pension);
            w.municipality.spend_this_month += paid;
            if paid < pension {
                break;
            }
        }
    }
    if benefit <= 0 {
        return;
    }
    let recipients: Vec<_> = w
        .citizens
        .iter()
        .filter(|c| {
            c.seeks_work
                && c.employment.is_none()
                && c.is_working_age(tick)
                && c.unemployed_since.is_some_and(|s| tick.days_since(s) >= 7)
        })
        .map(|c| c.household)
        .collect();
    for hh in recipients {
        let acct = w.households[hh.idx()].account;
        let paid = w.ledger.transfer_up_to(
            tick,
            MUNICIPALITY,
            acct,
            benefit,
            TxReason::UnemploymentBenefit,
        );
        w.municipality.spend_this_month += paid;
        if paid < benefit {
            break;
        }
    }
}

/// Monthly: national grant, budget bookkeeping and tax policy.
pub fn monthly(w: &mut World) {
    let tick = w.tick;
    let grant = w.config.economy.national_grant_monthly;
    if grant > 0 {
        w.ledger
            .transfer(tick, EXTERNAL, MUNICIPALITY, grant, TxReason::NationalGrant)
            .expect("external pays");
    }
    let m = &mut w.municipality;
    let balance = w.ledger.balance(MUNICIPALITY);
    m.last_month_spend = m.spend_this_month;
    m.last_month_income = balance - m.balance_at_month_start + m.spend_this_month;
    m.spend_this_month = 0;
    m.balance_at_month_start = balance;
    let spend = m.last_month_spend.max(1);
    let reserve_months = balance as f64 / spend as f64;
    let old = (m.income_tax_rate * 100.0).round() as u32;
    let new = if reserve_months < 2.0 && old < 25 {
        old + 1
    } else if reserve_months > 8.0 && old > 5 {
        old.saturating_sub(if reserve_months > 16.0 { 2 } else { 1 })
            .max(5)
    } else {
        old
    };
    if new != old {
        m.income_tax_rate = new as f64 / 100.0;
        w.record_event(
            EventKind::TaxRateChanged {
                old_percent: old,
                new_percent: new,
            },
            Visibility::Public,
            0.6,
        );
    }
}
