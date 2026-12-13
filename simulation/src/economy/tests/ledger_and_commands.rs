use society_economy::*;

fn system(world: &mut EconomyWorld, cmd: EconomyCommand) -> Result<Outcome, CommandError> {
    world.apply_command(Issuer::System, cmd)
}

fn rejects(world: &mut EconomyWorld, issuer: Issuer, cmd: EconomyCommand, error: CommandError) {
    let before = world.state_hash();
    assert_eq!(world.apply_command(issuer, cmd), Err(error));
    assert_eq!(world.state_hash(), before, "rejected command mutated state");
}

#[test]
fn ledger_conserves_and_audits_atomic_transfers() {
    let mut ledger = Ledger::default();
    let cash = ledger.open_account().unwrap();
    assert_eq!(cash, AccountId(3));
    let transfer = ledger.transfer(
        Tick(8),
        EXTERNAL,
        cash,
        100,
        TxReason::OpeningBalance,
        Some("opening"),
    );
    assert_eq!(transfer, Ok(TxId(0)));
    let before = ledger.clone();
    assert_eq!(
        ledger.transfer(
            Tick(8),
            EXTERNAL,
            cash,
            100,
            TxReason::OpeningBalance,
            Some("opening")
        ),
        Err(LedgerError::DuplicateKey)
    );
    for (from, to, amount, error) in [
        (cash, MUNICIPALITY, 101, LedgerError::InsufficientFunds),
        (cash, MUNICIPALITY, 0, LedgerError::InvalidAmount),
        (cash, MUNICIPALITY, -1, LedgerError::InvalidAmount),
        (cash, cash, 1, LedgerError::SameAccount),
        (cash, AccountId(100), 1, LedgerError::UnknownAccount),
        (AccountId(100), cash, 1, LedgerError::UnknownAccount),
    ] {
        assert_eq!(
            ledger.transfer(Tick(9), from, to, amount, TxReason::Gift, Some("retry")),
            Err(error)
        );
        assert_eq!(ledger, before);
    }
    assert_eq!(
        ledger.transfer(
            Tick(9),
            cash,
            MUNICIPALITY,
            25,
            TxReason::Tax,
            Some("retry")
        ),
        Ok(TxId(1))
    );
    assert_eq!(
        ledger.transfer(Tick(10), cash, EXTERNAL, 10, TxReason::Utilities, None),
        Ok(TxId(2))
    );
    assert_eq!(ledger.balance(cash), Some(65));
    assert_eq!(ledger.balance(MUNICIPALITY), Some(25));
    assert_eq!(ledger.balance(EXTERNAL), Some(-90));
    assert_eq!(ledger.external_flows(), (100, 10));
    assert_eq!(
        ledger.transactions()[0].idempotency_key.as_deref(),
        Some("opening")
    );
    assert_eq!(ledger.transactions()[1].reason, TxReason::Tax);
    ledger.verify_invariants().unwrap();
}

#[test]
fn checked_arithmetic_never_partially_posts() {
    let mut ledger = Ledger::default();
    ledger
        .transfer(
            Tick(0),
            EXTERNAL,
            MUNICIPALITY,
            Money::MAX,
            TxReason::OpeningBalance,
            None,
        )
        .unwrap();
    ledger
        .transfer(Tick(0), EXTERNAL, BANK, 1, TxReason::OpeningBalance, None)
        .unwrap();
    let before = ledger.clone();
    assert_eq!(
        ledger.transfer(Tick(1), EXTERNAL, BANK, 1, TxReason::OpeningBalance, None),
        Err(LedgerError::Overflow)
    );
    assert_eq!(
        ledger.transfer(Tick(1), BANK, MUNICIPALITY, 1, TxReason::Gift, None),
        Err(LedgerError::Overflow)
    );
    assert_eq!(ledger, before);
    ledger.verify_invariants().unwrap();
}

