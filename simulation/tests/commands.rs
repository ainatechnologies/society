mod common;
use society_sim::citizens::{Activity, Ambition, Sex};
use society_sim::commands::{apply, Command, CommandError, Issuer, Outcome};
use society_sim::economy::labor;
use society_sim::ids::CitizenId;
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
