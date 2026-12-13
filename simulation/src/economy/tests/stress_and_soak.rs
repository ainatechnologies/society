use society_economy::*;
use std::collections::BTreeMap;

fn shock(world: &mut EconomyWorld, demand: u32, supply: u32) {
    world
        .set_market_conditions(
            Issuer::System,
            MarketConditions {
                trade_demand_basis_points: demand,
                resource_supply_basis_points: supply,
            },
        )
        .unwrap();
}

#[test]
fn rapid_population_growth_pressures_food_supply() {
    let mut world = EconomyWorld::seed_nahrabad(1);
    for _ in 0..200 {
        world
            .add_resident(Issuer::System, Controller::Ai, 30_000)
            .unwrap();
    }
    let mut baseline = EconomyWorld::seed_nahrabad(1);
    world.run_ticks(2 * HOURS_PER_WEEK);
    baseline.run_ticks(2 * HOURS_PER_WEEK);
    assert_eq!(world.summary().population, 240);
    assert!(world.summary().shortage_units > baseline.summary().shortage_units);
    assert!(world.summary().grocery_price > baseline.summary().grocery_price);
    assert!(
        world.business_view(BusinessId(0)).unwrap().hourly_wage
            > baseline.business_view(BusinessId(0)).unwrap().hourly_wage
    );
    world.verify_invariants().unwrap();
}

#[test]
fn low_population_and_empty_settlement_remain_valid() {
    for population in [0, 1, 4] {
        let mut world = EconomyWorld::seed_with_population(2, population);
        world.run_ticks(3 * HOURS_PER_MONTH);
        assert_eq!(world.summary().population, population as usize);
        assert!(world.summary().employed <= population as usize);
        if population == 0 {
            assert_eq!(world.summary().gdp, 0);
            assert_eq!(world.summary().grocery_price, None);
        }
        world.verify_invariants().unwrap();
    }
}

#[test]
fn recession_lowers_sales_and_gdp() {
    let mut baseline = EconomyWorld::seed_nahrabad(3);
    let mut recession = EconomyWorld::seed_nahrabad(3);
    shock(&mut recession, 3_500, 10_000);
    baseline.run_ticks(HOURS_PER_MONTH);
    recession.run_ticks(HOURS_PER_MONTH);
    assert!(recession.summary().gdp < baseline.summary().gdp);
    let revenue = |world: &EconomyWorld| {
        world
            .business_view(BusinessId(1))
            .unwrap()
            .latest_statement
            .unwrap()
            .revenue
    };
    assert!(revenue(&recession) < revenue(&baseline));
    recession.verify_invariants().unwrap();
}

#[test]
fn business_failure_releases_staff_and_premises_but_preserves_liabilities() {
    let mut world = EconomyWorld::seed_nahrabad(4);
    shock(&mut world, 0, 0);
    let owner = CitizenId(1);
    let business = BusinessId(1);
    world
        .apply_command(
            Issuer::System,
            EconomyCommand::TakeLoan {
                citizen: owner,
                borrower: Borrower::Business(business),
                amount: 50_000,
                collateral: Some(Collateral::Equipment(business)),
            },
        )
        .unwrap();
    world.run_ticks(4 * HOURS_PER_MONTH);
    let closed = world.business_view(business).unwrap();
    assert!(!closed.open);
    assert!(closed.employees.is_empty());
    assert!(closed.premises.is_none());
    assert!(closed.wage_arrears > 0);
    assert!(closed.debt > 0);
    assert_eq!(
        world.loans()[0].collateral,
        Some(Collateral::Equipment(business))
    );
    assert!(world.events().iter().any(
        |event| matches!(event.kind, EventKind::BusinessClosed { business: id } if id == business)
    ));
    world.verify_invariants().unwrap();
}

#[test]
fn closed_bank_does_not_accept_deposits_outside_resolution() {
    let mut world = EconomyWorld::seed_nahrabad(4);
    shock(&mut world, 0, 0);
    world.run_ticks(4 * HOURS_PER_MONTH);
    assert!(!world.business_view(BusinessId(6)).unwrap().open);
    assert!(world.resolution().is_none());
    let citizen = world
        .add_resident(Issuer::System, Controller::Ai, 10_000)
        .unwrap();
    let before = world.state_hash();
    assert_eq!(
        world.apply_command(
            Issuer::Ai,
            EconomyCommand::DepositSavings {
                citizen,
                amount: 100
            }
        ),
        Err(CommandError::BusinessClosed)
    );
    assert_eq!(world.state_hash(), before);
}