#[test]
fn v1_identifier_time_and_tagged_json_shapes() {
    assert_eq!(
        [
            CitizenId(12).to_string(),
            HouseholdId(3).to_string(),
            BusinessId(7).to_string(),
            PropertyId(40).to_string(),
            AccountId(2).to_string(),
            EventId(1001).to_string(),
            TxId(55).to_string()
        ],
        ["cit-12", "hh-3", "biz-7", "prop-40", "acct-2", "evt-1001", "tx-55"]
    );
    assert_eq!(Tick(8).to_string(), "Y1 M01 D01 08:00");
    assert_eq!(Tick(720).to_string(), "Y1 M02 D01 00:00");
    assert_eq!(Tick(8640).to_string(), "Y2 M01 D01 00:00");
    assert!(Tick(5 * 24 + 8).is_workday());
    assert!(!Tick(6 * 24 + 8).is_workday());
    assert_eq!(
        serde_json::to_value(EventKind::Hired {
            citizen: CitizenId(4),
            business: BusinessId(2)
        })
        .unwrap(),
        serde_json::json!({"type":"Hired", "citizen":4, "business":2})
    );
    let command = EconomyCommand::QuitJob {
        citizen: CitizenId(4),
    };
    let serialized = serde_json::to_string(&command).unwrap();
    assert_eq!(serialized, r#"{"type":"QuitJob","citizen":4}"#);
    assert_eq!(
        serde_json::from_str::<EconomyCommand>(&serialized).unwrap(),
        command
    );
}

#[test]
fn staffing_and_owner_commands_require_authority_and_valid_state() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_nahrabad(8);
    let owner = CitizenId(0);
    let business = BusinessId(0);
    let applicant = world
        .add_resident(
            Issuer::System,
            Controller::Human {
                player_id: "applicant".into(),
                online: true,
                delegation: Delegation::default(),
            },
            0,
        )
        .unwrap();
    let player = Issuer::Player {
        player_id: "applicant".into(),
    };
    let apply = ApplyForJob {
        citizen: applicant,
        business,
    };
    let hire = Hire {
        owner,
        business,
        applicant,
    };
    rejects(
        &mut world,
        Issuer::Ai,
        apply.clone(),
        CommandError::Unauthorized,
    );
    rejects(
        &mut world,
        Issuer::Player {
            player_id: "other".into(),
        },
        apply.clone(),
        CommandError::Unauthorized,
    );
    rejects(
        &mut world,
        Issuer::System,
        hire.clone(),
        CommandError::NotAnApplicant,
    );
    assert_eq!(
        world.apply_command(player.clone(), apply.clone()),
        Ok(Outcome::Applied)
    );
    rejects(
        &mut world,
        player.clone(),
        apply.clone(),
        CommandError::AlreadyApplied,
    );
    rejects(
        &mut world,
        player.clone(),
        hire.clone(),
        CommandError::Unauthorized,
    );
    rejects(
        &mut world,
        Issuer::System,
        Hire {
            owner: CitizenId(1),
            business,
            applicant,
        },
        CommandError::Unauthorized,
    );
    system(&mut world, hire.clone()).unwrap();
    rejects(
        &mut world,
        player.clone(),
        apply.clone(),
        CommandError::AlreadyEmployed,
    );
    system(
        &mut world,
        SetWage {
            owner,
            business,
            hourly_wage: 1_100,
        },
    )
    .unwrap();
    system(
        &mut world,
        SetPrice {
            owner,
            business,
            price: 300,
        },
    )
    .unwrap();
    assert_eq!(world.business_view(business).unwrap().hourly_wage, 1_100);
    assert_eq!(world.summary().cpi_basis_points, 12_500);
    rejects(
        &mut world,
        Issuer::System,
        SetWage {
            owner,
            business,
            hourly_wage: -1,
        },
        CommandError::InvalidAmount,
    );
    rejects(
        &mut world,
        Issuer::System,
        SetPrice {
            owner,
            business,
            price: Money::MAX,
        },
        CommandError::InvalidAmount,
    );
    rejects(
        &mut world,
        player.clone(),
        WorkHour { citizen: applicant },
        CommandError::NotWorkingHours,
    );
    world.run_ticks(8);
    world
        .apply_command(player.clone(), WorkHour { citizen: applicant })
        .unwrap();
    rejects(
        &mut world,
        player.clone(),
        WorkHour { citizen: applicant },
        CommandError::AlreadyWorked,
    );
    let quit = QuitJob { citizen: applicant };
    world.apply_command(player.clone(), quit.clone()).unwrap();
    rejects(&mut world, player.clone(), quit, CommandError::NotEmployed);
    world.apply_command(player, apply).unwrap();
    system(&mut world, hire).unwrap();
    let layoff = LayOff {
        owner,
        business,
        employee: applicant,
    };
    system(&mut world, layoff.clone()).unwrap();
    rejects(
        &mut world,
        Issuer::System,
        layoff,
        CommandError::NotEmployed,
    );
    assert_eq!(world.business_view(business).unwrap().wage_arrears, 1_100);
    world.run_ticks(HOURS_PER_WEEK - 8);
    assert!(world
        .ledger()
        .transactions()
        .iter()
        .any(|tx| tx.reason == TxReason::Payroll && tx.amount == 1_100));
    assert!(world.events().iter().any(
        |event| matches!(event.kind, EventKind::LaidOff { citizen, .. } if citizen == applicant)
    ));
    world.verify_invariants().unwrap();
}

