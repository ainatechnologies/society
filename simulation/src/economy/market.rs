//! Goods markets: production, retail purchases, restocking, trade with the outside
//! economy, price adjustment and monthly business accounts.

use crate::economy::business::BusinessKind;
use crate::economy::ledger::{TxReason, EXTERNAL, MUNICIPALITY};
use crate::ids::{BusinessId, CitizenId, HouseholdId};
use crate::world::World;
use crate::{sikka, Money};

fn record_sale(w: &mut World, b: BusinessId, amount: Money, units: u32) {
    let s = &mut w.businesses[b.idx()].stats;
    s.revenue_week += amount;
    s.revenue_month += amount;
    s.lifetime_revenue += amount;
    s.sold_today += units;
}

fn has_capacity(w: &World, b: BusinessId) -> bool {
    let biz = &w.businesses[b.idx()];
    let served = if biz.stats.served_hour == w.tick.0 {
        biz.stats.served_this_hour
    } else {
        0
    };
    served < biz.stats.on_shift * biz.kind.service_per_staff_hour()
}

fn record_served(w: &mut World, b: BusinessId) {
    let tick = w.tick.0;
    let biz = &mut w.businesses[b.idx()];
    if biz.stats.served_hour != tick {
        biz.stats.served_hour = tick;
        biz.stats.served_this_hour = 0;
    }
    biz.stats.served_this_hour += 1;
}

/// Whether the business has a free counter this hour (staff on shift x service rate).
fn try_serve(w: &mut World, b: BusinessId) -> bool {
    if has_capacity(w, b) {
        record_served(w, b);
        true
    } else {
        w.businesses[b.idx()].stats.turned_away_week += 1;
        false
    }
}

/// Retailers of `kind` open now with stock, cheapest first (ties: the customer's regard
/// for the owner, then id).
fn open_sellers(w: &World, kind: BusinessKind, customer: CitizenId) -> Vec<BusinessId> {
    let mut v: Vec<(Money, i64, BusinessId)> = w
        .businesses
        .iter()
        .filter(|b| {
            b.kind == kind && b.is_open_at(w.tick) && b.inventory > 0 && b.stats.on_shift > 0
        })
        .map(|b| {
            let regard = b.owner.map_or(0.0, |o| w.social.affection(customer, o));
            let effective = b.price as f64 * (1.0 - 0.1 * regard);
            (effective.round() as Money, -(regard * 100.0) as i64, b.id)
        })
        .collect();
    v.sort();
    v.into_iter().map(|x| x.2).collect()
}

/// A shopper buys groceries for their household. Returns units bought.
/// Leaves world state untouched if no grocer can serve the purchase.
pub fn buy_food(w: &mut World, shopper: CitizenId, hh: HouseholdId) -> u32 {
    let want = w.households[hh.idx()]
        .food_target()
        .saturating_sub(w.households[hh.idx()].food);
    if want == 0 {
        return 0;
    }
    let acct = w.households[hh.idx()].account;
    let balance = w.ledger.balance(acct);
    let tick = w.tick;
    let mut turned_away = Vec::new();
    for b in open_sellers(w, BusinessKind::Grocer, shopper) {
        let (price, inventory, biz_acct) = {
            let biz = &w.businesses[b.idx()];
            (biz.price, biz.inventory, biz.account)
        };
        if balance < price {
            continue;
        }
        if !has_capacity(w, b) {
            turned_away.push(b);
            continue;
        }
        let affordable = (balance / price.max(1)).max(0) as u32;
        let qty = want.min(affordable).min(inventory);
        if qty == 0 {
            return 0;
        }
        for missed in turned_away {
            w.businesses[missed.idx()].stats.turned_away_week += 1;
        }
        w.today.grocery_trips += 1;
        record_served(w, b);
        if inventory < want {
            w.businesses[b.idx()].stats.stockouts_week += 1;
        }
        w.ledger
            .transfer(
                tick,
                acct,
                biz_acct,
                price * qty as Money,
                TxReason::FoodPurchase,
            )
            .expect("affordable");
        w.businesses[b.idx()].inventory -= qty;
        w.households[hh.idx()].food += qty;
        record_sale(w, b, price * qty as Money, qty);
        return qty;
    }
    0
}

