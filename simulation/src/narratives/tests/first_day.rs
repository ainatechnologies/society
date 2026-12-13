use rand_chacha::ChaCha8Rng;
use rand_core::SeedableRng;
use society_narratives::{
    Cast, Choice, CitizenId, Content, DialogueContext, Narrative, NarrativeEvent, Relationship,
    Source, Stage, Tick, Visibility,
};

const PLAYER: CitizenId = CitizenId(5);
const STRANGER: CitizenId = CitizenId(6);
const CAST: Cast = Cast {
    family: CitizenId(1),
    neighbour: CitizenId(2),
    cafe_owner: CitizenId(3),
    printer: CitizenId(4),
};
const HOME: DialogueContext<'static> = context(CAST.family, "home");
const CAFE: DialogueContext<'static> = context(CAST.cafe_owner, "sun_cafe");
const SHOP: DialogueContext<'static> = context(CAST.printer, "commercial_print_shop");
const LANE: DialogueContext<'static> = context(CAST.neighbour, "residential_lane");

const fn context(speaker: CitizenId, location: &str) -> DialogueContext<'_> {
    DialogueContext {
        speaker,
        listener: PLAYER,
        location,
    }
}

fn story() -> Narrative {
    Narrative::first_day(PLAYER, CAST, Tick(8))
}

fn line<'a>(story: &mut Narrative, content: &'a Content, context: DialogueContext<'_>) -> &'a str {
    story
        .dialogue(content, context, &mut ChaCha8Rng::seed_from_u64(42))
        .unwrap()
        .id()
}

fn reload(story: &Narrative) -> Narrative {
    serde_json::from_str(&serde_json::to_string(story).unwrap()).unwrap()
}

#[test]
fn delivers_after_visiting_the_print_shop_and_earns_a_work_lead() {
    let content = Content::first_day().unwrap();
    let mut state = story();
    assert_eq!(line(&mut state, &content, CAFE), "cafe_offer");
    assert_eq!(line(&mut state, &content, SHOP), "shop_work");
    assert!(!state.choose(SHOP, Choice::PromisePickup));
    assert!(!state.choose(
        DialogueContext {
            listener: STRANGER,
            ..CAFE
        },
        Choice::PromisePickup
    ));
    assert!(state.choose(CAFE, Choice::PromisePickup));
    assert_eq!(line(&mut state, &content, CAFE), "cafe_waiting");
    assert_eq!(line(&mut state, &content, SHOP), "shop_pickup");
    assert!(!state.choose(CAFE, Choice::DeliverMenus));
    assert!(state.choose(SHOP, Choice::CollectMenus));
    state = reload(&state);
    assert_eq!(line(&mut state, &content, CAFE), "cafe_handoff");
    assert!(state.choose(CAFE, Choice::DeliverMenus));
    state = reload(&state);
    assert_eq!(state.stage(), Stage::Delivered);
    assert_eq!(
        state.relationship(CAST.cafe_owner, PLAYER),
        Relationship {
            warmth: 0,
            trust: 2,
            professional_respect: 1,
        }
    );
    assert_eq!(line(&mut state, &content, CAFE), "cafe_future_work");
    assert_eq!(
        state.knowledge(PLAYER, "first_day.menus_delivered"),
        Some(&Source::Experienced)
    );
    assert!(state.apply(NarrativeEvent::AdvanceTo(Tick(40))));
    assert_eq!(state.stage(), Stage::Delivered);
}

#[test]
fn declining_is_respected_and_does_not_become_a_broken_promise() {
    let content = Content::first_day().unwrap();
    let mut state = story();
    assert!(state.choose(CAFE, Choice::DeclinePickup));
    state = reload(&state);
    assert!(state.apply(NarrativeEvent::AdvanceTo(Tick(20))));
    assert_eq!(state.stage(), Stage::Declined);
    assert_eq!(state.relationship(CAST.cafe_owner, PLAYER).trust, 1);
    assert_eq!(line(&mut state, &content, CAFE), "cafe_declined");
    assert!(state.choices(CAFE).is_empty());
}

