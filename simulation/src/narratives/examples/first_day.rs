use rand_chacha::ChaCha8Rng;
use rand_core::SeedableRng;
use society_narratives::{
    Cast, Choice, CitizenId, Content, DialogueContext, Narrative, NarrativeEvent, Source, Tick,
    Visibility,
};

fn main() -> Result<(), serde_json::Error> {
    let cast = Cast {
        family: CitizenId(1),
        neighbour: CitizenId(2),
        cafe_owner: CitizenId(3),
        printer: CitizenId(4),
    };
    let player = CitizenId(5);
    let mut story = Narrative::first_day(player, cast, Tick(8));
    let mut rng = ChaCha8Rng::seed_from_u64(42);
    let content = Content::first_day()?;
    let fact = String::from("market_bus_detour");
    story.apply(NarrativeEvent::RecordFact {
        fact: fact.clone(),
        visibility: Visibility::Public,
    });
    story.apply(NarrativeEvent::LearnFact {
        citizen: cast.neighbour,
        fact,
        source: Source::Experienced,
    });
    println!("The First Day — outskirts of Nahrabad, Daryastan");
    for (hour, speaker, location, choice) in [
        (8, cast.family, "home", None),
        (9, cast.neighbour, "residential_lane", None),
        (10, cast.cafe_owner, "sun_cafe", Some(Choice::PromisePickup)),
        (
            11,
            cast.printer,
            "commercial_print_shop",
            Some(Choice::CollectMenus),
        ),
        (12, cast.cafe_owner, "sun_cafe", Some(Choice::DeliverMenus)),
        (12, cast.cafe_owner, "sun_cafe", None),
        (19, cast.family, "home", None),
    ] {
        assert!(story.apply(NarrativeEvent::AdvanceTo(Tick(hour))));
        let context = DialogueContext {
            speaker,
            listener: player,
            location,
        };
        if let Some(line) = story.dialogue(&content, context, &mut rng) {
            let name = content.speaker_name(cast, speaker).expect("scripted cast");
            println!("{hour:02}:00 {name}: {}", line.text());
        }
        if let Some(choice) = choice {
            assert!(story.choose(context, choice));
            let speech = match choice {
                Choice::PromisePickup => "I’m headed that way anyway. I’ll bring them back.",
                Choice::CollectMenus => "I’ve got the envelope. Thanks!",
                Choice::DeliverMenus => "Here you go, still in one piece.",
                Choice::DeclinePickup => "I won’t have time today.",
            };
            println!("      You: {speech}");
        }
    }
    Ok(())
}
