use super::*;
use crate::citizens::{Ambition, OfflineDelegation, Partner};
use crate::economy::BusinessKind;
use crate::persistence;
use crate::time::DAYS_PER_MONTH;
use crate::{invariants, SimConfig};

fn config(seed: u64, count: u32) -> SimConfig {
    let mut cfg = SimConfig::new(seed, count);
    cfg.population_dynamics = true;
    cfg
}

fn home(w: &mut World, capacity: u32, rent: i64) -> HouseholdId {
    let property = generator::new_property(
        w,
        PropertyKind::Residential { capacity },
        PropertyOwner::Municipality,
        rent,
    );
    generator::new_household(w, "Daryai".into(), property, 0)
}

fn citizen(w: &mut World, h: HouseholdId, age: u32, sex: Sex) -> CitizenId {
    generator::new_citizen(
        w,
        h,
        "Noor".into(),
        "Daryai".into(),
        sex,
        age,
        Controller::Ai,
    )
}

fn fund(w: &mut World, h: HouseholdId, amount: i64) {
    w.ledger
        .transfer(
            w.tick,
            EXTERNAL,
            w.households[h.idx()].account,
            amount,
            TxReason::InitialEndowment,
        )
        .unwrap();
}

#[test]
fn siblings_with_a_shared_parent_never_date_even_without_a_direct_tie() {
    let mut w = generator::empty_world(config(10, 7));
    let h = home(&mut w, 7, 0);
    let mother = citizen(&mut w, h, 45, Sex::Female);
    let father = citizen(&mut w, h, 45, Sex::Male);
    let other_parent = citizen(&mut w, h, 45, Sex::Male);
    let younger = citizen(&mut w, h, 20, Sex::Female);
    let half_sibling = citizen(&mut w, h, 22, Sex::Male);
    let original_sibling = citizen(&mut w, h, 23, Sex::Male);
    let unrelated = citizen(&mut w, h, 23, Sex::Male);
    w.citizens[younger.idx()].population.parents = Some([mother, father]);
    w.citizens[half_sibling.idx()].population.parents = Some([mother, other_parent]);
    w.social
        .add_tie_pair(mother, original_sibling, Tie::Family, Tie::Family, w.tick);

    for other in [half_sibling, original_sibling, unrelated] {
        for _ in 0..150 {
            for (a, b) in [(younger, other), (other, younger)] {
                let bond = w.social.bond_mut(a, b, w.tick);
                bond.affection = 1.0;
                bond.familiarity = 1.0;
            }
            crate::autonomy::social::talk(&mut w, other, younger);
        }
        assert!(!w.social.has_tie(younger, other, Tie::Family));
        assert_eq!(w.citizen(other).partner.is_some(), other == unrelated);
    }
}