#[test]
fn founding_uses_liquid_household_assets_and_a_vacant_lease() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_nahrabad(9);
    let citizen = CitizenId(0);
    let found = |name: &str| FoundBusiness {
        citizen,
        kind: BusinessKind::PropertyDevelopment,
        name: name.into(),
    };
    rejects(&mut world, Issuer::Ai, found(""), CommandError::InvalidName);
    rejects(
        &mut world,
        Issuer::Ai,
        found("Reedwall Housing"),
        CommandError::Ledger(LedgerError::InsufficientFunds),
    );
    system(
        &mut world,
        GiveMoney {
            from: CitizenId(1),
            to: citizen,
            amount: 10_000,
        },
    )
    .unwrap();
    system(
        &mut world,
        DepositSavings {
            citizen,
            amount: 20_000,
        },
    )
    .unwrap();
    let Outcome::BusinessFounded(business) =
        system(&mut world, found("  Reedwall Housing  ")).unwrap()
    else {
        panic!("missing business ID")
    };
    let view = world.business_view(business).unwrap();
    assert_eq!(view.name, "Reedwall Housing");
    assert_eq!(view.cash, 45_000);
    assert!(view.premises.is_some());
    let household = world.household_view(HouseholdId(0)).unwrap();
    assert_eq!((household.checking, household.savings), (0, 5_000));
    for id in 1..8 {
        let founder = world
            .add_resident(Issuer::System, Controller::Ai, 50_000)
            .unwrap();
        assert_eq!(
            system(
                &mut world,
                FoundBusiness {
                    citizen: founder,
                    kind: BusinessKind::RetailStore,
                    name: format!("Shop {id}")
                }
            ),
            Ok(Outcome::BusinessFounded(BusinessId(10 + id)))
        );
    }
    rejects(
        &mut world,
        Issuer::System,
        found("No Room"),
        CommandError::NoPremises,
    );
    world.verify_invariants().unwrap();
}

