//! Labour market: applications, hiring, layoffs, payroll, staffing decisions,
//! labour participation and entrepreneurship.

use crate::citizens::{Education, Employment, Role};
use crate::economy::business::{Business, BusinessKind, BusinessStats, BusinessStatus};
use crate::economy::housing::{Occupant, PropertyKind};
use crate::economy::ledger::{AccountOwner, TxReason, MUNICIPALITY};
use crate::ids::{BusinessId, CitizenId};
use crate::narratives::events::{EventKind, Visibility};
use crate::world::social::Tie;
use crate::world::World;
use crate::Money;
use rand::Rng;

pub fn qualifies(w: &World, c: CitizenId, b: BusinessId) -> bool {
    let cit = &w.citizens[c.idx()];
    let biz = &w.businesses[b.idx()];
    biz.is_operating()
        && cit.education >= biz.kind.min_education()
        && biz.owner != Some(c)
        && cit.employer() != Some(b)
        && cit
            .employment
            .as_ref()
            .is_none_or(|e| e.role != Role::Owner)
}

/// The citizen applies to the most attractive open vacancy they qualify for.
pub fn apply_for_best_job(w: &mut World, c: CitizenId) -> Option<BusinessId> {
    let current_wage = w.citizens[c.idx()]
        .employer()
        .map(|b| w.businesses[b.idx()].hourly_wage);
    let mut best: Option<(f64, BusinessId)> = None;
    for b in &w.businesses {
        if b.openings == 0 || !qualifies(w, c, b.id) || b.applicants.contains(&c) {
            continue;
        }
        if current_wage.is_some_and(|cw| b.hourly_wage <= cw) {
            continue;
        }
        let skill = w.citizens[c.idx()].skills.get(b.kind.key_skill());
        let owner_regard = b
            .owner
            .map_or(0.0, |o| w.social.affection(c, o) + w.social.trust(c, o));
        let score = b.hourly_wage as f64 / 100.0
            + skill * 0.1
            + owner_regard * 5.0
            + w.rng.gen::<f64>() * 4.0;
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, b.id));
        }
    }
    let (_, b) = best?;
    w.businesses[b.idx()].applicants.push(c);
    w.citizens[c.idx()].applications_today += 1;
    Some(b)
}

/// End of day: each business with openings hires its preferred applicants. Owners
/// favour skill, education, and people they like and trust.
pub fn process_applications(w: &mut World) {
    for bi in 0..w.businesses.len() {
        let owner_is_player = w.businesses[bi]
            .owner
            .is_some_and(|o| !w.citizens[o.idx()].is_ai());
        if owner_is_player {
            // Player owners hire through the Hire command.
            continue;
        }
        let applicants = std::mem::take(&mut w.businesses[bi].applicants);
        if applicants.is_empty()
            || w.businesses[bi].openings == 0
            || !w.businesses[bi].is_operating()
        {
            continue;
        }
        let b = BusinessId(bi as u32);
        let kind = w.businesses[bi].kind;
        let owner = w.businesses[bi].owner;
        let mut ranked: Vec<(f64, CitizenId)> = applicants
            .into_iter()
            .filter(|&c| qualifies(w, c, b))
            .map(|c| {
                let cit = &w.citizens[c.idx()];
                let regard = owner.map_or(0.0, |o| {
                    w.social.affection(o, c) * 15.0 + w.social.trust(o, c) * 10.0
                });
                let family =
                    owner.is_some_and(|o| w.social.has_tie(o, c, Tie::Family)) as u8 as f64 * 20.0;
                (
                    cit.skills.get(kind.key_skill())
                        + cit.education as u8 as f64 * 5.0
                        + regard
                        + family,
                    c,
                )
            })
            .collect();
        for r in &mut ranked {
            r.0 += w.rng.gen::<f64>() * 10.0;
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, c) in ranked {
            if w.businesses[bi].openings == 0 {
                break;
            }
            hire(w, c, b);
        }
    }
}

