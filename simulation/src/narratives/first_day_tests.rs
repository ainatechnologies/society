use super::first_day::{Choice, FirstDayCast, Stage};
use crate::citizens::population::{Exit, ExitKind};
use crate::citizens::{Activity, Ambition, Location, Sex};
use crate::commands::{apply, Command, CommandError, Issuer, Outcome};
use crate::economy::BusinessKind;
use crate::ids::CitizenId;
use crate::narratives::events::{EventKind, Visibility};
use crate::narratives::memory::KnowledgeSource;
use crate::persistence::{load_str, save_string, state_hash};
use crate::{generator, views, SimConfig, World};

fn scenario() -> (World, Issuer, CitizenId, FirstDayCast) {
    let mut world = generator::generate(SimConfig::new(19, 100));
    world.run_hours(8);
    let issuer = Issuer::Player {
        player_id: "first-day".into(),
    };
    let Outcome::CharacterCreated {
        citizen: player, ..
    } = apply(
        &mut world,
        &issuer,
        Command::CreateCharacter {
            player_id: "first-day".into(),
            given_name: "Ayesha".into(),
            family_name: "Daryai".into(),
            sex: Sex::Female,
            age_years: 24,
            ambition: Ambition::Family,
        },
    )
    .unwrap()
    else {
        panic!("player not created");
    };
    let (cafe, cafe_owner, print_shop, printer) = world
        .businesses
        .iter()
        .filter(|b| b.kind == BusinessKind::Cafe && b.is_operating())
        .filter_map(|cafe| Some((cafe, cafe.owner?)))
        .find_map(|(cafe, owner)| {
            world
                .businesses
                .iter()
                .filter(|b| b.kind == BusinessKind::Workshop && b.is_operating())
                .find_map(|shop| {
                    shop.owner
                        .filter(|&printer| printer != owner)
                        .map(|printer| (cafe.id, owner, shop.id, printer))
                })
        })
        .expect("scenario needs separately owned cafe and workshop");
    let mut actors = world
        .citizens
        .iter()
        .map(|c| c.id)
        .filter(|&c| ![player, cafe_owner, printer].contains(&c));
    let cast = FirstDayCast {
        family: actors.next().unwrap(),
        neighbour: actors.next().unwrap(),
        cafe_owner,
        printer,
        cafe,
        print_shop,
    };
    world.start_first_day(player, cast).unwrap();
    (world, issuer, player, cast)
}

fn place(world: &mut World, location: Location, actors: &[CitizenId]) {
    for actor in actors {
        let citizen = &mut world.citizens[actor.idx()];
        citizen.location = location;
        citizen.activity = Activity::Socializing;
    }
}

#[test]
fn archived_cast_member_cannot_take_part_in_dialogue() {
    let (mut world, issuer, player, cast) = scenario();
    place(&mut world, Location::Square, &[player, cast.neighbour]);
    assert!(world
        .talk_first_day(&issuer, player, cast.neighbour)
        .is_ok());
    world.citizens[cast.neighbour.idx()].population.exit = Some(Exit {
        at: world.tick,
        kind: ExitKind::Death,
    });
    assert!(matches!(
        world.talk_first_day(&issuer, player, cast.neighbour),
        Err(CommandError::Unavailable(_))
    ));
}

#[test]
fn dialogue_and_pickup_use_world_location_authority_and_persist_consequences() {
    let (mut world, issuer, player, cast) = scenario();
    let home = Location::Home(world.citizen(player).household);
    place(&mut world, home, &[player, cast.family]);
    let home_line = world
        .talk_first_day(&issuer, player, cast.family)
        .unwrap()
        .line
        .unwrap();
    assert!(matches!(home_line.id.as_str(), "home_bus" | "home_tea"));

    place(
        &mut world,
        Location::Business(cast.cafe),
        &[cast.cafe_owner],
    );
    assert!(world
        .talk_first_day(&issuer, player, cast.cafe_owner)
        .is_err());
    place(&mut world, Location::Business(cast.cafe), &[player]);
    let before = state_hash(&world);
    assert_eq!(
        world.choose_first_day(&Issuer::Ai, player, cast.cafe_owner, Choice::PromisePickup),
        Err(CommandError::NotAuthorized),
    );
    assert_eq!(state_hash(&world), before);
    let offer = world
        .talk_first_day(&issuer, player, cast.cafe_owner)
        .unwrap();
    assert_eq!(offer.line.unwrap().id, "cafe_offer");
    assert_eq!(
        offer.choices,
        [Choice::PromisePickup, Choice::DeclinePickup]
    );
    world
        .choose_first_day(&issuer, player, cast.cafe_owner, Choice::PromisePickup)
        .unwrap();

    place(
        &mut world,
        Location::Business(cast.print_shop),
        &[player, cast.printer],
    );
    world
        .choose_first_day(&issuer, player, cast.printer, Choice::CollectMenus)
        .unwrap();
    world = load_str(&save_string(&world).unwrap()).unwrap();
    place(
        &mut world,
        Location::Business(cast.cafe),
        &[player, cast.cafe_owner],
    );
    world
        .choose_first_day(&issuer, player, cast.cafe_owner, Choice::DeliverMenus)
        .unwrap();
    world = load_str(&save_string(&world).unwrap()).unwrap();
    assert_eq!(world.first_day_stage(player), Some(Stage::Delivered));
    assert_eq!(world.social.trust(cast.cafe_owner, player), 0.2);
    let response = world
        .talk_first_day(&issuer, player, cast.cafe_owner)
        .unwrap();
    assert_eq!(response.line.unwrap().id, "cafe_future_work");
    assert!(response.choices.is_empty());
}