#[test]
fn unclaimed_and_promised_work_resolve_offline_at_the_deadline() {
    let content = Content::first_day().unwrap();
    for (promised, collected, stage, trust, id, fact) in [
        (
            false,
            false,
            Stage::Reassigned,
            0,
            "cafe_reassigned",
            "first_day.menus_reassigned",
        ),
        (
            true,
            false,
            Stage::Missed,
            -2,
            "cafe_missed",
            "first_day.menus_missed",
        ),
        (
            true,
            true,
            Stage::Missed,
            -2,
            "cafe_missed_collected",
            "first_day.menus_missed",
        ),
    ] {
        let mut state = story();
        if promised {
            assert!(state.choose(CAFE, Choice::PromisePickup));
        }
        if collected {
            assert!(state.choose(SHOP, Choice::CollectMenus));
        }
        state = reload(&state);
        assert!(state.apply(NarrativeEvent::AdvanceTo(Tick(14))));
        assert!(state.apply(NarrativeEvent::AdvanceTo(Tick(48))));
        assert!(!state.apply(NarrativeEvent::AdvanceTo(Tick(13))));
        assert_eq!(state.stage(), stage);
        assert!(state.choices(CAFE).is_empty());
        assert_eq!(state.relationship(CAST.cafe_owner, PLAYER).trust, trust);
        assert_eq!(state.knowledge(PLAYER, fact), None);
        assert_eq!(
            line(
                &mut state,
                &content,
                DialogueContext {
                    listener: STRANGER,
                    ..CAFE
                }
            ),
            "cafe_greeting"
        );
        assert_eq!(state.knowledge(STRANGER, fact), None);
        assert_eq!(line(&mut state, &content, CAFE), id);
        if collected {
            let response = state
                .dialogue(&content, CAFE, &mut ChaCha8Rng::seed_from_u64(42))
                .unwrap();
            assert!(response.text().contains("I’ve asked Navid for a spare set"));
            assert!(!state.choose(CAFE, Choice::DeliverMenus));
            assert_eq!(state.stage(), Stage::Missed);
        }
        assert_eq!(
            reload(&state).knowledge(PLAYER, fact),
            Some(&Source::ToldBy(CAST.cafe_owner))
        );
    }
}

#[test]
fn dialogue_requires_independent_relationship_dimensions_and_place() {
    let content = Content::first_day().unwrap();
    let mut state = story();
    for (warmth, trust, expected) in [
        (3, 0, "lane_greeting"),
        (1, 9, "lane_greeting"),
        (2, 1, "lane_warm"),
    ] {
        assert!(state.apply(NarrativeEvent::SetRelationship {
            speaker: CAST.neighbour,
            listener: PLAYER,
            relationship: Relationship {
                warmth,
                trust,
                professional_respect: 0
            },
        }));
        assert_eq!(line(&mut state, &content, LANE), expected);
        assert!(state
            .dialogue(
                &content,
                context(CAST.neighbour, "home"),
                &mut ChaCha8Rng::seed_from_u64(42)
            )
            .is_none());
    }
}

#[test]
fn knowledge_gates_depend_on_source_and_audience() {
    let content = Content::first_day().unwrap();
    for visibility in [Visibility::Public, Visibility::Household] {
        let mut state = story();
        let fact = "market_bus_detour";
        assert!(state.apply(NarrativeEvent::RecordFact {
            fact: fact.into(),
            visibility
        }));
        assert_eq!(line(&mut state, &content, LANE), "lane_greeting");
        let learn = |state: &mut Narrative, citizen, source| {
            state.apply(NarrativeEvent::LearnFact {
                citizen,
                fact: fact.into(),
                source,
            })
        };
        assert!(learn(&mut state, CAST.neighbour, Source::Rumour));
        if visibility == Visibility::Public {
            assert_eq!(line(&mut state, &content, LANE), "lane_detour_rumour");
        } else {
            assert_eq!(line(&mut state, &content, LANE), "lane_greeting");
            assert!(learn(&mut state, PLAYER, Source::Rumour));
        }
        assert!(learn(&mut state, CAST.family, Source::Experienced));
        assert!(learn(
            &mut state,
            CAST.neighbour,
            Source::ToldBy(CAST.family)
        ));
        if visibility != Visibility::Public {
            assert_eq!(line(&mut state, &content, LANE), "lane_greeting");
            assert!(learn(&mut state, PLAYER, Source::ToldBy(CAST.family)));
        }
        assert_eq!(line(&mut state, &content, LANE), "lane_detour_told_by");
        assert!(learn(&mut state, CAST.neighbour, Source::Experienced));
        assert_eq!(line(&mut state, &content, LANE), "lane_detour_experienced");
    }
}

#[test]
fn same_seed_and_save_reload_reproduce_dialogue_and_respect_the_hour() {
    let content = Content::first_day().unwrap();
    let mut uninterrupted = (story(), ChaCha8Rng::seed_from_u64(42));
    let mut restored = (story(), ChaCha8Rng::seed_from_u64(42));
    let mut morning_lines = Vec::new();
    for turn in 0..16 {
        if turn == 8 {
            restored = serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
        }
        let expected = uninterrupted
            .0
            .dialogue(&content, HOME, &mut uninterrupted.1)
            .unwrap()
            .id();
        let actual = restored
            .0
            .dialogue(&content, HOME, &mut restored.1)
            .unwrap()
            .id();
        assert_eq!(expected, actual);
        morning_lines.push(actual);
    }
    assert!(morning_lines.contains(&"home_bus"));
    assert!(morning_lines.contains(&"home_tea"));
    assert_eq!(restored, uninterrupted);
    assert!(restored.0.apply(NarrativeEvent::AdvanceTo(Tick(19))));
    assert_eq!(line(&mut restored.0, &content, HOME), "home_evening");
}