/// Last resort when the pantry is empty and no grocer can serve: buy a day's food from
/// travelling traders (outside economy) at a steep markup.
pub fn buy_food_direct(w: &mut World, hh: HouseholdId) -> u32 {
    let price = w.import_price(w.config.economy.food_import_price) * 3 / 2;
    let acct = w.households[hh.idx()].account;
    let want = w.households[hh.idx()].members.len() as u32 * 3;
    let qty = want.min((w.ledger.balance(acct) / price.max(1)).max(0) as u32);
    if qty == 0 {
        return 0;
    }
    w.ledger
        .transfer(
            w.tick,
            acct,
            EXTERNAL,
            price * qty as Money,
            TxReason::Import,
        )
        .expect("affordable");
    w.households[hh.idx()].food += qty;
    w.today.food_bought_direct += qty as u64;
    qty
}

/// Household goods purchase (restores comfort). Prefers local workshops.
pub fn buy_goods(w: &mut World, shopper: CitizenId, hh: HouseholdId) -> bool {
    let acct = w.households[hh.idx()].account;
    let tick = w.tick;
    for b in open_sellers(w, BusinessKind::Workshop, shopper) {
        let price = w.businesses[b.idx()].price;
        if w.ledger.balance(acct) < price {
            return false;
        }
        if !try_serve(w, b) {
            continue;
        }
        let biz_acct = w.businesses[b.idx()].account;
        w.ledger
            .transfer(tick, acct, biz_acct, price, TxReason::GoodsPurchase)
            .expect("checked");
        w.businesses[b.idx()].inventory -= 1;
        record_sale(w, b, price, 1);
        w.households[hh.idx()].comfort = (w.households[hh.idx()].comfort + 0.35).min(1.0);
        return true;
    }
    let price = w.import_price(w.config.economy.goods_import_retail_price);
    if w.ledger
        .transfer(tick, acct, EXTERNAL, price, TxReason::Import)
        .is_ok()
    {
        w.today.goods_imported_direct += 1;
        w.households[hh.idx()].comfort = (w.households[hh.idx()].comfort + 0.35).min(1.0);
        return true;
    }
    false
}

/// A citizen buys a meal at a cafe. Returns the cafe if served.
/// Leaves world state untouched if no cafe can serve the meal.
pub fn buy_meal(w: &mut World, c: CitizenId) -> Option<BusinessId> {
    let hh = w.citizens[c.idx()].household;
    let acct = w.households[hh.idx()].account;
    let balance = w.ledger.balance(acct);
    let mut turned_away = Vec::new();
    for b in open_sellers(w, BusinessKind::Cafe, c) {
        let (price, biz_acct) = {
            let biz = &w.businesses[b.idx()];
            (biz.price, biz.account)
        };
        if balance < price * 2 {
            return None;
        }
        if !has_capacity(w, b) {
            turned_away.push(b);
            continue;
        }
        for missed in turned_away {
            w.businesses[missed.idx()].stats.turned_away_week += 1;
        }
        record_served(w, b);
        w.ledger
            .transfer(w.tick, acct, biz_acct, price, TxReason::MealPurchase)
            .expect("checked");
        w.businesses[b.idx()].inventory -= 1;
        record_sale(w, b, price, 1);
        w.today.meals_at_cafes += 1;
        w.citizens[c.idx()].stats.cafe_visits += 1;
        return Some(b);
    }
    None
}