pub fn hire(w: &mut World, c: CitizenId, b: BusinessId) {
    if let Some(prev) = w.citizens[c.idx()].employer() {
        quit(w, c, prev, false);
    }
    let tick = w.tick;
    let biz = &mut w.businesses[b.idx()];
    biz.employees.push(c);
    biz.openings = biz.openings.saturating_sub(1);
    let owner = biz.owner;
    let cit = &mut w.citizens[c.idx()];
    cit.employment = Some(Employment {
        business: b,
        role: Role::Staff,
        since: tick,
        hours_this_week: 0,
    });
    cit.unemployed_since = None;
    cit.seeks_work = true;
    cit.stats.jobs_held += 1;
    if let Some(o) = owner {
        w.social
            .add_tie_pair(c, o, Tie::Employer, Tie::Employee, tick);
        w.social.bond_mut(o, c, tick).familiarity += 0.05;
    }
    w.record_event(
        EventKind::Hired {
            citizen: c,
            business: b,
        },
        Visibility::Workplace(b),
        0.4,
    );
}

/// Pays a departing employee for hours worked since the last payroll.
fn settle_final_wages(w: &mut World, c: CitizenId, b: BusinessId) {
    let hours = w.citizens[c.idx()]
        .employment
        .as_ref()
        .map_or(0, |e| e.hours_this_week);
    if hours == 0 {
        return;
    }
    let biz = &w.businesses[b.idx()];
    let payer = if biz.kind.is_public() {
        MUNICIPALITY
    } else {
        biz.account
    };
    let gross = (biz.hourly_wage * hours as Money).min(w.ledger.balance(payer));
    if gross <= 0 {
        return;
    }
    let tick = w.tick;
    let tax = (gross as f64 * w.municipality.income_tax_rate).round() as Money;
    let hh_acct = w.households[w.citizens[c.idx()].household.idx()].account;
    if tax > 0 && payer != MUNICIPALITY {
        w.ledger
            .transfer(tick, payer, MUNICIPALITY, tax, TxReason::IncomeTax)
            .expect("within balance");
    }
    w.ledger
        .transfer(tick, payer, hh_acct, gross - tax, TxReason::Wage)
        .expect("within balance");
    w.citizens[c.idx()].stats.wages_earned += gross - tax;
    w.businesses[b.idx()].stats.expenses_month += gross;
    if payer == MUNICIPALITY {
        w.municipality.spend_this_month += gross;
    }
}

fn detach(w: &mut World, c: CitizenId, b: BusinessId) {
    settle_final_wages(w, c, b);
    w.businesses[b.idx()].employees.retain(|&e| e != c);
    let cit = &mut w.citizens[c.idx()];
    cit.employment = None;
    cit.unemployed_since = Some(w.tick);
    if let Some(o) = w.businesses[b.idx()].owner {
        w.social.remove_tie_pair(c, o, Tie::Employer, Tie::Employee);
    }
}

pub fn quit(w: &mut World, c: CitizenId, b: BusinessId, record: bool) {
    detach(w, c, b);
    if record {
        w.record_event(
            EventKind::Quit {
                citizen: c,
                business: b,
            },
            Visibility::Workplace(b),
            0.3,
        );
    }
}

pub fn lay_off(w: &mut World, c: CitizenId, b: BusinessId) {
    let owner = w.businesses[b.idx()].owner;
    detach(w, c, b);
    let tick = w.tick;
    if let Some(o) = owner {
        w.social.bond_mut(c, o, tick).nudge(-0.25, -0.35, 0.0);
    }
    let hh = w.citizens[c.idx()].household;
    w.record_event(
        EventKind::LaidOff {
            citizen: c,
            business: b,
            by: owner,
        },
        Visibility::Household(hh),
        0.65,
    );
}