#[test]
fn resource_shortages_raise_food_prices_and_cause_hunger() {
    let mut world = EconomyWorld::seed_nahrabad(5);
    shock(&mut world, 10_000, 0);
    let initial_price = world.summary().grocery_price.unwrap();
    world.run_ticks(HOURS_PER_MONTH);
    assert!(world.summary().shortage_units > 0);
    assert!(world.summary().grocery_price.unwrap() > initial_price);
    assert!(world.summary().inflation_basis_points > 0);
    assert!(world
        .events()
        .iter()
        .any(|event| matches!(event.kind, EventKind::WentHungry { .. })));
    world.verify_invariants().unwrap();
}

#[test]
fn concentrated_wealth_does_not_make_poor_households_overdraw() {
    let mut world = EconomyWorld::seed_nahrabad(6);
    let supply = world.summary().money_supply;
    for from in 1..40 {
        world
            .apply_command(
                Issuer::System,
                EconomyCommand::GiveMoney {
                    from: CitizenId(from),
                    to: CitizenId(0),
                    amount: 40_000,
                },
            )
            .unwrap();
    }
    assert_eq!(
        world.household_view(HouseholdId(0)).unwrap().checking,
        1_600_000
    );
    assert_eq!(world.summary().money_supply, supply);
    assert_eq!(world.household_view(HouseholdId(39)).unwrap().checking, 0);
    world.run_ticks(2 * HOURS_PER_MONTH);
    let household = world.household_view(HouseholdId(39)).unwrap();
    assert!(household.evicted);
    assert!(household.rent_arrears > 0 && household.bill_arrears > 0);
    assert!(
        household.standard_of_living
            < world
                .household_view(HouseholdId(0))
                .unwrap()
                .standard_of_living
    );
    world.verify_invariants().unwrap();
}

#[test]
fn inactive_players_only_work_and_shop_as_delegated() {
    let mut world = EconomyWorld::seed_nahrabad(7);
    let player = Issuer::Player {
        player_id: "sleeper".into(),
    };
    let citizen = world
        .add_resident(
            Issuer::System,
            Controller::Human {
                player_id: "sleeper".into(),
                online: true,
                delegation: Delegation::default(),
            },
            40_000,
        )
        .unwrap();
    let business = BusinessId(2);
    world
        .apply_command(
            player.clone(),
            EconomyCommand::ApplyForJob { citizen, business },
        )
        .unwrap();
    world.run_ticks(HOURS_PER_DAY); // AI manager hires at day end.
    assert!(world
        .business_view(business)
        .unwrap()
        .employees
        .contains(&citizen));
    world
        .apply_command(
            player.clone(),
            EconomyCommand::SetPresence {
                citizen,
                online: false,
            },
        )
        .unwrap();
    world.run_ticks(2 * HOURS_PER_WEEK - HOURS_PER_DAY);
    let h = HouseholdId(citizen.0);
    let inactive = world.household_view(h).unwrap();
    assert_eq!(
        (inactive.checking, inactive.pantry, inactive.meals_eaten),
        (40_000, 3, 0)
    );
    assert_eq!(inactive.meals_missed, 14);
    world
        .apply_command(
            player,
            EconomyCommand::SetDelegation {
                citizen,
                delegation: Delegation {
                    work: true,
                    essentials: true,
                },
            },
        )
        .unwrap();
    world.run_ticks(HOURS_PER_WEEK);
    let active = world.household_view(h).unwrap();
    assert!(active.checking > inactive.checking);
    assert_eq!(active.meals_eaten, 7);
    world.verify_invariants().unwrap();
}

#[test]
fn excess_currency_imports_are_explicit_and_overflow_is_rejected() {
    let mut world = EconomyWorld::seed_nahrabad(8);
    assert_eq!(
        world.import_municipal_funds(Issuer::Ai, 1),
        Err(CommandError::Unauthorized)
    );
    let before = world.summary();
    let amount = 100_000_000;
    let tx = world
        .import_municipal_funds(Issuer::System, amount)
        .unwrap();
    let after = world.summary();
    assert_eq!(
        after.money_entered - before.money_entered,
        i128::from(amount)
    );
    assert_eq!(after.money_supply - before.money_supply, i128::from(amount));
    assert_eq!(
        world.ledger().transactions()[tx.0 as usize].reason,
        TxReason::MunicipalTransfer
    );
    let hash = world.state_hash();
    assert_eq!(
        world.import_municipal_funds(Issuer::System, Money::MAX),
        Err(CommandError::Ledger(LedgerError::Overflow))
    );
    assert_eq!(world.state_hash(), hash);
    world.run_ticks(HOURS_PER_MONTH);
    assert!(world.summary().money_supply > before.money_supply);
    world.verify_invariants().unwrap();
}