/// One worker-hour of production at a farm or workshop.
pub fn produce(w: &mut World, b: BusinessId, worker: CitizenId) {
    let kind = w.businesses[b.idx()].kind;
    let skill = w.citizens[worker.idx()].skills.get(kind.key_skill());
    let factor = 0.5 + skill / 100.0;
    match kind {
        BusinessKind::Farm => {
            let out =
                w.config.economy.food_per_farm_hour * factor * w.config.economy.farm_productivity;
            let biz = &mut w.businesses[b.idx()];
            biz.output_carry += out;
            let units = biz.output_carry.floor();
            biz.output_carry -= units;
            biz.inventory += units as u32;
            biz.stats.produced_week += units as u32;
        }
        BusinessKind::Workshop => {
            let raw_cost = w.import_price(w.config.economy.goods_raw_material_cost);
            let out = w.config.economy.goods_per_workshop_hour * factor;
            w.businesses[b.idx()].output_carry += out;
            while w.businesses[b.idx()].output_carry >= 1.0 {
                let acct = w.businesses[b.idx()].account;
                if w.ledger
                    .transfer(w.tick, acct, EXTERNAL, raw_cost, TxReason::RawMaterials)
                    .is_err()
                {
                    w.businesses[b.idx()].output_carry = 0.0;
                    break;
                }
                let biz = &mut w.businesses[b.idx()];
                biz.output_carry -= 1.0;
                biz.inventory += 1;
                biz.stats.produced_week += 1;
                biz.stats.expenses_month += raw_cost;
            }
        }
        _ => {}
    }
}

/// Restocks a retailer with food: local farms first, then imports.
fn restock_food(w: &mut World, b: BusinessId, target: u32) {
    let tick = w.tick;
    let mut need = target.saturating_sub(w.businesses[b.idx()].inventory);
    if need == 0 {
        return;
    }
    let acct = w.businesses[b.idx()].account;
    let mut farms: Vec<(Money, BusinessId)> = w
        .businesses
        .iter()
        .filter(|f| f.kind == BusinessKind::Farm && f.is_operating() && f.inventory > 0)
        .map(|f| (f.price, f.id))
        .collect();
    farms.sort();
    for (price, f) in farms {
        if need == 0 {
            break;
        }
        let budget = w.ledger.balance(acct) * 4 / 5;
        let qty = need
            .min(w.businesses[f.idx()].inventory)
            .min((budget / price.max(1)).max(0) as u32);
        if qty == 0 {
            return;
        }
        let farm_acct = w.businesses[f.idx()].account;
        let cost = price * qty as Money;
        w.ledger
            .transfer(tick, acct, farm_acct, cost, TxReason::Wholesale)
            .expect("budgeted");
        w.businesses[f.idx()].inventory -= qty;
        w.businesses[b.idx()].inventory += qty;
        w.businesses[b.idx()].stats.expenses_month += cost;
        record_sale(w, f, cost, qty);
        need -= qty;
    }
    if need == 0 {
        return;
    }
    for f in w
        .businesses
        .iter_mut()
        .filter(|f| f.kind == BusinessKind::Farm && f.is_operating())
    {
        f.stats.unmet_wholesale_week += 1;
    }
    let price = w.import_price(w.config.economy.food_import_price);
    let budget = w.ledger.balance(acct) * 4 / 5;
    let qty = need.min((budget / price.max(1)).max(0) as u32);
    if qty > 0 {
        let cost = price * qty as Money;
        w.ledger
            .transfer(tick, acct, EXTERNAL, cost, TxReason::Import)
            .expect("budgeted");
        w.businesses[b.idx()].inventory += qty;
        w.businesses[b.idx()].stats.expenses_month += cost;
        w.today.food_imported += qty as u64;
    }
}

fn export(w: &mut World, b: BusinessId, keep: u32, base_price: Money) -> u32 {
    let surplus = w.businesses[b.idx()].inventory.saturating_sub(keep);
    if surplus == 0 {
        return 0;
    }
    let price = w.export_price(base_price);
    let acct = w.businesses[b.idx()].account;
    w.ledger
        .transfer(
            w.tick,
            EXTERNAL,
            acct,
            price * surplus as Money,
            TxReason::Export,
        )
        .expect("external pays");
    w.businesses[b.idx()].inventory -= surplus;
    w.businesses[b.idx()].stats.exported_week += surplus;
    record_sale(w, b, price * surplus as Money, 0);
    surplus
}