/// Weekly payroll for hours actually worked. Income tax is withheld to the municipality.
pub fn weekly_payroll(w: &mut World) {
    let tick = w.tick;
    let tax_rate = w.municipality.income_tax_rate;
    for bi in 0..w.businesses.len() {
        if !w.businesses[bi].is_operating() {
            continue;
        }
        let payer = if w.businesses[bi].kind.is_public() {
            MUNICIPALITY
        } else {
            w.businesses[bi].account
        };
        let wage = w.businesses[bi].hourly_wage;
        let staff = w.businesses[bi].employees.clone();
        let due: Vec<(CitizenId, Money)> = staff
            .iter()
            .map(|&c| {
                (
                    c,
                    wage * w.citizens[c.idx()]
                        .employment
                        .as_ref()
                        .map_or(0, |e| e.hours_this_week) as Money,
                )
            })
            .collect();
        let total: Money = due.iter().map(|d| d.1).sum();
        let available = w.ledger.balance(payer);
        let ratio = if total <= available || total == 0 {
            1.0
        } else {
            available as f64 / total as f64
        };
        let mut paid_total = 0;
        for (c, gross) in due {
            let gross = (gross as f64 * ratio).floor() as Money;
            if let Some(e) = w.citizens[c.idx()].employment.as_mut() {
                e.hours_this_week = 0;
            }
            if gross <= 0 {
                continue;
            }
            let tax = (gross as f64 * tax_rate).round() as Money;
            let hh_acct = w.households[w.citizens[c.idx()].household.idx()].account;
            if tax > 0 && payer != MUNICIPALITY {
                w.ledger
                    .transfer(tick, payer, MUNICIPALITY, tax, TxReason::IncomeTax)
                    .expect("within available");
            }
            w.ledger
                .transfer(tick, payer, hh_acct, gross - tax, TxReason::Wage)
                .expect("within available");
            w.citizens[c.idx()].stats.wages_earned += gross - tax;
            paid_total += gross;
        }
        let stats = &mut w.businesses[bi].stats;
        stats.payroll_last_week = paid_total;
        stats.expenses_month += paid_total;
        if ratio < 0.999 {
            stats.consecutive_missed_payrolls += 1;
            let owner = w.businesses[bi].owner;
            let b = BusinessId(bi as u32);
            if let Some(o) = owner {
                for &c in &staff {
                    w.social.bond_mut(c, o, tick).nudge(-0.1, -0.2, -0.05);
                }
            }
            w.record_event(
                EventKind::PayrollMissed { business: b, owner },
                Visibility::Workplace(b),
                0.5,
            );
        } else {
            stats.consecutive_missed_payrolls = 0;
        }
    }
    // Owners are not on the staff roster; reset their weekly hours here.
    for c in &mut w.citizens {
        if let Some(e) = c.employment.as_mut().filter(|e| e.role == Role::Owner) {
            e.hours_this_week = 0;
        }
    }
}

fn desired_public_staff(w: &World, kind: BusinessKind) -> u32 {
    let today = w.tick;
    let pop = w.citizens.len() as u32;
    match kind {
        BusinessKind::School => {
            let children = w
                .citizens
                .iter()
                .filter(|c| c.age_years(today) >= 5 && c.age_years(today) < 18)
                .count() as u32;
            children.div_ceil(18).max(1)
        }
        BusinessKind::MunicipalOffice => {
            let base = pop.div_ceil(70).max(1);
            let monthly = w.municipality.last_month_spend.max(1);
            let reserve_months = w.ledger.balance(MUNICIPALITY) as f64 / monthly as f64;
            if reserve_months > 6.0 {
                // Spend surplus on public works: one more post per year of funding above 6 months' reserve.
                let wage = BusinessKind::MunicipalOffice.base_wage() * 48 * 52;
                let surplus = w.ledger.balance(MUNICIPALITY) - monthly * 6;
                base + (surplus / wage.max(1)).max(0) as u32
            } else if reserve_months < 2.0 {
                base / 2
            } else {
                base
            }
        }
        _ => 0,
    }
}