#[test]
fn reserve_house_reconciles_claims_without_writing_off_failed_loans() {
    let mut world = EconomyWorld::seed_nahrabad(13);
    shock(&mut world, 0, 0);
    for id in [0, 1, 2] {
        world
            .apply_command(
                Issuer::System,
                EconomyCommand::DepositSavings {
                    citizen: CitizenId(id),
                    amount: 39_000,
                },
            )
            .unwrap();
    }
    let citizen = CitizenId(35);
    world
        .apply_command(
            Issuer::System,
            EconomyCommand::GiveMoney {
                from: CitizenId(34),
                to: citizen,
                amount: 35_000,
            },
        )
        .unwrap();
    world
        .apply_command(
            Issuer::Ai,
            EconomyCommand::TakeLoan {
                citizen,
                borrower: Borrower::Household(HouseholdId(35)),
                amount: 40_000,
                collateral: None,
            },
        )
        .unwrap();
    world
        .apply_command(
            Issuer::Ai,
            EconomyCommand::GiveMoney {
                from: citizen,
                to: CitizenId(30),
                amount: 115_000,
            },
        )
        .unwrap();
    world.run_ticks(2 * HOURS_PER_MONTH);
    let resolution = world
        .resolution()
        .expect("unfunded deposit claims enter resolution");
    assert!(resolution.initial_claims > 117_000);
    assert_eq!(world.loans()[0].delinquent_months, 2);
    assert!(world.loans()[0].outstanding() >= 40_000);
    let before = world.loans()[0].outstanding();
    let recovered = resolution.recovered;
    assert_eq!(
        world.apply_command(
            Issuer::Ai,
            EconomyCommand::WithdrawSavings {
                citizen: CitizenId(0),
                amount: 1,
            }
        ),
        Err(CommandError::BankInResolution)
    );
    world
        .apply_command(
            Issuer::Ai,
            EconomyCommand::GiveMoney {
                from: CitizenId(30),
                to: citizen,
                amount: 10_000,
            },
        )
        .unwrap();
    world
        .apply_command(
            Issuer::Ai,
            EconomyCommand::RepayLoan {
                citizen,
                loan: 0,
                amount: 10_000,
            },
        )
        .unwrap();
    world.run_ticks(HOURS_PER_MONTH);
    assert!(world.resolution().unwrap().recovered > recovered);
    assert!(world.loans()[0].outstanding() < before);
    world.verify_invariants().unwrap();
}

#[test]
fn identical_seed_and_command_schedule_yield_identical_state() {
    let simulate = |seed| {
        let mut world = EconomyWorld::seed_nahrabad(seed);
        world.run_ticks(3 * HOURS_PER_WEEK);
        shock(&mut world, 7_000, 8_000);
        world.run_ticks(2 * HOURS_PER_MONTH);
        world.state_hash()
    };
    let hash = simulate(42);
    assert_eq!(hash, simulate(42));
    assert_ne!(hash, simulate(43));
}

#[test]
fn one_year_headless_soak_checks_every_hour_and_replays_cash_journal() {
    let mut world = EconomyWorld::seed_nahrabad(42);
    for hour in 1..=HOURS_PER_YEAR {
        world.step_hour();
        world
            .verify_invariants()
            .unwrap_or_else(|error| panic!("hour {hour}: {error}"));
        if hour % (3 * HOURS_PER_MONTH) == 0 {
            let s = world.summary();
            println!(
                "{}: pop={} employed={} open={} closed={} CPI={} GDP={} supply={} shortages={}",
                s.tick,
                s.population,
                s.employed,
                s.operating_businesses,
                s.closed_businesses,
                s.cpi_basis_points,
                s.gdp,
                s.money_supply,
                s.shortage_units,
            );
        }
    }
    let mut replay = BTreeMap::<AccountId, Money>::new();
    let txs = world.ledger().transactions();
    for (i, tx) in txs.iter().enumerate() {
        assert_eq!(tx.id, TxId(i as u64));
        assert!(tx.amount > 0);
        assert_ne!(tx.from, tx.to);
        *replay.entry(tx.from).or_default() -= tx.amount;
        assert!(tx.from == EXTERNAL || replay[&tx.from] >= 0);
        *replay.entry(tx.to).or_default() += tx.amount;
    }
    for (account, balance) in replay {
        assert_eq!(world.ledger().balance(account), Some(balance));
    }
    let result = world.summary();
    assert_eq!(result.tick, Tick(8_640));
    assert_eq!(world.financial_statements(BusinessId(0)).unwrap().len(), 12);
    assert!(result.gdp > 0 && result.employed > 0);
    assert_eq!(
        result.money_entered - result.money_left,
        result.money_supply
    );
    println!(
        "annual checkpoint: {} hours, {} transactions, hash={:016x}; ledger replay matched",
        result.tick.0,
        txs.len(),
        world.state_hash()
    );
}