#[test]
fn groceries_and_gifts_move_cash_meals_use_pantry_and_only_system_sets_tax() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_nahrabad(10);
    let citizen = CitizenId(0);
    let h = HouseholdId(0);
    for _ in 0..3 {
        system(&mut world, EatMeal { citizen }).unwrap();
    }
    assert_eq!(world.household_view(h).unwrap().pantry, 0);
    rejects(
        &mut world,
        Issuer::Ai,
        EatMeal { citizen },
        CommandError::EmptyPantry,
    );
    system(&mut world, BuyGroceries { citizen }).unwrap();
    assert_eq!(world.household_view(h).unwrap().checking, 40_000 - 720);
    assert_eq!(world.household_view(h).unwrap().pantry, 3);
    assert_eq!(world.business_view(BusinessId(0)).unwrap().inventory, 117);
    system(
        &mut world,
        GiveMoney {
            from: citizen,
            to: CitizenId(1),
            amount: 500,
        },
    )
    .unwrap();
    assert_eq!(
        world.household_view(HouseholdId(1)).unwrap().checking,
        40_500
    );
    rejects(
        &mut world,
        Issuer::Ai,
        GiveMoney {
            from: citizen,
            to: citizen,
            amount: 500,
        },
        CommandError::Ledger(LedgerError::SameAccount),
    );
    rejects(
        &mut world,
        Issuer::Ai,
        SetTaxRate {
            basis_points: 1_200,
        },
        CommandError::Unauthorized,
    );
    rejects(
        &mut world,
        Issuer::System,
        SetTaxRate {
            basis_points: 10_001,
        },
        CommandError::InvalidTaxRate,
    );
    system(
        &mut world,
        SetTaxRate {
            basis_points: 1_200,
        },
    )
    .unwrap();
    world.run_ticks(HOURS_PER_MONTH);
    assert_eq!(world.summary().tax_rate_basis_points, 1_200);
    assert!(world
        .ledger()
        .transactions()
        .iter()
        .any(|tx| tx.reason == TxReason::Tax && tx.to == MUNICIPALITY));
    assert!(
        world
            .business_view(BusinessId(1))
            .unwrap()
            .latest_statement
            .unwrap()
            .revenue
            > 0
    );
    let mut empty = EconomyWorld::seed_with_population(10, 0);
    let resident = empty
        .add_resident(Issuer::System, Controller::Ai, 40_000)
        .unwrap();
    assert_eq!(
        system(&mut empty, BuyGroceries { citizen: resident }),
        Err(CommandError::NoGroceries)
    );
    assert_eq!(empty.summary().shortage_units, 3);
}

#[test]
fn out_of_stock_player_order_counts_as_demand_without_posting_a_sale() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_with_population(18, 0);
    let citizen = world
        .add_resident(
            Issuer::System,
            Controller::Human {
                player_id: "shopper".into(),
                online: true,
                delegation: Delegation::default(),
            },
            50_000,
        )
        .unwrap();
    let player = Issuer::Player {
        player_id: "shopper".into(),
    };
    let Outcome::BusinessFounded(id) = world
        .apply_command(
            player.clone(),
            FoundBusiness {
                citizen,
                kind: BusinessKind::RetailStore,
                name: "Empty market".into(),
            },
        )
        .unwrap()
    else {
        panic!("missing business ID")
    };
    world
        .set_market_conditions(
            Issuer::System,
            MarketConditions {
                trade_demand_basis_points: 0,
                resource_supply_basis_points: 0,
            },
        )
        .unwrap();
    let initial = world.business_view(id).unwrap();
    assert_eq!(initial.inventory, 0);
    let household = world.household_view(HouseholdId(citizen.0)).unwrap();
    let journal_len = world.ledger().transactions().len();
    rejects(
        &mut world,
        Issuer::Ai,
        BuyGroceries { citizen },
        CommandError::Unauthorized,
    );
    assert_eq!(
        world.apply_command(player, BuyGroceries { citizen }),
        Err(CommandError::NoGroceries)
    );
    assert_eq!(world.summary().shortage_units, 3);
    assert_eq!(world.household_view(household.id).unwrap(), household);
    assert_eq!(world.business_view(id).unwrap(), initial);
    assert_eq!(world.ledger().transactions().len(), journal_len);
    world.run_ticks(HOURS_PER_WEEK);
    let updated = world.business_view(id).unwrap();
    assert!(updated.price > initial.price);
    assert!(updated.hourly_wage > initial.hourly_wage);
    assert_eq!(world.summary().shortage_units, 3);
}