/// Weekly: businesses decide whether to post openings or shed staff from market signals.
pub fn weekly_staffing(w: &mut World) {
    for bi in 0..w.businesses.len() {
        if !w.businesses[bi].is_operating() {
            continue;
        }
        let b = BusinessId(bi as u32);
        let kind = w.businesses[bi].kind;
        let staff = w.businesses[bi].employees.len() as u32;
        let wage = w.businesses[bi].hourly_wage;
        let weekly_cost_one = wage * 48;
        let target: u32 = if kind.is_public() {
            desired_public_staff(w, kind)
        } else {
            let s = &w.businesses[bi].stats;
            let cash = w.ledger.balance(w.businesses[bi].account);
            let payroll = (staff as Money * weekly_cost_one).max(1);
            let weeks_of_cash = cash as f64 / payroll as f64;
            let losing = s.revenue_week < s.payroll_last_week;
            let mut t = staff;
            let wants_more = match kind {
                BusinessKind::Grocer | BusinessKind::Cafe => s.turned_away_week > 5,
                BusinessKind::Farm => s.exported_week > 0 || s.unmet_wholesale_week > 0,
                BusinessKind::Workshop => s.exported_week > 0 || w.businesses[bi].inventory < 60,
                _ => false,
            };
            let overstocked =
                matches!(kind, BusinessKind::Workshop) && w.businesses[bi].inventory > 300;
            if wants_more && !losing && cash > weekly_cost_one * 6 {
                t += 1;
            } else if staff > 0 && ((losing && weeks_of_cash < 3.0) || overstocked) {
                t -= 1;
            }
            t
        };
        let target = target.min(kind.max_staff());
        if target > staff {
            w.businesses[bi].openings = target - staff;
            w.businesses[bi].stats.weeks_with_openings += 1;
            if w.businesses[bi].stats.weeks_with_openings >= 3 {
                w.businesses[bi].hourly_wage = (wage as f64 * 1.04).round() as Money;
                w.businesses[bi].stats.weeks_with_openings = 0;
            }
        } else {
            w.businesses[bi].openings = 0;
            w.businesses[bi].stats.weeks_with_openings = 0;
            let owner_is_player = w.businesses[bi]
                .owner
                .is_some_and(|o| !w.citizens[o.idx()].is_ai());
            // Player owners lay off through the LayOff command.
            let surplus = if owner_is_player { staff } else { target };
            for _ in surplus..staff {
                let owner = w.businesses[bi].owner;
                let victim = w.businesses[bi].employees.iter().copied().min_by(|&x, &y| {
                    let score = |c: CitizenId| {
                        w.citizens[c.idx()].skills.get(kind.key_skill())
                            + owner.map_or(0.0, |o| {
                                w.social.affection(o, c) * 30.0
                                    + w.social.has_tie(o, c, Tie::Family) as u8 as f64 * 50.0
                            })
                    };
                    score(x).total_cmp(&score(y)).then(x.cmp(&y))
                });
                if let Some(v) = victim {
                    lay_off(w, v, b);
                }
            }
        }
        let s = &mut w.businesses[bi].stats;
        s.revenue_week = 0;
        s.turned_away_week = 0;
        s.stockouts_week = 0;
        s.unmet_wholesale_week = 0;
        s.exported_week = 0;
        s.produced_week = 0;
    }
}

/// Monthly: adults decide whether to be in the labour market.
pub fn monthly_labour_participation(w: &mut World) {
    let t = w.tick;
    for ci in 0..w.citizens.len() {
        let c = &w.citizens[ci];
        if !c.is_ai() || c.employment.is_some() {
            continue;
        }
        let working_age = c.is_working_age(t);
        let hh = c.household;
        let cash = w.household_cash(hh);
        let members = w.households[hh.idx()].members.len() as Money;
        let earners = w.households[hh.idx()]
            .members
            .iter()
            .filter(|&&m| w.citizens[m.idx()].employment.is_some())
            .count();
        let comfortable = cash > members * crate::sikka(6000) && earners > 0;
        let c = &mut w.citizens[ci];
        c.seeks_work = working_age
            && !(comfortable
                && matches!(
                    c.ambition,
                    crate::citizens::Ambition::Family | crate::citizens::Ambition::Comfort
                ));
        if c.seeks_work && c.unemployed_since.is_none() {
            c.unemployed_since = Some(t);
        }
        if !c.seeks_work {
            c.unemployed_since = None;
        }
    }
}