pub fn end_of_day(w: &mut World) {
    let food_strained = food_supply_strained(w);
    for bi in 0..w.businesses.len() {
        if !w.businesses[bi].is_operating() {
            continue;
        }
        let b = BusinessId(bi as u32);
        match w.businesses[bi].kind {
            BusinessKind::Grocer => {
                let target = ((w.businesses[bi].stats.avg_daily_sales * 3.0) as u32).max(80);
                restock_food(w, b, target);
            }
            BusinessKind::Cafe => {
                let target = ((w.businesses[bi].stats.avg_daily_sales * 2.0) as u32).max(30);
                restock_food(w, b, target);
            }
            _ => {}
        }
    }
    if food_strained {
        emergency_food(w);
    }
    // Exports happen after domestic restocking so local demand is served first.
    for bi in 0..w.businesses.len() {
        if !w.businesses[bi].is_operating() {
            continue;
        }
        let b = BusinessId(bi as u32);
        match w.businesses[bi].kind {
            BusinessKind::Farm => {
                let n = export(w, b, 300, w.config.economy.food_export_price);
                w.today.food_exported += n as u64;
            }
            BusinessKind::Workshop => {
                let n = export(w, b, 80, w.config.economy.goods_export_price);
                w.today.goods_exported += n as u64;
            }
            _ => {}
        }
        let s = &mut w.businesses[bi].stats;
        s.avg_daily_sales = s.avg_daily_sales * 0.85 + s.sold_today as f64 * 0.15;
        s.sold_today = 0;
    }
    for h in &mut w.households {
        h.comfort = (h.comfort - 0.03).max(0.0);
    }
}

pub(super) fn food_capacity_gap(w: &World, kind: BusinessKind) -> u32 {
    let people = w.citizens.len() as u32;
    let target = match kind {
        BusinessKind::Farm => people.div_ceil(200),
        BusinessKind::Grocer => people.div_ceil(130),
        _ => return 0,
    };
    let operating = w
        .businesses
        .iter()
        .filter(|b| b.kind == kind && b.is_operating())
        .count() as u32;
    target.saturating_sub(operating)
}

fn food_supply_strained(w: &World) -> bool {
    w.config.economy.farm_productivity < 0.75
        || food_capacity_gap(w, BusinessKind::Grocer) > 0
        || food_capacity_gap(w, BusinessKind::Farm) > 0
        || w.businesses
            .iter()
            .filter(|b| b.kind == BusinessKind::Grocer && b.is_operating())
            .map(|b| u64::from(b.inventory))
            .sum::<u64>()
            < w.citizens.len() as u64 / 2
}

fn emergency_food(w: &mut World) {
    let households = w.households.len();
    if households == 0 {
        return;
    }
    let start = (w.tick.day_index() % households as u64) as usize;
    let price = w.import_price(w.config.economy.food_import_price);
    let mut budget =
        (crate::institutions::discretionary_cash(w) / 60).min(w.municipality.last_month_spend / 50);
    for hi in (start..households).chain(0..start) {
        if budget < price {
            break;
        }
        let h = &w.households[hi];
        if h.dissolved || h.food > 0 || h.members.is_empty() {
            continue;
        }
        let ration = (h.members.len() as Money * 2).min(budget / price);
        if w.ledger.balance(h.account) >= ration * price {
            continue;
        }
        let cost = ration * price;
        if w.ledger
            .transfer(w.tick, MUNICIPALITY, EXTERNAL, cost, TxReason::Import)
            .is_ok()
        {
            w.households[hi].food += ration as u32;
            w.today.food_imported += ration as u64;
            w.municipality.spend_this_month += cost;
            budget -= cost;
        }
    }
}