#[test]
fn world_resolves_a_promise_offline_and_continues_identically_after_restore() {
    let (mut world, issuer, player, cast) = scenario();
    place(
        &mut world,
        Location::Business(cast.cafe),
        &[player, cast.cafe_owner],
    );
    world
        .choose_first_day(&issuer, player, cast.cafe_owner, Choice::PromisePickup)
        .unwrap();
    apply(
        &mut world,
        &issuer,
        Command::SetPresence {
            citizen: player,
            online: false,
        },
    )
    .unwrap();
    assert!(world
        .talk_first_day(&issuer, player, cast.cafe_owner)
        .is_err());
    let mut restored = load_str(&save_string(&world).unwrap()).unwrap();
    world.run_hours(6);
    restored.run_hours(6);
    assert_eq!(state_hash(&world), state_hash(&restored));
    assert_eq!(restored.first_day_stage(player), Some(Stage::Missed));
    assert!(restored.social.trust(cast.cafe_owner, player) < 0.0);

    apply(
        &mut restored,
        &issuer,
        Command::SetPresence {
            citizen: player,
            online: true,
        },
    )
    .unwrap();
    place(
        &mut restored,
        Location::Business(cast.cafe),
        &[player, cast.cafe_owner],
    );
    let response = restored
        .talk_first_day(&issuer, player, cast.cafe_owner)
        .unwrap();
    assert_eq!(response.line.unwrap().id, "cafe_missed");
    assert!(response.choices.is_empty());
}

#[test]
fn world_event_dialogue_requires_the_speakers_memory_and_respects_visibility() {
    let (mut world, issuer, player, cast) = scenario();
    place(&mut world, Location::Square, &[player, cast.neighbour]);
    let dialogue = |world: &mut World| {
        world
            .talk_first_day(&issuer, player, cast.neighbour)
            .unwrap()
            .line
            .unwrap()
    };
    assert_eq!(dialogue(&mut world).id, "lane_greeting");
    assert_eq!(world.first_day_heard_news(&issuer, player).unwrap(), None);
    let closed = |owner| EventKind::BusinessClosed {
        business: cast.print_shop,
        owner: Some(owner),
        reason: "test event".into(),
    };
    let unwitnessed = world.record_event(closed(cast.printer), Visibility::Public, 0.8);
    let private = world.record_event(closed(cast.neighbour), Visibility::Participants, 0.8);
    assert_eq!(dialogue(&mut world).id, "lane_greeting");
    assert_eq!(world.first_day_heard_news(&issuer, player).unwrap(), None);
    let shared = world.record_event(closed(cast.neighbour), Visibility::Public, 0.8);
    assert!(!world.citizen(player).knows_event(shared));
    let line = dialogue(&mut world);
    assert_eq!(line.id, "lane_business_closed");
    let world = load_str(&save_string(&world).unwrap()).unwrap();
    let news = world
        .first_day_heard_news(&issuer, player)
        .unwrap()
        .unwrap();
    assert_eq!(news.source, KnowledgeSource::ToldBy(cast.neighbour));
    assert_eq!(news.text, line.text);
    assert!(!news
        .text
        .contains(&world.businesses[cast.print_shop.idx()].name));
    assert!(!news.text.contains("test event"));
    let known = views::citizen(&world, player, true)
        .unwrap()
        .known_events
        .unwrap();
    assert!(!known.iter().any(
        |event| [unwitnessed, private, shared].contains(&event.event)
            || event
                .text
                .contains(&world.businesses[cast.print_shop.idx()].name)
            || event.text.contains("test event")
    ));
    assert_eq!(
        world.first_day_heard_news(&Issuer::Ai, player),
        Err(CommandError::NotAuthorized)
    );
}
