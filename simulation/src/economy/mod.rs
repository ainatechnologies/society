//! The living economy: authoritative ledger, businesses, housing and markets.

pub mod business;
pub mod housing;
pub mod labor;
pub mod ledger;
pub mod market;

pub use business::{Business, BusinessKind, BusinessStatus};
pub use ledger::{AccountOwner, Ledger, LedgerError, TxReason};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::generator::generate;
    use crate::ids::HouseholdId;
    use crate::time::Tick;
    use crate::{institutions, sikka};
    use ledger::{EXTERNAL, MUNICIPALITY};

    #[test]
    fn reserve_controller_raises_tax_under_deficit_and_does_not_fund_new_posts() {
        let mut w = generate(SimConfig::new(1, 60));
        w.municipality.income_tax_rate = 0.05;
        w.municipality.spend_this_month = sikka(10_000);
        w.ledger
            .transfer(
                w.tick,
                MUNICIPALITY,
                EXTERNAL,
                sikka(1_000),
                TxReason::Import,
            )
            .unwrap();
        institutions::monthly(&mut w);
        assert_eq!(w.municipality.income_tax_rate, 0.06);
        assert_eq!(institutions::public_works_posts(&w, sikka(100)), 0);

        w.municipality.spend_this_month = sikka(10_000);
        w.ledger
            .transfer(
                w.tick,
                EXTERNAL,
                MUNICIPALITY,
                sikka(1_000),
                TxReason::NationalGrant,
            )
            .unwrap();
        institutions::monthly(&mut w);
        assert_eq!(w.municipality.income_tax_rate, 0.05);
        assert_eq!(institutions::public_works_posts(&w, sikka(100)), 2);

        w.municipality.spend_this_month = sikka(10_000);
        let before = w.ledger.balance(MUNICIPALITY);
        w.ledger
            .transfer(
                w.tick,
                EXTERNAL,
                MUNICIPALITY,
                sikka(1_000),
                TxReason::NationalGrant,
            )
            .unwrap();
        institutions::monthly(&mut w);
        let rebated = before + sikka(1_000) - w.ledger.balance(MUNICIPALITY);
        assert!(rebated > 0 && rebated <= sikka(1_000));
        assert_eq!(w.municipality.last_month_income, sikka(11_000));
        assert_eq!(w.municipality.last_month_spend, sikka(10_000) + rebated);
    }

    #[test]
    fn emergency_import_feeds_an_empty_pantry_and_is_booked_as_public_spend() {
        let mut w = generate(SimConfig::new(2, 60));
        for household in &mut w.households {
            household.food = 1;
        }
        let h = HouseholdId(0);
        let account = w.households[h.idx()].account;
        w.households[h.idx()].food = 0;
        w.ledger
            .transfer_up_to(w.tick, account, EXTERNAL, i64::MAX, TxReason::Import);
        w.config.economy.farm_productivity = 0.4;
        w.municipality.last_month_spend = sikka(20_000);
        let before = w.ledger.balance(MUNICIPALITY);
        market::end_of_day(&mut w);
        let paid = w.municipality.spend_this_month;
        assert!(paid > 0);
        assert_eq!(before - w.ledger.balance(MUNICIPALITY), paid);
        assert_eq!(
            w.households[h.idx()].food as i64 * w.config.economy.food_import_price,
            paid
        );
        assert!(w.ledger.recent.iter().any(|tx| tx.from == MUNICIPALITY
            && tx.to == EXTERNAL
            && tx.reason == TxReason::Import));
    }

    #[test]
    fn scarce_grocer_gets_a_budgeted_startup_grant() {
        let mut w = generate(SimConfig::new(2, 60));
        let grocers: Vec<_> = w
            .businesses
            .iter()
            .filter(|b| b.kind == BusinessKind::Grocer)
            .map(|b| b.id)
            .collect();
        for b in grocers {
            labor::close_business(&mut w, b, "test shortage");
        }
        let owner = w
            .citizens
            .iter()
            .find(|c| c.is_working_age(w.tick) && c.employment.is_none())
            .unwrap()
            .id;
        let home = w.citizens[owner.idx()].household;
        let acct = w.households[home.idx()].account;
        w.ledger
            .transfer_up_to(w.tick, acct, EXTERNAL, i64::MAX, TxReason::Import);
        let capital = w.config.economy.startup_capital;
        w.ledger
            .transfer(
                Tick(0),
                EXTERNAL,
                acct,
                capital / 2,
                TxReason::ExternalGrant,
            )
            .unwrap();
        let before = w.ledger.balance(MUNICIPALITY);
        let b = labor::found_business(&mut w, owner, BusinessKind::Grocer, "New grocer".into())
            .unwrap();
        assert_eq!(w.ledger.balance(w.businesses[b.idx()].account), capital);
        assert_eq!(before - w.ledger.balance(MUNICIPALITY), capital / 2);
        assert_eq!(w.municipality.spend_this_month, capital / 2);
    }

    #[test]
    fn weak_sales_lower_ai_wages_and_recovery_reopens_vacancies() {
        let mut w = generate(SimConfig::new(2, 60));
        let b = w
            .businesses
            .iter()
            .find(|b| {
                b.kind == BusinessKind::Farm
                    && !b.employees.is_empty()
                    && b.headcount() < b.kind.max_staff()
            })
            .unwrap()
            .id;
        let starting_wage = w.businesses[b.idx()].hourly_wage;
        w.businesses[b.idx()].stats.payroll_last_week = sikka(3_000);
        labor::weekly_staffing(&mut w);
        assert!(w.businesses[b.idx()].hourly_wage < starting_wage);
        w.businesses[b.idx()].stats.revenue_week = sikka(10_000);
        w.businesses[b.idx()].stats.unmet_wholesale_week = 5;
        let account = w.businesses[b.idx()].account;
        w.ledger
            .transfer(w.tick, EXTERNAL, account, sikka(200_000), TxReason::Export)
            .unwrap();
        labor::weekly_staffing(&mut w);
        assert!(w.businesses[b.idx()].openings > 0);
    }

    #[test]
    fn insolvency_pays_shares_by_hours_not_roster_order() {
        let mut w = generate(SimConfig::new(2, 60));
        w.municipality.income_tax_rate = 0.0;
        let b = w
            .businesses
            .iter()
            .find(|b| !b.kind.is_public() && b.employees.len() >= 2)
            .unwrap()
            .id;
        let staff = w.businesses[b.idx()].employees.clone();
        let mut ranked = staff.clone();
        ranked.sort_unstable();
        for &c in &ranked {
            w.citizens[c.idx()]
                .employment
                .as_mut()
                .unwrap()
                .hours_this_week = 0;
        }
        let (a, z) = (ranked[0], ranked[1]);
        w.citizens[a.idx()]
            .employment
            .as_mut()
            .unwrap()
            .hours_this_week = 1;
        w.citizens[z.idx()]
            .employment
            .as_mut()
            .unwrap()
            .hours_this_week = 2;
        w.businesses[b.idx()].employees.reverse();
        let acct = w.businesses[b.idx()].account;
        w.ledger
            .transfer(
                w.tick,
                acct,
                EXTERNAL,
                w.ledger.balance(acct) - 101,
                TxReason::Import,
            )
            .unwrap();
        let first_final_tx = w.ledger.next_tx;
        labor::close_business(&mut w, b, "test insolvency");
        assert_eq!(w.citizens[a.idx()].stats.wages_earned, 33);
        assert_eq!(w.citizens[z.idx()].stats.wages_earned, 68);
        let payouts: Vec<_> = w
            .ledger
            .recent
            .iter()
            .filter(|tx| tx.id.0 >= first_final_tx)
            .map(|tx| (tx.reason, tx.amount))
            .collect();
        assert_eq!(payouts, [(TxReason::Wage, 33), (TxReason::Wage, 68)]);
        assert_eq!(w.ledger.balance(acct), 0);
        assert!(!w.businesses[b.idx()].is_operating());
        assert!(ranked
            .iter()
            .all(|c| w.citizens[c.idx()].employment.is_none()));
    }
}