pub fn weekly_prices(w: &mut World) {
    let e = w.config.economy.clone();
    let import_food = w.import_price(e.food_import_price);
    let import_goods = w.import_price(e.goods_import_retail_price);
    let export_food = w.export_price(e.food_export_price);
    let weak_exports = w.external.export_multiplier < 0.85;
    let food_strained = food_supply_strained(w);
    for b in w.businesses.iter_mut().filter(|b| b.is_operating()) {
        let s = &b.stats;
        let (up, down, lo, hi) = match b.kind {
            BusinessKind::Grocer => (
                s.stockouts_week > 3,
                b.inventory as f64 > s.avg_daily_sales * 6.0,
                if food_strained {
                    import_food * 11 / 10
                } else {
                    e.food_wholesale_price * 11 / 10
                },
                import_food * 9 / 5,
            ),
            BusinessKind::Cafe => (
                s.turned_away_week > 20,
                s.avg_daily_sales < 15.0,
                e.food_wholesale_price * 3,
                e.meal_price * 5 / 2,
            ),
            BusinessKind::Workshop => (
                b.inventory < 30,
                b.inventory > 200 || (weak_exports && b.inventory > 50 && s.avg_daily_sales < 15.0),
                e.goods_raw_material_cost * 3 / 2,
                import_goods * 6 / 5,
            ),
            BusinessKind::Farm => (
                s.unmet_wholesale_week > 3,
                b.inventory > 250,
                export_food,
                import_food * 9 / 10,
            ),
            _ => continue,
        };
        let percent = if up {
            103
        } else if down {
            98
        } else {
            100
        };
        b.price = (((i128::from(b.price) * percent + 50) / 100)
            .clamp(i128::from(lo), i128::from(hi.max(lo)))) as Money;
    }
}

/// Monthly close: business tax on profit, owner draw from surplus cash, and
/// closure of businesses that cannot pay staff or keep losing money.
pub fn monthly_accounts(w: &mut World) {
    let tick = w.tick;
    let rate = w.municipality.business_tax_rate;
    let startup = w.config.economy.startup_capital;
    for bi in 0..w.businesses.len() {
        let biz = &w.businesses[bi];
        if !biz.is_operating() || biz.kind.is_public() {
            continue;
        }
        let b = BusinessId(bi as u32);
        let acct = biz.account;
        let profit = biz.stats.revenue_month - biz.stats.expenses_month;
        if profit > 0 {
            let tax = (profit as f64 * rate).round() as Money;
            w.ledger
                .transfer_up_to(tick, acct, MUNICIPALITY, tax, TxReason::BusinessTax);
        }
        let biz = &w.businesses[bi];
        let reserve = (biz.stats.payroll_last_week * 6).max(startup / 2);
        let cash = w.ledger.balance(acct);
        if let Some(o) = biz.owner {
            if cash > reserve {
                let hh_acct = w.households[w.citizens[o.idx()].household.idx()].account;
                w.ledger
                    .transfer(
                        tick,
                        acct,
                        hh_acct,
                        (cash - reserve) / 2,
                        TxReason::OwnerDraw,
                    )
                    .ok();
            }
        }
        let s = &mut w.businesses[bi].stats;
        if profit < 0 {
            s.consecutive_loss_months += 1;
        } else {
            s.consecutive_loss_months = 0;
        }
        let missed = s.consecutive_missed_payrolls;
        let loss_months = s.consecutive_loss_months;
        let revenue = s.revenue_month;
        let payroll = s.payroll_last_week;
        s.revenue_month = 0;
        s.expenses_month = 0;
        let cash = w.ledger.balance(acct);
        let age_days = tick.days_since(w.businesses[bi].founded);
        if missed >= 3 {
            crate::economy::labor::close_business(w, b, "could not pay its staff");
        } else if loss_months >= 4 && cash < payroll.max(startup / 10) {
            crate::economy::labor::close_business(w, b, "sustained losses");
        } else if revenue == 0 && age_days > 60 {
            crate::economy::labor::close_business(w, b, "no customers");
        }
    }
}

