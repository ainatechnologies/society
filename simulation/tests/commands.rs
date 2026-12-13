mod common;
use society_sim::citizens::{Activity, Ambition, Location, Sex};
use society_sim::commands::{apply, Command, CommandError, Issuer, Outcome};
use society_sim::economy::{labor, BusinessKind};
use society_sim::ids::{BusinessId, CitizenId, HouseholdId};
use society_sim::persistence::state_hash;
use society_sim::{invariants, World};

fn player(id: &str) -> Issuer {
    Issuer::Player {
        player_id: id.into(),
    }
}

fn create(w: &mut World, id: &str) -> CitizenId {
    let cmd = Command::CreateCharacter {
        player_id: id.into(),
        given_name: "Ayesha".into(),
        family_name: "Daryai".into(),
        sex: Sex::Female,
        age_years: 24,
        ambition: Ambition::Wealth,
    };
    match apply(w, &player(id), cmd).unwrap() {
        Outcome::CharacterCreated { citizen, .. } => citizen,
        o => panic!("unexpected {o:?}"),
    }
}

#[test]
fn players_act_only_as_their_own_citizen() {
    let mut w = common::world(1, 200);
    let me = create(&mut w, "p1");
    let ai = CitizenId(0);
    assert_eq!(
        apply(&mut w, &player("p2"), Command::QuitJob { citizen: me }),
        Err(CommandError::NotAuthorized)
    );
    assert_eq!(
        apply(&mut w, &player("p1"), Command::QuitJob { citizen: ai }),
        Err(CommandError::NotAuthorized)
    );
    assert_eq!(
        apply(&mut w, &Issuer::Ai, Command::QuitJob { citizen: me }),
        Err(CommandError::NotAuthorized)
    );
    assert_eq!(
        apply(&mut w, &player("p1"), Command::QuitJob { citizen: me }),
        Err(CommandError::NotEmployed)
    );
    let bad = Command::CreateCharacter {
        player_id: "p3".into(),
        given_name: " ".into(),
        family_name: "X".into(),
        sex: Sex::Male,
        age_years: 30,
        ambition: Ambition::Family,
    };
    assert!(matches!(
        apply(&mut w, &player("p3"), bad),
        Err(CommandError::InvalidArgument(_))
    ));
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn rejected_commands_change_nothing() {
    let mut w = common::world(2, 200);
    let me = create(&mut w, "p1");
    let before = state_hash(&w);
    let other = CitizenId(1);
    assert_eq!(
        apply(
            &mut w,
            &player("p1"),
            Command::GiveMoney {
                from: me,
                to: other,
                amount: i64::MAX / 2
            }
        ),
        Err(CommandError::InsufficientFunds)
    );
    assert!(apply(
        &mut w,
        &player("p1"),
        Command::GiveMoney {
            from: me,
            to: other,
            amount: -5
        }
    )
    .is_err());
    let biz = w.businesses.iter().find(|b| b.owner.is_some()).unwrap().id;
    assert_eq!(
        apply(
            &mut w,
            &player("p1"),
            Command::LayOff {
                owner: me,
                business: biz,
                employee: other
            }
        ),
        Err(CommandError::NotOwner)
    );
    assert_eq!(state_hash(&w), before);
}

#[test]
fn gift_moves_money_and_feelings() {
    let mut w = common::world(3, 200);
    let me = create(&mut w, "p1");
    let other = CitizenId(5);
    let (mine, theirs) = (w.citizen_cash(me), w.citizen_cash(other));
    apply(
        &mut w,
        &player("p1"),
        Command::GiveMoney {
            from: me,
            to: other,
            amount: 1000,
        },
    )
    .unwrap();
    assert_eq!(w.citizen_cash(me), mine - 1000);
    assert_eq!(w.citizen_cash(other), theirs + 1000);
    assert!(w.social.affection(other, me) > 0.0);
    assert!(w.citizen(other).memories.iter().any(|m| matches!(
        w.events.get(m.event).unwrap().kind,
        society_sim::narratives::events::EventKind::Gift { .. }
    )));
}

#[test]
fn player_founds_hires_and_lays_off() {
    let mut w = common::world(4, 300);
    let me = create(&mut w, "p1");
    let acct = w.households[w.citizen(me).household.idx()].account;
    w.ledger
        .transfer(
            w.tick,
            society_sim::economy::ledger::EXTERNAL,
            acct,
            society_sim::sikka(20_000),
            society_sim::economy::TxReason::ExternalGrant,
        )
        .unwrap();
    let biz = match apply(
        &mut w,
        &player("p1"),
        Command::FoundBusiness {
            citizen: me,
            kind: society_sim::economy::BusinessKind::Cafe,
            name: "Ayesha's Chai".into(),
        },
    )
    .unwrap()
    {
        Outcome::BusinessFounded { business } => business,
        o => panic!("{o:?}"),
    };
    let worker = w
        .citizens
        .iter()
        .find(|c| c.is_ai() && c.employment.is_none() && c.is_working_age(w.tick))
        .unwrap()
        .id;
    assert_eq!(
        apply(
            &mut w,
            &player("p1"),
            Command::Hire {
                owner: me,
                business: biz,
                applicant: worker
            }
        ),
        Err(CommandError::NotApplicant)
    );
    apply(
        &mut w,
        &Issuer::Ai,
        Command::ApplyForJob {
            citizen: worker,
            business: biz,
        },
    )
    .unwrap();
    apply(
        &mut w,
        &player("p1"),
        Command::Hire {
            owner: me,
            business: biz,
            applicant: worker,
        },
    )
    .unwrap();
    assert_eq!(w.citizen(worker).employer(), Some(biz));
    apply(
        &mut w,
        &player("p1"),
        Command::LayOff {
            owner: me,
            business: biz,
            employee: worker,
        },
    )
    .unwrap();
    assert_eq!(w.citizen(worker).employer(), None);
    assert!(
        w.social.trust(worker, me) < 0.0,
        "being laid off should cost trust"
    );
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn online_players_are_not_moved_offline_ones_follow_delegation() {
    let mut w = common::world(5, 300);
    let me = create(&mut w, "p1");
    let biz = w
        .businesses
        .iter()
        .find(|b| b.owner.is_some() && b.kind == society_sim::economy::BusinessKind::Farm)
        .unwrap()
        .id;
    w.businesses[biz.idx()].openings = 1;
    labor::hire(&mut w, me, biz);
    w.citizens[me.idx()].activity = Activity::Leisure;
    // Monday 08:00, farm open: an online player is not pulled to work.
    w.run_hours(8);
    w.run_hours(1);
    assert_eq!(w.citizen(me).activity, Activity::Leisure);
    apply(
        &mut w,
        &player("p1"),
        Command::SetPresence {
            citizen: me,
            online: false,
        },
    )
    .unwrap();
    w.run_hours(1);
    assert_eq!(w.citizen(me).activity, Activity::Working);
}

#[test]
fn online_players_can_move_and_talk() {
    let mut w = common::world(6, 200);
    let p1 = create(&mut w, "p1");
    let p2 = create(&mut w, "p2");

    // Separate households: Talk is rejected until they meet.
    assert!(matches!(
        apply(
            &mut w,
            &player("p1"),
            Command::Talk {
                citizen: p1,
                target: p2,
            },
        ),
        Err(CommandError::Unavailable(_))
    ));

    // Invalid targets and unauthorized callers are rejected without changing state.
    let before = state_hash(&w);
    assert_eq!(
        apply(
            &mut w,
            &player("p2"),
            Command::Move {
                citizen: p1,
                location: Location::Square,
            },
        ),
        Err(CommandError::NotAuthorized)
    );
    assert!(matches!(
        apply(
            &mut w,
            &player("p1"),
            Command::Move {
                citizen: p1,
                location: Location::Home(HouseholdId(999_999)),
            },
        ),
        Err(CommandError::InvalidArgument(_))
    ));
    assert_eq!(
        apply(
            &mut w,
            &player("p1"),
            Command::Move {
                citizen: p1,
                location: Location::Business(BusinessId(999_999)),
            },
        ),
        Err(CommandError::UnknownBusiness(BusinessId(999_999)))
    );
    assert_eq!(state_hash(&w), before);

    // Put p2 to sleep to verify Move also wakes a sleeping citizen.
    w.citizens[p2.idx()].activity = Activity::Sleeping;
    apply(
        &mut w,
        &player("p1"),
        Command::Move {
            citizen: p1,
            location: Location::Square,
        },
    )
    .unwrap();
    apply(
        &mut w,
        &player("p2"),
        Command::Move {
            citizen: p2,
            location: Location::Square,
        },
    )
    .unwrap();
    assert_eq!(w.citizen(p1).location, Location::Square);
    assert_eq!(w.citizen(p2).location, Location::Square);
    assert_eq!(w.citizen(p2).activity, Activity::Leisure);

    assert!(matches!(
        apply(
            &mut w,
            &player("p1"),
            Command::Talk {
                citizen: p1,
                target: p2,
            },
        ),
        Ok(Outcome::Talked { .. })
    ));

    let biz = w.businesses.iter().find(|b| b.is_operating()).unwrap().id;
    apply(
        &mut w,
        &player("p1"),
        Command::Move {
            citizen: p1,
            location: Location::Business(biz),
        },
    )
    .unwrap();
    assert_eq!(w.citizen(p1).location, Location::Business(biz));
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn online_player_can_work_shift_and_earn_wages() {
    let mut w = common::world(7, 300);
    let me = create(&mut w, "p1");

    // Unemployed citizen cannot work a shift.
    assert_eq!(
        apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }),
        Err(CommandError::NotEmployed)
    );

    let biz = w
        .businesses
        .iter()
        .find(|b| b.owner.is_some() && b.kind == BusinessKind::Farm)
        .unwrap()
        .id;
    w.businesses[biz.idx()].openings = 1;
    labor::hire(&mut w, me, biz);

    // At 00:00 the farm (06:00..14:00) is closed.
    let before_closed = state_hash(&w);
    assert!(matches!(
        apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }),
        Err(CommandError::Unavailable(_))
    ));
    assert_eq!(state_hash(&w), before_closed);

    // Advance to Monday 08:00 (farm open).
    w.run_hours(8);
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        0
    );

    apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }).unwrap();
    let emp = w.citizen(me).employment.as_ref().unwrap();
    assert_eq!(emp.hours_this_week, 1);
    assert_eq!(w.citizen(me).stats.last_worked, Some((w.tick, biz)));
    assert_eq!(w.citizen(me).activity, Activity::Working);
    assert_eq!(w.citizen(me).location, Location::Business(biz));

    // Cannot work twice in the same tick.
    let after_first = state_hash(&w);
    assert!(matches!(
        apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }),
        Err(CommandError::Unavailable(_))
    ));
    assert_eq!(state_hash(&w), after_first);

    // Going offline before the current hour ticks must not double-log the same hour.
    apply(
        &mut w,
        &player("p1"),
        Command::SetPresence {
            citizen: me,
            online: false,
        },
    )
    .unwrap();
    w.run_hours(1);
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        1
    );

    // Back online for the next hour: can log another shift without inheriting last hour's on_shift.
    apply(
        &mut w,
        &player("p1"),
        Command::SetPresence {
            citizen: me,
            online: true,
        },
    )
    .unwrap();
    w.businesses[biz.idx()].stats.on_shift = 5;
    apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }).unwrap();
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        2
    );
    assert_eq!(
        w.businesses[biz.idx()].stats.on_shift,
        1,
        "WorkShift in a new hour must reset stale on_shift from the previous hour"
    );

    // Staying online past exhaustion does not soft-lock manual WorkShift (no rest command yet).
    w.run_hours(1);
    w.citizens[me.idx()].needs.energy = 1.0;
    apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }).unwrap();
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        3
    );

    // Changing jobs in the same tick must not allow a second paid WorkShift in that tick.
    let other_biz = w
        .businesses
        .iter()
        .find(|b| b.id != biz && b.is_operating() && b.is_open_at(w.tick))
        .unwrap()
        .id;
    apply(&mut w, &player("p1"), Command::QuitJob { citizen: me }).unwrap();
    w.businesses[other_biz.idx()].openings = 1;
    labor::hire(&mut w, me, other_biz);
    let before_dup = state_hash(&w);
    assert!(matches!(
        apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }),
        Err(CommandError::Unavailable(_))
    ));
    assert_eq!(state_hash(&w), before_dup);

    // Logging the 54th weekly hour and disconnecting before step() still restores on_shift.
    w.run_hours(1);
    let cap_biz = w.businesses.iter().find(|b| b.id == other_biz).unwrap().id;
    w.citizens[me.idx()]
        .employment
        .as_mut()
        .unwrap()
        .hours_this_week = 53;
    // Cap other workers' weekly hours so on_shift reflects only this player.
    let others: Vec<_> = w.businesses[cap_biz.idx()]
        .employees
        .iter()
        .copied()
        .chain(w.businesses[cap_biz.idx()].owner)
        .filter(|&c| c != me)
        .collect();
    for c in others {
        if let Some(emp) = w.citizens[c.idx()].employment.as_mut() {
            emp.hours_this_week = 54;
        }
    }
    apply(&mut w, &player("p1"), Command::WorkShift { citizen: me }).unwrap();
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        54
    );
    apply(
        &mut w,
        &player("p1"),
        Command::SetPresence {
            citizen: me,
            online: false,
        },
    )
    .unwrap();
    w.step();
    assert_eq!(
        w.businesses[cap_biz.idx()].stats.on_shift,
        1,
        "disconnecting after logging the 54th weekly hour must keep the completed shift on_shift"
    );
    assert_eq!(
        w.citizen(me).employment.as_ref().unwrap().hours_this_week,
        54
    );

    // Weekly payroll pays the connected player for the hours worked.
    let wages_before = w.citizen(me).stats.wages_earned;
    w.run_days(7);
    assert!(
        w.citizen(me).stats.wages_earned > wages_before,
        "online player should receive weekly wages for worked shifts"
    );
    assert!(invariants::check(&w).is_empty());
}