#[test]
fn conception_requires_finances_and_room_and_birth_keeps_both_parent_ids() {
    let mut w = generator::empty_world(config(42, 2));
    let h = home(&mut w, 2, 0);
    let a = citizen(&mut w, h, 24, Sex::Female);
    let b = citizen(&mut w, h, 25, Sex::Male);
    let status = PartnerStatus::Married { since: w.tick };
    w.citizens[a.idx()].partner = Some(Partner { citizen: b, status });
    w.citizens[b.idx()].partner = Some(Partner { citizen: a, status });
    w.social
        .add_tie_pair(a, b, Tie::Spouse, Tie::Spouse, w.tick);
    let residence = w.households[h.idx()].residence;
    for _ in 0..120 {
        conceive(&mut w);
    }
    assert!(w.citizen(a).population.pregnancy.is_none());
    w.properties[residence.idx()].kind = PropertyKind::Residential { capacity: 3 };
    for _ in 0..120 {
        conceive(&mut w);
    }
    assert!(w.citizen(a).population.pregnancy.is_none());
    fund(&mut w, h, sikka(10000));
    for _ in 0..120 {
        conceive(&mut w);
    }
    let due = w.citizen(a).population.pregnancy.unwrap().due_day;
    assert_eq!(due, GESTATION_DAYS);
    w.tick = Tick::from_day_hour(due - 1, 0);
    depart(&mut w, b, ExitKind::Death);
    births(&mut w);
    assert_eq!(w.population(), 1);
    let mut w = persistence::load_str(&persistence::save_string(&w).unwrap()).unwrap();
    w.tick = Tick::from_day_hour(due, 0);
    births(&mut w);
    let child = w.citizen(CitizenId(2));
    assert_eq!(child.household, h);
    assert_eq!(child.birth_day, due as i64);
    assert_eq!(child.population.parents, Some([a, b]));
    assert_eq!(child.fidelity, Fidelity::Ambient);
    assert_eq!(w.population(), 2);
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn eviction_reserves_a_place_for_the_expected_newborn() {
    let mut w = generator::empty_world(config(14, 2));
    let h = home(&mut w, 3, sikka(2000));
    let mother = citizen(&mut w, h, 27, Sex::Female);
    let father = citizen(&mut w, h, 28, Sex::Male);
    let small = generator::new_property(
        &mut w,
        PropertyKind::Residential { capacity: 2 },
        PropertyOwner::Municipality,
        0,
    );
    let fits = generator::new_property(
        &mut w,
        PropertyKind::Residential { capacity: 3 },
        PropertyOwner::Municipality,
        sikka(1),
    );
    w.citizens[mother.idx()].population.pregnancy = Some(Pregnancy {
        other_parent: father,
        due_day: 31,
    });
    w.households[h.idx()].rent_arrears_months = 2;
    w.tick = Tick::from_day_hour(30, 0);
    crate::economy::housing::collect_household_rent(&mut w);
    assert_eq!(w.households[h.idx()].residence, fits);
    assert!(w.properties[small.idx()].is_vacant());
    w.tick = Tick::from_day_hour(31, 0);
    births(&mut w);
    assert_eq!(w.households[h.idx()].members.len(), 3);
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn owner_death_settles_business_and_estate_without_creating_money() {
    let mut w = generator::empty_world(config(17, 2));
    let estate = home(&mut w, 2, 0);
    let heir = home(&mut w, 2, 0);
    let owner = citizen(&mut w, estate, 78, Sex::Male);
    let heir_id = citizen(&mut w, heir, 37, Sex::Female);
    let staff = citizen(&mut w, heir, 33, Sex::Male);
    w.social
        .add_tie_pair(owner, heir_id, Tie::Family, Tie::Family, w.tick);
    generator::new_property(
        &mut w,
        PropertyKind::Commercial,
        PropertyOwner::Municipality,
        0,
    );
    let title = w.households[estate.idx()].residence;
    w.properties[title.idx()].owner = PropertyOwner::Household(estate);
    let capital = w.config.economy.startup_capital;
    fund(&mut w, estate, capital + sikka(2_000));
    let b =
        labor::found_business(&mut w, owner, BusinessKind::Workshop, "Workshop".into()).unwrap();
    labor::hire(&mut w, staff, b);
    w.citizens[staff.idx()]
        .employment
        .as_mut()
        .unwrap()
        .hours_this_week = 3;
    let external = w.ledger.balance(EXTERNAL);
    let expected = w.household_cash(estate) + w.ledger.balance(w.businesses[b.idx()].account);
    depart(&mut w, owner, ExitKind::Death);
    assert_eq!(w.ledger.balance(EXTERNAL), external);
    assert_eq!(w.ledger.total(), 0);
    assert_eq!(w.household_cash(estate), 0);
    assert!(w.household_cash(heir) <= expected);
    assert!(w.household_cash(heir) > 0);
    assert_eq!(
        w.household_cash(heir) + w.ledger.balance(MUNICIPALITY),
        expected
    );
    assert_eq!(w.ledger.balance(w.businesses[b.idx()].account), 0);
    assert_eq!(
        w.properties[title.idx()].owner,
        PropertyOwner::Household(heir)
    );
    assert!(!w.businesses[b.idx()].is_operating());
    assert!(w.citizen(staff).employment.is_none());
    assert!(w.citizen(staff).stats.wages_earned > 0);
    assert_eq!(
        commands::apply(
            &mut w,
            &Issuer::System,
            Command::BuyGroceries { citizen: owner }
        )
        .unwrap_err(),
        commands::CommandError::UnknownCitizen(owner)
    );
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn orphans_move_together_with_the_household_estate() {
    let mut w = generator::empty_world(config(73, 4));
    let origin = home(&mut w, 4, 0);
    let relative_home = home(&mut w, 4, 0);
    let guardian = citizen(&mut w, relative_home, 29, Sex::Male);
    let adult = citizen(&mut w, origin, 28, Sex::Female);
    let child = citizen(&mut w, origin, 4, Sex::Female);
    let sibling = citizen(&mut w, origin, 2, Sex::Male);
    w.social
        .add_tie_pair(adult, guardian, Tie::Family, Tie::Family, w.tick);
    fund(&mut w, origin, 300);
    depart(&mut w, adult, ExitKind::Death);
    assert_eq!(
        w.households[relative_home.idx()].members,
        [guardian, child, sibling]
    );
    assert_eq!(w.household_cash(relative_home), 300);
    assert!(w.households[origin.idx()].dissolved);
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn human_birthdays_and_migration_are_protected_online_and_offline() {
    let mut w = generator::empty_world(config(92, 2));
    for online in [true, false] {
        let h = home(&mut w, 1, sikka(2000));
        let id = generator::new_citizen(
            &mut w,
            h,
            "Noor".into(),
            "Daryai".into(),
            Sex::Female,
            64,
            Controller::Human {
                player_id: online.to_string(),
                online,
                delegation: OfflineDelegation::default(),
            },
        );
        w.citizens[id.idx()].birth_day = -(65 * DAYS_PER_YEAR as i64) + 1;
        w.citizens[id.idx()].seeks_work = true;
        w.citizens[id.idx()].ambition = Ambition::Wealth;
        w.citizens[id.idx()].unemployed_since = Some(Tick(0));
    }
    w.run_days(2);
    for month in 1..=120 {
        w.tick = Tick::from_day_hour(month * DAYS_PER_MONTH, 0);
        w.step();
    }
    assert_eq!(w.population(), 2);
    for c in &w.citizens {
        assert_eq!(c.age_years(w.tick), 64);
        assert!(c.seeks_work && c.is_working_age(w.tick));
        assert_eq!(c.population.exit, None);
    }
}

#[test]
fn local_migration_reuses_the_cheaper_family_household() {
    let mut w = generator::empty_world(config(16, 2));
    let from = home(&mut w, 1, sikka(2000));
    let to = home(&mut w, 2, sikka(1000));
    let mover = citizen(&mut w, from, 23, Sex::Female);
    let relative = citizen(&mut w, to, 25, Sex::Female);
    w.households[from.idx()].rent_arrears_months = 2;
    w.social
        .add_tie_pair(mover, relative, Tie::Family, Tie::Family, w.tick);
    w.social.bond_mut(mover, relative, w.tick).trust = 0.8;
    w.social.bond_mut(relative, mover, w.tick).trust = 0.8;
    let a = &w.properties[w.households[from.idx()].residence.idx()].address;
    let b = &w.properties[w.households[to.idx()].residence.idx()].address;
    assert_ne!(
        a.rsplit_once(", ").unwrap().1,
        b.rsplit_once(", ").unwrap().1
    );
    assert!(crate::autonomy::relocate(&mut w, mover));
    assert_eq!(w.citizen(mover).household, to);
    assert_eq!(report(&w, 0).emigrants, 0);
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn unfavorable_job_and_housing_market_can_drive_emigration() {
    let mut w = generator::empty_world(config(5, 40));
    for _ in 0..40 {
        let h = home(&mut w, 1, sikka(3000));
        w.households[h.idx()].rent_arrears_months = 4;
        fund(&mut w, h, 100);
        let id = citizen(&mut w, h, 30, Sex::Female);
        w.citizens[id.idx()].seeks_work = true;
        w.citizens[id.idx()].unemployed_since = Some(w.tick);
    }
    w.tick = Tick::from_day_hour(60, 0);
    migration(&mut w);
    assert_eq!(w.population(), 40);
    for month in 3..=6 {
        w.tick = Tick::from_day_hour(month * DAYS_PER_MONTH, 0);
        migration(&mut w);
    }
    let report = report(&w, 0);
    assert!(report.emigrants > 0);
    assert_eq!(report.immigrants, 0);
    assert_eq!(w.population(), 40 - report.emigrants as usize);
    assert_eq!(w.ledger.balance(EXTERNAL), -(w.population() as i64) * 100);
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn seeded_population_stays_bounded_and_resumes_identically() {
    let mut w = generator::generate(config(12, 120));
    let mut resumed = generator::generate(config(12, 120));
    let initial = w.population();
    for year in 1..=5 {
        w.run_days(DAYS_PER_YEAR);
        let n = w.population();
        assert!((initial / 2..initial * 2).contains(&n), "year {year}: {n}");
        let r = report(&w, 0);
        assert_eq!(n, r.age_pyramid.iter().sum::<u32>() as usize);
        assert_eq!(
            n as i64,
            initial as i64 + i64::from(r.births) + i64::from(r.immigrants)
                - i64::from(r.deaths)
                - i64::from(r.emigrants)
        );
        let violations = invariants::check(&w);
        assert!(violations.is_empty(), "{violations:?}");
        if year == 1 {
            resumed.run_days(DAYS_PER_YEAR);
            assert_eq!(
                persistence::state_hash(&w),
                persistence::state_hash(&resumed)
            );
            resumed = persistence::load_str(&persistence::save_string(&resumed).unwrap()).unwrap();
        } else if year == 2 {
            resumed.run_days(DAYS_PER_YEAR);
            assert_eq!(
                persistence::state_hash(&w),
                persistence::state_hash(&resumed)
            );
        }
    }
    let r = report(&w, 0);
    assert!(
        r.births > 0 && r.deaths > 0 && r.immigrants > 0,
        "births={} deaths={} immigration={} emigration={}",
        r.births,
        r.deaths,
        r.immigrants,
        r.emigrants
    );
}
