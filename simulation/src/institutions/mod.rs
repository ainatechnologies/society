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

pub(crate) fn discretionary_cash(w: &World) -> Money {
    let reserve = w.municipality.last_month_spend.max(0);
    (w.ledger.balance(MUNICIPALITY) - reserve).max(0)
}

pub(crate) fn public_works_posts(w: &World, monthly_wage: Money) -> u32 {
    let m = &w.municipality;
    let spend = m.last_month_spend.max(1);
    let balance = w.ledger.balance(MUNICIPALITY);
    if i128::from(balance) < i128::from(spend) * 4 {
        return 0;
    }
    let surplus = (m.last_month_income - spend).max(0);
    let high_unemployment = w
        .metrics
        .daily
        .last()
        .is_some_and(|d| d.unemployment_rate >= 0.12);
    let works_budget = surplus / if high_unemployment { 2 } else { 5 };
    (works_budget / monthly_wage.max(1)).min(i64::from(u32::MAX)) as u32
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
            .filter(|c| c.is_resident() && c.age_years(tick) >= 65)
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
    let benefit = benefit.min(discretionary_cash(w) / recipients.len().max(1) as Money);
    if benefit == 0 {
        return;
    }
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
    let balance = w.ledger.balance(MUNICIPALITY);
    let m = &w.municipality;
    let income = balance - m.balance_at_month_start + m.spend_this_month;
    let spend = i128::from(m.spend_this_month.max(1));
    let net = i128::from(income) - spend;
    let reserve = i128::from(balance);
    let old = (m.income_tax_rate * 100.0).round() as u32;
    let new = if (net < -spend / 100 || (reserve < spend * 4 && net <= 0)) && old < 25 {
        old + 1
    } else if reserve > spend * 8 && net > spend / 12 && old > 5 {
        old - 1
    } else {
        old
    };
    if old == 5 && net > 0 && reserve > spend * 8 {
        let excess = reserve - spend * 8;
        rebate_reserve(w, (excess / 2).min(net) as Money);
    }
    let m = &mut w.municipality;
    m.last_month_spend = m.spend_this_month;
    m.last_month_income = income;
    m.spend_this_month = 0;
    m.balance_at_month_start = w.ledger.balance(MUNICIPALITY);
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

fn rebate_reserve(w: &mut World, budget: Money) {
    let per_person = budget / (w.population().max(1) as Money);
    if per_person == 0 {
        return;
    }
    for h in w.households.iter().filter(|h| !h.dissolved) {
        let paid = w.ledger.transfer_up_to(
            w.tick,
            MUNICIPALITY,
            h.account,
            per_person * h.members.len() as Money,
            TxReason::IncomeTax,
        );
        w.municipality.spend_this_month += paid;
    }
}