#[test]
fn rejected_purchases_leave_demand_counters_unchanged() {
    let mut w = common::world(8, 300);
    let me = create(&mut w, "p1");
    let hh = w.citizen(me).household;

    // Advance to Monday 10:00 so both Grocers (8..20) and Cafes (10..23) are open.
    w.run_hours(10);
    w.households[hh.idx()].food = 0;

    // Give every operating grocer and cafe stock and 1 staff on shift, but saturate their counters.
    let tick = w.tick.0;
    for b in &mut w.businesses {
        if b.is_operating() && matches!(b.kind, BusinessKind::Grocer | BusinessKind::Cafe) {
            b.inventory = 50;
            b.stats.on_shift = 1;
            b.stats.served_hour = tick;
            b.stats.served_this_hour = b.kind.service_per_staff_hour();
        }
    }

    let before = state_hash(&w);
    assert!(matches!(
        apply(&mut w, &player("p1"), Command::BuyGroceries { citizen: me }),
        Err(CommandError::Unavailable(_))
    ));
    assert_eq!(
        state_hash(&w),
        before,
        "rejected BuyGroceries must not mutate demand counters or grocery_trips"
    );

    assert!(matches!(
        apply(&mut w, &player("p1"), Command::EatMeal { citizen: me }),
        Err(CommandError::Unavailable(_))
    ));
    assert_eq!(
        state_hash(&w),
        before,
        "rejected EatMeal must not mutate cafe demand counters"
    );

    // When a second grocer has capacity, the purchase succeeds and the busy cheaper grocer records a turn-away.
    let grocers: Vec<BusinessId> = w
        .businesses
        .iter()
        .filter(|b| b.is_operating() && b.kind == BusinessKind::Grocer)
        .map(|b| b.id)
        .collect();
    if grocers.len() >= 2 {
        let busy = grocers[0];
        let free = grocers[1];
        w.businesses[busy.idx()].price = 100;
        w.businesses[free.idx()].price = 500;
        w.businesses[free.idx()].stats.served_this_hour = 0;
        let busy_turned_before = w.businesses[busy.idx()].stats.turned_away_week;

        let outcome = apply(&mut w, &player("p1"), Command::BuyGroceries { citizen: me }).unwrap();
        assert!(matches!(outcome, Outcome::BoughtFood { units } if units > 0));
        assert_eq!(
            w.businesses[busy.idx()].stats.turned_away_week,
            busy_turned_before + 1
        );
    }
    assert!(invariants::check(&w).is_empty());
}