fn market_gap(w: &World, kind: BusinessKind) -> f64 {
    let pop = w.citizens.len() as f64;
    let operating = w
        .businesses
        .iter()
        .filter(|b| b.is_operating() && b.kind == kind)
        .count() as f64;
    let recent = w.metrics.daily.iter().rev().take(30);
    let (mut food_imports, mut goods_imports) = (0.0, 0.0);
    for d in recent {
        food_imports += (d.food_imported + d.food_bought_direct) as f64;
        goods_imports += d.goods_imported_direct as f64;
    }
    let turned_away: f64 = w
        .businesses
        .iter()
        .filter(|b| b.is_operating() && b.kind == kind)
        .map(|b| b.stats.turned_away_week as f64)
        .sum();
    match kind {
        BusinessKind::Grocer => pop / 120.0 - operating + turned_away / 20.0,
        BusinessKind::Cafe => pop / 130.0 - operating + turned_away / 20.0,
        BusinessKind::Farm | BusinessKind::Workshop => {
            // Export-oriented: a gap exists while incumbents are profitable and full.
            let incumbents: Vec<_> = w
                .businesses
                .iter()
                .filter(|b| b.is_operating() && b.kind == kind)
                .collect();
            let full = incumbents
                .iter()
                .all(|b| b.employees.len() as u32 >= kind.max_staff() - 1);
            let avg_cash = incumbents
                .iter()
                .map(|b| w.ledger.balance(b.account) as f64)
                .sum::<f64>()
                / incumbents.len().max(1) as f64;
            let imports = if kind == BusinessKind::Farm {
                food_imports / 30.0 / 600.0
            } else {
                goods_imports / 30.0 / 8.0
            };
            imports
                + if full || incumbents.is_empty() {
                    avg_cash / w.config.economy.startup_capital as f64 - 1.5
                } else {
                    -1.0
                }
        }
        _ => f64::MIN,
    }
}