/// Weekly: households spend part of their savings above a buffer on local workshop goods
/// and imported luxuries. Keeps consumption income-elastic so savings do not grow unbounded.
pub fn weekly_discretionary(w: &mut World) {
    let tick = w.tick;
    let mut workshop_cursor = 0usize;
    for hi in 0..w.households.len() {
        let h = &w.households[hi];
        if h.dissolved {
            continue;
        }
        let acct = h.account;
        let buffer = h.members.len() as Money * sikka(4000);
        let excess = w.ledger.balance(acct) - buffer;
        if excess <= 0 {
            continue;
        }
        let mut budget = excess / 25;
        let workshops: Vec<BusinessId> = w
            .businesses
            .iter()
            .filter(|b| b.is_operating() && b.kind == BusinessKind::Workshop && b.inventory > 0)
            .map(|b| b.id)
            .collect();
        if !workshops.is_empty() {
            let b = workshops[workshop_cursor % workshops.len()];
            workshop_cursor += 1;
            let (price, inv, bacct) = {
                let biz = &w.businesses[b.idx()];
                (biz.price.max(1), biz.inventory, biz.account)
            };
            let units = ((budget / 2) / price).min(inv as Money).min(5);
            if units > 0
                && w.ledger
                    .transfer(tick, acct, bacct, units * price, TxReason::GoodsPurchase)
                    .is_ok()
            {
                let biz = &mut w.businesses[b.idx()];
                biz.inventory -= units as u32;
                record_sale(w, b, units * price, units as u32);
                budget -= units * price;
            }
        }
        if budget > 0 {
            let _ = w
                .ledger
                .transfer(tick, acct, EXTERNAL, budget, TxReason::LuxuryImport);
        }
        let h = &mut w.households[hi];
        h.comfort = (h.comfort + 0.1).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::generator::generate;
    use crate::time::Tick;

    #[test]
    fn daytime_stockout_triggers_aid_even_when_grocers_restock() {
        let mut w = generate(SimConfig::new(2, 60));
        w.municipality.last_month_spend = sikka(20_000);
        for household in &mut w.households {
            household.food = 1;
        }
        let household = &mut w.households[0];
        household.food = 0;
        w.ledger.transfer_up_to(
            w.tick,
            household.account,
            EXTERNAL,
            Money::MAX,
            TxReason::Import,
        );

        assert!(!food_supply_strained(&w));
        let mut stocked = w.clone();
        end_of_day(&mut stocked);
        assert_eq!(stocked.households[0].food, 0);

        for grocer in w
            .businesses
            .iter_mut()
            .filter(|b| b.kind == BusinessKind::Grocer)
        {
            grocer.inventory = 0;
        }
        assert!(food_supply_strained(&w));
        end_of_day(&mut w);
        assert!(!food_supply_strained(&w));
        assert!(w.households[0].food > 0);
    }

    #[test]
    fn emergency_food_rotates_first_recipient_with_a_one_ration_budget() {
        let mut w = generate(SimConfig::new(2, 60));
        let price = w.import_price(w.config.economy.food_import_price);
        let households = w.households.len() as u64;
        assert!(households > 3);
        for household in &mut w.households {
            household.food = 1;
        }
        for hi in [0, 2] {
            let household = &mut w.households[hi];
            household.food = 0;
            w.ledger.transfer_up_to(
                w.tick,
                household.account,
                EXTERNAL,
                Money::MAX,
                TxReason::Import,
            );
        }
        emergency_food(&mut w);
        assert_eq!(w.municipality.spend_this_month, 0);

        w.municipality.last_month_spend = price * 50;
        for (day, recipient, skipped) in [
            (0, 0, 2),
            (1, 2, 0),
            (households - 1, 0, 2),
            (households, 0, 2),
        ] {
            w.tick = Tick::from_day_hour(day, 23);
            let before = w.ledger.balance(MUNICIPALITY);
            emergency_food(&mut w);
            assert_eq!(w.households[recipient].food, 1, "day {day}");
            assert_eq!(w.households[skipped].food, 0, "day {day}");
            assert_eq!(before - w.ledger.balance(MUNICIPALITY), price);
            w.households[recipient].food = 0;
        }

        w.households.clear();
        emergency_food(&mut w);
        assert_eq!(w.municipality.spend_this_month, price * 4);
    }
}