#[test]
fn loans_and_deposits_preserve_cash_and_validate_collateral() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_nahrabad(11);
    let citizen = CitizenId(0);
    let household = HouseholdId(0);
    let supply = world.summary().money_supply;
    system(
        &mut world,
        DepositSavings {
            citizen,
            amount: 18_000,
        },
    )
    .unwrap();
    system(
        &mut world,
        WithdrawSavings {
            citizen,
            amount: 6_000,
        },
    )
    .unwrap();
    assert_eq!(world.household_view(household).unwrap().savings, 12_000);
    rejects(
        &mut world,
        Issuer::Ai,
        WithdrawSavings {
            citizen,
            amount: 12_001,
        },
        CommandError::Ledger(LedgerError::InsufficientFunds),
    );
    let property = world.household_view(household).unwrap().property.unwrap();
    let take = |borrower, amount, collateral| TakeLoan {
        citizen,
        borrower,
        amount,
        collateral,
    };
    rejects(
        &mut world,
        Issuer::Ai,
        take(Borrower::Household(HouseholdId(1)), 20_000, None),
        CommandError::Unauthorized,
    );
    rejects(
        &mut world,
        Issuer::Ai,
        take(
            Borrower::Household(household),
            20_000,
            Some(Collateral::Property(PropertyId(1))),
        ),
        CommandError::InvalidCollateral,
    );
    rejects(
        &mut world,
        Issuer::Ai,
        take(Borrower::Household(household), 1_000_000, None),
        CommandError::CreditDenied,
    );
    let loan = take(
        Borrower::Household(household),
        24_000,
        Some(Collateral::Property(property)),
    );
    assert_eq!(system(&mut world, loan.clone()), Ok(Outcome::LoanIssued(0)));
    rejects(
        &mut world,
        Issuer::Ai,
        loan,
        CommandError::InvalidCollateral,
    );
    let business = BusinessId(0);
    assert_eq!(
        system(
            &mut world,
            take(
                Borrower::Business(business),
                20_000,
                Some(Collateral::Equipment(business))
            )
        ),
        Ok(Outcome::LoanIssued(1))
    );
    assert_eq!(world.summary().money_supply, supply);
    rejects(
        &mut world,
        Issuer::Ai,
        RepayLoan {
            citizen,
            loan: 0,
            amount: 24_001,
        },
        CommandError::InvalidAmount,
    );
    rejects(
        &mut world,
        Issuer::Ai,
        RepayLoan {
            citizen,
            loan: 5,
            amount: 1,
        },
        CommandError::UnknownLoan,
    );
    system(
        &mut world,
        RepayLoan {
            citizen,
            loan: 0,
            amount: 4_000,
        },
    )
    .unwrap();
    assert_eq!(world.household_view(household).unwrap().debt, 20_000);
    world.run_ticks(HOURS_PER_MONTH);
    assert_eq!(world.household_view(household).unwrap().savings, 12_020);
    assert_eq!(
        world.loans()[0].outstanding(),
        20_133,
        "interest accrues, but this month's installment is already paid"
    );
    world.verify_invariants().unwrap();
}

#[test]
fn month_end_collects_only_unpaid_installment_and_resets_credit() {
    use EconomyCommand::*;
    let mut world = EconomyWorld::seed_nahrabad(14);
    let citizen = CitizenId(0);
    system(
        &mut world,
        TakeLoan {
            citizen,
            borrower: Borrower::Household(HouseholdId(0)),
            amount: 24_000,
            collateral: None,
        },
    )
    .unwrap();
    for amount in [250, 500] {
        system(
            &mut world,
            RepayLoan {
                citizen,
                loan: 0,
                amount,
            },
        )
        .unwrap();
    }
    world.run_ticks(HOURS_PER_MONTH);
    let repayments_at = |world: &EconomyWorld, tick| {
        world
            .ledger()
            .transactions()
            .iter()
            .filter(|tx| tx.tick == Tick(tick) && tx.reason == TxReason::LoanRepayment)
            .map(|tx| tx.amount)
            .collect::<Vec<_>>()
    };
    assert_eq!(repayments_at(&world, HOURS_PER_MONTH), [1_250]);
    system(
        &mut world,
        RepayLoan {
            citizen,
            loan: 0,
            amount: 3_000,
        },
    )
    .unwrap();
    world.run_ticks(HOURS_PER_MONTH);
    assert!(repayments_at(&world, 2 * HOURS_PER_MONTH).is_empty());
    world.run_ticks(HOURS_PER_MONTH);
    assert_eq!(repayments_at(&world, 3 * HOURS_PER_MONTH), [2_000]);
    assert_eq!(world.loans()[0].delinquent_months, 0);
}