/// Monthly: ambitious citizens with savings open businesses where they see a gap.
pub fn entrepreneurship(w: &mut World) {
    let t = w.tick;
    let capital = w.config.economy.startup_capital;
    let mut gaps: Vec<(f64, BusinessKind)> = BusinessKind::PRIVATE
        .iter()
        .map(|&k| (market_gap(w, k), k))
        .collect();
    gaps.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best_gap, kind) = gaps[0];
    if best_gap <= 0.0 {
        return;
    }
    let mut candidates: Vec<(f64, CitizenId)> = w
        .citizens
        .iter()
        .filter(|c| {
            c.is_ai()
                && c.is_working_age(t)
                && c.employment.as_ref().is_none_or(|e| e.role != Role::Owner)
        })
        .filter(|c| w.household_cash(c.household) >= capital * 3 / 2)
        .map(|c| {
            let drive = c.personality.openness * 0.4
                + c.personality.conscientiousness * 0.4
                + (c.ambition == crate::citizens::Ambition::Wealth) as u8 as f64 * 0.5;
            (drive + c.skills.get(kind.key_skill()) / 100.0, c.id)
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let max_new = w.config.economy.max_new_businesses_per_month;
    for (drive, c) in candidates.into_iter().take(3) {
        if w.founded_this_month >= max_new {
            break;
        }
        if drive < 0.7 || w.rng.gen::<f64>() > 0.6 {
            continue;
        }
        let name = crate::names::business_name(w, c, kind);
        if found_business(w, c, kind, name).is_ok() {
            w.founded_this_month += 1;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundError {
    PublicKind,
    NoPremises,
    InsufficientCapital,
    AlreadyOwner,
}

pub fn found_business(
    w: &mut World,
    owner: CitizenId,
    kind: BusinessKind,
    name: String,
) -> Result<BusinessId, FoundError> {
    if kind.is_public() {
        return Err(FoundError::PublicKind);
    }
    if w.citizens[owner.idx()]
        .employment
        .as_ref()
        .is_some_and(|e| e.role == Role::Owner)
    {
        return Err(FoundError::AlreadyOwner);
    }
    let want_farmland = kind == BusinessKind::Farm;
    let premises = w
        .properties
        .iter()
        .find(|p| {
            p.is_vacant()
                && matches!(p.kind, PropertyKind::Farmland) == want_farmland
                && !matches!(p.kind, PropertyKind::Residential { .. })
        })
        .map(|p| p.id)
        .ok_or(FoundError::NoPremises)?;
    let capital = w.config.economy.startup_capital;
    let hh_acct = w.households[w.citizens[owner.idx()].household.idx()].account;
    if w.ledger.balance(hh_acct) < capital {
        return Err(FoundError::InsufficientCapital);
    }
    if let Some(prev) = w.citizens[owner.idx()].employer() {
        quit(w, owner, prev, true);
    }
    let id = BusinessId(w.businesses.len() as u32);
    let account = w.ledger.open(AccountOwner::Business(id));
    w.ledger
        .transfer(w.tick, hh_acct, account, capital, TxReason::StartupCapital)
        .expect("balance checked");
    w.properties[premises.idx()].occupant = Occupant::Business(id);
    let price = default_price(w, kind);
    w.businesses.push(Business {
        id,
        name,
        kind,
        owner: Some(owner),
        account,
        premises,
        employees: Vec::new(),
        openings: 1,
        applicants: Vec::new(),
        hourly_wage: kind.base_wage(),
        inventory: 0,
        price,
        output_carry: 0.0,
        status: BusinessStatus::Operating,
        founded: w.tick,
        stats: BusinessStats::default(),
    });
    let cit = &mut w.citizens[owner.idx()];
    cit.employment = Some(Employment {
        business: id,
        role: Role::Owner,
        since: w.tick,
        hours_this_week: 0,
    });
    cit.unemployed_since = None;
    cit.seeks_work = true;
    w.record_event(
        EventKind::BusinessFounded {
            business: id,
            owner,
            kind,
        },
        Visibility::Public,
        0.8,
    );
    Ok(id)
}

pub fn default_price(w: &World, kind: BusinessKind) -> Money {
    let e = &w.config.economy;
    match kind {
        BusinessKind::Farm => e.food_wholesale_price,
        BusinessKind::Grocer => e.food_retail_price,
        BusinessKind::Cafe => e.meal_price,
        BusinessKind::Workshop => e.goods_retail_price,
        _ => 0,
    }
}

/// Closes a business: staff are let go, remaining cash returns to the owner's household.
pub fn close_business(w: &mut World, b: BusinessId, reason: &str) {
    if !w.businesses[b.idx()].is_operating() {
        return;
    }
    for c in w.businesses[b.idx()].employees.clone() {
        lay_off(w, c, b);
    }
    let owner = w.businesses[b.idx()].owner;
    let acct = w.businesses[b.idx()].account;
    let bal = w.ledger.balance(acct);
    if let Some(o) = owner {
        let hh_acct = w.households[w.citizens[o.idx()].household.idx()].account;
        if bal > 0 {
            w.ledger
                .transfer(w.tick, acct, hh_acct, bal, TxReason::Liquidation)
                .expect("balance checked");
        }
        let cit = &mut w.citizens[o.idx()];
        cit.employment = None;
        cit.unemployed_since = Some(w.tick);
    }
    let premises = w.businesses[b.idx()].premises;
    w.properties[premises.idx()].occupant = Occupant::Vacant;
    w.businesses[b.idx()].openings = 0;
    w.businesses[b.idx()].applicants.clear();
    w.businesses[b.idx()].inventory = 0;
    w.businesses[b.idx()].status = BusinessStatus::Closed {
        at: w.tick,
        reason: reason.to_string(),
    };
    w.record_event(
        EventKind::BusinessClosed {
            business: b,
            owner,
            reason: reason.to_string(),
        },
        Visibility::Public,
        0.8,
    );
}

pub fn education_from_hours(hours: u32, openness: f64, roll: f64) -> Education {
    if hours >= 1500 {
        if roll < 0.15 + openness * 0.35 {
            Education::University
        } else {
            Education::Secondary
        }
    } else if hours >= 300 {
        Education::Primary
    } else {
        Education::None
    }
}
